//! Validation suite. Every check compares the solver with a closed-form result or a published
//! benchmark, so a regression in the numerics is caught by `flexloads-cli selftest`, by
//! `cargo test`, or from Learn > Validation in the workbench.

use crate::model::*;
use crate::numerics::*;
use crate::gust;
use crate::solver::*;
use crate::stability;
use std::f64::consts::PI;

#[derive(Clone, Debug)]
pub struct TestResult {
    pub name: String,
    pub source: String,
    pub reference: f64,
    pub computed: f64,
    pub tolerance_pct: f64,
    pub pass: bool,
}

impl TestResult {
    pub fn error_pct(&self) -> f64 {
        if self.reference.abs() > 1e-12 {
            100.0 * (self.computed - self.reference) / self.reference
        } else {
            self.computed - self.reference
        }
    }
}

fn check(r: &mut Vec<TestResult>, name: &str, reference: f64, computed: f64, tol_pct: f64, source: &str) {
    let pass = !computed.is_nan() && (computed - reference).abs() <= reference.abs() * tol_pct / 100.0 + 1e-12;
    r.push(TestResult { name: name.into(), source: source.into(), reference, computed, tolerance_pct: tol_pct, pass });
}

fn closest(values: &[f64], target: f64) -> f64 {
    values.iter().cloned().fold(f64::NAN, |best, v| if best.is_nan() || (v - target).abs() < (best - target).abs() { v } else { best })
}

fn rigid_slope(p: &Project, mach: f64) -> f64 {
    let mesh = WingMesh::new(p).unwrap();
    let a = AeroModel::new(&mesh, p, mach);
    2.0 * a.sym.d.iter().sum::<f64>() / mesh.area
}

