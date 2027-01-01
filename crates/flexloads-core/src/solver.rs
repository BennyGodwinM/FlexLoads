//! Discretised aeroelastic model and static (trim + loads) solver.
//!
//! * [`WingMesh`]   geometry and beam finite-element stiffness (independent of mass case)
//! * [`MassModel`]  mass matrix, 1 g inertia loads and normal modes for one fuel state
//! * [`AeroModel`]  steady aerodynamic influence matrices for one Mach number
//! * [`AeroelasticSolver`] trim of the flexible aircraft and internal loads recovery
//!
//! Axes: x aft, y out the right wing, z up. The wing is a cantilever beam along the (possibly
//! swept) elastic axis with three degrees of freedom per node: `w` vertical deflection,
//! `phi = dw/ds` bending slope and `theta` twist about the beam axis. The airflow sees the
//! streamwise twist `alpha = theta cos(L) - phi sin(L)`, which is what couples bending into
//! twist on a swept wing.
//!
//! The fluid-structure coupling is solved in "strip space":
//! ```text
//!   L       = q A (alpha_rigid + alpha_elastic)          aerodynamics
//!   alpha_e = CaL L + CaM M + n alpha_g                  structure
//!   (I - q CaL A) alpha_e = q CaL A alpha_rigid + ...    coupled system
//! ```
//! The matrix `(I - q CaL A)` going singular is static divergence.

use crate::model::*;
use crate::numerics::*;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

pub const RHO0: f64 = 1.225;
pub const G0: f64 = 9.80665;

/// International Standard Atmosphere (sea level to 20 km): returns (density, speed of sound).
pub fn isa(h: f64) -> (f64, f64) {
    let h = h.max(0.0);
    let (t, p) = if h <= 11000.0 {
        let t = 288.15 - 0.0065 * h;
        (t, 101325.0 * (t / 288.15).powf(5.25588))
    } else {
        (216.65, 22632.06 * (-(h - 11000.0) * 9.80665 / (287.053 * 216.65)).exp())
    };
    (p / (287.053 * t), (1.4 * 287.053 * t).sqrt())
}

pub struct WingMesh {
    pub n: usize,
    pub dof: usize,
    pub semi_span: f64,
    pub dy: f64,
    pub le: f64,
    pub cos_l: f64,
    pub sin_l: f64,
    pub sweep_ea: f64,
    pub area: f64,
    pub mac: f64,
    pub x_le_mac: f64,
    pub y_node: Vec<f64>,
    pub chord_node: Vec<f64>,
    pub x_ea_node: Vec<f64>,
    pub x_le_node: Vec<f64>,
    pub y_mid: Vec<f64>,
    pub chord_mid: Vec<f64>,
    pub x_ea_mid: Vec<f64>,
    pub x_ac_mid: Vec<f64>,
    pub x_le_mid: Vec<f64>,
    pub twist_mid: Vec<f64>,
    pub ail_frac: Vec<f64>,
    pub sec_node: Vec<SectionProps>,
    pub sec_mid: Vec<SectionProps>,
    pub k: Mat,
    pub klu: Lu,
    /// Strip mid-point operators: elastic-axis deflection and streamwise twist (rows = strips).
    pub bw: Mat,
    pub ba: Mat,
    /// Displacement per unit strip lift / strip pitching moment (dof x n).
    pub ul: Mat,
    pub um: Mat,
    /// Streamwise twist per unit strip lift / moment: the structural flexibility seen by the air.
    pub ca_l: Mat,
    pub ca_m: Mat,
    /// Strip pitching moment per unit dynamic pressure (section cm0).
    pub mcm: Vec<f64>,
    pub ail_tau: f64,
    pub ail_cm: f64,
}

/// Reduced degree-of-freedom index of node `k` (0 = w, 1 = phi, 2 = theta); `None` for the clamped root.
#[inline]
pub fn idx(node: usize, d: usize) -> Option<usize> {
    if node == 0 {
        None
    } else {
        Some(3 * (node - 1) + d)
    }
}

