//! Dynamic response of the flexible aircraft to a discrete gust, in the time domain.
//!
//! The quasi-steady gust cases use Pratt's formula, which treats the aircraft as a rigid body
//! that heaves. Here the same gust is flown with the wing free to vibrate:
//!
//! * **Motion.** Heave of the whole aircraft plus the wing's normal modes (clamped at the root,
//!   which rides on the heaving fuselage). Pitch is not a freedom, as in Pratt's formula.
//! * **Aerodynamics.** The steady influence matrix of the static solver gives the strip lift for
//!   an *effective* angle of attack. That angle lags the wing's own motion through Wagner's
//!   function and the gust through Kussner's function, each written as a sum of exponentials so
//!   that it becomes a few extra state variables per strip. The apparent-mass terms are the
//!   ones the flutter solver uses. A long gust therefore ends at the static aeroelastic answer.
//! * **Penetration.** Each strip meets the gust when its own leading edge reaches it, so a swept
//!   wing enters the gust root first.
//! * **Loads.** Shear, bending and torque are summed outboard of each node from the air loads
//!   and the inertia of every mass lump, in the same way as the static solver does it.
//!
//! All results are increments about steady 1 g flight. The model is linear, so a down gust
//! gives the same histories with the sign reversed.

use crate::numerics::*;
use crate::solver::*;
use std::f64::consts::PI;

/// R. T. Jones' approximation of the Wagner function: `1 - sum(a exp(-b s))`, s in semi-chords.
const WAGNER: [(f64, f64); 2] = [(0.165, 0.0455), (0.335, 0.3)];
/// Sears and Sparks' approximation of the Kussner function, same form. It is the one behind
/// Pratt's gust factor (NACA Report 1206).
const KUSSNER: [(f64, f64); 3] = [(0.236, 0.058), (0.513, 0.364), (0.171, 2.42)];
/// Gradient distance of the gust that Pratt's formula is built on, in mean chords.
pub const PRATT_GRADIENT_CHORDS: f64 = 12.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GustShape {
    /// `U/2 (1 - cos(pi x / H))` over a length of 2 H; `gradient` is H [m].
    OneMinusCosine { gradient: f64 },
    /// Sharp-edged gust, followed for `duration` seconds.
    Step { duration: f64 },
}

#[derive(Clone, Debug)]
pub struct FlightPoint {
    pub gross_mass: f64,
    pub wing_fuel: f64,
    pub altitude: f64,
    pub veas: f64,
}

/// Time histories and spanwise extremes of one gust encounter. Everything is an increment
/// about 1 g flight.
#[derive(Clone, Debug, Default)]
pub struct GustHistory {
    pub t: Vec<f64>,
    /// Gust velocity at the foremost leading edge, true [m/s].
    pub gust: Vec<f64>,
    /// Load factor increment at the fuselage.
    pub dn: Vec<f64>,
    pub root_shear: Vec<f64>,
    pub root_bending: Vec<f64>,
    pub root_torque: Vec<f64>,
    pub tip_deflection: Vec<f64>,
    /// Largest and smallest value reached at each node.
    pub max_shear: Vec<f64>,
    pub min_shear: Vec<f64>,
    pub max_bending: Vec<f64>,
    pub min_bending: Vec<f64>,
    pub max_torque: Vec<f64>,
    pub min_torque: Vec<f64>,
    pub max_dn: f64,
    pub min_dn: f64,
}

fn gust_velocity(shape: GustShape, u: f64, v: f64, tau: f64) -> f64 {
    if tau <= 0.0 {
        return 0.0;
    }
    match shape {
        GustShape::OneMinusCosine { gradient } => {
            let x = v * tau;
            if x >= 2.0 * gradient {
                0.0
            } else {
                0.5 * u * (1.0 - (PI * x / gradient).cos())
            }
        }
        GustShape::Step { .. } => u,
    }
}

