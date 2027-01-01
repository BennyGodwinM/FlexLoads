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
/// Jones' approximation of the Kussner function, same form (NACA Report 681).
const KUSSNER: [(f64, f64); 3] = [(0.236, 0.058), (0.513, 0.364), (0.171, 2.42)];
/// The same two functions for elliptic wings of aspect ratio 6 and 3, from the same report as
/// quoted in NACA Report 1010, equations 20 and 21. They tend to 1: the steady lift of the
/// finite wing is in the lift-curve slope, not in these. `s` is counted in semi-chords of the
/// centre-line chord.
const WAGNER_A6: [(f64, f64); 1] = [(0.361, 0.381)];
const WAGNER_A3: [(f64, f64); 1] = [(0.283, 0.540)];
const KUSSNER_A6: [(f64, f64); 3] = [(0.448, 0.290), (0.272, 0.725), (0.193, 3.00)];
const KUSSNER_A3: [(f64, f64); 2] = [(0.679, 0.558), (0.227, 3.20)];

/// The Wagner and Kussner functions of a wing of aspect ratio `ar` as lists of `(a, b)` in
/// `1 - sum(a exp(-b s))`. The published functions for aspect ratios 3, 6 and infinity are
/// blended linearly in 1 / aspect ratio; below 3 the functions for 3 are used.
pub fn finite_wing_lift_functions(ar: f64) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
    let x = if ar > 0.0 { (1.0 / ar).min(1.0 / 3.0) } else { 0.0 };
    // Weights of the functions for aspect ratio 3, 6 and infinity.
    let (w3, w6, winf) = if x >= 1.0 / 6.0 {
        let w = (x - 1.0 / 6.0) * 6.0;
        (w, 1.0 - w, 0.0)
    } else {
        (0.0, 6.0 * x, 1.0 - 6.0 * x)
    };
    let blend = |parts: [(f64, &[(f64, f64)]); 3]| -> Vec<(f64, f64)> { parts.iter().filter(|p| p.0 > 1e-12).flat_map(|p| p.1.iter().map(move |t| (p.0 * t.0, t.1))).collect() };
    (blend([(w3, &WAGNER_A3), (w6, &WAGNER_A6), (winf, &WAGNER)]), blend([(w3, &KUSSNER_A3), (w6, &KUSSNER_A6), (winf, &KUSSNER)]))
}
/// Gradient distance of the gust that Pratt's formula is built on, in mean chords.
pub const PRATT_GRADIENT_CHORDS: f64 = 12.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GustShape {
    /// `U/2 (1 - cos(pi x / H))` over a length of 2 H; `gradient` is H [m].
    OneMinusCosine { gradient: f64 },
    /// Sharp-edged gust, followed for `duration` seconds.
    Step { duration: f64 },
}

/// How the lift lags behind the motion and the gust, and what else to record. The default is
/// what the analysis uses; the other settings exist to reproduce published cases that were
/// computed with other lift functions.
#[derive(Clone, Debug)]
pub struct GustOptions {
    /// Wagner function as `1 - sum(a exp(-b s))`, s in semi-chords.
    pub wagner: Vec<(f64, f64)>,
    /// Kussner function in the same form.
    pub kussner: Vec<(f64, f64)>,
    /// Semi-chord that `s` is counted in. `None` uses each strip's own.
    pub lag_semi_chord: Option<f64>,
    /// Span fractions at which the deflection and bending histories are kept.
    pub probes: Vec<f64>,
    /// Time steps per gust length and per period of the highest mode kept.
    pub steps_per_gust: f64,
    pub steps_per_period: f64,
    /// Periods of the first mode followed after the gust has passed.
    pub ring_periods: f64,
    pub min_steps: usize,
}

impl Default for GustOptions {
    fn default() -> Self {
        GustOptions { wagner: WAGNER.to_vec(), kussner: KUSSNER.to_vec(), lag_semi_chord: None, probes: Vec::new(), steps_per_gust: 240.0, steps_per_period: 24.0, ring_periods: 2.5, min_steps: 200 }
    }
}

impl GustOptions {
    /// The lift functions the project's settings ask for.
    pub fn for_project(p: &crate::model::Project) -> Self {
        match p.settings.gust_lift {
            crate::model::GustLift::TwoDimensional => GustOptions::default(),
            crate::model::GustLift::AspectRatio => {
                let (wagner, kussner) = finite_wing_lift_functions(p.wing.aspect_ratio());
                GustOptions { wagner, kussner, lag_semi_chord: Some(0.5 * p.wing.chord(0.0)), ..Default::default() }
            }
        }
    }