impl WingMesh {
    pub fn new(p: &Project) -> Result<WingMesh, String> {
        let g = &p.wing;
        let n = p.settings.strips.clamp(6, 80);
        let dof = 3 * n;
        let semi_span = g.semi_span();
        let dy = semi_span / n as f64;
        let sweep_ea = ((g.x_ea(1.0) - g.x_ea(0.0)) / semi_span).atan();
        let (cos_l, sin_l) = (sweep_ea.cos(), sweep_ea.sin());
        let le = dy / cos_l;

        let etas_node: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
        let etas_mid: Vec<f64> = (0..n).map(|i| (i as f64 + 0.5) / n as f64).collect();
        let sec_node: Vec<SectionProps> = etas_node.iter().map(|&e| p.structure.section_at(g, e)).collect();
        let sec_mid: Vec<SectionProps> = etas_mid.iter().map(|&e| p.structure.section_at(g, e)).collect();
        let chord_mid: Vec<f64> = etas_mid.iter().map(|&e| g.chord(e)).collect();

        let ail_frac: Vec<f64> = (0..n)
            .map(|i| {
                if !p.aileron.enabled {
                    return 0.0;
                }
                let a = (i as f64 / n as f64).max(p.aileron.eta_inboard);
                let b = ((i as f64 + 1.0) / n as f64).min(p.aileron.eta_outboard);
                (b - a).max(0.0) * n as f64
            })
            .collect();
        // Thin-aerofoil flap derivatives, hinge at x/c = 1 - E.
        let e = p.aileron.chord_frac.clamp(0.05, 0.6);
        let th = (2.0 * e - 1.0).acos();
        let ail_tau = 1.0 - (th - th.sin()) / PI;
        let ail_cm = -0.5 * th.sin() * (1.0 - th.cos());

        // Beam stiffness, root node clamped.
        let mut k = Mat::zeros(dof, dof);
        for el in 0..n {
            let (ei, gj, l) = (sec_mid[el].ei, sec_mid[el].gj, le);
            let kb = [
                [12.0, 6.0 * l, -12.0, 6.0 * l],
                [6.0 * l, 4.0 * l * l, -6.0 * l, 2.0 * l * l],
                [-12.0, -6.0 * l, 12.0, -6.0 * l],
                [6.0 * l, 2.0 * l * l, -6.0 * l, 4.0 * l * l],
            ];
            let bi = [idx(el, 0), idx(el, 1), idx(el + 1, 0), idx(el + 1, 1)];
            let f = ei / (l * l * l);
            for r in 0..4 {
                for c in 0..4 {
                    if let (Some(a), Some(b)) = (bi[r], bi[c]) {
                        k[(a, b)] += f * kb[r][c];
                    }
                }
            }
            let kt = gj / l;
            let t2 = idx(el + 1, 2).unwrap();
            if let Some(t1) = idx(el, 2) {
                k[(t1, t1)] += kt;
                k[(t1, t2)] -= kt;
                k[(t2, t1)] -= kt;
            }
            k[(t2, t2)] += kt;
        }
        let klu = Lu::new(&k);
        if klu.singular {
            return Err("Wing stiffness matrix is singular: check EI and GJ.".into());
        }

        let mut mesh = WingMesh {
            n,
            dof,
            semi_span,
            dy,
            le,
            cos_l,
            sin_l,
            sweep_ea,
            area: g.area(),
            mac: g.mac(),
            x_le_mac: g.x_le_mac(),
            y_node: etas_node.iter().map(|e| e * semi_span).collect(),
            chord_node: etas_node.iter().map(|&e| g.chord(e)).collect(),
            x_ea_node: etas_node.iter().map(|&e| g.x_ea(e)).collect(),
            x_le_node: etas_node.iter().map(|&e| g.x_le(e)).collect(),
            y_mid: etas_mid.iter().map(|e| e * semi_span).collect(),
            x_ea_mid: etas_mid.iter().map(|&e| g.x_ea(e)).collect(),
            x_ac_mid: etas_mid.iter().map(|&e| g.x_qc(e)).collect(),
            x_le_mid: etas_mid.iter().map(|&e| g.x_le(e)).collect(),
            twist_mid: etas_mid.iter().map(|&e| g.twist_rad(e)).collect(),
            mcm: chord_mid.iter().map(|c| g.cm0 * c * c * dy).collect(),
            chord_mid,
            ail_frac,
            sec_node,
            sec_mid,
            k,
            klu,
            bw: Mat::zeros(n, dof),
            ba: Mat::zeros(n, dof),
            ul: Mat::zeros(0, 0),
            um: Mat::zeros(0, 0),
            ca_l: Mat::zeros(0, 0),
            ca_m: Mat::zeros(0, 0),
            ail_tau,
            ail_cm,
        };

        let mut fl = Mat::zeros(dof, n);
        let mut fm = Mat::zeros(dof, n);
        for i in 0..n {
            let (w, a) = (mesh.shape_w(i, 0.5), mesh.shape_alpha(i, 0.5));
            let d_ac = mesh.x_ac_mid[i] - mesh.x_ea_mid[i];
            for d in 0..dof {
                mesh.bw[(i, d)] = w[d];
                mesh.ba[(i, d)] = a[d];
                fl[(d, i)] = w[d] - d_ac * a[d];
                fm[(d, i)] = a[d];
            }
        }
        mesh.ul = mesh.klu.solve_mat(&fl);
        mesh.um = mesh.klu.solve_mat(&fm);
        mesh.ca_l = mesh.ba.mul(&mesh.ul);
        mesh.ca_m = mesh.ba.mul(&mesh.um);
        Ok(mesh)
    }