/// Flies one gust. `u_true` is the gust velocity as a true speed; `n_modes = 0` gives the rigid
/// aircraft in heave.
pub fn simulate(s: &AeroelasticSolver, fp: &FlightPoint, shape: GustShape, u_true: f64, n_modes: usize) -> Result<GustHistory, String> {
    let me = &s.mesh;
    let n = me.n;
    let (mach, v, _) = s.effective_mach(fp.altitude, fp.veas);
    if v < 1.0 {
        return Err("The gust response needs a flight speed.".into());
    }
    let (rho, _) = isa(fp.altitude);
    let qd = 0.5 * rho * v * v;
    let aero = s.aero(mach);
    let mass = s.mass(fp.wing_fuel);
    let m_half = 0.5 * fp.gross_mass;
    let modes = if n_modes > 0 { Some(mass.modes(me, n_modes)?) } else { None };
    let nm = modes.as_ref().map_or(0, |m| m.omega.len().min(n_modes));
    if nm > 0 && m_half <= mass.semi_wing_mass {
        return Err("The gross mass is not larger than the mass of the wing, so the aircraft cannot be flown through a gust.".into());
    }
    let nq = nm + 1;

    // Strip kinematics in the generalised coordinates q = [heave, modes]: upward displacement
    // of the elastic axis and streamwise twist.
    let mut wz = Mat::zeros(n, nq);
    let mut al = Mat::zeros(n, nq);
    for i in 0..n {
        wz[(i, 0)] = 1.0;
    }
    let (mut mq, mut kq, mut cq) = (Mat::zeros(nq, nq), Mat::zeros(nq, nq), Mat::zeros(nq, nq));
    mq[(0, 0)] = m_half;
    if let Some(m) = &modes {
        let (wm, am) = (me.bw.mul(&m.phi), me.ba.mul(&m.phi));
        // K ug is the 1 g inertia load, so its projection on a mode is that mode's share of the
        // wing mass in heave.
        let fg = me.k.mul_vec(&mass.ug);
        for j in 0..nm {
            for i in 0..n {
                wz[(i, j + 1)] = wm[(i, j)];
                al[(i, j + 1)] = am[(i, j)];
            }
            let share = -(0..me.dof).map(|d| fg[d] * m.phi[(d, j)]).sum::<f64>() / G0;
            mq[(0, j + 1)] = share;
            mq[(j + 1, 0)] = share;
            mq[(j + 1, j + 1)] = 1.0;
            kq[(j + 1, j + 1)] = m.omega[j] * m.omega[j];
            cq[(j + 1, j + 1)] = s.p.settings.structural_damping * m.omega[j];
        }
    }

    // Aerodynamics. `a_off` is the elastic axis aft of mid-chord in semi-chords, as in the
    // flutter solver.
    let a_off = 2.0 * s.p.wing.elastic_axis_frac - 1.0;
    let phi0 = 1.0 - WAGNER.iter().map(|w| w.0).sum::<f64>();
    let psi0 = 1.0 - KUSSNER.iter().map(|k| k.0).sum::<f64>();
    let semi: Vec<f64> = me.chord_mid.iter().map(|c| 0.5 * c).collect();
    let knc: Vec<f64> = semi.iter().map(|b| PI * rho * b * b * me.dy).collect();
    let (mut e0, mut e1, mut pm) = (Mat::zeros(n, nq), Mat::zeros(n, nq), Mat::zeros(nq, n));
    for i in 0..n {
        let b = semi[i];
        let d_ac = me.x_ac_mid[i] - me.x_ea_mid[i];
        for j in 0..nq {
            let (wj, aj) = (wz[(i, j)], al[(i, j)]);
            e0[(i, j)] = aj;
            e1[(i, j)] = (-wj + b * (0.5 - a_off) * aj) / v;
            pm[(j, i)] = wj - d_ac * aj;
            for l in 0..nq {
                let (wl, a_l) = (wz[(i, l)], al[(i, l)]);
                mq[(j, l)] += knc[i] * (wj * wl + b * a_off * (wj * a_l + aj * wl) + b * b * (0.125 + a_off * a_off) * aj * a_l);
                cq[(j, l)] += knc[i] * v * (-wj * a_l + b * (0.5 - a_off) * aj * a_l);
            }
        }
    }
    let mlu = Lu::new(&mq);
    if mlu.singular {
        return Err("The mass matrix of the gust model is singular.".into());
    }
    let minv = mlu.inverse();
    let mut bc = pm.mul(&aero.sym);
    bc.d.iter_mut().for_each(|x| *x *= qd);
    let (be0, be1) = (bc.mul(&e0), bc.mul(&e1));

    // State vector [q, q', Wagner states 1, Wagner states 2] and its matrix.
    let nst = 2 * nq + 2 * n;
    let mut jm = Mat::zeros(nst, nst);
    let mut force = Mat::zeros(nst, n);
    let mib = minv.mul(&bc);
    for i in 0..nq {
        jm[(i, nq + i)] = 1.0;
        for j in 0..nq {
            let (mut sk, mut sc) = (0.0, 0.0);
            for l in 0..nq {
                sk += minv[(i, l)] * (phi0 * be0[(l, j)] - kq[(l, j)]);
                sc += minv[(i, l)] * (phi0 * be1[(l, j)] - cq[(l, j)]);
            }
            jm[(nq + i, j)] = sk;
            jm[(nq + i, nq + j)] = sc;
        }
        for st in 0..n {
            jm[(nq + i, 2 * nq + st)] = mib[(i, st)];
            jm[(nq + i, 2 * nq + n + st)] = mib[(i, st)];
            force[(nq + i, st)] = mib[(i, st)];
        }
    }
    for (k, w) in WAGNER.iter().enumerate() {
        for i in 0..n {
            let r = 2 * nq + k * n + i;
            let lam = w.1 * v / semi[i];
            jm[(r, r)] = -lam;
            for j in 0..nq {
                jm[(r, j)] += lam * w.0 * e0[(i, j)];
                jm[(r, nq + j)] += lam * w.0 * e1[(i, j)];
            }
        }
    }

    // Time step: resolve the gust and the highest mode kept, within a fixed budget of steps.
    let x_front = me.x_le_mid.iter().cloned().fold(f64::MAX, f64::min);
    let delay: Vec<f64> = me.x_le_mid.iter().map(|x| (x - x_front) / v).collect();
    let tau_max = delay.iter().cloned().fold(0.0, f64::max);
    let period = |j: usize| modes.as_ref().map_or(0.0, |m| 2.0 * PI / m.omega[j]);
    let (t_end, mut dt) = match shape {
        GustShape::OneMinusCosine { gradient } => {
            let tg = 2.0 * gradient / v;
            let ring = if nm > 0 { 2.5 * period(0) } else { 0.0 };
            (tg + tau_max + ring.max(0.5 * tg), tg / 240.0)
        }
        GustShape::Step { duration } => (duration, duration / 2000.0),
    };
    if t_end.is_nan() || t_end <= 0.0 {
        return Err("The gust has no length.".into());
    }
    if nm > 0 {
        dt = dt.min(period(nm - 1) / 24.0);
    }
    let steps = ((t_end / dt).ceil() as usize).clamp(200, 6000);
    let dt = t_end / steps as f64;

    // Trapezoidal rule as one propagation matrix: exact for the stability of every mode.
    let (mut im, mut ip) = (Mat::identity(nst), Mat::identity(nst));
    for i in 0..nst {
        for j in 0..nst {
            im[(i, j)] -= 0.5 * dt * jm[(i, j)];
            ip[(i, j)] += 0.5 * dt * jm[(i, j)];
        }
    }
    let ilu = Lu::new(&im);
    if ilu.singular {
        return Err("The gust response could not be integrated.".into());
    }
    let prop = ilu.solve_mat(&ip);
    force.d.iter_mut().for_each(|x| *x *= 0.5 * dt);
    let gam = ilu.solve_mat(&force);

    // Load recovery: shear, bending and torque at every node from [circulatory strip lift, q'', q'].
    let nn = n + 1;
    let ncol = n + 2 * nq;
    let mut rec = Mat::zeros(3 * nn, ncol);
    let nl = mass.lump_m.len();
    let (mut lz, mut la) = (Mat::zeros(nl, nq), Mat::zeros(nl, nq));
    for j in 0..nl {
        lz[(j, 0)] = 1.0;
        if let Some(m) = &modes {
            let eta = (mass.lump_y[j] / me.semi_span).clamp(0.0, 0.999999);
            let el = ((eta * n as f64) as usize).min(n - 1);
            let xi = eta * n as f64 - el as f64;
            let d = mass.lump_x[j] - s.p.wing.x_ea(eta);
            let (sw, sa) = (me.shape_w(el, xi), me.shape_alpha(el, xi));
            for l in 0..nm {
                let (mut z, mut a) = (0.0, 0.0);
                for dof in 0..me.dof {
                    z += (sw[dof] - d * sa[dof]) * m.phi[(dof, l)];
                    a += sa[dof] * m.phi[(dof, l)];
                }
                lz[(j, l + 1)] = z;
                la[(j, l + 1)] = a;
            }
        }
    }
    let (mut fr, mut mxr, mut myr) = (vec![0.0; ncol], vec![0.0; ncol], vec![0.0; ncol]);
    for k in 0..nn {
        fr.iter_mut().chain(mxr.iter_mut()).chain(myr.iter_mut()).for_each(|x| *x = 0.0);
        let (yk, xk) = (me.y_node[k], me.x_ea_node[k]);
        for i in k..n {
            let (b, arm) = (semi[i], me.y_mid[i] - yk);
            fr[i] += 1.0;
            mxr[i] += arm;
            myr[i] -= me.x_ac_mid[i] - xk;
            let x_arm = me.x_ea_mid[i] - xk;
            for j in 0..nq {
                let (wj, aj) = (wz[(i, j)], al[(i, j)]);
                // Apparent-mass lift at the elastic axis and moment about it.
                let (l_a, l_v) = (knc[i] * (-wj - b * a_off * aj), knc[i] * v * aj);
                let (m_a, m_v) = (knc[i] * (-b * a_off * wj - b * b * (0.125 + a_off * a_off) * aj), -knc[i] * v * b * (0.5 - a_off) * aj);
                for (col, lift, mom) in [(n + j, l_a, m_a), (n + nq + j, l_v, m_v)] {
                    fr[col] += lift;
                    mxr[col] += arm * lift;
                    myr[col] += -x_arm * lift + mom;
                }
            }
        }
        for j in 0..nl {
            if mass.lump_y[j] <= yk {
                continue;
            }
            for l in 0..nq {
                let f = -mass.lump_m[j] * lz[(j, l)];
                fr[n + l] += f;
                mxr[n + l] += (mass.lump_y[j] - yk) * f;
                myr[n + l] += -(mass.lump_x[j] - xk) * f - mass.lump_icg[j] * la[(j, l)];
            }
        }
        for c in 0..ncol {
            rec[(k, c)] = fr[c];
            rec[(nn + k, c)] = mxr[c] * me.cos_l - myr[c] * me.sin_l;
            rec[(2 * nn + k, c)] = mxr[c] * me.sin_l + myr[c] * me.cos_l;
        }
    }

    // Kussner states, advanced exactly for a gust that is linear within a step.
    let kus: Vec<Vec<(f64, f64, f64)>> = (0..n)
        .map(|i| {
            KUSSNER
                .iter()
                .map(|k| {
                    let lam = k.1 * v / semi[i];
                    let e = (-lam * dt).exp();
                    (k.0, e, (1.0 - e) / (lam * dt))
                })
                .collect()
        })
        .collect();
    let mut ky = vec![[0.0; 3]; n];
    let mut u_prev = vec![0.0; n];
    let tip_row = idx(n, 0).unwrap();

    let mut h = GustHistory { max_shear: vec![0.0; nn], min_shear: vec![0.0; nn], max_bending: vec![0.0; nn], min_bending: vec![0.0; nn], max_torque: vec![0.0; nn], min_torque: vec![0.0; nn], ..Default::default() };
    for list in [&mut h.t, &mut h.gust, &mut h.dn, &mut h.root_shear, &mut h.root_bending, &mut h.root_torque, &mut h.tip_deflection] {
        list.reserve(steps + 1);
        list.push(0.0);
    }
    let mut x = vec![0.0; nst];
    let (mut ag0, mut ag1, mut sum) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let (mut aeff, mut input) = (vec![0.0; n], vec![0.0; ncol]);
    for step in 1..=steps {
        let t = step as f64 * dt;
        for i in 0..n {
            let u = gust_velocity(shape, u_true, v, t - delay[i]) / v;
            let mut a = psi0 * u;
            for (k, (c, e, g)) in kus[i].iter().enumerate() {
                ky[i][k] = e * ky[i][k] + c * (u - e * u_prev[i] - (u - u_prev[i]) * g);
                a += ky[i][k];
            }
            u_prev[i] = u;
            ag1[i] = a;
            sum[i] = ag0[i] + a;
        }
        let mut next = prop.mul_vec(&x);
        for (r, row) in next.iter_mut().enumerate() {
            *row += dot(gam.row(r), &sum);
        }
        x = next;
        ag0.copy_from_slice(&ag1);

        let (q, qv) = (&x[..nq], &x[nq..2 * nq]);
        for i in 0..n {
            aeff[i] = phi0 * (dot(e0.row(i), q) + dot(e1.row(i), qv)) + x[2 * nq + i] + x[2 * nq + n + i] + ag1[i];
        }
        let lift: Vec<f64> = aero.sym.mul_vec(&aeff).iter().map(|l| l * qd).collect();
        // q'' from the equation of motion, with the circulatory lift already known.
        let rhs: Vec<f64> = (0..nq).map(|j| dot(pm.row(j), &lift) - dot(cq.row(j), qv) - dot(kq.row(j), q)).collect();
        let acc = minv.mul_vec(&rhs);
        input[..n].copy_from_slice(&lift);
        input[n..n + nq].copy_from_slice(&acc);
        input[n + nq..].copy_from_slice(qv);
        let loads = rec.mul_vec(&input);
        for k in 0..nn {
            h.max_shear[k] = h.max_shear[k].max(loads[k]);
            h.min_shear[k] = h.min_shear[k].min(loads[k]);
            h.max_bending[k] = h.max_bending[k].max(loads[nn + k]);
            h.min_bending[k] = h.min_bending[k].min(loads[nn + k]);
            h.max_torque[k] = h.max_torque[k].max(loads[2 * nn + k]);
            h.min_torque[k] = h.min_torque[k].min(loads[2 * nn + k]);
        }
        let dn = acc[0] / G0;
        h.max_dn = h.max_dn.max(dn);
        h.min_dn = h.min_dn.min(dn);
        h.t.push(t);
        h.gust.push(gust_velocity(shape, u_true, v, t));
        h.dn.push(dn);
        h.root_shear.push(loads[0]);
        h.root_bending.push(loads[nn]);
        h.root_torque.push(loads[2 * nn]);
        h.tip_deflection.push(modes.as_ref().map_or(0.0, |m| (0..nm).map(|j| m.phi[(tip_row, j)] * q[j + 1]).sum()));
    }
    Ok(h)
}

