//! Flight envelope, load-case generation, envelope search and issue detection.
//!
//! For every enabled mass case and altitude station the V-n diagram is built and its corner
//! points become load cases (manoeuvre, gust, roll). Mission segments add the in-service
//! flight points. All cases are solved in parallel, then enveloped.

use crate::model::*;
use crate::solver::*;
use crate::gust::{self, FlightPoint, GustPoint};
use crate::stability::{self, StabilityPoint};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Clone, Debug, Default)]
pub struct VnData {
    pub mass_name: String,
    pub gross_mass: f64,
    pub altitude: f64,
    pub vs1: f64,
    pub vs_neg: f64,
    pub va: f64,
    pub va_neg: f64,
    pub vb: f64,
    pub vc: f64,
    pub vd: f64,
    pub n_max: f64,
    pub n_min: f64,
    pub n_min_vd: f64,
    pub dn_vb: f64,
    pub dn_vc: f64,
    pub dn_vd: f64,
    /// Closed manoeuvre-envelope polygon.
    pub man_v: Vec<f64>,
    pub man_n: Vec<f64>,
    pub gust_v: Vec<f64>,
    pub gust_pos_n: Vec<f64>,
    pub gust_neg_n: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Ok,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: Severity,
    pub category: String,
    pub title: String,
    pub detail: String,
    pub case_id: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct EnvelopeData {
    pub max_shear: Vec<f64>,
    pub min_shear: Vec<f64>,
    pub max_bending: Vec<f64>,
    pub min_bending: Vec<f64>,
    pub max_torque: Vec<f64>,
    pub min_torque: Vec<f64>,
    pub min_margin: Vec<f64>,
    pub max_shear_case: Vec<usize>,
    pub min_shear_case: Vec<usize>,
    pub max_bending_case: Vec<usize>,
    pub min_bending_case: Vec<usize>,
    pub max_torque_case: Vec<usize>,
    pub min_torque_case: Vec<usize>,
    pub min_margin_case: Vec<usize>,
    pub min_margin_mode: Vec<String>,
}

pub struct AnalysisResults {
    pub solver: AeroelasticSolver,
    pub cases: Vec<CaseResult>,
    pub vn: Vec<VnData>,
    pub stability: Vec<StabilityPoint>,
    /// Dynamic gust response at the design speeds; empty when it is switched off.
    pub gust: Vec<GustPoint>,
    pub envelope: EnvelopeData,
    /// Envelope of the quasi-steady cases alone. The same as `envelope` unless the dynamic
    /// gust loads are part of it.
    pub static_envelope: EnvelopeData,
    /// Number of dynamic gust cases, which stand at the end of `cases`.
    pub dynamic_cases: usize,
    pub issues: Vec<Issue>,
    pub elapsed_seconds: f64,
    /// Heaviest wing (structure + items, no fuel), both sides [kg].
    pub wing_mass: f64,
    pub max_tip_deflection: f64,
    /// Rotor results; present for helicopter and multi-rotor projects, whose fixed-wing
    /// result sets stay empty.
    pub rotor: Option<crate::rotor::RotorResults>,
}

impl AnalysisResults {
    pub fn project(&self) -> &Project {
        &self.solver.p
    }
    pub fn mesh(&self) -> &WingMesh {
        &self.solver.mesh
    }
    /// Case ids are 1-based and equal to position + 1.
    pub fn case(&self, id: usize) -> Option<&CaseResult> {
        if id >= 1 {
            self.cases.get(id - 1)
        } else {
            None
        }
    }
}

/// Runs `f(0..n)` on all cores and returns the results in order. Stops early when `cancel` is set.
pub fn par_map<T: Send, F: Fn(usize) -> T + Sync>(n: usize, cancel: &AtomicBool, f: F) -> Vec<Option<T>> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<T>>> = Mutex::new((0..n).map(|_| None).collect());
    let threads = std::thread::available_parallelism().map(|v| v.get()).unwrap_or(4).min(n.max(1));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let v = f(i);
                out.lock().unwrap()[i] = Some(v);
            });
        }
    });
    out.into_inner().unwrap()
}

pub fn altitudes(c: &DesignCriteria) -> Vec<f64> {
    let n = c.altitude_stations.clamp(1, 12);
    (0..n).map(|i| if n == 1 { 0.0 } else { c.max_altitude * i as f64 / (n as f64 - 1.0) }).collect()
}

/// Design speeds at altitude (VC, VD in EAS): the EAS values are cut back by the Mach limits.
pub fn design_speeds(c: &DesignCriteria, altitude: f64) -> (f64, f64) {
    let (rho, a) = isa(altitude);
    let sigma = (rho / RHO0).sqrt();
    let vc = c.vc_eas.min(c.mc * a * sigma);
    let vd = c.vd_eas.min(c.md * a * sigma).max(vc * 1.02);
    (vc, vd)
}

fn gust_scale(altitude: f64, high_fraction: f64) -> f64 {
    let ft = altitude / 0.3048;
    if ft <= 20000.0 {
        1.0
    } else {
        1.0 - ((ft - 20000.0) / 30000.0).min(1.0) * (1.0 - high_fraction)
    }
}

/// Pratt discrete-gust load-factor increment for the flexible aircraft.
pub fn gust_increment(s: &AeroelasticSolver, gross_mass: f64, altitude: f64, veas: f64, ude: f64) -> f64 {
    let (_, flex) = s.lift_slopes(altitude, veas);
    let (rho, _) = isa(altitude);
    let ws = gross_mass * G0 / s.mesh.area;
    let mu = 2.0 * (gross_mass / s.mesh.area) / (rho * s.mesh.mac * flex);
    let kg = 0.88 * mu / (5.3 + mu);
    kg * RHO0 * ude * veas * flex / (2.0 * ws)
}