    fn put(v: &mut [f64], node: usize, d: usize, val: f64) {
        if let Some(i) = idx(node, d) {
            v[i] += val;
        }
    }

    /// Operator returning the elastic-axis deflection at element `e`, local coordinate `xi`.
    pub fn shape_w(&self, e: usize, xi: f64) -> Vec<f64> {
        let mut v = vec![0.0; self.dof];
        let (x2, x3) = (xi * xi, xi * xi * xi);
        Self::put(&mut v, e, 0, 1.0 - 3.0 * x2 + 2.0 * x3);
        Self::put(&mut v, e, 1, self.le * (xi - 2.0 * x2 + x3));
        Self::put(&mut v, e + 1, 0, 3.0 * x2 - 2.0 * x3);
        Self::put(&mut v, e + 1, 1, self.le * (x3 - x2));
        v
    }

    /// Operator returning the streamwise twist at element `e`, local coordinate `xi`.
    pub fn shape_alpha(&self, e: usize, xi: f64) -> Vec<f64> {
        let mut v = vec![0.0; self.dof];
        let x2 = xi * xi;
        let (s, c) = (self.sin_l, self.cos_l);
        Self::put(&mut v, e, 0, -s * (-6.0 * xi + 6.0 * x2) / self.le);
        Self::put(&mut v, e, 1, -s * (1.0 - 4.0 * xi + 3.0 * x2));
        Self::put(&mut v, e + 1, 0, -s * (6.0 * xi - 6.0 * x2) / self.le);
        Self::put(&mut v, e + 1, 1, -s * (-2.0 * xi + 3.0 * x2));
        Self::put(&mut v, e, 2, c * (1.0 - xi));
        Self::put(&mut v, e + 1, 2, c * xi);
        v
    }
}

pub struct Modes {
    pub omega: Vec<f64>,
    /// Mass-normalised mode shapes, one column per mode.
    pub phi: Mat,
}

/// Wing mass distribution for one fuel state.
pub struct MassModel {
    pub wing_fuel: f64,
    pub semi_wing_mass: f64,
    pub lump_y: Vec<f64>,
    pub lump_x: Vec<f64>,
    pub lump_m: Vec<f64>,
    /// Pitch inertia of each lump about its own centre of gravity.
    pub lump_icg: Vec<f64>,
    pub m: Mat,
    /// Displacement under a 1 g downward inertia load.
    pub ug: Vec<f64>,
    /// Streamwise twist of each strip under that load.
    pub alpha_g: Vec<f64>,
    modes: Mutex<Option<Arc<Modes>>>,
}

const GAUSS_X: [f64; 4] = [0.0694318442029737, 0.3300094782075719, 0.6699905217924281, 0.9305681557970263];
const GAUSS_W: [f64; 4] = [0.1739274225687269, 0.3260725774312731, 0.3260725774312731, 0.1739274225687269];