    /// Coarser time stepping for the sweep of gust lengths, where only the peaks are kept.
    /// The trapezoidal rule is stable at any step; at these values the peak loads move by
    /// well under 1 %.
    pub fn sweep(self) -> Self {
        GustOptions { steps_per_gust: 60.0, steps_per_period: 16.0, ring_periods: 1.25, min_steps: 100, ..self }
    }
}

/// Histories at one span station.
#[derive(Clone, Debug, Default)]
pub struct GustProbe {
    pub eta: f64,
    /// Upward displacement of the elastic axis, heave included [m].
    pub deflection: Vec<f64>,
    /// Bending moment at the nearest node [N m].
    pub bending: Vec<f64>,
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
    /// Upward displacement of the fuselage [m].
    pub heave: Vec<f64>,
    pub probes: Vec<GustProbe>,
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
    simulate_with(s, fp, shape, u_true, n_modes, &GustOptions::for_project(&s.p))
}

/// `simulate` with other lift functions or with histories at chosen stations.
pub fn simulate_with(s: &AeroelasticSolver, fp: &FlightPoint, shape: GustShape, u_true: f64, n_modes: usize, opt: &GustOptions) -> Result<GustHistory, String> {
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
    let phi0 = 1.0 - opt.wagner.iter().map(|w| w.0).sum::<f64>();
    let psi0 = 1.0 - opt.kussner.iter().map(|k| k.0).sum::<f64>();
    let semi: Vec<f64> = me.chord_mid.iter().map(|c| 0.5 * c).collect();
    let knc: Vec<f64> = semi.iter().map(|b| PI * rho * b * b * me.dy).collect();
    // Semi-chord the lift functions count distance in.
    let lag_b: Vec<f64> = semi.iter().map(|b| opt.lag_semi_chord.unwrap_or(*b)).collect();
    let nw = opt.wagner.len();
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

    // State vector [q, q', one block of Wagner states per exponential] and its matrix.
    let nst = 2 * nq + nw * n;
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
            for k in 0..nw {
                jm[(nq + i, 2 * nq + k * n + st)] = mib[(i, st)];
            }
            force[(nq + i, st)] = mib[(i, st)];
        }
    }
    for (k, w) in opt.wagner.iter().enumerate() {
        for i in 0..n {
            let r = 2 * nq + k * n + i;
            let lam = w.1 * v / lag_b[i];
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
            let ring = if nm > 0 { opt.ring_periods * period(0) } else { 0.0 };
            (tg + tau_max + ring.max(0.5 * tg), tg / opt.steps_per_gust)
        }
        GustShape::Step { duration } => (duration, duration / 2000.0),
    };
    if t_end.is_nan() || t_end <= 0.0 {
        return Err("The gust has no length.".into());
    }
    if nm > 0 {
        dt = dt.min(period(nm - 1) / opt.steps_per_period);
    }
    let steps = ((t_end / dt).ceil() as usize).clamp(opt.min_steps.max(2), 6000);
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
            opt.kussner
                .iter()
                .map(|k| {
                    let lam = k.1 * v / lag_b[i];
                    let e = (-lam * dt).exp();
                    (k.0, e, (1.0 - e) / (lam * dt))
                })
                .collect()
        })
        .collect();
    let mut ky = vec![vec![0.0; opt.kussner.len()]; n];
    let mut u_prev = vec![0.0; n];
    let tip_row = idx(n, 0).unwrap();
    // Probes: the row of mode shapes that gives the elastic deflection, and the nearest node.
    let probes: Vec<(Vec<f64>, usize)> = opt
        .probes
        .iter()
        .map(|eta| {
            let e = eta.clamp(0.0, 0.999999) * n as f64;
            let (el, xi) = ((e as usize).min(n - 1), e - (e as usize).min(n - 1) as f64);
            let sw = me.shape_w(el, xi);
            let row = modes.as_ref().map_or(Vec::new(), |m| (0..nm).map(|l| (0..me.dof).map(|d| sw[d] * m.phi[(d, l)]).sum()).collect());
            (row, ((eta * n as f64).round() as usize).min(n))
        })
        .collect();

    let mut h = GustHistory { max_shear: vec![0.0; nn], min_shear: vec![0.0; nn], max_bending: vec![0.0; nn], min_bending: vec![0.0; nn], max_torque: vec![0.0; nn], min_torque: vec![0.0; nn], ..Default::default() };
    h.probes = opt.probes.iter().map(|eta| GustProbe { eta: *eta, deflection: vec![0.0], bending: vec![0.0] }).collect();
    for list in [&mut h.t, &mut h.gust, &mut h.dn, &mut h.root_shear, &mut h.root_bending, &mut h.root_torque, &mut h.tip_deflection, &mut h.heave] {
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
            aeff[i] = phi0 * (dot(e0.row(i), q) + dot(e1.row(i), qv)) + (0..nw).map(|k| x[2 * nq + k * n + i]).sum::<f64>() + ag1[i];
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
        h.heave.push(q[0]);
        for (p, (row, node)) in h.probes.iter_mut().zip(&probes) {
            p.deflection.push(q[0] + dot(row, &q[1..]));
            p.bending.push(loads[nn + node]);
        }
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
    /// The sweep of gust lengths of 25.341(a), when it is switched on.
    pub tuned: Option<TunedGust>,
}