pub fn run() -> Vec<TestResult> {
    let mut r = Vec::new();

    // --- numerics ---------------------------------------------------------------------------
    let (c02, c10) = (theodorsen(0.2), theodorsen(1.0));
    check(&mut r, "Theodorsen F(k=0.2)", 0.7276, c02.re, 0.1, "Theodorsen, NACA Report 496 tables");
    check(&mut r, "Theodorsen G(k=0.2)", -0.1886, c02.im, 0.1, "Theodorsen, NACA Report 496 tables");
    check(&mut r, "Theodorsen F(k=1.0)", 0.5394, c10.re, 0.1, "Theodorsen, NACA Report 496 tables");
    check(&mut r, "Theodorsen G(k=1.0)", -0.1003, c10.im, 0.1, "Theodorsen, NACA Report 496 tables");

    // Companion matrix of (x-1)(x-2)(x-3)(x^2+4): eigenvalues 1, 2, 3, +/-2i.
    let coef = [-24.0, 44.0, -30.0, 15.0, -6.0];
    let mut comp = Mat::zeros(5, 5);
    for i in 0..4 {
        comp[(i + 1, i)] = 1.0;
    }
    for i in 0..5 {
        comp[(i, 4)] = -coef[i];
    }
    let ev = eigenvalues_real(&comp);
    check(&mut r, "Complex QR: largest imaginary part", 2.0, ev.iter().map(|e| e.im.abs()).fold(0.0, f64::max), 1e-6, "Companion matrix with known roots");
    check(&mut r, "Complex QR: trace of eigenvalues", 6.0, ev.iter().map(|e| e.re).sum(), 1e-6, "Companion matrix with known roots");

    // --- structure --------------------------------------------------------------------------
    let g = goland_wing();
    let mesh = WingMesh::new(&g).unwrap();
    let (l, ei, gj) = (mesh.semi_span, 9.77e6, 0.987e6);
    let u = mesh.klu.solve(&mesh.shape_w(mesh.n - 1, 1.0));
    check(&mut r, "Cantilever tip deflection, unit tip load [m/N]", l.powi(3) / (3.0 * ei), u[idx(mesh.n, 0).unwrap()], 0.01, "Euler-Bernoulli beam: P L^3 / 3EI");
    let mut tip_torque = vec![0.0; mesh.dof];
    tip_torque[idx(mesh.n, 2).unwrap()] = 1.0;
    let ut = mesh.klu.solve(&tip_torque);
    check(&mut r, "Cantilever tip twist, unit tip torque [rad/Nm]", l / gj, ut[idx(mesh.n, 2).unwrap()], 0.01, "St Venant torsion: T L / GJ");

    // Uncoupled frequencies: put the section CG on the elastic axis.
    let mut gu = goland_wing();
    gu.structure.section_cg_frac = gu.wing.elastic_axis_frac;
    let mesh_u = WingMesh::new(&gu).unwrap();
    let mass_u = MassModel::new(&mesh_u, &gu, 0.0);
    let wu = mass_u.modes(&mesh_u, 6).unwrap();
    let m = 35.71;
    let rg = gu.structure.radius_gyration_frac * 1.8288;
    let ia = m * rg * rg;
    let beam = (ei / (m * l.powi(4))).sqrt();
    let wt1 = PI / (2.0 * l) * (gj / ia).sqrt();
    check(&mut r, "Cantilever 1st bending frequency [rad/s]", 3.516015 * beam, closest(&wu.omega, 3.516015 * beam), 0.2, "Exact: 3.516 sqrt(EI / m L^4)");
    check(&mut r, "Cantilever 2nd bending frequency [rad/s]", 22.0345 * beam, closest(&wu.omega, 22.0345 * beam), 0.2, "Exact: 22.03 sqrt(EI / m L^4)");
    check(&mut r, "Cantilever 1st torsion frequency [rad/s]", wt1, closest(&wu.omega, wt1), 0.2, "Exact: (pi / 2L) sqrt(GJ / I_alpha)");

    let mass_g = MassModel::new(&mesh, &g, 0.0);
    let wg = mass_g.modes(&mesh, 6).unwrap();
    check(&mut r, "Goland wing coupled mode 1 [Hz]", 7.66, wg.omega[0] / (2.0 * PI), 1.0, "Commonly published Goland wing modal data");
    check(&mut r, "Goland wing coupled mode 2 [Hz]", 15.24, wg.omega[1] / (2.0 * PI), 1.0, "Commonly published Goland wing modal data");
    check(&mut r, "Goland semi-wing mass [kg]", m * l, mass_g.semi_wing_mass, 0.01, "m L");

    // --- aerodynamics -----------------------------------------------------------------------
    let mut rect = goland_wing();
    rect.settings.aero = AeroMethod::VortexLattice;
    rect.settings.strips = 40;
    rect.wing.span = 6.0;
    rect.wing.root_chord = 1.0;
    rect.wing.tip_chord = 1.0;
    check(&mut r, "Vortex lattice CL-alpha, rectangular AR 6 [1/rad]", 4.45, rigid_slope(&rect, 0.0), 6.0, "Lifting-line 4.52, lifting-surface 4.3 to 4.4");
    rect.wing.span = 400.0;
    check(&mut r, "Vortex lattice CL-alpha, AR 400 (2-D limit) [1/rad]", 2.0 * PI * 400.0 / 402.0, rigid_slope(&rect, 0.0), 2.5, "Thin-aerofoil theory: 2 pi AR / (AR + 2)");
    rect.wing.span = 6.0;
    let (a0, a6) = (rigid_slope(&rect, 0.0), rigid_slope(&rect, 0.6));
    let helm = |beta2: f64| 2.0 * PI * 6.0 / (2.0 + (36.0 * beta2 + 4.0_f64).sqrt());
    check(&mut r, "Compressibility ratio CL-alpha(M 0.6) / CL-alpha(0)", helm(0.64) / helm(1.0), a6 / a0, 2.0, "Prandtl-Glauert via the Helmbold equation");

    // --- aeroelasticity (Goland wing, strip theory, sea level) ------------------------------
    let sol = AeroelasticSolver::new(&g).unwrap();
    let e_off = 0.08 * 1.8288;
    let qd = (PI / (2.0 * l)).powi(2) * gj / (1.8288 * e_off * 2.0 * PI);
    let qdc = stability::divergence_q(&sol.mesh, &sol.aero(0.0).sym);
    check(&mut r, "Goland divergence speed [m/s]", (2.0 * qd / RHO0).sqrt(), (2.0 * qdc / RHO0).sqrt(), 1.0, "Closed form: q_D = (pi/2L)^2 GJ / (c e a0)");
    let fl = stability::flutter(&mesh, &mass_g, 0.33, 2.0 * PI, RHO0, 220.0, 220, 6, 0.0).unwrap();
    check(&mut r, "Goland flutter speed [m/s]", 137.2, fl.speed_tas, 3.0, "Goland and Luke 1948, exact strip theory");
    check(&mut r, "Goland flutter frequency [rad/s]", 70.7, fl.freq_hz * 2.0 * PI, 4.0, "Goland and Luke 1948, exact strip theory");

    // --- trim equilibrium (regional transport) ----------------------------------------------
    let t = regional_transport();
    let ts = AeroelasticSolver::new(&t).unwrap();
    let lc = LoadCase {
        id: 1,
        label: "check".into(),
        case_type: CaseType::Maneuver,
        mass_name: "MTOW".into(),
        gross_mass: 38000.0,
        wing_fuel: 6000.0,
        cg_frac: 0.25,
        altitude: 3000.0,
        veas: 150.0,
        nz: 2.5,
        aileron_deg: 0.0,
        gust_ude: 0.0,
    };
    let cr = ts.solve(&lc);
    let lift: f64 = cr.lift.iter().map(|v| 2.0 * v).sum();
    check(&mut r, "Trim: wing lift + tail load = n W [N]", 2.5 * 38000.0 * G0, lift + cr.tail_load, 1e-6, "Vertical force equilibrium");
    let tm = ts.mass(6000.0);
    check(&mut r, "Root shear = lift - n g m (semi-wing) [N]", lift / 2.0 - 2.5 * G0 * tm.semi_wing_mass, cr.shear[0], 1e-6, "Free body of the semi-wing");
    check(&mut r, "Aft sweep: flexible / rigid lift slope below 1", 1.0, if cr.cl_alpha_flex < cr.cl_alpha_rigid { 1.0 } else { 0.0 }, 0.0, "Bend-twist wash-out of a swept-back wing");

    // --- dynamic gust -----------------------------------------------------------------------
    for mu in [15.0, 40.0, 120.0] {
        let kg = gust::rigid_gust_factor(&sol, mu, gust::PRATT_GRADIENT_CHORDS).unwrap_or(f64::NAN);
        check(&mut r, &format!("Gust factor of the rigid aircraft, mass ratio {:.0}", mu), gust::pratt_factor(mu), kg, 2.5, "Pratt and Walker, NACA Report 1206: 0.88 mu / (5.3 + mu), itself a curve fit");
    }
    let mut tg = regional_transport();
    tg.settings.modes = 12;
    let (lift_end, lift_static) = gust::steady_gust_lift(&AeroelasticSolver::new(&tg).unwrap(), 6000.0, 3000.0, 150.0, 5.0).unwrap_or((f64::NAN, f64::NAN));
    check(&mut r, "Sharp-edged gust on an aircraft too heavy to move: final wing lift [N]", lift_static, lift_end, 0.5, "Static aeroelastic solution of the same wing");
    // A flexible aircraft in a sharp-edged gust, against the solution published with the method
    // of NACA Report 1010. The reference values were measured on the report's figures 9 and 10
    // (scanned at 300 dots per inch), which fixes them to about 2 %.
    let src = "Houbolt, NACA Report 1010 (1951), example aircraft, figures 9 and 10 (read from the figures to about 2 %)";
    let (ht, hw, hm) = gust::houbolt_response().unwrap_or((vec![0.0], vec![vec![f64::NAN]; 6], vec![f64::NAN]));
    let at = |x: &[f64], time: f64| x[(0..ht.len()).min_by(|a, b| (ht[*a] - time).abs().total_cmp(&(ht[*b] - time).abs())).unwrap_or(0).min(x.len() - 1)];
    check(&mut r, "Flexible aircraft in a sharp-edged gust: fuselage rise after 0.18 s [in]", 0.98, at(&hw[0], 0.18), 5.0, src);
    check(&mut r, "Flexible aircraft in a sharp-edged gust: mid-wing deflection after 0.18 s [in]", 3.04, at(&hw[3], 0.18), 5.0, src);
    check(&mut r, "Flexible aircraft in a sharp-edged gust: outer-wing deflection after 0.18 s [in]", 5.84, at(&hw[5], 0.18), 5.0, src);
    check(&mut r, "Flexible aircraft in a sharp-edged gust: wing bending moment after 0.16 s [lb in]", 1.050e6, at(&hm, 0.16), 5.0, src);

    // Tuned discrete gust: the velocities of the rule, worked by hand from its formulas.
    // 30 000 ft: 44 - 23.14 x 15 000 / 45 000. Sea level, Zmo 40 000 ft, R1 0.8, R2 0.75:
    // Fgz 0.84, Fgm sqrt(0.75 tan 36 deg) = 0.73818. H = 30 ft: 56 x 0.78909 x (30 / 350)^(1/6).
    let src = "14 CFR 25.341(a)(4) to (6), Amendment 25-141, worked by hand";
    let (ft, zmo) = (0.3048, 40000.0 * 0.3048);
    let fg = gust::flight_profile_factor(0.0, zmo, 0.8, 0.75);
    check(&mut r, "Tuned gust: reference gust velocity at 30 000 ft [ft/s EAS]", 36.2867, gust::reference_gust_velocity(30000.0 * ft) / ft, 0.01, src);
    check(&mut r, "Tuned gust: flight profile alleviation factor at sea level", 0.789089, fg, 0.01, src);
    check(&mut r, "Tuned gust: design gust velocity for a 30 ft gradient at sea level [ft/s EAS]", 29.3420, gust::design_gust_velocity(gust::reference_gust_velocity(0.0), fg, 30.0 * ft) / ft, 0.01, src);
    rotor_checks(&mut r);
    r
}

