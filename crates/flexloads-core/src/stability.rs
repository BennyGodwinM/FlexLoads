//! Aeroelastic stability: flutter (p-k), static divergence and aileron reversal.
//!
//! Flutter uses the wing's normal modes with unsteady strip aerodynamics (Theodorsen). At each
//! speed the p-k iteration matches the reduced frequency used for the aerodynamics to the
//! frequency of the root being tracked; flutter is where a root's damping crosses zero.

use crate::numerics::*;
use crate::solver::*;
use std::f64::consts::PI;

#[derive(Clone, Debug, Default)]
pub struct FlutterCurve {
    pub vtas: Vec<f64>,
    pub veas: Vec<f64>,
    /// `[mode][speed]`
    pub freq_hz: Vec<Vec<f64>>,
    /// `[mode][speed]`, g = 2 Re(p) / Im(p); positive = unstable.
    pub damping: Vec<Vec<f64>>,
}

#[derive(Clone, Debug)]
pub struct FlutterResult {
    /// Flutter speed (TAS), NaN when no crossing was found in the sweep.
    pub speed_tas: f64,
    pub freq_hz: f64,
    pub mode: usize,
    pub curve: FlutterCurve,
}

#[derive(Clone, Debug)]
pub struct StabilityPoint {
    pub mass_name: String,
    pub wing_fuel: f64,
    pub altitude: f64,
    pub rho: f64,
    pub vd_eas: f64,
    pub flutter_eas: f64,
    pub flutter_freq_hz: f64,
    pub flutter_mode: usize,
    pub divergence_eas: f64,
    pub reversal_eas: f64,
    pub aileron_eff_at_vd: f64,
    pub mode_freq_hz: Vec<f64>,
    pub curve: FlutterCurve,
    pub eff_v: Vec<f64>,
    pub eff_value: Vec<f64>,
}

/// p-k flutter sweep at constant density, from 0 to `v_max` (TAS).
pub fn flutter(mesh: &WingMesh, mass: &MassModel, ea_frac: f64, cl_alpha: f64, rho: f64, v_max: f64, steps: usize, n_modes: usize, g_struct: f64) -> Result<FlutterResult, String> {
    let modes = mass.modes(mesh, n_modes)?;
    let wn = &modes.omega;
    let nm = wn.len().min(n_modes);
    let n = mesh.n;
    // Modal deflection and streamwise twist at each strip.
    let wm = mesh.bw.mul(&modes.phi);
    let am = mesh.ba.mul(&modes.phi);
    let a_off = 2.0 * ea_frac - 1.0; // elastic axis aft of mid-chord, in semi-chords
    let slope = cl_alpha / (2.0 * PI);

    let steps = steps.max(10);
    let mut curve = FlutterCurve { vtas: vec![0.0; steps], veas: vec![0.0; steps], freq_hz: vec![vec![0.0; steps]; nm], damping: vec![vec![0.0; steps]; nm] };
    let mut p_prev: Vec<C64> = (0..nm).map(|m| C64::new(0.0, wn[m])).collect();
    let mut p_last = vec![C64::ZERO; nm];
    let mut dmat = vec![C64::ZERO; nm * nm];
    let mut res = FlutterResult { speed_tas: f64::NAN, freq_hz: f64::NAN, mode: 0, curve: FlutterCurve::default() };

    for iv in 0..steps {
        let v = v_max * (iv as f64 + 1.0) / steps as f64;
        curve.vtas[iv] = v;
        curve.veas[iv] = v * (rho / RHO0).sqrt();
        for m in 0..nm {
            let mut target = p_prev[m];
            let mut w = target.im.max(1e-3);
            let mut p = target;
            for _ in 0..40 {
                modal_aero(mesh, &wm, &am, nm, n, w, v, rho, a_off, slope, &mut dmat);
                for i in 0..nm {
                    for j in 0..nm {
                        let diag = if i == j { C64::new(wn[i] * wn[i], g_struct * wn[i] * wn[i]) } else { C64::ZERO };
                        dmat[i * nm + j] = diag - dmat[i * nm + j];
                    }
                }
                let lam = eigenvalues_complex(&mut dmat, nm);
                let mut best = f64::MAX;
                for l in &lam {
                    let mut cand = (-*l).sqrt();
                    if cand.im < 0.0 {
                        cand = -cand;
                    }
                    let dist = (cand - target).abs();
                    if dist < best {
                        best = dist;
                        p = cand;
                    }
                }
                let w_new = p.im.max(1e-3);
                if (w_new - w).abs() < 1e-6 * w.max(1.0) {
                    break;
                }
                w = 0.5 * (w + w_new);
                target = p;
            }
            curve.freq_hz[m][iv] = p.im / (2.0 * PI);
            curve.damping[m][iv] = if p.im > 1e-3 { 2.0 * p.re / p.im } else { 0.0 };
            if iv > 0 && p_last[m].re <= 0.0 && p.re > 0.0 && p.im > 0.3 {
                let t = -p_last[m].re / (p.re - p_last[m].re);
                let vc = curve.vtas[iv - 1] + t * (v - curve.vtas[iv - 1]);
                if res.speed_tas.is_nan() || vc < res.speed_tas {
                    res.speed_tas = vc;
                    res.mode = m;
                    res.freq_hz = (p_last[m].im + t * (p.im - p_last[m].im)) / (2.0 * PI);
                }
            }
            p_prev[m] = p;
            p_last[m] = p;
        }
    }
    res.curve = curve;
    Ok(res)
}