/// Dynamic gust response at one design speed of one mass case and altitude, with the
/// quasi-steady gust case it stands next to.
#[derive(Clone, Debug)]
pub struct GustPoint {
    pub mass_name: String,
    pub gross_mass: f64,
    pub wing_fuel: f64,
    pub altitude: f64,
    /// "VB", "VC" or "VD".
    pub speed_name: String,
    pub veas: f64,
    /// Derived gust velocity at this altitude, EAS [m/s].
    pub ude: f64,
    /// Gradient distance H [m].
    pub gradient: f64,
    pub modes: usize,
    /// Load factor increment from Pratt's formula and the largest one in the simulation.
    pub dn_pratt: f64,
    pub dn_dynamic: f64,
    /// Per node: loads in 1 g flight, and the quasi-steady increment of the up-gust case.
    pub level_shear: Vec<f64>,
    pub level_bending: Vec<f64>,
    pub level_torque: Vec<f64>,
    pub static_shear: Vec<f64>,
    pub static_bending: Vec<f64>,
    pub static_torque: Vec<f64>,
    /// Per node: largest dynamic increment in either direction of gust.
    pub peak_shear: Vec<f64>,
    pub peak_bending: Vec<f64>,
    pub peak_torque: Vec<f64>,
    /// Dynamic over quasi-steady increment of root bending; NaN when the static increment is zero.
    pub root_bending_factor: f64,
    pub history: GustHistory,
}