impl MassModel {
    pub fn new(mesh: &WingMesh, p: &Project, wing_fuel_total: f64) -> MassModel {
        let g = &p.wing;
        let (n, dof) = (mesh.n, mesh.dof);
        let mut mm = MassModel {
            wing_fuel: wing_fuel_total,
            semi_wing_mass: 0.0,
            lump_y: Vec::new(),
            lump_x: Vec::new(),
            lump_m: Vec::new(),
            lump_icg: Vec::new(),
            m: Mat::zeros(dof, dof),
            ug: Vec::new(),
            alpha_g: Vec::new(),
            modes: Mutex::new(None),
        };
        let mut fg = vec![0.0; dof];

        // Fuel is spread along the tank in proportion to the local cross-section (chord squared).
        let e1 = p.fuel.eta_inboard.clamp(0.0, 1.0);
        let e2 = p.fuel.eta_outboard.clamp(e1 + 1e-3, 1.0);
        let nq = 200;
        let c2int: f64 = (0..nq)
            .map(|i| {
                let c = g.chord(e1 + (e2 - e1) * (i as f64 + 0.5) / nq as f64);
                c * c * (e2 - e1) * mesh.semi_span / nq as f64
            })
            .sum();
        let fuel_semi = (0.5 * wing_fuel_total).max(0.0);

        for el in 0..n {
            for q in 0..4 {
                let xi = GAUSS_X[q];
                let eta = (el as f64 + xi) / n as f64;
                let c = g.chord(eta);
                let s = p.structure.section_at(g, eta);
                let ms = s.mass_per_length * mesh.le * GAUSS_W[q];
                let ds = (s.cg_frac - g.elastic_axis_frac) * c;
                let df = (p.fuel.fuel_cg_frac - g.elastic_axis_frac) * c;
                let mf = if fuel_semi > 0.0 && eta >= e1 && eta <= e2 { fuel_semi * c * c / c2int * mesh.dy * GAUSS_W[q] } else { 0.0 };
                let m = ms + mf;
                if m <= 0.0 {
                    continue;
                }
                let d = (ms * ds + mf * df) / m;
                let icg = ms * (s.rg * s.rg + (ds - d) * (ds - d)) + mf * (0.0225 * c * c + (df - d) * (df - d));
                mm.add_lump(mesh, el, xi, m, d, icg, &mut fg);
                mm.lump_y.push(eta * mesh.semi_span);
                mm.lump_x.push(g.x_ea(eta) + d);
                mm.lump_m.push(m);
                mm.lump_icg.push(icg);
            }
        }
        for pm in &p.point_masses {
            if pm.mass <= 0.0 {
                continue;
            }
            let eta = pm.eta.clamp(0.0, 0.999999);
            let el = ((eta * n as f64) as usize).min(n - 1);
            let xi = eta * n as f64 - el as f64;
            mm.add_lump(mesh, el, xi, pm.mass, pm.x_offset, pm.pitch_inertia.max(0.0), &mut fg);
            mm.lump_y.push(eta * mesh.semi_span);
            mm.lump_x.push(g.x_ea(eta) + pm.x_offset);
            mm.lump_m.push(pm.mass);
            mm.lump_icg.push(pm.pitch_inertia.max(0.0));
        }
        mm.semi_wing_mass = mm.lump_m.iter().sum();
        mm.ug = mesh.klu.solve(&fg);
        mm.alpha_g = mesh.ba.mul_vec(&mm.ug);
        mm
    }

    fn add_lump(&mut self, mesh: &WingMesh, el: usize, xi: f64, m: f64, d: f64, icg: f64, fg: &mut [f64]) {
        let (bw, ba) = (mesh.shape_w(el, xi), mesh.shape_alpha(el, xi));
        // Only the six degrees of freedom of this element are non-zero.
        let lo = if el == 0 { 0 } else { 3 * (el - 1) };
        let hi = (3 * (el + 1)).min(mesh.dof);
        let bz: Vec<f64> = (0..mesh.dof).map(|i| bw[i] - d * ba[i]).collect();
        for i in lo..hi {
            fg[i] -= G0 * m * bz[i];
            for j in lo..hi {
                self.m[(i, j)] += m * bz[i] * bz[j] + icg * ba[i] * ba[j];
            }
        }
    }

    /// Normal modes, computed on first use and cached.
    pub fn modes(&self, mesh: &WingMesh, count: usize) -> Result<Arc<Modes>, String> {
        let mut guard = self.modes.lock().unwrap();
        if let Some(m) = guard.as_ref() {
            if m.omega.len() >= count.min(mesh.dof) {
                return Ok(m.clone());
            }
        }
        let (omega, phi) = generalized_eig(&mesh.k, &self.m, count)?;
        let m = Arc::new(Modes { omega, phi });
        *guard = Some(m.clone());
        Ok(m)
    }
}

/// Steady aerodynamic influence: strip lift `L = q A alpha` for symmetric (`sym`) and
/// antisymmetric (`anti`, aileron/roll) loading. The vortex lattice is one chordwise row of
/// horseshoe vortices (Weissinger L-method) with a Prandtl-Glauert stretch for Mach effects.
pub struct AeroModel {
    pub mach: f64,
    pub sym: Mat,
    pub anti: Mat,
}