/// Generalised unsteady aerodynamic forces Q(omega, V) in modal coordinates (Theodorsen strip theory).
#[allow(clippy::too_many_arguments)]
fn modal_aero(mesh: &WingMesh, wm: &Mat, am: &Mat, nm: usize, n: usize, w: f64, v: f64, rho: f64, a: f64, slope: f64, q: &mut [C64]) {
    q.iter_mut().for_each(|z| *z = C64::ZERO);
    let iw = C64::new(0.0, w);
    for s in 0..n {
        let b = 0.5 * mesh.chord_mid[s];
        let ck = theodorsen(w * b / v) * slope;
        let nc = PI * rho * b * b; // non-circulatory (apparent mass) factor
        let circ = ck * (2.0 * PI * rho * v * b); // circulatory factor
        let down = C64::new(v, 0.0) + iw * (b * (0.5 - a)); // downwash per unit pitch
        let lw = C64::new(nc * w * w, 0.0) - circ * iw;
        let la = (iw * v + C64::new(b * a * w * w, 0.0)) * nc + circ * down;
        let mw = C64::new(nc * b * a * w * w, 0.0) - circ * iw * (b * (a + 0.5));
        let ma = (C64::new(b * b * (0.125 + a * a) * w * w, 0.0) - iw * (v * b * (0.5 - a))) * nc + circ * down * (b * (a + 0.5));
        for i in 0..nm {
            let (wi, ai) = (wm[(s, i)], am[(s, i)]);
            for j in 0..nm {
                let (wj, aj) = (wm[(s, j)], am[(s, j)]);
                q[i * nm + j] = q[i * nm + j] + ((lw * wj + la * aj) * wi + (mw * wj + ma * aj) * ai) * mesh.dy;
            }
        }
    }
}

/// Divergence dynamic pressure for one aerodynamic matrix; NaN when the wing cannot diverge.
pub fn divergence_q(mesh: &WingMesh, aero: &Mat) -> f64 {
    let mu = eigenvalues_real(&mesh.ca_l.mul(aero));
    let mut best = 0.0;
    for c in mu {
        if c.re > best && c.im.abs() < 1e-6 * c.re.abs() + 1e-14 {
            best = c.re;
        }
    }
    if best > 1e-14 {
        1.0 / best
    } else {
        f64::NAN
    }
}

/// Divergence speed (EAS) with the Mach number matched to the altitude.
pub fn divergence_eas(solver: &AeroelasticSolver, altitude: f64) -> f64 {
    let (rho, a) = isa(altitude);
    let mut mach = 0.0;
    let mut q = f64::NAN;
    for _ in 0..8 {
        q = divergence_q(&solver.mesh, &solver.aero(mach).sym);
        if q.is_nan() {
            return f64::NAN;
        }
        let m2 = ((2.0 * q / rho).sqrt() / a).min(solver.p.settings.max_mach_pg);
        if (m2 - mach).abs() < 2e-3 {
            break;
        }
        mach = m2;
    }
    (2.0 * q / RHO0).sqrt()
}