impl GustPoint {
    /// Largest and smallest total load at a node: 1 g plus or minus the dynamic increment.
    pub fn total(level: &[f64], peak: &[f64], k: usize) -> (f64, f64) {
        (level[k] + peak[k], level[k] - peak[k])
    }
}

/// One flight point: flies the 1 - cosine gust and solves the matching quasi-steady cases.
#[allow(clippy::too_many_arguments)]
pub fn assess(s: &AeroelasticSolver, mass_name: &str, fp: &FlightPoint, cg_frac: f64, speed_name: &str, ude: f64, dn_pratt: f64, gradient_chords: f64) -> Result<GustPoint, String> {
    let (rho, _) = isa(fp.altitude);
    let gradient = gradient_chords.max(1.0) * s.mesh.mac;
    let modes = s.p.settings.modes;
    let history = simulate(s, fp, GustShape::OneMinusCosine { gradient }, ude * (RHO0 / rho).sqrt(), modes)?;
    let case = |nz: f64| {
        s.solve(&LoadCase { id: 0, label: String::new(), case_type: CaseType::Gust, mass_name: mass_name.to_string(), gross_mass: fp.gross_mass, wing_fuel: fp.wing_fuel, cg_frac, altitude: fp.altitude, veas: fp.veas, nz, aileron_deg: 0.0, gust_ude: 0.0 })
    };
    let (level, up) = (case(1.0), case(1.0 + dn_pratt));
    let diff = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(x, y)| x - y).collect() };
    let peak = |hi: &[f64], lo: &[f64]| -> Vec<f64> { hi.iter().zip(lo).map(|(a, b)| a.max(-b)).collect() };
    let static_bending = diff(&up.bending, &level.bending);
    let peak_bending = peak(&history.max_bending, &history.min_bending);
    Ok(GustPoint {
        mass_name: mass_name.to_string(),
        gross_mass: fp.gross_mass,
        wing_fuel: fp.wing_fuel,
        altitude: fp.altitude,
        speed_name: speed_name.to_string(),
        veas: fp.veas,
        ude,
        gradient,
        modes,
        dn_pratt,
        dn_dynamic: history.max_dn.max(-history.min_dn),
        root_bending_factor: if static_bending[0].abs() > 1e-9 { peak_bending[0] / static_bending[0].abs() } else { f64::NAN },
        static_shear: diff(&up.shear, &level.shear),
        static_torque: diff(&up.torque, &level.torque),
        static_bending,
        peak_shear: peak(&history.max_shear, &history.min_shear),
        peak_torque: peak(&history.max_torque, &history.min_torque),
        peak_bending,
        level_shear: level.shear,
        level_bending: level.bending,
        level_torque: level.torque,
        history,
    })
}