pub fn build_vn(s: &AeroelasticSolver, mc: &MassCase, altitude: f64) -> VnData {
    let c = &s.p.criteria;
    let w = mc.gross_mass * G0;
    let area = s.mesh.area;
    let (vc, vd) = design_speeds(c, altitude);
    let (n_max, n_min, n_min_vd) = (c.n_max(mc.gross_mass), c.n_min(mc.gross_mass), c.n_min_at_vd(mc.gross_mass));
    let vs1 = (2.0 * w / (RHO0 * area * c.cl_max)).sqrt();
    let vs_neg = (2.0 * w / (RHO0 * area * c.cl_min.abs())).sqrt();
    let va = (vs1 * n_max.sqrt()).min(vc);
    let va_neg = (vs_neg * n_min.abs().sqrt()).min(vc);

    let (u_b, u_c, u_d) = (c.gust_vb * gust_scale(altitude, 38.0 / 66.0), c.gust_vc * gust_scale(altitude, 0.5), c.gust_vd * gust_scale(altitude, 0.5));
    let dn_vc = gust_increment(s, mc.gross_mass, altitude, vc, u_c);
    let dn_vd = gust_increment(s, mc.gross_mass, altitude, vd, u_d);
    // VB: where the VB gust line meets the positive stall boundary.
    let k_b = dn_vc / vc * (u_b / u_c);
    let vb = vc.min(0.5 * vs1 * vs1 * (k_b + (k_b * k_b + 4.0 / (vs1 * vs1)).sqrt()));
    let dn_vb = gust_increment(s, mc.gross_mass, altitude, vb, u_b);

    let np = 24;
    let (mut man_v, mut man_n) = (Vec::new(), Vec::new());
    for i in 0..=np {
        let vv = va * i as f64 / np as f64;
        man_v.push(vv);
        man_n.push(n_max.min((vv / vs1).powi(2)));
    }
    man_v.push(vd);
    man_n.push(n_max.min((va / vs1).powi(2)));
    man_v.push(vd);
    man_n.push(n_min_vd);
    man_v.push(vc);
    man_n.push(n_min);
    for i in (0..=np).rev() {
        let vv = va_neg * i as f64 / np as f64;
        man_v.push(vv);
        man_n.push(n_min.max(-(vv / vs_neg).powi(2)));
    }
    VnData {
        mass_name: mc.name.clone(),
        gross_mass: mc.gross_mass,
        altitude,
        vs1,
        vs_neg,
        va,
        va_neg,
        vb,
        vc,
        vd,
        n_max,
        n_min,
        n_min_vd,
        dn_vb,
        dn_vc,
        dn_vd,
        man_v,
        man_n,
        gust_v: vec![0.0, vb, vc, vd],
        gust_pos_n: vec![1.0, 1.0 + dn_vb, 1.0 + dn_vc, 1.0 + dn_vd],
        gust_neg_n: vec![1.0, 1.0 - dn_vb, 1.0 - dn_vc, 1.0 - dn_vd],
    }
}

#[allow(clippy::too_many_arguments)]
fn add(list: &mut Vec<LoadCase>, label: &str, case_type: CaseType, mc: &MassCase, altitude: f64, veas: f64, nz: f64, aileron_deg: f64, gust_ude: f64) {
    if veas < 1.0 {
        return;
    }
    list.push(LoadCase {
        id: list.len() + 1,
        label: label.to_string(),
        case_type,
        mass_name: mc.name.clone(),
        gross_mass: mc.gross_mass,
        wing_fuel: mc.wing_fuel,
        cg_frac: mc.cg_frac_mac,
        altitude,
        veas,
        nz,
        aileron_deg,
        gust_ude,
    });
}