impl GustPoint {
    /// Largest and smallest total load at a node: 1 g plus or minus the dynamic increment.
    pub fn total(level: &[f64], peak: &[f64], k: usize) -> (f64, f64) {
        (level[k] + peak[k], level[k] - peak[k])
    }
}

/// One flight point: flies the 1 - cosine gust and solves the matching quasi-steady cases.
/// With `tuned`, the family of gust lengths of 25.341(a) is flown as well.
#[allow(clippy::too_many_arguments)]
pub fn assess(s: &AeroelasticSolver, mass_name: &str, fp: &FlightPoint, cg_frac: f64, speed_name: &str, ude: f64, dn_pratt: f64, gradient_chords: f64, tuned: Option<&TunedCriteria>) -> Result<GustPoint, String> {
    let (rho, _) = isa(fp.altitude);
    let gradient = gradient_chords.max(1.0) * s.mesh.mac;
    let modes = s.p.settings.modes;
    let history = simulate(s, fp, GustShape::OneMinusCosine { gradient }, ude * (RHO0 / rho).sqrt(), modes)?;
    let tuned = match tuned {
        Some(tc) => Some(tuned_gust(s, fp, speed_name == "VD", tc, modes)?),
        None => None,
    };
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
        tuned,
    })
}

/// Shortest and longest gradient distance of the tuned discrete gust, 30 ft and 350 ft [m].
pub const TUNED_GRADIENT_RANGE: (f64, f64) = (30.0 * 0.3048, 350.0 * 0.3048);
/// Gust lengths flown in the sweep, spaced evenly in the logarithm of the length.
pub const TUNED_GRADIENTS: usize = 12;

/// Reference gust velocity of 14 CFR 25.341(a)(5) between VB and VC, EAS [m/s]: 56 ft/s at sea
/// level, 44 ft/s at 15 000 ft and 20.86 ft/s at 60 000 ft, linear in between. At VD it is half.
pub fn reference_gust_velocity(altitude: f64) -> f64 {
    let ft = (altitude / 0.3048).max(0.0);
    let fps = if ft <= 15000.0 { 56.0 - 12.0 * ft / 15000.0 } else { (44.0 - 23.14 * (ft - 15000.0) / 45000.0).max(20.86) };
    fps * 0.3048
}

/// Flight profile alleviation factor of 25.341(a)(6): the sea-level value from the maximum
/// operating altitude and the weight ratios, rising linearly to 1 at that altitude.
pub fn flight_profile_factor(altitude: f64, max_operating_altitude: f64, mlw_ratio: f64, mzfw_ratio: f64) -> f64 {
    let zmo = max_operating_altitude.max(0.0);
    let fgz = 1.0 - zmo / 0.3048 / 250000.0;
    let fgm = (mzfw_ratio.clamp(0.0, 1.0) * (PI * mlw_ratio.clamp(0.0, 1.0) / 4.0).tan()).sqrt();
    let sea = (0.5 * (fgz + fgm)).clamp(0.0, 1.0);
    if zmo <= 0.0 {
        return sea;
    }
    sea + (1.0 - sea) * (altitude / zmo).clamp(0.0, 1.0)
}

/// Design gust velocity of 25.341(a)(4) for the gradient distance `gradient` [m], EAS.
pub fn design_gust_velocity(u_ref: f64, fg: f64, gradient: f64) -> f64 {
    u_ref * fg * (gradient / TUNED_GRADIENT_RANGE.1).powf(1.0 / 6.0)
}

/// What the tuned discrete gust needs besides the flight point.
#[derive(Clone, Copy, Debug)]
pub struct TunedCriteria {
    pub max_operating_altitude: f64,
    /// Maximum landing weight over maximum take-off weight.
    pub mlw_ratio: f64,
    /// Maximum zero-fuel weight over maximum take-off weight.
    pub mzfw_ratio: f64,
}

