//! Rotor load-case generation for any rotor layout.
//!
//! Nothing here depends on the vehicle being a "helicopter" or a "multi-rotor": the cases
//! follow from the number and position of the rotors, the centre of gravity of each mass
//! case, and the switches in the flight envelope. Rotors that carry the same thrust share on
//! the same arm length are solved once, as a group.

use crate::model::{MassCase, Project};
use crate::rotor::{altitudes, CaseDef, RotorCaseKind, RotorControl, RotorMount, RotorSystem};

/// Thrust distribution over the rotors for steady flight.
#[derive(Clone, Debug)]
pub struct Allocation {
    /// Share of the total thrust carried by each rotor (zero for a failed rotor).
    pub shares: Vec<f64>,
    /// Thrust, rolling and pitching moment about the CG are all satisfied.
    pub balanced: bool,
    /// No rotor is asked for negative thrust.
    pub all_lifting: bool,
}

/// Least-norm thrust shares with total thrust 1 and no rolling or pitching moment about the
/// centre of gravity `cg` (x aft, y right). `out` names a failed rotor. Yaw is not balanced.
///
/// The three conditions are built up by Gram-Schmidt, so layouts whose conditions are not
/// independent (one rotor, or all rotors on one line) are handled without a matrix inverse.
pub fn trim_shares(rotors: &[RotorMount], cg: (f64, f64), out: Option<usize>) -> Allocation {
    let live: Vec<usize> = (0..rotors.len()).filter(|&i| Some(i) != out).collect();
    let mut shares = vec![0.0; rotors.len()];
    if live.is_empty() {
        return Allocation { shares, balanced: false, all_lifting: true };
    }
    let rows: [(Vec<f64>, f64); 3] = [
        (live.iter().map(|_| 1.0).collect(), 1.0),
        (live.iter().map(|&i| rotors[i].y - cg.1).collect(), 0.0),
        (live.iter().map(|&i| rotors[i].x - cg.0).collect(), 0.0),
    ];
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let scale = live.iter().map(|&i| (rotors[i].x - cg.0).hypot(rotors[i].y - cg.1)).fold(1e-6, f64::max);
    let mut basis: Vec<(Vec<f64>, f64)> = Vec::new();
    let mut balanced = true;
    for (k, (row, rhs)) in rows.iter().enumerate() {
        let mut v = row.clone();
        let mut r = *rhs;
        for (q, t) in &basis {
            let p = dot(row, q);
            for (vi, qi) in v.iter_mut().zip(q) {
                *vi -= p * qi;
            }
            r -= p * t;
        }
        let norm = dot(&v, &v).sqrt();
        let size = if k == 0 { 1.0 } else { scale } * (live.len() as f64).sqrt();
        if norm > 1e-9 * size {
            basis.push((v.iter().map(|x| x / norm).collect(), r / norm));
        } else if r.abs() > 1e-6 * size {
            // This condition repeats an earlier one but asks for something different.
            balanced = false;
        }
    }
    for (q, t) in &basis {
        for (j, &i) in live.iter().enumerate() {
            shares[i] += t * q[j];
        }
    }
    let all_lifting = live.iter().all(|&i| shares[i] >= -1e-9);
    Allocation { shares, balanced, all_lifting }
}

/// Rotors that carry the same thrust share on the same arm length.
#[derive(Clone, Debug)]
pub struct Group {
    /// Representative rotor (its arm is the one checked).
    pub rotor: usize,
    pub share: f64,
    pub label: String,
}

pub fn groups(sys: &RotorSystem, shares: &[f64]) -> Vec<Group> {
    let arms = sys.has_arms();
    let key = |i: usize| ((shares[i] * 1e4).round() as i64, if arms { (sys.arm_length(i) * 1e4).round() as i64 } else { 0 });
    let mut found: Vec<((i64, i64), Vec<usize>)> = Vec::new();
    for i in 0..sys.rotors.len() {
        let k = key(i);
        match found.iter_mut().find(|f| f.0 == k) {
            Some(f) => f.1.push(i),
            None => found.push((k, vec![i])),
        }
    }
    let single = found.len() == 1;
    found
        .into_iter()
        .map(|(_, members)| {
            let first = members[0];
            let label = if members.len() == 1 {
                sys.rotors[first].name.clone()
            } else if single {
                "all rotors".to_string()
            } else if members.len() <= 3 {
                members.iter().map(|&i| sys.rotors[i].name.as_str()).collect::<Vec<_>>().join(", ")
            } else {
                format!("{} + {} more", sys.rotors[first].name, members.len() - 1)
            };
            Group { rotor: first, share: shares[first], label }
        })
        .collect()
}

/// Centre of gravity of a mass case in the rotor layout axes.
pub fn cg_of(mc: &MassCase) -> (f64, f64) {
    (mc.cg_x, mc.cg_y)
}