pub fn build_cases(s: &AeroelasticSolver) -> (Vec<LoadCase>, Vec<VnData>) {
    let p = &s.p;
    let c = &p.criteria;
    let (mut cases, mut vn) = (Vec::new(), Vec::new());
    for mc in p.mass_cases.iter().filter(|m| m.enabled) {
        for alt in altitudes(c) {
            let v = build_vn(s, mc, alt);
            let n_a = v.n_max.min((v.va / v.vs1).powi(2));
            if c.include_maneuver_cases {
                add(&mut cases, "MAN +n VA (PHAA)", CaseType::Maneuver, mc, alt, v.va, n_a, 0.0, 0.0);
                add(&mut cases, "MAN +n VC", CaseType::Maneuver, mc, alt, v.vc, v.n_max, 0.0, 0.0);
                add(&mut cases, "MAN +n VD (PLAA)", CaseType::Maneuver, mc, alt, v.vd, v.n_max, 0.0, 0.0);
                let n_n = v.n_min.max(-(v.va_neg / v.vs_neg).powi(2));
                add(&mut cases, "MAN -n VA (NHAA)", CaseType::Maneuver, mc, alt, v.va_neg, n_n, 0.0, 0.0);
                add(&mut cases, "MAN -n VC", CaseType::Maneuver, mc, alt, v.vc, v.n_min, 0.0, 0.0);
                add(&mut cases, "MAN -n VD (NLAA)", CaseType::Maneuver, mc, alt, v.vd, v.n_min_vd, 0.0, 0.0);
                add(&mut cases, "LEVEL 1g VC", CaseType::Level, mc, alt, v.vc, 1.0, 0.0, 0.0);
            }
            if c.include_gust_cases {
                add(&mut cases, "GUST + VB", CaseType::Gust, mc, alt, v.vb, 1.0 + v.dn_vb, 0.0, c.gust_vb);
                add(&mut cases, "GUST - VB", CaseType::Gust, mc, alt, v.vb, 1.0 - v.dn_vb, 0.0, -c.gust_vb);
                add(&mut cases, "GUST + VC", CaseType::Gust, mc, alt, v.vc, 1.0 + v.dn_vc, 0.0, c.gust_vc);
                add(&mut cases, "GUST - VC", CaseType::Gust, mc, alt, v.vc, 1.0 - v.dn_vc, 0.0, -c.gust_vc);
                add(&mut cases, "GUST + VD", CaseType::Gust, mc, alt, v.vd, 1.0 + v.dn_vd, 0.0, c.gust_vd);
                add(&mut cases, "GUST - VD", CaseType::Gust, mc, alt, v.vd, 1.0 - v.dn_vd, 0.0, -c.gust_vd);
            }
            if c.include_roll_cases && p.aileron.enabled {
                // 14 CFR 25.349 style: two thirds of the limit load factor combined with aileron input.
                let n23 = 2.0 / 3.0 * v.n_max;
                let dm = p.aileron.max_deflection_deg;
                let (d_c, d_d) = (dm * v.va / v.vc, dm * v.va / (3.0 * v.vd));
                add(&mut cases, "ROLL + VA", CaseType::Roll, mc, alt, v.va, n23.min(n_a), dm, 0.0);
                add(&mut cases, "ROLL - VA", CaseType::Roll, mc, alt, v.va, n23.min(n_a), -dm, 0.0);
                add(&mut cases, "ROLL + VC", CaseType::Roll, mc, alt, v.vc, n23, d_c, 0.0);
                add(&mut cases, "ROLL - VC", CaseType::Roll, mc, alt, v.vc, n23, -d_c, 0.0);
                add(&mut cases, "ROLL + VD", CaseType::Roll, mc, alt, v.vd, n23, d_d, 0.0);
                add(&mut cases, "ROLL - VD", CaseType::Roll, mc, alt, v.vd, n23, -d_d, 0.0);
            }
            vn.push(v);
        }
    }
    // Mission flight points: 1 g, design gust and limit manoeuvre at each segment.
    for seg in &p.mission {
        if !c.include_mission_cases || seg.gross_mass <= 0.0 || seg.mach <= 0.0 {
            continue;
        }
        let (rho, a) = isa(seg.altitude);
        let veas = seg.mach * a * (rho / RHO0).sqrt();
        let cg = p
            .mass_cases
            .iter()
            .filter(|m| m.enabled)
            .min_by(|x, y| (x.gross_mass - seg.gross_mass).abs().partial_cmp(&(y.gross_mass - seg.gross_mass).abs()).unwrap())
            .map(|m| m.cg_frac_mac)
            .unwrap_or(0.25);
        let m = MassCase::new(&format!("Mission: {}", seg.name), seg.gross_mass, seg.wing_fuel, cg);
        let ude = c.gust_vc * gust_scale(seg.altitude, 0.5);
        let dn = gust_increment(s, seg.gross_mass, seg.altitude, veas, ude);
        add(&mut cases, "MSN 1g", CaseType::Mission, &m, seg.altitude, veas, 1.0, 0.0, 0.0);
        add(&mut cases, "MSN gust +", CaseType::Mission, &m, seg.altitude, veas, 1.0 + dn, 0.0, ude);
        add(&mut cases, "MSN gust -", CaseType::Mission, &m, seg.altitude, veas, 1.0 - dn, 0.0, -ude);
        add(&mut cases, "MSN man +n", CaseType::Mission, &m, seg.altitude, veas, c.n_max(seg.gross_mass), 0.0, 0.0);
        add(&mut cases, "MSN man -n", CaseType::Mission, &m, seg.altitude, veas, c.n_min(seg.gross_mass), 0.0, 0.0);
    }
    // Cases written by the user: flown exactly as entered. A gust speed adds its Pratt
    // load-factor increment to the load factor given.
    for uc in p.custom_cases.iter().filter(|u| u.enabled) {
        let Some(mc) = p.mass_cases.iter().find(|m| m.name == uc.mass_case).or_else(|| p.mass_cases.iter().find(|m| m.enabled)) else { continue };
        let dn = if uc.gust != 0.0 { uc.gust.signum() * gust_increment(s, mc.gross_mass, uc.altitude, uc.speed, uc.gust.abs()) } else { 0.0 };
        add(&mut cases, &uc.name, CaseType::Custom, mc, uc.altitude, uc.speed, uc.nz + dn, uc.aileron_deg, uc.gust);
    }
    (cases, vn)
}