impl AeroModel {
    pub fn new(mesh: &WingMesh, p: &Project, mach: f64) -> AeroModel {
        let n = mesh.n;
        let g = &p.wing;
        let beta = (1.0 - mach * mach).max(1e-4).sqrt();
        let mut sym = Mat::zeros(n, n);
        let mut anti = Mat::zeros(n, n);
        if p.settings.aero == AeroMethod::StripTheory {
            for i in 0..n {
                let v = g.cl_alpha * mesh.chord_mid[i] * mesh.dy / beta;
                sym[(i, i)] = v;
                anti[(i, i)] = v;
            }
            return AeroModel { mach, sym, anti };
        }
        let mut ds = Mat::zeros(n, n);
        let mut da = Mat::zeros(n, n);
        let cp_frac = 0.25 + g.cl_alpha / (4.0 * PI);
        for i in 0..n {
            let xc = mesh.x_le_mid[i] + cp_frac * mesh.chord_mid[i];
            let yc = beta * mesh.y_mid[i];
            for j in 0..n {
                let (e1, e2) = (j as f64 / n as f64, (j as f64 + 1.0) / n as f64);
                let (xa, ya, xb, yb) = (g.x_qc(e1), beta * mesh.y_node[j], g.x_qc(e2), beta * mesh.y_node[j + 1]);
                let direct = horseshoe(xc, yc, xa, ya, xb, yb);
                let image = horseshoe(xc, yc, xb, -yb, xa, -ya);
                ds[(i, j)] = direct + image;
                da[(i, j)] = direct - image;
            }
        }
        let (inv_s, inv_a) = (Lu::new(&ds).inverse(), Lu::new(&da).inverse());
        for i in 0..n {
            for j in 0..n {
                sym[(i, j)] = -2.0 * mesh.dy * inv_s[(i, j)] / beta;
                anti[(i, j)] = -2.0 * mesh.dy * inv_a[(i, j)] / beta;
            }
        }
        AeroModel { mach, sym, anti }
    }
}