/// Hover at 1 g, sea level, first enabled mass case: the reference point of the performance sweeps.
pub fn reference_case(p: &Project) -> Option<CaseDef> {
    let sys = &p.rotor;
    let mc = p.mass_cases.iter().find(|m| m.enabled)?;
    let alloc = trim_shares(&sys.rotors, cg_of(mc), None);
    let g = groups(sys, &alloc.shares).into_iter().max_by(|a, b| a.share.partial_cmp(&b.share).unwrap())?;
    Some(CaseDef { label: "HOVER 1g".into(), kind: RotorCaseKind::Hover, mass_name: mc.name.clone(), gross_mass: mc.gross_mass, altitude: 0.0, speed: 0.0, nz: 1.0, gust: 0.0, rotor: g.label, rotor_index: g.rotor, share: g.share, rpm_factor: 1.0, untrimmed: false })
}

pub fn build_cases(p: &Project) -> Vec<CaseDef> {
    let sys = &p.rotor;
    let v = &sys.envelope;
    let n = sys.rotors.len();
    let mut out = Vec::new();
    if n == 0 {
        return out;
    }
    let enabled: Vec<&MassCase> = p.mass_cases.iter().filter(|m| m.enabled).collect();
    for (mi, mc) in enabled.iter().enumerate() {
        if !v.standard_cases {
            break;
        }
        let alloc = trim_shares(&sys.rotors, cg_of(mc), None);
        let gs = groups(sys, &alloc.shares);
        for (ai, alt) in altitudes(v).into_iter().enumerate() {
            let mut add = |label: &str, kind, speed: f64, nz: f64, gust: f64, rotor: &str, idx: usize, share: f64, rpm_factor: f64, untrimmed: bool| {
                out.push(CaseDef { label: label.into(), kind, mass_name: mc.name.clone(), gross_mass: mc.gross_mass, altitude: alt, speed, nz, gust, rotor: rotor.into(), rotor_index: idx, share, rpm_factor, untrimmed });
            };
            use RotorCaseKind::*;
            for (gi, g) in gs.iter().enumerate() {
                let (who, idx, s) = (g.label.as_str(), g.rotor, g.share);
                add("HOVER 1g", Hover, 0.0, 1.0, 0.0, who, idx, s, 1.0, false);
                add("HOVER +n", Maneuver, 0.0, v.n_max, 0.0, who, idx, s, 1.0, false);
                add("HOVER -n", Maneuver, 0.0, v.n_min, 0.0, who, idx, s, 1.0, false);
                if v.v_max > 0.0 {
                    add("FWD 0.5 VH 1g", Forward, 0.5 * v.v_max, 1.0, 0.0, who, idx, s, 1.0, false);
                    add("FWD VH 1g", Forward, v.v_max, 1.0, 0.0, who, idx, s, 1.0, false);
                    add("FWD VH +n", Maneuver, v.v_max, v.n_max, 0.0, who, idx, s, 1.0, false);
                    add("FWD VH -n", Maneuver, v.v_max, v.n_min, 0.0, who, idx, s, 1.0, false);
                    if v.vne_factor > 1.0 {
                        add("FWD VNE 1g", Forward, v.vne_factor * v.v_max, 1.0, 0.0, who, idx, s, 1.0, false);
                    }
                }
                if v.gust_w > 0.0 {
                    add("GUST up, hover", Gust, 0.0, 1.0, v.gust_w, who, idx, s, 1.0, false);
                    add("GUST down, hover", Gust, 0.0, 1.0, -v.gust_w, who, idx, s, 1.0, false);
                    if v.v_max > 0.0 {
                        add("GUST up, VH", Gust, v.v_max, 1.0, v.gust_w, who, idx, s, 1.0, false);
                        add("GUST down, VH", Gust, v.v_max, 1.0, -v.gust_w, who, idx, s, 1.0, false);
                    }
                }
                if n > 1 && v.control_fraction > 0.0 {
                    let f = v.control_fraction;
                    let (hi, lo) = if gs.len() == 1 { ("high-thrust rotor".to_string(), "low-thrust rotor".to_string()) } else { (format!("{}, control high", who), format!("{}, control low", who)) };
                    add("CTRL max, hover", Control, 0.0, 1.0, 0.0, &hi, idx, s * (1.0 + f), 1.0, false);
                    add("CTRL min, hover", Control, 0.0, 1.0, 0.0, &lo, idx, s * (1.0 - f).max(0.05), 1.0, false);
                    if v.v_max > 0.0 {
                        add("CTRL max, VH", Control, v.v_max, 1.0, 0.0, &hi, idx, s * (1.0 + f), 1.0, false);
                    }
                }
                if sys.control == RotorControl::CollectiveCyclic {
                    if v.overspeed > 1.0 {
                        add("OVERSPEED 1g", Overspeed, 0.0, 1.0, 0.0, who, idx, s, v.overspeed, false);
                    }
                } else if mi == 0 && ai == 0 && gi == 0 {
                    add("MAX RPM static", Overspeed, 0.0, 1.0, 0.0, who, idx, s, 1.0, true);
                }
            }
            if v.rotor_out && n >= 2 {
                // The most heavily loaded surviving rotor over every single failure that the
                // remaining rotors can balance in thrust, roll and pitch.
                let mut worst: Option<(f64, usize, usize)> = None;
                for k in 0..n {
                    let a = trim_shares(&sys.rotors, cg_of(mc), Some(k));
                    if !(a.balanced && a.all_lifting) {
                        continue;
                    }
                    for (i, s) in a.shares.iter().enumerate() {
                        if worst.map_or(true, |w| *s > w.0) {
                            worst = Some((*s, i, k));
                        }
                    }
                }
                if let Some((s, i, k)) = worst {
                    add(&format!("ROTOR OUT ({})", sys.rotors[k].name), RotorOut, 0.0, 1.0, 0.0, &sys.rotors[i].name, i, s, 1.0, false);
                }
            }
        }
    }
    // Cases written by the user: taken exactly as entered.
    for uc in p.custom_cases.iter().filter(|c| c.enabled) {
        let Some(mc) = p.mass_cases.iter().find(|m| m.name == uc.mass_case).or(enabled.first().copied()) else { continue };
        let alloc = trim_shares(&sys.rotors, cg_of(mc), None);
        for g in groups(sys, &alloc.shares) {
            out.push(CaseDef {
                label: uc.name.clone(),
                kind: RotorCaseKind::Custom,
                mass_name: mc.name.clone(),
                gross_mass: mc.gross_mass,
                altitude: uc.altitude,
                speed: uc.speed.max(0.0),
                nz: uc.nz,
                gust: uc.gust,
                rotor: g.label,
                rotor_index: g.rotor,
                share: g.share,
                rpm_factor: if uc.rpm_factor > 0.0 { uc.rpm_factor } else { 1.0 },
                untrimmed: false,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotor::ring_layout;

    fn mount(x: f64, y: f64) -> RotorMount {
        RotorMount { name: "R".into(), x, y, z: 0.0, clockwise: false }
    }

    #[test]
    fn symmetric_layouts_share_equally() {
        for n in [3usize, 4, 6, 8] {
            let a = trim_shares(&ring_layout(n, 0.5, 15.0), (0.0, 0.0), None);
            assert!(a.balanced && a.all_lifting);
            for s in &a.shares {
                assert!((s - 1.0 / n as f64).abs() < 1e-12, "{} rotors: share {}", n, s);
            }
        }
    }

    #[test]
    fn tandem_follows_the_lever_rule() {
        // Rotors 1 m ahead and 1 m behind; CG 0.25 m ahead of the middle.
        let a = trim_shares(&[mount(-1.0, 0.0), mount(1.0, 0.0)], (-0.25, 0.0), None);
        assert!(a.balanced && a.all_lifting);
        assert!((a.shares[0] - 0.625).abs() < 1e-12 && (a.shares[1] - 0.375).abs() < 1e-12);
    }

    #[test]
    fn single_rotor_off_the_cg_is_reported() {
        assert!(trim_shares(&[mount(0.0, 0.0)], (0.0, 0.0), None).balanced);
        let a = trim_shares(&[mount(0.0, 0.0)], (0.2, 0.0), None);
        assert!(!a.balanced && (a.shares[0] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn quad_with_one_rotor_out_unloads_the_opposite_rotor() {
        let quad = ring_layout(4, 0.3, 45.0);
        let a = trim_shares(&quad, (0.0, 0.0), Some(0));
        assert!(a.balanced && a.all_lifting);
        assert!(a.shares[0] == 0.0 && a.shares[2].abs() < 1e-12);
        assert!((a.shares[1] - 0.5).abs() < 1e-12 && (a.shares[3] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn moments_vanish_for_an_irregular_layout() {
        let r = [mount(-0.4, 0.3), mount(0.5, 0.35), mount(0.45, -0.3), mount(-0.5, -0.4), mount(0.0, 0.6)];
        let cg = (0.03, -0.02);
        let a = trim_shares(&r, cg, None);
        let (t, mx, my) = r.iter().zip(&a.shares).fold((0.0, 0.0, 0.0), |acc, (m, s)| (acc.0 + s, acc.1 + s * (m.y - cg.1), acc.2 + s * (m.x - cg.0)));
        assert!(a.balanced && (t - 1.0).abs() < 1e-12 && mx.abs() < 1e-12 && my.abs() < 1e-12);
    }
}