/// Pratt's gust alleviation factor for the mass ratio `mu`.
pub fn pratt_factor(mu: f64) -> f64 {
    0.88 * mu / (5.3 + mu)
}

/// Gust factor of the rigid aircraft in the simulation: largest lift over the lift a
/// sharp-edged gust would give with no lag and no motion. `mu` is Pratt's mass ratio.
pub fn rigid_gust_factor(s: &AeroelasticSolver, mu: f64, gradient_chords: f64) -> Result<f64, String> {
    let (v, u) = (100.0, 10.0);
    let me = &s.mesh;
    // The lift slope at the Mach number the simulation flies at, so that the ratio is pure dynamics.
    let slope = 2.0 * s.aero(s.effective_mach(0.0, v).0).sym.d.iter().sum::<f64>() / me.area;
    let gross_mass = 0.5 * mu * RHO0 * me.mac * slope * me.area;
    let fp = FlightPoint { gross_mass, wing_fuel: 0.0, altitude: 0.0, veas: v };
    let h = simulate(s, &fp, GustShape::OneMinusCosine { gradient: gradient_chords * me.mac }, u, 0)?;
    Ok(h.max_dn * G0 * gross_mass / (0.5 * RHO0 * v * u * slope * me.area))
}

/// Wing lift at the end of a long sharp-edged gust on an aircraft too heavy to move, and the
/// static aeroelastic lift for the same change of incidence: (simulated, static) [N].
pub fn steady_gust_lift(s: &AeroelasticSolver, wing_fuel: f64, altitude: f64, veas: f64, u_true: f64) -> Result<(f64, f64), String> {
    let (_, flex) = s.lift_slopes(altitude, veas);
    let (rho, _) = isa(altitude);
    let v = veas * (RHO0 / rho).sqrt();
    let fp = FlightPoint { gross_mass: 1.0e9, wing_fuel, altitude, veas };
    let h = simulate(s, &fp, GustShape::Step { duration: 12.0 }, u_true, s.p.settings.modes)?;
    // Root shear is the lift of the semi-wing, because a wing that has stopped moving has no inertia load.
    Ok((2.0 * h.root_shear.last().copied().unwrap_or(f64::NAN), 0.5 * rho * v * v * s.mesh.area * flex * u_true / v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn rigid_aircraft_follows_pratt() {
        let s = AeroelasticSolver::new(&goland_wing()).unwrap();
        // Below a mass ratio of about 10 the apparent mass of the air, which Pratt left out, is no longer small.
        for mu in [10.0, 15.0, 20.0, 40.0, 50.0, 100.0, 120.0, 300.0] {
            let kg = rigid_gust_factor(&s, mu, PRATT_GRADIENT_CHORDS).unwrap();
            println!("mu {:6.1}  simulated {:.4}  Pratt {:.4}  error {:+.2} %", mu, kg, pratt_factor(mu), 100.0 * (kg / pratt_factor(mu) - 1.0));
            assert!((kg / pratt_factor(mu) - 1.0).abs() < 0.025, "mu {}: {} against {}", mu, kg, pratt_factor(mu));
        }
    }

    /// The rigid aircraft solved a second way: Duhamel integrals of the Wagner and Kussner
    /// functions marched in time, with no state variables and no propagation matrix.
    #[test]
    fn rigid_aircraft_matches_the_convolution_solution() {
        let s = AeroelasticSolver::new(&goland_wing()).unwrap();
        let me = &s.mesh;
        let (v, u, b) = (100.0, 10.0, 0.5 * me.mac);
        let slope = 2.0 * s.aero(s.effective_mach(0.0, v).0).sym.d.iter().sum::<f64>() / me.area;
        let wagner = |t: f64| 1.0 - WAGNER.iter().map(|w| w.0 * (-w.1 * v * t / b).exp()).sum::<f64>();
        let kussner = |t: f64| 1.0 - KUSSNER.iter().map(|k| k.0 * (-k.1 * v * t / b).exp()).sum::<f64>();
        for mu in [8.0, 40.0, 1.0e6] {
            let gross = 0.5 * mu * RHO0 * me.mac * slope * me.area;
            let grad = PRATT_GRADIENT_CHORDS * me.mac;
            let h = simulate(&s, &FlightPoint { gross_mass: gross, wing_fuel: 0.0, altitude: 0.0, veas: v }, GustShape::OneMinusCosine { gradient: grad }, u, 0).unwrap();

            let lift_slope = 0.5 * RHO0 * v * v * 0.5 * me.area * slope; // semi-wing lift per radian
            let m_eff = 0.5 * gross + PI * RHO0 * b * b * me.semi_span;
            let (steps, t_end) = (3000, 2.0 * grad / v);
            let dt = t_end / steps as f64;
            let rate = |t: f64| 0.5 * u / v * (PI * v / grad) * (PI * v * t / grad).sin();
            let mut acc = vec![0.0; steps + 1];
            let mut peak: f64 = 0.0;
            for n in 1..=steps {
                let t = n as f64 * dt;
                let mut gust = 0.5 * kussner(0.0) * rate(t) * dt;
                let mut motion = 0.0;
                for k in 1..n {
                    let tk = k as f64 * dt;
                    gust += kussner(t - tk) * rate(tk) * dt;
                    motion += wagner(t - tk) * acc[k] * dt;
                }
                acc[n] = lift_slope * (gust - motion / v) / (m_eff + lift_slope * wagner(0.0) * 0.5 * dt / v);
                peak = peak.max(acc[n]);
            }
            println!("mu {:9.1}  state space {:.5}  convolution {:.5}  factor {:.4}", mu, h.max_dn * G0, peak, peak * gross / (0.5 * RHO0 * v * u * slope * me.area));
            assert!((h.max_dn * G0 / peak - 1.0).abs() < 0.003);
        }
    }

    /// A sharp-edged gust on a very heavy aircraft ends at the static aeroelastic lift.
    #[test]
    fn long_gust_ends_at_the_static_lift() {
        let mut p = regional_transport();
        p.settings.modes = 12;
        let s = AeroelasticSolver::new(&p).unwrap();
        let (lift, expected) = steady_gust_lift(&s, 6000.0, 3000.0, 150.0, 5.0).unwrap();
        println!("lift {:.1}  static {:.1}  error {:+.2} %", lift, expected, 100.0 * (lift / expected - 1.0));
        assert!((lift / expected - 1.0).abs() < 0.005);
    }

    /// The whole analysis produces one gust point per design speed, mass case and altitude.
    #[test]
    fn the_analysis_reports_every_design_speed() {
        let p = regional_transport();
        let start = std::time::Instant::now();
        let res = crate::envelope::run(&p, &|_, _| {}, &std::sync::atomic::AtomicBool::new(false), false).unwrap();
        println!("analysis with {} gust points in {:.2} s", res.gust.len(), start.elapsed().as_secs_f64());
        assert_eq!(res.gust.len(), 3 * res.vn.len());
        for g in &res.gust {
            println!(
                "{:>6} {:6.0} m {} {:5.1} m/s  H {:5.1} m  dn {:.3} (Pratt {:.3})  root bending: dynamic {:9.0}  static {:9.0}  factor {:.3}  steps {}",
                g.mass_name, g.altitude, g.speed_name, g.veas, g.gradient, g.dn_dynamic, g.dn_pratt, g.peak_bending[0], g.static_bending[0], g.root_bending_factor, g.history.t.len()
            );
            assert!(g.root_bending_factor > 0.3 && g.root_bending_factor < 3.0);
            assert!(g.dn_dynamic > 0.0 && g.peak_bending.iter().all(|v| v.is_finite()));
        }
        for i in res.issues.iter().filter(|i| i.category == "Gust response") {
            println!("[{:?}] {}\n    {}", i.severity, i.title, i.detail);
        }
    }

    #[test]
    fn a_down_gust_mirrors_an_up_gust() {
        let p = regional_transport();
        let s = AeroelasticSolver::new(&p).unwrap();
        let fp = FlightPoint { gross_mass: 38000.0, wing_fuel: 6000.0, altitude: 3000.0, veas: 150.0 };
        let shape = GustShape::OneMinusCosine { gradient: 30.0 };
        let (up, down) = (simulate(&s, &fp, shape, 12.0, 6).unwrap(), simulate(&s, &fp, shape, -12.0, 6).unwrap());
        assert!((up.max_bending[0] + down.min_bending[0]).abs() < 1e-6 * up.max_bending[0].abs());
        assert!(up.max_dn > 0.0 && up.max_bending[0] > 0.0);
    }
}