/// The sweep of gust lengths of 14 CFR / CS 25.341(a) at one flight point. Increments about
/// 1 g flight; each peak is the largest value in either direction of gust.
#[derive(Clone, Debug, Default)]
pub struct TunedGust {
    /// Reference gust velocity at this altitude and speed, EAS [m/s].
    pub u_ref: f64,
    /// Flight profile alleviation factor.
    pub fg: f64,
    /// Gradient distances H [m] and the design gust velocity of each, EAS [m/s].
    pub gradients: Vec<f64>,
    pub u_ds: Vec<f64>,
    /// Per gradient: peak load factor increment and peak root loads.
    pub dn: Vec<f64>,
    pub root_shear: Vec<f64>,
    pub root_bending: Vec<f64>,
    pub root_torque: Vec<f64>,
    /// Per node: largest increment over all gradients.
    pub peak_shear: Vec<f64>,
    pub peak_bending: Vec<f64>,
    pub peak_torque: Vec<f64>,
    /// Index of the gradient with the largest root bending, shear and torque.
    pub critical_bending: usize,
    pub critical_shear: usize,
    pub critical_torque: usize,
}

/// Flies the family of 1 - cosine gusts from 30 ft to 350 ft gradient distance.
pub fn tuned_gust(s: &AeroelasticSolver, fp: &FlightPoint, at_vd: bool, tc: &TunedCriteria, n_modes: usize) -> Result<TunedGust, String> {
    let (rho, _) = isa(fp.altitude);
    let u_ref = reference_gust_velocity(fp.altitude) * if at_vd { 0.5 } else { 1.0 };
    let fg = flight_profile_factor(fp.altitude, tc.max_operating_altitude, tc.mlw_ratio, tc.mzfw_ratio);
    let nn = s.mesh.n + 1;
    let mut t = TunedGust { u_ref, fg, peak_shear: vec![0.0; nn], peak_bending: vec![0.0; nn], peak_torque: vec![0.0; nn], ..Default::default() };
    let (lo, hi) = TUNED_GRADIENT_RANGE;
    for i in 0..TUNED_GRADIENTS {
        let gradient = lo * (hi / lo).powf(i as f64 / (TUNED_GRADIENTS - 1) as f64);
        let u_ds = design_gust_velocity(u_ref, fg, gradient);
        let h = simulate_with(s, fp, GustShape::OneMinusCosine { gradient }, u_ds * (RHO0 / rho).sqrt(), n_modes, &GustOptions::for_project(&s.p).sweep())?;
        for (peak, max, min) in [(&mut t.peak_shear, &h.max_shear, &h.min_shear), (&mut t.peak_bending, &h.max_bending, &h.min_bending), (&mut t.peak_torque, &h.max_torque, &h.min_torque)] {
            for k in 0..nn {
                peak[k] = peak[k].max(max[k]).max(-min[k]);
            }
        }
        t.gradients.push(gradient);
        t.u_ds.push(u_ds);
        t.dn.push(h.max_dn.max(-h.min_dn));
        t.root_shear.push(h.max_shear[0].max(-h.min_shear[0]));
        t.root_bending.push(h.max_bending[0].max(-h.min_bending[0]));
        t.root_torque.push(h.max_torque[0].max(-h.min_torque[0]));
    }
    let arg_max = |v: &[f64]| (0..v.len()).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(0);
    t.critical_bending = arg_max(&t.root_bending);
    t.critical_shear = arg_max(&t.root_shear);
    t.critical_torque = arg_max(&t.root_torque);
    Ok(t)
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

/// Span fractions of the six stations of the example aircraft in NACA Report 1010.
pub const HOUBOLT_STATIONS: [f64; 6] = [0.09, 0.27, 0.44, 0.60, 0.76, 0.92];

/// The two-engine transport of Houbolt's NACA Report 1010 (1951), figure 8 and tables 2 and 4:
/// six concentrated weights on a semi-span of 560 in, bending stiffness and chord given at the
/// six stations, fuselage rigid, wing rigid in torsion.
pub fn houbolt_transport() -> crate::model::Project {
    use crate::model::*;
    const INCH: f64 = 0.0254;
    const LB: f64 = 0.45359237;
    let semi_span = 560.0 * INCH;
    let chords = [154.0, 136.0, 118.0, 102.0, 85.0, 68.0];
    let edges: [f64; 7] = [0.0, 0.18, 0.36, 0.52, 0.68, 0.84, 1.0];
    let inertia = [2700.0, 1870.0, 1100.0, 520.0, 235.0, 67.5];
    let weights = [10769.0, 6050.0, 1433.0, 382.0, 201.0, 118.0];
    // E I at station 0 from E I0 / b^3 = 165 lb/in.
    let ei0 = 165.0 * 560.0_f64.powi(3) * LB * G0 * INCH * INCH;

    let mut p = goland_wing();
    p.name = "NACA Report 1010 example".into();
    p.description = "Two-engine transport of Houbolt's NACA Report 1010, for the gust response check.".into();
    // The report's strip carries one chord over its whole width and meets the gust at once:
    // a stepped planform with a straight leading edge, which is also the elastic axis.
    let mut stations = Vec::new();
    for i in 0..6 {
        for eta in [edges[i] + 1e-7, edges[i + 1] - 1e-7] {
            stations.push(PlanformStation { eta: eta.clamp(0.0, 1.0), chord: chords[i] * INCH, x_le: 0.0, twist_deg: 0.0, ..Default::default() });
        }
    }
    let (mach, aspect) = (0.276_f64, 10.0);
    let a_c = aspect * (1.0 - mach * mach).sqrt();
    p.wing = WingGeometry {
        planform_table: true,
        stations,
        span: 2.0 * semi_span,
        root_chord: chords[0] * INCH,
        tip_chord: chords[5] * INCH,
        sweep_qc_deg: 0.0,
        root_incidence_deg: 0.0,
        tip_twist_deg: 0.0,
        // The report's factor A'/(A' + 2); the solver applies the Prandtl-Glauert factor itself.
        cl_alpha: 2.0 * PI * a_c / (a_c + 2.0),
        cm0: 0.0,
        cl_max_section: 1.5,
        elastic_axis_frac: 0.0,
    };
    // 1/(E I) varies linearly between the stations, as the report assumes.
    let flexibility = |eta: f64| -> f64 {
        let e = eta.clamp(HOUBOLT_STATIONS[0], HOUBOLT_STATIONS[5]);
        let i = (0..4).rev().find(|i| e >= HOUBOLT_STATIONS[*i]).unwrap_or(0);
        let i = if e >= HOUBOLT_STATIONS[4] { 4 } else { i };
        let t = (e - HOUBOLT_STATIONS[i]) / (HOUBOLT_STATIONS[i + 1] - HOUBOLT_STATIONS[i]);
        (1.0 / inertia[i] + (1.0 / inertia[i + 1] - 1.0 / inertia[i]) * t) * inertia[0] / ei0
    };
    p.structure = WingStructure {
        mode: StructureMode::StationTable,
        stations: (0..=100)
            .map(|k| {
                let eta = k as f64 / 100.0;
                // A trace of distributed mass keeps the rotational freedoms of the beam defined.
                StationProp { eta, ei: 1.0 / flexibility(eta), gj: 1.0e12, mass_per_length: 0.02, cg_frac: 0.0, rg_frac: 0.1, ..Default::default() }
            })
            .collect(),
        check_skin_buckling: false,
        ..Default::default()
    };
    p.point_masses = (0..6).map(|i| PointMass { name: format!("Station {}", i), eta: HOUBOLT_STATIONS[i], mass: weights[i] * LB, x_offset: 0.0, pitch_inertia: 0.0, ..Default::default() }).collect();
    p.settings.aero = AeroMethod::StripTheory;
    p.settings.strips = 50;
    p.settings.modes = 6;
    p.settings.structural_damping = 0.0;
    p.settings.max_mach_pg = 0.9;
    p.aileron.enabled = false;
    p.mass_cases = vec![MassCase::new("Example", 2.0 * weights.iter().sum::<f64>() * LB, 0.0, 0.25)];
    p
}

/// The report's sharp-edged gust of 10 ft/s at 3700 in/s, with the lift functions it used:
/// one-term Wagner function for aspect ratio 6 and the two-term Kussner function, both counted
/// in semi-chords of the root chord. Returns the time [s], the deflection of the six stations
/// [in] and the bending moment at station 0 [lb in], the units of the report.
pub fn houbolt_response() -> Result<(Vec<f64>, Vec<Vec<f64>>, Vec<f64>), String> {
    let p = houbolt_transport();
    let s = AeroelasticSolver::new(&p)?;
    let mass = s.mass(0.0);
    // The whole half-aircraft is in the six weights; the fuselage itself gets a token mass.
    let fp = FlightPoint { gross_mass: 2.0 * (mass.semi_wing_mass + 0.5), wing_fuel: 0.0, altitude: 0.0, veas: 3700.0 * 0.0254 };
    let opt = GustOptions { wagner: vec![(0.361, 0.381)], kussner: vec![(0.5, 0.13), (0.5, 1.0)], lag_semi_chord: Some(77.0 * 0.0254), probes: HOUBOLT_STATIONS.iter().cloned().chain([0.08, 0.10]).collect(), ..Default::default() };
    let h = simulate_with(&s, &fp, GustShape::Step { duration: 0.18 }, 120.0 * 0.0254, p.settings.modes, &opt)?;
    // Station 0 lies midway between two nodes of the 50-strip mesh.
    let to_lb_in = 1.0 / (0.45359237 * G0 * 0.0254);
    let bending = h.probes[6].bending.iter().zip(&h.probes[7].bending).map(|(a, b)| 0.5 * (a + b) * to_lb_in).collect();
    Ok((h.t.clone(), h.probes[..6].iter().map(|pr| pr.deflection.iter().map(|w| w / 0.0254).collect()).collect(), bending))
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
            let t = g.tuned.as_ref().expect("the template switches the gust-length sweep on");
            assert!(t.fg > 0.5 && t.fg <= 1.0 && t.root_bending.iter().all(|v| v.is_finite() && *v > 0.0));
        }
        for i in res.issues.iter().filter(|i| i.category == "Gust response") {
            println!("[{:?}] {}\n    {}", i.severity, i.title, i.detail);
        }
    }

    /// NACA Report 1010: the example aircraft in a sharp-edged gust. The reference values were
    /// measured on the report's figure 9 (deflection of the six stations, in) and figure 10
    /// (station loads, from which the bending moment at station 0 follows, lb in).
    #[test]
    fn houbolt_example_aircraft() {
        let p = houbolt_transport();
        let s = AeroelasticSolver::new(&p).unwrap();
        let mass = s.mass(0.0);
        let modes = mass.modes(&s.mesh, 8).unwrap();
        println!("semi-wing mass {:.1} kg, mach {:.4}, lift slope {:.4}", mass.semi_wing_mass, s.effective_mach(0.0, 3700.0 * 0.0254).0, 2.0 * s.aero(s.effective_mach(0.0, 3700.0 * 0.0254).0).sym.d.iter().sum::<f64>() / s.mesh.area);
        println!("frequencies [Hz]: {:?}", modes.omega.iter().map(|w| (w / (2.0 * PI) * 100.0).round() / 100.0).collect::<Vec<_>>());
        let (t, w, m) = houbolt_response().unwrap();
        let at = |time: f64| (0..t.len()).min_by(|a, b| (t[*a] - time).abs().total_cmp(&(t[*b] - time).abs())).unwrap();
        let figure_9: [(usize, [f64; 6]); 5] = [
            (10, [0.174, 0.377, 0.771, 1.330, 2.050, 2.851]),
            (12, [0.264, 0.565, 1.116, 1.835, 2.739, 3.762]),
            (14, [0.453, 0.812, 1.416, 2.266, 3.392, 4.726]),
            (16, [0.687, 1.082, 1.740, 2.660, 3.884, 5.333]),
            (18, [0.978, 1.361, 2.072, 3.041, 4.327, 5.838]),
        ];
        let mut worst: f64 = 0.0;
        for (n, reference) in figure_9 {
            let k = at(0.01 * n as f64);
            let line: Vec<String> = (0..6).map(|i| format!("{:6.3} ({:+5.1} %)", w[i][k], 100.0 * (w[i][k] / reference[i] - 1.0))).collect();
            println!("n {:2}  w [in]: {}", n, line.join("  "));
            for i in 0..6 {
                // Below half an inch the width of the drawn line is a tenth of the value.
                if reference[i] > 0.5 {
                    worst = worst.max((w[i][k] / reference[i] - 1.0).abs());
                }
            }
        }
        println!("largest deflection difference above 0.5 in: {:.1} %", 100.0 * worst);
        assert!(worst < 0.05);
        for (n, reference) in [(10, 582.1e3), (12, 829.5e3), (14, 996.8e3), (16, 1050.2e3)] {
            println!("n {:2}  M0 {:9.0} lb in  figure 10: {:9.0}  ({:+.1} %)", n, m[at(0.01 * n as f64)], reference, 100.0 * (m[at(0.01 * n as f64)] / reference - 1.0));
        }
        let peak = m.iter().cloned().fold(0.0, f64::max);
        // Figure 10 at n = 16 scaled by the stress history of figure 11, which peaks 1 % higher.
        println!("peak M0 {:.0} lb in, figures 10 and 11: {:.0}  ({:+.1} %)", peak, 1.061e6, 100.0 * (peak / 1.061e6 - 1.0));
        assert!((m[at(0.16)] / 1050.2e3 - 1.0).abs() < 0.05 && (peak / 1.061e6 - 1.0).abs() < 0.05);
        // For information: the same aircraft with the lift functions the analysis itself uses.
        let fp = FlightPoint { gross_mass: 2.0 * (mass.semi_wing_mass + 0.5), wing_fuel: 0.0, altitude: 0.0, veas: 3700.0 * 0.0254 };
        let own = simulate_with(&s, &fp, GustShape::Step { duration: 0.18 }, 120.0 * 0.0254, 6, &GustOptions { probes: vec![0.92, 0.08, 0.10], ..Default::default() }).unwrap();
        let own_peak = own.probes[1].bending.iter().zip(&own.probes[2].bending).map(|(a, b)| 0.5 * (a + b)).fold(0.0, f64::max) / (0.45359237 * G0 * 0.0254);
        println!("with the analysis's own lift functions: outer-wing deflection {:.3} in after 0.18 s, peak M0 {:.0} lb in", own.probes[0].deflection.last().unwrap() / 0.0254, own_peak);
        // And with lift build-up by aspect ratio (10 for this wing).
        let mut pa = houbolt_transport();
        pa.settings.gust_lift = crate::model::GustLift::AspectRatio;
        println!("aspect ratio {:.2}, centre-line semi-chord {:.1} in", pa.wing.aspect_ratio(), 0.5 * pa.wing.chord(0.0) / 0.0254);
        let by_ar = simulate_with(&s, &fp, GustShape::Step { duration: 0.18 }, 120.0 * 0.0254, 6, &GustOptions { probes: vec![0.92, 0.08, 0.10], ..GustOptions::for_project(&pa) }).unwrap();
        let ar_peak = by_ar.probes[1].bending.iter().zip(&by_ar.probes[2].bending).map(|(a, b)| 0.5 * (a + b)).fold(0.0, f64::max) / (0.45359237 * G0 * 0.0254);
        let ar_defl = by_ar.probes[0].deflection.last().unwrap() / 0.0254;
        println!("with lift build-up by aspect ratio: outer-wing deflection {:.3} in after 0.18 s ({:+.1} %), peak M0 {:.0} lb in ({:+.1} %)", ar_defl, 100.0 * (ar_defl / 5.838 - 1.0), ar_peak, 100.0 * (ar_peak / 1.061e6 - 1.0));
    }

    /// The blend of Jones' functions: exact at the published aspect ratios, and close to the
    /// curve NACA Report 1010 (equation 24) reads off for aspect ratio 10.
    #[test]
    fn finite_wing_lift_functions_blend_the_published_ones() {
        let value = |terms: &[(f64, f64)], s: f64| 1.0 - terms.iter().map(|t| t.0 * (-t.1 * s).exp()).sum::<f64>();
        for s in [0.0, 0.5, 2.0, 8.0] {
            for (ar, w, k) in [(6.0, &WAGNER_A6[..], &KUSSNER_A6[..]), (3.0, &WAGNER_A3[..], &KUSSNER_A3[..]), (2.0, &WAGNER_A3[..], &KUSSNER_A3[..]), (1e12, &WAGNER[..], &KUSSNER[..])] {
                let (fw, fk) = finite_wing_lift_functions(ar);
                assert!((value(&fw, s) - value(w, s)).abs() < 1e-9 && (value(&fk, s) - value(k, s)).abs() < 1e-9, "aspect ratio {} at s = {}", ar, s);
            }
            // Between the published curves the blend lies between them.
            let (lo, mid, hi) = (value(&WAGNER, s), value(&finite_wing_lift_functions(10.0).0, s), value(&WAGNER_A6, s));
            assert!(mid >= lo - 1e-12 && mid <= hi + 1e-12);
        }
        let (w10, _) = finite_wing_lift_functions(10.0);
        for s in [0.0, 1.0, 2.0, 4.0, 8.0] {
            let (mine, report) = (value(&w10, s), 1.0 - 0.41 * (-0.3 * s as f64).exp());
            println!("aspect ratio 10, s = {:.0}: blend {:.4}, NACA 1010 equation 24 {:.4}", s, mine, report);
            assert!((mine - report).abs() < 0.035);
        }
    }

    /// The formulas of 14 CFR 25.341(a)(4) to (6), against values worked by hand.
    #[test]
    fn tuned_gust_velocities_follow_the_rule() {
        let ft = 0.3048;
        assert!((reference_gust_velocity(0.0) / ft - 56.0).abs() < 1e-9);
        assert!((reference_gust_velocity(15000.0 * ft) / ft - 44.0).abs() < 1e-9);
        assert!((reference_gust_velocity(50000.0 * ft) / ft - 26.0).abs() < 0.01);
        assert!((reference_gust_velocity(60000.0 * ft) / ft - 20.86).abs() < 1e-9);
        // Zmo 40 000 ft, R1 0.8, R2 0.75: Fgz 0.84, Fgm sqrt(0.75 tan(pi/5)) = 0.73818.
        let fg = flight_profile_factor(0.0, 40000.0 * ft, 0.8, 0.75);
        assert!((fg - 0.78909).abs() < 1e-5, "{}", fg);
        assert!((flight_profile_factor(40000.0 * ft, 40000.0 * ft, 0.8, 0.75) - 1.0).abs() < 1e-12);
        assert!((flight_profile_factor(20000.0 * ft, 40000.0 * ft, 0.8, 0.75) - 0.5 * (1.0 + fg)).abs() < 1e-12);
        assert!((design_gust_velocity(56.0, fg, 350.0 * ft) - 56.0 * fg).abs() < 1e-9);
        assert!((design_gust_velocity(56.0, fg, 30.0 * ft) - 29.342).abs() < 2e-3, "{}", design_gust_velocity(56.0, fg, 30.0 * ft));
    }

    /// The sweep covers 30 ft to 350 ft, and each entry is the gust flown on its own.
    #[test]
    fn tuned_gust_sweep_is_the_single_gusts() {
        let p = regional_transport();
        let s = AeroelasticSolver::new(&p).unwrap();
        let fp = FlightPoint { gross_mass: 38000.0, wing_fuel: 6000.0, altitude: 3000.0, veas: 150.0 };
        let tc = TunedCriteria { max_operating_altitude: 11000.0, mlw_ratio: 0.93, mzfw_ratio: 0.87 };
        let start = std::time::Instant::now();
        let t = tuned_gust(&s, &fp, false, &tc, p.settings.modes).unwrap();
        println!("sweep of {} gusts in {:.3} s; u_ref {:.2} m/s, Fg {:.3}", t.gradients.len(), start.elapsed().as_secs_f64(), t.u_ref, t.fg);
        for i in 0..t.gradients.len() {
            println!("H {:6.1} m  Uds {:5.2} m/s  dn {:.3}  root bending {:9.0}  shear {:8.0}  torque {:8.0}", t.gradients[i], t.u_ds[i], t.dn[i], t.root_bending[i], t.root_shear[i], t.root_torque[i]);
        }
        assert_eq!(t.gradients.len(), TUNED_GRADIENTS);
        assert!((t.gradients[0] - 9.144).abs() < 1e-9 && (t.gradients[TUNED_GRADIENTS - 1] - 106.68).abs() < 1e-9);
        let i = t.critical_bending;
        let (rho, _) = isa(fp.altitude);
        // Every entry against the same gust flown with the fine time step of the single gust.
        let mut worst: f64 = 0.0;
        for j in 0..t.gradients.len() {
            let h = simulate(&s, &fp, GustShape::OneMinusCosine { gradient: t.gradients[j] }, t.u_ds[j] * (RHO0 / rho).sqrt(), p.settings.modes).unwrap();
            for (fine, coarse) in [(h.max_bending[0].max(-h.min_bending[0]), t.root_bending[j]), (h.max_shear[0].max(-h.min_shear[0]), t.root_shear[j]), (h.max_torque[0].max(-h.min_torque[0]), t.root_torque[j]), (h.max_dn.max(-h.min_dn), t.dn[j])] {
                worst = worst.max((coarse / fine - 1.0).abs());
            }
        }
        println!("largest difference between the sweep and the fine time step: {:.3} %", 100.0 * worst);
        assert!(worst < 0.01);
        assert!((t.peak_bending[0] / t.root_bending[i] - 1.0).abs() < 1e-12);
        assert!(t.root_bending.iter().all(|m| *m > 0.0 && m.is_finite()));
    }

    /// The lift build-up setting reaches the analysis, and on a transport wing it moves the
    /// gust loads by a few per cent only.
    #[test]
    fn lift_build_up_by_aspect_ratio_is_a_small_change() {
        let mut p = regional_transport();
        let fp = FlightPoint { gross_mass: 38000.0, wing_fuel: 6000.0, altitude: 5500.0, veas: 150.0 };
        let mut peaks = Vec::new();
        for lift in [crate::model::GustLift::TwoDimensional, crate::model::GustLift::AspectRatio] {
            p.settings.gust_lift = lift;
            let s = AeroelasticSolver::new(&p).unwrap();
            let g = assess(&s, "MTOW", &fp, 0.25, "VC", 15.24, 1.2, PRATT_GRADIENT_CHORDS, Some(&TunedCriteria { max_operating_altitude: 11000.0, mlw_ratio: 0.93, mzfw_ratio: 0.87 })).unwrap();
            let t = g.tuned.unwrap();
            println!("{:?}: dn {:.3}, root bending {:.0} N m, tuned {:.0} N m at {:.0} m", lift, g.dn_dynamic, g.peak_bending[0], t.root_bending[t.critical_bending], t.gradients[t.critical_bending]);
            peaks.push((g.peak_bending[0], t.root_bending[t.critical_bending]));
        }
        assert!(peaks[0] != peaks[1]);
        assert!((peaks[1].0 / peaks[0].0 - 1.0).abs() < 0.10 && (peaks[1].1 / peaks[0].1 - 1.0).abs() < 0.10);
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