/// Aileron rolling-moment effectiveness of the flexible wing relative to the rigid wing.
pub fn aileron_effectiveness(solver: &AeroelasticSolver, altitude: f64, veas: f64) -> f64 {
    let me = &solver.mesh;
    let n = me.n;
    let (mach, _, _) = solver.effective_mach(altitude, veas);
    let q = 0.5 * RHO0 * veas * veas;
    let aero = solver.aero(mach);
    let aa = &aero.anti;
    let tau: Vec<f64> = me.ail_frac.iter().map(|f| me.ail_tau * f).collect();
    let md: Vec<f64> = (0..n).map(|i| me.ail_cm * me.chord_mid[i] * me.chord_mid[i] * me.dy * me.ail_frac[i]).collect();
    let ca = me.ca_l.mul(aa);
    let mut s = Mat::zeros(n, n);
    for i in 0..n {
        for j in 0..n {
            s[(i, j)] = if i == j { 1.0 } else { 0.0 } - q * ca[(i, j)];
        }
    }
    let rm = me.ca_m.mul_vec(&md);
    let rd: Vec<f64> = ca.mul_vec(&tau).iter().zip(&rm).map(|(a, b)| q * (a + b)).collect();
    let lu = Lu::new(&s);
    if lu.singular {
        return f64::NAN;
    }
    let ed = lu.solve(&rd);
    let tt: Vec<f64> = tau.iter().zip(&ed).map(|(a, b)| a + b).collect();
    let (lf, lr) = (aa.mul_vec(&tt), aa.mul_vec(&tau));
    let rf: f64 = lf.iter().zip(&me.y_mid).map(|(l, y)| l * y).sum();
    let rr: f64 = lr.iter().zip(&me.y_mid).map(|(l, y)| l * y).sum();
    if rr.abs() > 1e-12 {
        rf / rr
    } else {
        f64::NAN
    }
}

/// Full stability assessment of one mass state at one altitude.
pub fn assess(solver: &AeroelasticSolver, mass_name: &str, wing_fuel: f64, altitude: f64, vd_eas: f64) -> Result<StabilityPoint, String> {
    let p = &solver.p;
    let (rho, _) = isa(altitude);
    let sigma = (rho / RHO0).sqrt();
    let mass = solver.mass(wing_fuel);
    let modes = mass.modes(&solver.mesh, p.settings.modes)?;
    let v_max_tas = p.settings.flutter_vmax_factor * vd_eas / sigma;
    let fl = flutter(
        &solver.mesh,
        &mass,
        p.wing.elastic_axis_frac,
        p.wing.cl_alpha,
        rho,
        v_max_tas,
        p.settings.flutter_speed_steps,
        p.settings.modes,
        p.settings.structural_damping,
    )?;
    let mut sp = StabilityPoint {
        mass_name: mass_name.to_string(),
        wing_fuel,
        altitude,
        rho,
        vd_eas,
        flutter_eas: fl.speed_tas * sigma,
        flutter_freq_hz: fl.freq_hz,
        flutter_mode: fl.mode,
        divergence_eas: divergence_eas(solver, altitude),
        reversal_eas: f64::NAN,
        aileron_eff_at_vd: f64::NAN,
        mode_freq_hz: modes.omega.iter().map(|w| w / (2.0 * PI)).collect(),
        curve: fl.curve,
        eff_v: Vec::new(),
        eff_value: Vec::new(),
    };
    if p.aileron.enabled {
        let ne = 60;
        let v_top = p.settings.flutter_vmax_factor * vd_eas;
        let (mut prev_v, mut prev_e) = (0.0, 1.0);
        for i in 0..ne {
            let v = v_top * (i as f64 + 1.0) / ne as f64;
            let e = aileron_effectiveness(solver, altitude, v);
            sp.eff_v.push(v);
            sp.eff_value.push(e);
            if sp.reversal_eas.is_nan() && !e.is_nan() && prev_e > 0.0 && e <= 0.0 {
                sp.reversal_eas = prev_v + (v - prev_v) * prev_e / (prev_e - e);
            }
            // Past divergence the static solution is meaningless: stop the scan.
            if !sp.divergence_eas.is_nan() && v > sp.divergence_eas {
                break;
            }
            prev_v = v;
            prev_e = e;
        }
        sp.aileron_eff_at_vd = aileron_effectiveness(solver, altitude, vd_eas);
    }
    Ok(sp)
}