/// Upwash at (x, y) from a unit horseshoe vortex with bound segment A-B and legs trailing to +x.
fn horseshoe(x: f64, y: f64, xa: f64, ya: f64, xb: f64, yb: f64) -> f64 {
    let (r1x, r1y, r2x, r2y) = (x - xa, y - ya, x - xb, y - yb);
    let (r1, r2) = (r1x.hypot(r1y), r2x.hypot(r2y));
    let mut w = 0.0;
    let cross = r1x * r2y - r1y * r2x;
    if cross.abs() > 1e-12 && r1 > 1e-12 && r2 > 1e-12 {
        let (r0x, r0y) = (xb - xa, yb - ya);
        w += (r0x * (r1x / r1 - r2x / r2) + r0y * (r1y / r1 - r2y / r2)) / cross;
    }
    if r1y.abs() > 1e-12 {
        w -= (1.0 + r1x / r1) / r1y;
    }
    if r2y.abs() > 1e-12 {
        w += (1.0 + r2x / r2) / r2y;
    }
    w / (4.0 * PI)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum CaseType {
    Maneuver,
    Gust,
    Roll,
    Level,
    Mission,
    /// A case entered by the user.
    Custom,
    /// Peak loads of the dynamic gust response about 1 g flight: the largest shear, bending
    /// and torque at every station, which need not occur at the same instant.
    DynamicGust,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct LoadCase {
    pub id: usize,
    pub label: String,
    pub case_type: CaseType,
    pub mass_name: String,
    pub gross_mass: f64,
    pub wing_fuel: f64,
    pub cg_frac: f64,
    pub altitude: f64,
    pub veas: f64,
    pub nz: f64,
    pub aileron_deg: f64,
    pub gust_ude: f64,
}

#[derive(Clone, Debug)]
pub struct CaseResult {
    pub case: LoadCase,
    pub mach: f64,
    pub vtas: f64,
    pub q: f64,
    pub alpha_deg: f64,
    pub tail_load: f64,
    pub cl: f64,
    pub cl_alpha_rigid: f64,
    pub cl_alpha_flex: f64,
    pub max_section_cl: f64,
    pub stall_limited: bool,
    pub mach_clamped: bool,
    /// Per strip.
    pub lift: Vec<f64>,
    pub cl_section: Vec<f64>,
    pub twist_elastic: Vec<f64>,
    /// Per node.
    pub shear: Vec<f64>,
    pub bending: Vec<f64>,
    pub torque: Vec<f64>,
    pub deflection: Vec<f64>,
    pub node_twist: Vec<f64>,
    pub margin: Vec<f64>,
    pub min_margin: f64,
    pub min_margin_node: usize,
    pub min_margin_mode: String,
    pub tip_deflection: f64,
    pub tip_twist_deg: f64,
}

pub struct AeroelasticSolver {
    pub p: Project,
    pub mesh: WingMesh,
    aero_cache: Mutex<HashMap<i64, Arc<AeroModel>>>,
    mass_cache: Mutex<HashMap<i64, Arc<MassModel>>>,
}

fn coupled(ca_l: &Mat, a: &Mat, q: f64) -> (Mat, Mat) {
    let ca = ca_l.mul(a);
    let n = a.r;
    let mut s = Mat::zeros(n, n);
    for i in 0..n {
        for j in 0..n {
            s[(i, j)] = if i == j { 1.0 } else { 0.0 } - q * ca[(i, j)];
        }
    }
    (s, ca)
}

impl AeroelasticSolver {
    pub fn new(p: &Project) -> Result<AeroelasticSolver, String> {
        Ok(AeroelasticSolver { p: p.clone(), mesh: WingMesh::new(p)?, aero_cache: Mutex::new(HashMap::new()), mass_cache: Mutex::new(HashMap::new()) })
    }

    pub fn aero(&self, mach: f64) -> Arc<AeroModel> {
        let key = (mach * 500.0).round() as i64;
        if let Some(a) = self.aero_cache.lock().unwrap().get(&key) {
            return a.clone();
        }
        let built = Arc::new(AeroModel::new(&self.mesh, &self.p, key as f64 / 500.0));
        self.aero_cache.lock().unwrap().entry(key).or_insert(built).clone()
    }

    pub fn mass(&self, wing_fuel: f64) -> Arc<MassModel> {
        let key = (wing_fuel * 10.0).round() as i64;
        if let Some(m) = self.mass_cache.lock().unwrap().get(&key) {
            return m.clone();
        }
        let built = Arc::new(MassModel::new(&self.mesh, &self.p, wing_fuel));
        self.mass_cache.lock().unwrap().entry(key).or_insert(built).clone()
    }

    /// Returns (Mach used for aerodynamics, true airspeed, true Mach). The aerodynamic Mach is
    /// capped at the Prandtl-Glauert validity limit.
    pub fn effective_mach(&self, altitude: f64, veas: f64) -> (f64, f64, f64) {
        let (rho, a) = isa(altitude);
        let vtas = veas * (RHO0 / rho).sqrt();
        let true_mach = vtas / a;
        (true_mach.min(self.p.settings.max_mach_pg), vtas, true_mach)
    }

    /// Aircraft lift-curve slope of the rigid and of the flexible wing at a flight point [1/rad].
    pub fn lift_slopes(&self, altitude: f64, veas: f64) -> (f64, f64) {
        let n = self.mesh.n;
        let (mach, _, _) = self.effective_mach(altitude, veas);
        let q = 0.5 * RHO0 * veas * veas;
        let aero = self.aero(mach);
        let (s, ca) = coupled(&self.mesh.ca_l, &aero.sym, q);
        let ones = vec![1.0; n];
        let rhs: Vec<f64> = ca.mul_vec(&ones).iter().map(|v| v * q).collect();
        let e = Lu::new(&s).solve(&rhs);
        let tot: Vec<f64> = e.iter().map(|v| 1.0 + v).collect();
        let sr: f64 = aero.sym.mul_vec(&ones).iter().sum();
        let sf: f64 = aero.sym.mul_vec(&tot).iter().sum();
        (2.0 * sr / self.mesh.area, 2.0 * sf / self.mesh.area)
    }

    pub fn solve(&self, lc: &LoadCase) -> CaseResult {
        let me = &self.mesh;
        let p = &self.p;
        let n = me.n;
        let (mach, vtas, true_mach) = self.effective_mach(lc.altitude, lc.veas);
        let q = 0.5 * RHO0 * lc.veas * lc.veas;
        let aero = self.aero(mach);
        let mass = self.mass(lc.wing_fuel);
        let weight = lc.gross_mass * G0;

        let (s, ca) = coupled(&me.ca_l, &aero.sym, q);
        let lu = Lu::new(&s);
        let ones = vec![1.0; n];
        let ra: Vec<f64> = ca.mul_vec(&ones).iter().map(|v| v * q).collect();
        let rm = me.ca_m.mul_vec(&me.mcm);
        let r0: Vec<f64> = ca.mul_vec(&me.twist_mid).iter().zip(&rm).map(|(a, b)| q * (a + b)).collect();
        let (ea, e0, en) = (lu.solve(&ra), lu.solve(&r0), lu.solve(&mass.alpha_g));

        let ta: Vec<f64> = ea.iter().map(|v| 1.0 + v).collect();
        let t0: Vec<f64> = e0.iter().zip(&me.twist_mid).map(|(e, t)| e + t).collect();
        let la: Vec<f64> = aero.sym.mul_vec(&ta).iter().map(|v| v * q).collect();
        let l0: Vec<f64> = aero.sym.mul_vec(&t0).iter().map(|v| v * q).collect();
        let ln: Vec<f64> = aero.sym.mul_vec(&en).iter().map(|v| v * q).collect();
        let lrig = aero.sym.mul_vec(&ones);
        let xcg = me.x_le_mac + lc.cg_frac * me.mac;
        let (mut s_la, mut s_l0, mut s_ln, mut m_a, mut m_0, mut m_n, mut s_rigid) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for i in 0..n {
            let arm = xcg - me.x_ac_mid[i];
            s_la += 2.0 * la[i];
            s_l0 += 2.0 * l0[i];
            s_ln += 2.0 * ln[i];
            s_rigid += 2.0 * lrig[i];
            m_a += 2.0 * la[i] * arm;
            m_0 += 2.0 * (l0[i] * arm + q * me.mcm[i]);
            m_n += 2.0 * ln[i] * arm;
        }
        // Two equations (vertical force, pitching moment about the CG), two unknowns (alpha, tail load).
        let lt = me.x_le_mac + 0.25 * me.mac + p.tail.arm - xcg;
        let nz = lc.nz;
        let rhs1 = nz * weight - s_l0 - s_ln * nz;
        let rhs2 = -m_0 - m_n * nz;
        let den = m_a + lt * s_la;
        let (alpha, tail) = if p.tail.enabled {
            let alpha = if den.abs() > 1e-9 { (rhs2 + lt * rhs1) / den } else { 0.0 };
            (alpha, rhs1 - s_la * alpha)
        } else {
            // No balancing surface: the wing carries the whole load and pitch is left untrimmed.
            (if s_la.abs() > 1e-9 { rhs1 / s_la } else { 0.0 }, 0.0)
        };
        let cl = if q > 1e-9 { nz * weight / (q * me.area) } else { 0.0 };

        let mut lift: Vec<f64> = (0..n).map(|i| alpha * la[i] + l0[i] + nz * ln[i]).collect();
        let mut twist: Vec<f64> = (0..n).map(|i| alpha * ea[i] + e0[i] + nz * en[i]).collect();
        let mut mom: Vec<f64> = me.mcm.iter().map(|m| q * m).collect();

        // Antisymmetric aileron increment (roll initiation; +delta = down-going aileron on this wing).
        if p.aileron.enabled && lc.aileron_deg.abs() > 1e-9 {
            let delta = lc.aileron_deg * PI / 180.0;
            let (s2, ca2) = coupled(&me.ca_l, &aero.anti, q);
            let tau: Vec<f64> = me.ail_frac.iter().map(|f| me.ail_tau * f).collect();
            let md: Vec<f64> = (0..n).map(|i| me.ail_cm * me.chord_mid[i] * me.chord_mid[i] * me.dy * me.ail_frac[i]).collect();
            let rdm = me.ca_m.mul_vec(&md);
            let rd: Vec<f64> = ca2.mul_vec(&tau).iter().zip(&rdm).map(|(a, b)| q * (a + b)).collect();
            let ed = Lu::new(&s2).solve(&rd);
            let tt: Vec<f64> = tau.iter().zip(&ed).map(|(a, b)| a + b).collect();
            let ld = aero.anti.mul_vec(&tt);
            for i in 0..n {
                lift[i] += q * ld[i] * delta;
                twist[i] += ed[i] * delta;
                mom[i] += q * md[i] * delta;
            }
        }

        let cl_section: Vec<f64> = (0..n).map(|i| if q > 1e-9 { lift[i] / (q * me.chord_mid[i] * me.dy) } else { 0.0 }).collect();
        let max_section_cl = cl_section.iter().fold(0.0_f64, |m, &v| if v.abs() > m.abs() { v } else { m });

        // Deformed shape.
        let mut deflection = vec![0.0; n + 1];
        let mut node_twist = vec![0.0; n + 1];
        let mut u = vec![0.0; me.dof];
        for d in 0..me.dof {
            let mut sum = nz * mass.ug[d];
            for i in 0..n {
                sum += me.ul[(d, i)] * lift[i] + me.um[(d, i)] * mom[i];
            }
            u[d] = sum;
        }
        for k in 1..=n {
            deflection[k] = u[3 * (k - 1)];
            node_twist[k] = me.cos_l * u[3 * (k - 1) + 2] - me.sin_l * u[3 * (k - 1) + 1];
        }

        // Internal loads: cut the wing at each node and sum everything outboard.
        let (mut shear, mut bending, mut torque) = (vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
        let ng = nz * G0;
        for k in 0..=n {
            let (yk, xk) = (me.y_node[k], me.x_ea_node[k]);
            let (mut f, mut mx, mut my) = (0.0, 0.0, 0.0);
            for i in k..n {
                f += lift[i];
                mx += (me.y_mid[i] - yk) * lift[i];
                my += -(me.x_ac_mid[i] - xk) * lift[i] + mom[i];
            }
            for j in 0..mass.lump_m.len() {
                if mass.lump_y[j] <= yk {
                    continue;
                }
                let fi = -ng * mass.lump_m[j];
                f += fi;
                mx += (mass.lump_y[j] - yk) * fi;
                my += -(mass.lump_x[j] - xk) * fi;
            }
            shear[k] = f;
            bending[k] = mx * me.cos_l - my * me.sin_l;
            torque[k] = mx * me.sin_l + my * me.cos_l;
        }

        let mut r = CaseResult {
            case: lc.clone(),
            mach: true_mach,
            vtas,
            q,
            alpha_deg: alpha * 180.0 / PI,
            tail_load: tail,
            cl,
            cl_alpha_rigid: s_rigid / me.area,
            cl_alpha_flex: if q > 1e-9 { s_la / (q * me.area) } else { s_rigid / me.area },
            max_section_cl,
            stall_limited: cl > p.criteria.cl_max * 1.03 || cl < p.criteria.cl_min * 1.03,
            mach_clamped: true_mach > mach + 1e-9,
            lift,
            cl_section,
            twist_elastic: twist,
            shear,
            bending,
            torque,
            tip_deflection: deflection[n],
            tip_twist_deg: node_twist[n] * 180.0 / PI,
            deflection,
            node_twist,
            margin: vec![f64::NAN; n + 1],
            min_margin: f64::NAN,
            min_margin_node: 0,
            min_margin_mode: String::new(),
        };
        self.compute_margins(&mut r);
        r
    }

    /// Replaces the shear, bending and torque of a solved case and works out its margins
    /// again. Everything else in the case is left as it was.
    pub fn with_loads(&self, mut r: CaseResult, shear: Vec<f64>, bending: Vec<f64>, torque: Vec<f64>) -> CaseResult {
        r.shear = shear;
        r.bending = bending;
        r.torque = torque;
        r.min_margin = f64::NAN;
        r.min_margin_node = 0;
        r.min_margin_mode = String::new();
        self.compute_margins(&mut r);
        r
    }

    /// Margins of safety at ultimate load: MS = allowable / (factor x applied) - 1.
    fn compute_margins(&self, r: &mut CaseResult) {
        let st = &self.p.structure;
        let uf = self.p.criteria.ultimate_factor;
        for k in 0..=self.mesh.n {
            let sec = &self.mesh.sec_node[k];
            let (mb, tq, sh) = (r.bending[k].abs() * uf, r.torque[k].abs() * uf, r.shear[k].abs() * uf);
            let mut ms = f64::NAN;
            let mut mode = "";
            if sec.has_box {
                let sigma = mb * 0.5 * sec.box_height / sec.inertia;
                let q_t = tq / (2.0 * sec.enclosed_area);
                let tau_skin = q_t / sec.skin_t;
                let tau_web = (q_t + sh / (2.0 * sec.box_height)) / sec.web_t;
                let mut fc = st.fcy;
                let mut buckling = false;
                if st.check_skin_buckling && st.stringer_pitch > 0.0 {
                    let scr = st.buckling_k * st.e * (sec.skin_t / st.stringer_pitch).powi(2);
                    if scr < fc {
                        fc = scr;
                        buckling = true;
                    }
                }
                ms = f64::INFINITY;
                if sigma > 1.0 {
                    let mt = st.ftu / sigma - 1.0;
                    if mt < ms {
                        ms = mt;
                        mode = "Cover tension";
                    }
                    let (rc, rs) = (sigma / fc, tau_skin / st.fsu);
                    let mc = 2.0 / (rc + (rc * rc + 4.0 * rs * rs).sqrt()) - 1.0;
                    if mc < ms {
                        ms = mc;
                        mode = match (buckling, rs > 0.3 * rc) {
                            (true, true) => "Skin buckling + shear",
                            (true, false) => "Skin buckling",
                            (false, true) => "Cover compression + shear",
                            (false, false) => "Cover compression",
                        };
                    }
                }
                if tau_web > 1.0 {
                    let mw = st.fsu / tau_web - 1.0;
                    if mw < ms {
                        ms = mw;
                        mode = "Spar web shear";
                    }
                }
            } else if sec.mb_allow > 0.0 || sec.t_allow > 0.0 {
                let rb = if sec.mb_allow > 0.0 { mb / sec.mb_allow } else { 0.0 };
                let rt = if sec.t_allow > 0.0 { tq / sec.t_allow } else { 0.0 };
                let rr = rb.hypot(rt);
                ms = if rr > 1e-9 { 1.0 / rr - 1.0 } else { f64::INFINITY };
                mode = "Bending-torsion interaction";
            }
            if !ms.is_nan() {
                ms = ms.min(99.0);
            }
            r.margin[k] = ms;
            if !ms.is_nan() && (r.min_margin.is_nan() || ms < r.min_margin) {
                r.min_margin = ms;
                r.min_margin_node = k;
                r.min_margin_mode = mode.to_string();
            }
        }
    }
}