/// Runs the complete analysis. `progress(fraction, message)` may be called from worker threads.
pub fn run(p: &Project, progress: &(dyn Fn(f64, &str) + Sync), cancel: &AtomicBool, include_stability: bool) -> Result<AnalysisResults, String> {
    let start = std::time::Instant::now();
    let errors = p.validate();
    if !errors.is_empty() {
        return Err(format!("The model cannot be analysed:\n - {}", errors.join("\n - ")));
    }
    if p.kind != VehicleKind::FixedWing {
        let (rotor, issues) = crate::rotor::run(p, progress, cancel)?;
        // The wing solver only carries the project along here; its mesh is never used.
        let mut wing = p.clone();
        wing.wing = WingGeometry::default();
        wing.structure = WingStructure::default();
        let mut solver = AeroelasticSolver::new(&wing)?;
        solver.p = p.clone();
        let envelope = build_envelope(solver.mesh.n, &[]);
        let n = rotor.cases.len();
        let res = AnalysisResults { solver, cases: Vec::new(), vn: Vec::new(), stability: Vec::new(), gust: Vec::new(), static_envelope: envelope.clone(), envelope, dynamic_cases: 0, issues, elapsed_seconds: start.elapsed().as_secs_f64(), wing_mass: 0.0, max_tip_deflection: 0.0, rotor: Some(rotor) };
        progress(1.0, &format!("Analysis complete: {} rotor load cases in {:.2} s", n, res.elapsed_seconds));
        return Ok(res);
    }
    progress(0.02, "Building aeroelastic model");
    let solver = AeroelasticSolver::new(p)?;
    progress(0.05, "Generating V-n diagrams and load cases");
    let (cases, vn) = build_cases(&solver);
    if cases.is_empty() {
        return Err("No load cases: switch on at least one case family in the design criteria, or add a case of your own.".into());
    }
    let total = cases.len();
    let done = AtomicUsize::new(0);
    let solved = par_map(total, cancel, |i| {
        let r = solver.solve(&cases[i]);
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        if d % 16 == 0 || d == total {
            progress(0.05 + 0.55 * d as f64 / total as f64, &format!("Solving load cases {} / {}", d, total));
        }
        r
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Analysis cancelled.".into());
    }
    let results: Vec<CaseResult> = solved.into_iter().flatten().collect();

    let mut stab = Vec::new();
    if include_stability {
        let mut pts = Vec::new();
        for mc in p.mass_cases.iter().filter(|m| m.enabled) {
            for alt in altitudes(&p.criteria) {
                pts.push((mc.name.clone(), mc.wing_fuel, alt));
            }
        }
        let sdone = AtomicUsize::new(0);
        let sp = par_map(pts.len(), cancel, |i| {
            let (_, vd) = design_speeds(&p.criteria, pts[i].2);
            let r = stability::assess(&solver, &pts[i].0, pts[i].1, pts[i].2, vd);
            let d = sdone.fetch_add(1, Ordering::Relaxed) + 1;
            progress(0.60 + 0.28 * d as f64 / pts.len() as f64, &format!("Flutter / divergence sweep {} / {}", d, pts.len()));
            r
        });
        if cancel.load(Ordering::Relaxed) {
            return Err("Analysis cancelled.".into());
        }
        for r in sp.into_iter().flatten() {
            stab.push(r?);
        }
    }
    // Dynamic gust response at the gust speeds of every V-n diagram.
    let (mut gust_points, mut gust_errors) = (Vec::new(), Vec::new());
    if p.criteria.include_dynamic_gust {
        let c = &p.criteria;
        let mut pts = Vec::new();
        for v in &vn {
            let Some(mc) = p.mass_cases.iter().find(|m| m.enabled && m.name == v.mass_name) else { continue };
            for (name, veas, ude, dn) in [("VB", v.vb, c.gust_vb * gust_scale(v.altitude, 38.0 / 66.0), v.dn_vb), ("VC", v.vc, c.gust_vc * gust_scale(v.altitude, 0.5), v.dn_vc), ("VD", v.vd, c.gust_vd * gust_scale(v.altitude, 0.5), v.dn_vd)] {
                if veas >= 1.0 && ude > 0.0 {
                    pts.push((mc, v.altitude, name, veas, ude, dn));
                }
            }
        }
        let tuned = c.include_tuned_gust.then_some(gust::TunedCriteria { max_operating_altitude: c.max_altitude, mlw_ratio: c.gust_mlw_ratio, mzfw_ratio: c.gust_mzfw_ratio });
        let gdone = AtomicUsize::new(0);
        let gp = par_map(pts.len(), cancel, |i| {
            let (mc, altitude, name, veas, ude, dn) = pts[i];
            let fp = FlightPoint { gross_mass: mc.gross_mass, wing_fuel: mc.wing_fuel, altitude, veas };
            let r = gust::assess(&solver, &mc.name, &fp, mc.cg_frac_mac, name, ude, dn, c.gust_gradient_chords, tuned.as_ref());
            let d = gdone.fetch_add(1, Ordering::Relaxed) + 1;
            progress(0.88 + 0.07 * d as f64 / pts.len() as f64, &format!("Dynamic gust response {} / {}", d, pts.len()));
            r
        });
        if cancel.load(Ordering::Relaxed) {
            return Err("Analysis cancelled.".into());
        }
        for r in gp.into_iter().flatten() {
            match r {
                Ok(g) => gust_points.push(g),
                Err(e) => gust_errors.push(e),
            }
        }
    }
    progress(0.96, "Enveloping loads and checking margins");
    let static_envelope = build_envelope(solver.mesh.n, &results);
    let mut results = results;
    let n_static = results.len();
    if p.criteria.gust_loads_in_envelope {
        for g in &gust_points {
            results.extend(dynamic_cases(&solver, g, results.len()));
        }
    }
    let envelope = if results.len() > n_static { build_envelope(solver.mesh.n, &results) } else { static_envelope.clone() };
    let dynamic = results.len() - n_static;
    let mut res = AnalysisResults { solver, cases: results, vn, stability: stab, gust: gust_points, envelope, static_envelope, dynamic_cases: dynamic, issues: Vec::new(), elapsed_seconds: 0.0, wing_mass: 0.0, max_tip_deflection: 0.0, rotor: None };
    build_issues(&mut res);
    if let Some(first) = gust_errors.first() {
        res.issues.push(Issue { severity: Severity::Warning, category: "Gust response".into(), title: format!("Dynamic gust response not computed at {} flight point(s)", gust_errors.len()), detail: first.clone(), case_id: None });
    }
    for (title, detail) in p.advisories() {
        res.issues.push(Issue { severity: Severity::Warning, category: "Inputs".into(), title, detail, case_id: None });
    }
    res.issues.sort_by(|a, b| b.severity.cmp(&a.severity));
    res.elapsed_seconds = start.elapsed().as_secs_f64();
    progress(1.0, &format!("Analysis complete: {} load cases in {:.2} s", res.cases.len(), res.elapsed_seconds));
    Ok(res)
}

/// The load cases that put one gust point of the dynamic response into the envelope: 1 g
/// flight plus and minus the largest increment at every station, for the design gust (DYN)
/// and, when it was flown, for the sweep of gust lengths (TUN). `count` is the number of
/// cases already there; ids follow on from it.
///
/// Shear, bending and torque are each at their own peak, so a case is an envelope in itself
/// and not a set of loads in balance. Everything else in it is that of 1 g flight.
pub fn dynamic_cases(solver: &AeroelasticSolver, g: &GustPoint, count: usize) -> Vec<CaseResult> {
    let Some(mc) = solver.p.mass_cases.iter().find(|m| m.name == g.mass_name) else { return Vec::new() };
    let case = LoadCase { id: 0, label: String::new(), case_type: CaseType::DynamicGust, mass_name: g.mass_name.clone(), gross_mass: g.gross_mass, wing_fuel: g.wing_fuel, cg_frac: mc.cg_frac_mac, altitude: g.altitude, veas: g.veas, nz: 1.0, aileron_deg: 0.0, gust_ude: 0.0 };
    let level = solver.solve(&case);
    let mut sets = vec![("DYN", g.dn_dynamic, g.ude, &g.peak_shear, &g.peak_bending, &g.peak_torque)];
    if let Some(t) = &g.tuned {
        let dn = t.dn.iter().cloned().fold(0.0, f64::max);
        sets.push(("TUN", dn, t.u_ds[t.critical_bending], &t.peak_shear, &t.peak_bending, &t.peak_torque));
    }
    let mut out = Vec::new();
    for (tag, dn, ude, shear, bending, torque) in sets {
        for sign in [1.0, -1.0] {
            let add = |level: &[f64], peak: &[f64]| -> Vec<f64> { level.iter().zip(peak).map(|(l, p)| l + sign * p).collect() };
            let mut r = solver.with_loads(level.clone(), add(&level.shear, shear), add(&level.bending, bending), add(&level.torque, torque));
            r.case.id = count + out.len() + 1;
            r.case.label = format!("{} {} {}", tag, if sign > 0.0 { "+" } else { "-" }, g.speed_name);
            r.case.nz = 1.0 + sign * dn;
            r.case.gust_ude = sign * ude;
            out.push(r);
        }
    }
    out
}

pub fn build_envelope(n: usize, cases: &[CaseResult]) -> EnvelopeData {
    let m = n + 1;
    let mut e = EnvelopeData {
        max_shear: vec![f64::MIN; m],
        min_shear: vec![f64::MAX; m],
        max_bending: vec![f64::MIN; m],
        min_bending: vec![f64::MAX; m],
        max_torque: vec![f64::MIN; m],
        min_torque: vec![f64::MAX; m],
        min_margin: vec![f64::NAN; m],
        max_shear_case: vec![0; m],
        min_shear_case: vec![0; m],
        max_bending_case: vec![0; m],
        min_bending_case: vec![0; m],
        max_torque_case: vec![0; m],
        min_torque_case: vec![0; m],
        min_margin_case: vec![0; m],
        min_margin_mode: vec![String::new(); m],
    };
    for c in cases {
        if c.stall_limited {
            continue; // not achievable in flight: excluded from the design envelope
        }
        let id = c.case.id;
        for k in 0..m {
            if c.shear[k] > e.max_shear[k] {
                e.max_shear[k] = c.shear[k];
                e.max_shear_case[k] = id;
            }
            if c.shear[k] < e.min_shear[k] {
                e.min_shear[k] = c.shear[k];
                e.min_shear_case[k] = id;
            }
            if c.bending[k] > e.max_bending[k] {
                e.max_bending[k] = c.bending[k];
                e.max_bending_case[k] = id;
            }
            if c.bending[k] < e.min_bending[k] {
                e.min_bending[k] = c.bending[k];
                e.min_bending_case[k] = id;
            }
            if c.torque[k] > e.max_torque[k] {
                e.max_torque[k] = c.torque[k];
                e.max_torque_case[k] = id;
            }
            if c.torque[k] < e.min_torque[k] {
                e.min_torque[k] = c.torque[k];
                e.min_torque_case[k] = id;
            }
            let ms = c.margin[k];
            if !ms.is_nan() && (e.min_margin[k].is_nan() || ms < e.min_margin[k]) {
                e.min_margin[k] = ms;
                e.min_margin_case[k] = id;
            }
        }
    }
    for k in 0..m {
        if e.min_margin_case[k] > 0 {
            let c = &cases[e.min_margin_case[k] - 1];
            e.min_margin_mode[k] = if c.min_margin_node == k { c.min_margin_mode.clone() } else { "Combined".into() };
        }
    }
    e
}

fn build_issues(r: &mut AnalysisResults) {
    let mut issues: Vec<Issue> = Vec::new();
    let p = r.solver.p.clone();
    let n = r.solver.mesh.n;
    let semi = r.solver.mesh.semi_span;
    let margin = p.criteria.aeroelastic_margin;
    let mut push = |severity: Severity, category: &str, title: String, detail: String, case_id: Option<usize>| {
        issues.push(Issue { severity, category: category.to_string(), title, detail, case_id })
    };

    // Mass sanity
    r.wing_mass = 2.0 * r.solver.mass(0.0).semi_wing_mass;
    for mc in p.mass_cases.iter().filter(|m| m.enabled) {
        let wing = 2.0 * r.solver.mass(mc.wing_fuel).semi_wing_mass;
        if wing > mc.gross_mass {
            push(
                Severity::Error,
                "Mass",
                format!("Wing mass exceeds gross mass in '{}'", mc.name),
                format!("Wing structure, fuel and wing-mounted items total {:.0} kg but the gross mass is {:.0} kg.", wing, mc.gross_mass),
                None,
            );
        }
    }

    // Strength: report each failure mode once, at its worst case.
    let flyable: Vec<&CaseResult> = r.cases.iter().filter(|c| !c.stall_limited).collect();
    let worst = flyable.iter().filter(|c| !c.min_margin.is_nan()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap());
    match worst {
        None => push(
            Severity::Info,
            "Strength",
            "No strength allowables defined".into(),
            "Loads were generated but margins of safety were not computed. Use the wing-box idealisation or enter bending and torque allowables.".into(),
            None,
        ),
        Some(worst) => {
            let mut by_mode: BTreeMap<String, &CaseResult> = BTreeMap::new();
            for c in flyable.iter().copied().filter(|c| !c.min_margin.is_nan() && c.min_margin < 0.10) {
                let e = by_mode.entry(c.min_margin_mode.clone()).or_insert(c);
                if c.min_margin < e.min_margin {
                    *e = c;
                }
            }
            for (mode, c) in &by_mode {
                let fail = c.min_margin < 0.0;
                let k = c.min_margin_node;
                push(
                    if fail { Severity::Error } else { Severity::Warning },
                    "Strength",
                    format!("{}: {}, MS = {:+.2}", if fail { "Negative margin" } else { "Low margin" }, mode, c.min_margin),
                    format!(
                        "Station eta = {:.2} (y = {:.2} m), case LC{} '{}', {}, {:.0} m, n = {:.2}. Bending {:.0} kN m, torque {:.0} kN m at limit load; checked at {:.2} x limit.",
                        k as f64 / n as f64,
                        r.solver.mesh.y_node[k],
                        c.case.id,
                        c.case.label,
                        c.case.mass_name,
                        c.case.altitude,
                        c.case.nz,
                        c.bending[k] / 1000.0,
                        c.torque[k] / 1000.0,
                        p.criteria.ultimate_factor
                    ),
                    Some(c.case.id),
                );
            }
            if by_mode.is_empty() {
                push(
                    Severity::Ok,
                    "Strength",
                    "Static strength positive throughout the envelope".into(),
                    format!(
                        "Minimum margin of safety MS = {:+.2} ({}) at eta = {:.2}, case LC{} '{}', {}.",
                        worst.min_margin,
                        worst.min_margin_mode,
                        worst.min_margin_node as f64 / n as f64,
                        worst.case.id,
                        worst.case.label,
                        worst.case.mass_name
                    ),
                    Some(worst.case.id),
                );
            }
        }
    }

    // Deformation
    if let Some(tc) = flyable.iter().max_by(|a, b| a.tip_deflection.abs().partial_cmp(&b.tip_deflection.abs()).unwrap()) {
        r.max_tip_deflection = tc.tip_deflection;
        let ratio = tc.tip_deflection.abs() / semi;
        let sev = if ratio > 0.15 { Severity::Warning } else if ratio > 0.10 { Severity::Info } else { Severity::Ok };
        let note = if ratio > 0.10 {
            " Above about 10 % the linear beam assumption starts to miss geometric stiffening and follower-force effects; treat the loads as approximate."
        } else {
            ""
        };
        push(
            sev,
            "Deformation",
            format!("Maximum tip deflection {:.2} m ({:.1} % of semi-span)", tc.tip_deflection, 100.0 * ratio),
            format!("Case LC{} '{}', {}, tip twist {:.2} deg.{}", tc.case.id, tc.case.label, tc.case.mass_name, tc.tip_twist_deg, note),
            Some(tc.case.id),
        );
    }

    // Aeroelastic stability
    if !r.stability.is_empty() {
        let pick = |f: &dyn Fn(&StabilityPoint) -> f64| -> Option<(&StabilityPoint, f64)> {
            r.stability.iter().filter(|s| !f(s).is_nan()).min_by(|a, b| (f(a) / a.vd_eas).partial_cmp(&(f(b) / b.vd_eas)).unwrap()).map(|s| (s, f(s)))
        };
        let mut report = |kind: &str, hit: Option<(&StabilityPoint, f64)>, required: f64, extra: String| match hit {
            None => push(
                Severity::Ok,
                kind,
                format!("{}: none found within the sweep", kind),
                format!("No {} below {:.1} x VD for any mass case or altitude.", kind.to_lowercase(), p.settings.flutter_vmax_factor),
                None,
            ),
            Some((s, speed)) => {
                let ratio = speed / s.vd_eas;
                let sev = if ratio < required { Severity::Error } else if ratio < required * 1.15 { Severity::Warning } else { Severity::Ok };
                push(
                    sev,
                    kind,
                    format!("{} at {:.0} m/s EAS = {:.2} x VD{}", kind, speed, ratio, extra),
                    format!(
                        "Critical condition: {}, {:.0} m (VD = {:.0} m/s EAS). This {} {:.2} x VD.",
                        s.mass_name,
                        s.altitude,
                        s.vd_eas,
                        if ratio < required { "is BELOW the required" } else { "clears the required" },
                        required
                    ),
                    None,
                );
            }
        };
        let fl = pick(&|s| s.flutter_eas);
        let extra = fl.map(|(s, _)| format!(" at {:.2} Hz (mode {})", s.flutter_freq_hz, s.flutter_mode + 1)).unwrap_or_default();
        report("Flutter", fl, margin, extra);
        report("Divergence", pick(&|s| s.divergence_eas), margin, String::new());
        if p.aileron.enabled {
            report("Aileron reversal", pick(&|s| s.reversal_eas), 1.0, String::new());
            if let Some(s) = r.stability.iter().filter(|s| !s.aileron_eff_at_vd.is_nan()).min_by(|a, b| a.aileron_eff_at_vd.partial_cmp(&b.aileron_eff_at_vd).unwrap()) {
                if s.aileron_eff_at_vd > 0.0 && s.aileron_eff_at_vd < 0.5 {
                    push(
                        Severity::Warning,
                        "Aileron reversal",
                        format!("Aileron effectiveness at VD drops to {:.0} %", 100.0 * s.aileron_eff_at_vd),
                        format!(
                            "{} at {:.0} m. Wing twist under aileron load cancels more than half of the rigid rolling moment; consider more torsional stiffness or inboard roll control at high speed.",
                            s.mass_name, s.altitude
                        ),
                        None,
                    );
                }
            }
        }
    }

    // Dynamic gust: how it compares with the quasi-steady gust, and whether the static envelope covers it.
    if let Some(g) = r.gust.iter().filter(|g| !g.root_bending_factor.is_nan()).max_by(|a, b| a.root_bending_factor.partial_cmp(&b.root_bending_factor).unwrap()) {
        let f = g.root_bending_factor;
        push(
            if f > 1.0 { Severity::Info } else { Severity::Ok },
            "Gust response",
            format!("Dynamic gust: root bending increment up to {:.2} x the quasi-steady gust", f),
            format!(
                "Largest at {}, {:.0} m, {} = {:.0} m/s EAS: a {:.1} m/s EAS gust with a gradient of {:.1} m. The load factor increment peaks at {:.2}, against {:.2} from Pratt's formula. The simulation lets the wing vibrate and meet the gust root first; the quasi-steady case does neither.",
                g.mass_name, g.altitude, g.speed_name, g.veas, g.ude, g.gradient, g.dn_dynamic, g.dn_pratt
            ),
            None,
        );
        // Worst overshoot of 1 g plus or minus the dynamic increment beyond the static envelope,
        // looked for where the envelope is not close to zero. Magnitudes are compared, because
        // the margins of safety use the magnitude of each load.
        let env = &r.static_envelope;
        // `tuned` looks at the sweep of gust lengths instead of the single design gust.
        let overshoot = |tuned: bool| -> Option<(f64, &str, usize, &GustPoint)> {
            let mut worst: Option<(f64, &str, usize, &GustPoint)> = None;
            for g in &r.gust {
                let (pb, ps, pt) = match (tuned, &g.tuned) {
                    (false, _) => (&g.peak_bending, &g.peak_shear, &g.peak_torque),
                    (true, Some(t)) => (&t.peak_bending, &t.peak_shear, &t.peak_torque),
                    (true, None) => continue,
                };
                for (name, level, peak, hi, lo) in [("bending", &g.level_bending, pb, &env.max_bending, &env.min_bending), ("shear", &g.level_shear, ps, &env.max_shear, &env.min_shear), ("torque", &g.level_torque, pt, &env.max_torque, &env.min_torque)] {
                    let scale = hi.iter().chain(lo.iter()).fold(0.0_f64, |m, v| m.max(v.abs()));
                    for k in 0..hi.len().min(level.len()) {
                        let (top, bottom) = GustPoint::total(level, peak, k);
                        let (total, limit) = (top.abs().max(bottom.abs()), hi[k].abs().max(lo[k].abs()));
                        if limit > 0.05 * scale && total / limit > worst.map_or(1.0, |w| w.0) {
                            worst = Some((total / limit, name, k, g));
                        }
                    }
                }
            }
            worst
        };
        // The same report for the design gust and for the sweep of gust lengths. With the
        // dynamic loads in the envelope an excess is covered, so it is a note and not a warning.
        let included = p.criteria.gust_loads_in_envelope;
        let compare = |tuned: bool| -> (Severity, String, String) {
            let (what, tag, inside) = if tuned { ("Tuned gust", "TUN", "the largest increment of the gust-length sweep") } else { ("Dynamic gust", "DYN", "the dynamic gust increment") };
            match overshoot(tuned) {
                Some((ratio, name, k, g)) if ratio > 1.02 => {
                    let place = format!(
                        "At eta = {:.2} (y = {:.2} m), {}, {:.0} m, {}. The largest load of the quasi-steady cases at that station is exceeded by this much.",
                        k as f64 / n as f64,
                        r.solver.mesh.y_node[k],
                        g.mass_name,
                        g.altitude,
                        g.speed_name
                    );
                    if included {
                        (
                            Severity::Info,
                            format!("{} raises the load envelope: {} {:+.0} %", what, name, 100.0 * (ratio - 1.0)),
                            format!("{} The envelope and the margins of safety include these loads as the {} cases, so they are covered.", place, tag),
                        )
                    } else {
                        (
                            Severity::Warning,
                            format!("{} exceeds the static load envelope: {} {:+.0} %", what, name, 100.0 * (ratio - 1.0)),
                            format!("{} The envelope and the margins of safety are built from the quasi-steady cases only, so they do not cover this. Compare the two under Gust response and allow for the difference when sizing, or switch on \"Gust loads in the envelope\" under Design Criteria > Gusts.", place),
                        )
                    }
                }
                _ => (
                    Severity::Ok,
                    format!("{} loads stay inside the static load envelope", what),
                    format!("1 g flight plus or minus {} does not exceed the largest enveloped shear, bending or torque of the quasi-steady cases by more than 2 % at any station.", inside),
                ),
            }
        };
        let (severity, title, detail) = compare(false);
        push(severity, "Gust response", title, detail, None);

        // Tuned discrete gusts: the most severe gust length, and whether the static envelope covers it.
        let ratio = |g: &GustPoint| g.tuned.as_ref().map_or(f64::NAN, |t| t.root_bending[t.critical_bending] / g.static_bending[0].abs().max(1e-9));
        if let Some(g) = r.gust.iter().filter(|g| g.tuned.is_some()).max_by(|a, b| {
            let (ta, tb) = (a.tuned.as_ref().unwrap(), b.tuned.as_ref().unwrap());
            (a.level_bending[0].abs() + ta.root_bending[ta.critical_bending]).total_cmp(&(b.level_bending[0].abs() + tb.root_bending[tb.critical_bending]))
        }) {
            let t = g.tuned.as_ref().unwrap();
            let i = t.critical_bending;
            let edge = if i == 0 { " This is the shortest gust of the range." } else if i + 1 == t.gradients.len() { " This is the longest gust of the range." } else { "" };
            push(
                Severity::Info,
                "Gust response",
                format!("Tuned gust: root bending is largest for a gust gradient of {:.0} m", t.gradients[i]),
                format!(
                    "Largest root bending of the gust-length sweep of 14 CFR / CS 25.341(a): {}, {:.0} m, {} = {:.0} m/s EAS, gradient {:.0} m ({:.0} ft), design gust velocity {:.1} m/s EAS (reference {:.1} m/s, flight profile factor {:.2}). The increment is {:.2} x that of the quasi-steady gust case at the same point.{} {}",
                    g.mass_name, g.altitude, g.speed_name, g.veas, t.gradients[i], t.gradients[i] / 0.3048, t.u_ds[i], t.u_ref, t.fg, ratio(g), edge, if g.pitch.is_some() { "The aircraft heaves and pitches in these gusts." } else { "The aircraft heaves but does not pitch. Pitch would lower the first peak of a long gust and add a rebound, so treat the loads of the longest gusts with caution, or switch on pitch freedom under Design Criteria > Gusts." }
                ),
                None,
            );
            let (severity, title, detail) = compare(true);
            push(severity, "Gust response", title, detail, None);
        }
    }
    // Pitch freedom: say what the aircraft was taken to be, at the point with the least stability.
    if let Some((g, pm)) = r.gust.iter().filter_map(|g| g.pitch.map(|pm| (g, pm))).min_by(|a, b| (a.1.neutral_point - a.1.cg).total_cmp(&(b.1.neutral_point - b.1.cg))) {
        push(
            Severity::Info,
            "Gust response",
            format!("Gust response with pitch: smallest static margin {:.0} % MAC", 100.0 * (pm.neutral_point - pm.cg)),
            format!(
                "The aircraft heaves and pitches in the gust. At {}, {:.0} m, {} = {:.0} m/s EAS: neutral point of the rigid aircraft at {:.0} % MAC, {}; centre of gravity at {:.0} % MAC; pitch inertia {:.0} kg m2; short period of about {:.1} s. The loads of the long gusts depend on these figures. Check them against the aircraft's stability data and enter the neutral point under Tail and Fuselage if you have it.",
                g.mass_name,
                g.altitude,
                g.speed_name,
                g.veas,
                100.0 * pm.neutral_point,
                if p.tail.neutral_point > 0.0 { "as entered" } else { "estimated from the wing, the balancing surface and the fuselage" },
                100.0 * pm.cg,
                pm.inertia,
                pm.short_period
            ),
            None,
        );
    }

    // Model validity notes
    let stall = r.cases.iter().filter(|c| c.stall_limited).count();
    if stall > 0 {
        push(
            Severity::Info,
            "Envelope",
            format!("{} case(s) are stall-limited", stall),
            "The required lift coefficient is beyond CL max, so these points cannot be reached in flight. They stay in the case table but are excluded from the design envelope.".into(),
            None,
        );
    }
    let clamped = flyable.iter().filter(|c| c.mach_clamped).count();
    if clamped > 0 {
        push(
            Severity::Warning,
            "Aerodynamics",
            format!("{} case(s) exceed Mach {:.2}", clamped, p.settings.max_mach_pg),
            "Compressibility was capped at the Prandtl-Glauert limit. Transonic shock effects on the lift distribution and centre of pressure are not modelled; correct these cases with CFD or test data.".into(),
            None,
        );
    }
    if let Some(c) = r.cases.iter().min_by(|a, b| (a.cl_alpha_flex / a.cl_alpha_rigid).partial_cmp(&(b.cl_alpha_flex / b.cl_alpha_rigid)).unwrap()) {
        let ratio = c.cl_alpha_flex / c.cl_alpha_rigid;
        if ratio < 0.85 {
            push(
                Severity::Info,
                "Aerodynamics",
                format!("Flexibility removes up to {:.0} % of the rigid lift-curve slope", 100.0 * (1.0 - ratio)),
                format!("Largest at LC{} ({:.0} m/s EAS, {:.0} m). Rigid-aircraft aerodynamic data will over-predict manoeuvre and gust response.", c.case.id, c.case.veas, c.case.altitude),
                Some(c.case.id),
            );
        }
    }
    issues.sort_by(|a, b| b.severity.cmp(&a.severity));
    r.issues = issues;
}

/// Convex hull (Andrew monotone chain) for the bending-torque "potato" plots. Returns point indices.
pub fn convex_hull(x: &[f64], y: &[f64]) -> Vec<usize> {
    let n = x.len();
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| x[a].partial_cmp(&x[b]).unwrap().then(y[a].partial_cmp(&y[b]).unwrap()));
    if n < 3 {
        return idx;
    }
    let cross = |o: usize, a: usize, b: usize| (x[a] - x[o]) * (y[b] - y[o]) - (y[a] - y[o]) * (x[b] - x[o]);
    let mut h: Vec<usize> = Vec::with_capacity(2 * n);
    for &i in &idx {
        while h.len() >= 2 && cross(h[h.len() - 2], h[h.len() - 1], i) <= 0.0 {
            h.pop();
        }
        h.push(i);
    }
    let t = h.len() + 1;
    for &i in idx.iter().rev().skip(1) {
        while h.len() >= t && cross(h[h.len() - 2], h[h.len() - 1], i) <= 0.0 {
            h.pop();
        }
        h.push(i);
    }
    h.pop();
    h
}