fn rotor_checks(r: &mut Vec<TestResult>) {
    use crate::rotor::*;
    // --- rotating beam ----------------------------------------------------------------------
    // Uniform cantilever, unit properties: frequencies in units of sqrt(EI / m L^4).
    let unit = Blade { radius: 1.0, root_cutout: 0.0, mode: BladeMode::Direct, mass_root: 1.0, mass_tip: 1.0, ei_root: 1.0, ei_tip: 1.0, ea_root: 1.0, ea_tip: 1.0, pitch_ratio: 0.0, hub: HubType::Hingeless, ..Default::default() };
    let bm = BladeModel::new(&unit, 40);
    let src = "Wright et al. (1982), rotating uniform beam";
    for (speed, first, second) in [(0.0, 3.5160, 22.0345), (4.0, 5.5850, 24.2734), (12.0, 13.1702, 37.6031)] {
        let ms = bm.modes(speed, 2).unwrap();
        check(r, &format!("Rotating beam, speed {:.0}: 1st flap frequency", speed), first, ms.omega[0], 0.05, src);
        check(r, &format!("Rotating beam, speed {:.0}: 2nd flap frequency", speed), second, ms.omega[1], 0.05, src);
    }
    check(r, "Centrifugal tension at the root of a uniform blade", 0.5, bm.tension1[0], 1e-6, "T = m W^2 R^2 / 2");

    // Stiff hinged blade: rigid flapping at sqrt(1 + 3e / 2(1 - e)) per revolution.
    let e = 0.05;
    let hinged = Blade { radius: 5.0, root_cutout: e, n_blades: 4, chord_root: 0.3, chord_tip: 0.3, twist_root_deg: 0.0, twist_tip_deg: 0.0, hub: HubType::Articulated, mass_root: 6.0, mass_tip: 6.0, ei_root: 1.0e9, ei_tip: 1.0e9, ea_root: 1.0e9, ea_tip: 1.0e9, cd0: 0.0, cd2: 0.0, tip_loss: false, cl_max: 10.0, ..unit.clone() };
    let hm = BladeModel::new(&hinged, 24);
    let rot = 40.0;
    let hms = hm.modes(rot, 3).unwrap();
    check(r, "Hinged rigid blade: flap frequency per revolution", (1.0 + 1.5 * e / (1.0 - e)).sqrt(), hms.omega[0] / rot, 0.02, "Rigid-blade flapping with hinge offset");

    // --- hover aerodynamics -----------------------------------------------------------------
    // Untwisted blade at fixed pitch, no tip loss, no drag, incompressible: annular momentum
    // theory gives the inflow in closed form; thrust and induced power follow by quadrature.
    let (rho, theta) = (1.225, 8.0f64.to_radians());
    let flow = Flow { rho, a: 1.0e9, vx: 0.0, vz: 0.0 };
    let c = Controls { omega: rot, theta0: theta, ..Default::default() };
    let resp = respond(&hinged, &hm, &hms, flow, c, 72, &mut State::default(), true);
    let (nb, rad, chord) = (4.0, 5.0, 0.3);
    let sa = nb * chord / (PI * rad) * hinged.cl_alpha;
    let (mut t_ref, mut p_ref) = (0.0, 0.0);
    let steps = 20000;
    for i in 0..steps {
        let x = e + (1.0 - e) * (i as f64 + 0.5) / steps as f64;
        let lam = sa / 16.0 * ((1.0 + 32.0 * theta * x / sa).sqrt() - 1.0);
        let dt = nb * 0.5 * rho * (rot * rad * x).powi(2) * chord * hinged.cl_alpha * (theta - lam / x) * rad * (1.0 - e) / steps as f64;
        t_ref += dt;
        p_ref += dt * lam * rot * rad;
    }
    check(r, "Hover thrust, blade-element momentum theory [N]", t_ref, resp.thrust, 1.5, "Closed-form annular inflow, quadrature");
    check(r, "Hover induced power = thrust x inflow [W]", p_ref, resp.torque * rot, 2.0, "Momentum theory energy balance");
    let ideal = resp.thrust.powf(1.5) / (2.0 * rho * PI * rad * rad).sqrt();
    check(r, "Hover power above the ideal (momentum) power", 1.0, if resp.torque * rot > ideal { 1.0 } else { 0.0 }, 0.0, "Actuator-disc lower bound");
    // A hinge carries no moment: air load and centrifugal force balance about it.
    let aero: f64 = resp.lift_mean.iter().zip(&hm.r_mid).map(|(l, rm)| l * hm.dr * (rm - hm.r_node[0])).sum();
    check(r, "Flap hinge moment vanishes (fraction balanced)", 1.0, 1.0 - resp.bend_max[0].abs().max(resp.bend_min[0].abs()) / aero, 0.5, "Force summation at the flap hinge");

    // Pre-cone: a stiff clamped blade spinning without air load is bent toward the hub plane by
    // the centrifugal component across its axis.
    let beta = 2.0f64.to_radians();
    let coned = Blade { hub: HubType::Hingeless, precone_deg: 2.0, ..hinged.clone() };
    let cm = BladeModel::new(&coned, 24);
    let cms = cm.modes(rot, 3).unwrap();
    let still = Flow { rho: 1.0e-12, a: 1.0e9, vx: 0.0, vz: 0.0 };
    let cr = respond(&coned, &cm, &cms, still, Controls { omega: rot, ..Default::default() }, 72, &mut State::default(), true);
    let r0 = e * rad;
    let m_ref = -6.0 * rot * rot * beta * (rad.powi(3) / 3.0 - r0 * rad * rad / 2.0 + r0.powi(3) / 6.0);
    check(r, "Pre-coned stiff blade, no air load: root moment [N m]", m_ref, cr.bend_max[0], 0.5, "Integral of m W^2 r beta (r - r0)");

    let vh = (1000.0f64 / (2.0 * rho * 10.0)).sqrt();
    check(r, "Glauert inflow at V = 2 vh (ratio to hover)", 0.485868, momentum_inflow(1000.0, rho, 10.0, 2.0 * vh, 0.0) / vh, 0.01, "Momentum theory in forward flight");

    // --- trim -------------------------------------------------------------------------------
    let quad = quadcopter();
    let qm = BladeModel::new(&quad.rotor.blade, quad.rotor.elements);
    let hover = build_cases(&quad).into_iter().next().unwrap();
    let hc = solve_case(&quad, &qm, &hover, 1).unwrap();
    check(r, "Quadcopter hover: 4 x rotor thrust = weight [N]", quad.mass_cases[0].gross_mass * G0, 4.0 * hc.thrust, 0.05, "Vertical force equilibrium");
    let heli = light_helicopter();
    let lm = BladeModel::new(&heli.rotor.blade, heli.rotor.elements);
    let fwd = build_cases(&heli).into_iter().find(|d| d.label == "FWD VH 1g").unwrap();
    let fc = solve_case(&heli, &lm, &fwd, 1).unwrap();
    check(r, "Helicopter at VH: rotor thrust = trim demand [N]", fc.thrust_target, fc.thrust, 0.1, "Collective and cyclic trim");
    let k = fc.tip_psi.len() as f64;
    let (c1, s1) = fc.tip_psi.iter().enumerate().fold((0.0, 0.0), |a, (i, w)| {
        let psi = 2.0 * PI * i as f64 / k;
        (a.0 + 2.0 * w * psi.cos() / k, a.1 + 2.0 * w * psi.sin() / k)
    });
    check(r, "Helicopter at VH: tip path levelled by cyclic", 1.0, if c1.hypot(s1) / heli.rotor.blade.radius < 0.002 { 1.0 } else { 0.0 }, 0.0, "First-harmonic flapping trimmed out");
}

pub fn format(results: &[TestResult]) -> String {
    let mut s = format!("{:<52} {:>14} {:>14} {:>9}  Result\n{}\n", "Check", "Reference", "Computed", "Error %", "-".repeat(104));
    for t in results {
        s.push_str(&format!(
            "{:<52} {:>14.7} {:>14.7} {:>9.3}  {}\n",
            t.name,
            sig(t.reference),
            sig(t.computed),
            t.error_pct(),
            if t.pass { "PASS".to_string() } else { format!("FAIL (tol {} %)", t.tolerance_pct) }
        ));
    }
    let pass = results.iter().filter(|t| t.pass).count();
    s.push_str(&format!("{}\n{} of {} checks passed.\n", "-".repeat(104), pass, results.len()));
    s
}

/// Seven significant figures, like `%.7G`.
pub fn sig(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{}", v);
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-4..7).contains(&mag) {
        format!("{:.6e}", v)
    } else {
        let s = format!("{:.*}", (6 - mag).max(0) as usize, v);
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn validation_suite_passes() {
        let results = super::run();
        let failed: Vec<_> = results.iter().filter(|t| !t.pass).map(|t| t.name.clone()).collect();
        assert!(failed.is_empty(), "failed checks: {:?}", failed);
    }
}
