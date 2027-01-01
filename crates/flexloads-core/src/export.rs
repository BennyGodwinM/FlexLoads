//! Interfaces to other tools: neutral JSON, CSV tables, NASTRAN bulk data, configurable
//! connector profiles, station-table import and the HTML loads report.

use crate::envelope::*;
use crate::model::*;
use crate::solver::*;
use serde_json::json;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

mod rotor_io;
pub use rotor_io::{export_rotor_csv, export_rotor_json, rotor_report};

pub struct ExportSummary {
    pub files: Vec<PathBuf>,
    pub main_file: PathBuf,
}

/// Unit conversion factors applied on export.
struct Units {
    force: f64,
    moment: f64,
    length: f64,
    speed: f64,
    mass: f64,
    names: [&'static str; 5],
}

fn units(u: UnitSystem) -> Units {
    match u {
        UnitSystem::SI => Units { force: 1.0, moment: 1.0, length: 1.0, speed: 1.0, mass: 1.0, names: ["N", "N*m", "m", "m/s", "kg"] },
        UnitSystem::USCustomary => {
            Units { force: 0.224_808_94, moment: 8.850_745_8, length: 39.370_079, speed: 1.943_844_5, mass: 2.204_622_6, names: ["lbf", "lbf*in", "in", "kt", "lb"] }
        }
    }
}

/// Cases that set any envelope extreme or governing margin: the usual hand-off set for stress.
pub fn critical_case_ids(res: &AnalysisResults) -> Vec<usize> {
    if let Some(r) = &res.rotor {
        return r.critical_case_ids();
    }
    let e = &res.envelope;
    let mut ids: Vec<usize> = Vec::new();
    for list in [&e.max_shear_case, &e.min_shear_case, &e.max_bending_case, &e.min_bending_case, &e.max_torque_case, &e.min_torque_case, &e.min_margin_case] {
        ids.extend(list.iter().copied().filter(|&i| i > 0));
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn num(v: f64) -> String {
    if v.is_nan() {
        String::new()
    } else {
        format!("{:.6e}", v)
    }
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
}

pub fn export_csv(res: &AnalysisResults, dir: &Path, unit_system: UnitSystem) -> Result<ExportSummary, String> {
    if res.rotor.is_some() {
        return export_rotor_csv(res, dir);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
    let u = units(unit_system);
    let mesh = res.mesh();
    let n = mesh.n;
    let mut files = Vec::new();

    let mut s = String::new();
    let _ = writeln!(
        s,
        "case_id,label,type,mass_case,gross_mass_{m},wing_fuel_{m},altitude_{l},veas_{v},vtas_{v},mach,nz,aileron_deg,alpha_deg,CL,tail_load_{f},root_shear_{f},root_bending_{mo},root_torque_{mo},tip_deflection_{l},tip_twist_deg,min_margin,min_margin_eta,min_margin_mode,stall_limited,critical",
        f = u.names[0],
        mo = u.names[1],
        l = u.names[2],
        v = u.names[3],
        m = u.names[4]
    );
    let critical = critical_case_ids(res);
    for c in &res.cases {
        let lc = &c.case;
        let _ = writeln!(
            s,
            "{},{},{:?},{},{},{},{},{},{},{:.4},{:.4},{:.3},{:.4},{:.4},{},{},{},{},{},{:.4},{},{:.3},{},{},{}",
            lc.id,
            csv_escape(&lc.label),
            lc.case_type,
            csv_escape(&lc.mass_name),
            num(lc.gross_mass * u.mass),
            num(lc.wing_fuel * u.mass),
            num(lc.altitude * if unit_system == UnitSystem::SI { 1.0 } else { 3.280_84 }),
            num(lc.veas * u.speed),
            num(c.vtas * u.speed),
            c.mach,
            lc.nz,
            lc.aileron_deg,
            c.alpha_deg,
            c.cl,
            num(c.tail_load * u.force),
            num(c.shear[0] * u.force),
            num(c.bending[0] * u.moment),
            num(c.torque[0] * u.moment),
            num(c.tip_deflection * u.length),
            c.tip_twist_deg,
            num(c.min_margin),
            c.min_margin_node as f64 / n as f64,
            csv_escape(&c.min_margin_mode),
            c.stall_limited,
            critical.binary_search(&lc.id).is_ok()
        );
    }
    let p = dir.join("cases.csv");
    write_file(&p, &s)?;
    files.push(p.clone());
    let main_file = p;

    s.clear();
    let _ = writeln!(s, "case_id,station,eta,y_{l},shear_{f},bending_{mo},torque_{mo},deflection_{l},twist_deg,margin", f = u.names[0], mo = u.names[1], l = u.names[2]);
    for c in &res.cases {
        for k in 0..=n {
            let _ = writeln!(
                s,
                "{},{},{:.5},{},{},{},{},{},{:.5},{}",
                c.case.id,
                k,
                k as f64 / n as f64,
                num(mesh.y_node[k] * u.length),
                num(c.shear[k] * u.force),
                num(c.bending[k] * u.moment),
                num(c.torque[k] * u.moment),
                num(c.deflection[k] * u.length),
                c.node_twist[k].to_degrees(),
                num(c.margin[k])
            );
        }
    }
    let p = dir.join("spanwise_loads.csv");
    write_file(&p, &s)?;
    files.push(p);

    s.clear();
    let _ = writeln!(s, "case_id,strip,eta,y_{l},chord_{l},lift_{f},cl,elastic_twist_deg", f = u.names[0], l = u.names[2]);
    for c in &res.cases {
        for i in 0..n {
            let _ = writeln!(
                s,
                "{},{},{:.5},{},{},{},{:.5},{:.5}",
                c.case.id,
                i,
                (i as f64 + 0.5) / n as f64,
                num(mesh.y_mid[i] * u.length),
                num(mesh.chord_mid[i] * u.length),
                num(c.lift[i] * u.force),
                c.cl_section[i],
                c.twist_elastic[i].to_degrees()
            );
        }
    }
    let p = dir.join("strip_airloads.csv");
    write_file(&p, &s)?;
    files.push(p);

    s.clear();
    let e = &res.envelope;
    let _ = writeln!(
        s,
        "station,eta,y_{l},max_shear_{f},max_shear_case,min_shear_{f},min_shear_case,max_bending_{mo},max_bending_case,min_bending_{mo},min_bending_case,max_torque_{mo},max_torque_case,min_torque_{mo},min_torque_case,min_margin,min_margin_case,min_margin_mode",
        f = u.names[0],
        mo = u.names[1],
        l = u.names[2]
    );
    for k in 0..=n {
        let _ = writeln!(
            s,
            "{},{:.5},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            k,
            k as f64 / n as f64,
            num(mesh.y_node[k] * u.length),
            num(e.max_shear[k] * u.force),
            e.max_shear_case[k],
            num(e.min_shear[k] * u.force),
            e.min_shear_case[k],
            num(e.max_bending[k] * u.moment),
            e.max_bending_case[k],
            num(e.min_bending[k] * u.moment),
            e.min_bending_case[k],
            num(e.max_torque[k] * u.moment),
            e.max_torque_case[k],
            num(e.min_torque[k] * u.moment),
            e.min_torque_case[k],
            num(e.min_margin[k]),
            e.min_margin_case[k],
            csv_escape(&e.min_margin_mode[k])
        );
    }
    let p = dir.join("loads_envelope.csv");
    write_file(&p, &s)?;
    files.push(p);

    if !res.stability.is_empty() {
        s.clear();
        let _ = writeln!(s, "mass_case,altitude_m,vd_eas_{v},flutter_eas_{v},flutter_freq_hz,flutter_mode,divergence_eas_{v},reversal_eas_{v},aileron_effectiveness_at_vd", v = u.names[3]);
        for sp in &res.stability {
            let _ = writeln!(
                s,
                "{},{:.0},{},{},{},{},{},{},{}",
                csv_escape(&sp.mass_name),
                sp.altitude,
                num(sp.vd_eas * u.speed),
                num(sp.flutter_eas * u.speed),
                num(sp.flutter_freq_hz),
                if sp.flutter_eas.is_nan() { String::new() } else { (sp.flutter_mode + 1).to_string() },
                num(sp.divergence_eas * u.speed),
                num(sp.reversal_eas * u.speed),
                num(sp.aileron_eff_at_vd)
            );
        }
        let p = dir.join("aeroelastic_stability.csv");
        write_file(&p, &s)?;
        files.push(p);
    }

    if !res.gust.is_empty() {
        s.clear();
        let _ = writeln!(
            s,
            "mass_case,altitude_m,speed,veas_{v},gust_ude_{v},gradient_{l},dn_pratt,dn_dynamic,root_bending_1g_{mo},root_bending_static_increment_{mo},root_bending_dynamic_increment_{mo},root_bending_factor,root_shear_dynamic_increment_{f},root_torque_dynamic_increment_{mo},pitch_free,neutral_point_mac,static_margin_mac,short_period_s",
            v = u.names[3],
            l = u.names[2],
            mo = u.names[1],
            f = u.names[0]
        );
        for g in &res.gust {
            let _ = writeln!(
                s,
                "{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                csv_escape(&g.mass_name),
                g.altitude,
                g.speed_name,
                num(g.veas * u.speed),
                num(g.ude * u.speed),
                num(g.gradient * u.length),
                num(g.dn_pratt),
                num(g.dn_dynamic),
                num(g.level_bending[0] * u.moment),
                num(g.static_bending[0] * u.moment),
                num(g.peak_bending[0] * u.moment),
                num(g.root_bending_factor),
                num(g.peak_shear[0] * u.force),
                num(g.peak_torque[0] * u.moment),
                match &g.pitch {
                    Some(pm) => format!("1,{},{},{}", num(pm.neutral_point), num(pm.neutral_point - pm.cg), num(pm.short_period)),
                    None => "0,,,".to_string(),
                }
            );
        }
        let p = dir.join("gust_response.csv");
        write_file(&p, &s)?;
        files.push(p);

        // Spanwise: 1 g loads, the quasi-steady increment and the largest dynamic increment.
        s.clear();
        let _ = writeln!(
            s,
            "mass_case,altitude_m,speed,station,eta,y_{l},shear_1g_{f},shear_static_increment_{f},shear_dynamic_increment_{f},bending_1g_{mo},bending_static_increment_{mo},bending_dynamic_increment_{mo},torque_1g_{mo},torque_static_increment_{mo},torque_dynamic_increment_{mo},shear_tuned_increment_{f},bending_tuned_increment_{mo},torque_tuned_increment_{mo}",
            l = u.names[2],
            f = u.names[0],
            mo = u.names[1]
        );
        for g in &res.gust {
            for k in 0..=n {
                let _ = writeln!(
                    s,
                    "{},{:.0},{},{},{:.5},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    csv_escape(&g.mass_name),
                    g.altitude,
                    g.speed_name,
                    k,
                    k as f64 / n as f64,
                    num(mesh.y_node[k] * u.length),
                    num(g.level_shear[k] * u.force),
                    num(g.static_shear[k] * u.force),
                    num(g.peak_shear[k] * u.force),
                    num(g.level_bending[k] * u.moment),
                    num(g.static_bending[k] * u.moment),
                    num(g.peak_bending[k] * u.moment),
                    num(g.level_torque[k] * u.moment),
                    num(g.static_torque[k] * u.moment),
                    num(g.peak_torque[k] * u.moment),
                    g.tuned.as_ref().map(|t| num(t.peak_shear[k] * u.force)).unwrap_or_default(),
                    g.tuned.as_ref().map(|t| num(t.peak_bending[k] * u.moment)).unwrap_or_default(),
                    g.tuned.as_ref().map(|t| num(t.peak_torque[k] * u.moment)).unwrap_or_default()
                );
            }
        }
        let p = dir.join("gust_response_stations.csv");
        write_file(&p, &s)?;
        files.push(p);

        // Tuned discrete gusts: one row for each gust length flown at each flight point.
        if res.gust.iter().any(|g| g.tuned.is_some()) {
            s.clear();
            let _ = writeln!(
                s,
                "mass_case,altitude_m,speed,veas_{v},reference_gust_{v},flight_profile_factor,gradient_{l},design_gust_{v},dn,root_shear_increment_{f},root_bending_increment_{mo},root_torque_increment_{mo},critical_for",
                v = u.names[3],
                l = u.names[2],
                mo = u.names[1],
                f = u.names[0]
            );
            for g in &res.gust {
                let Some(t) = &g.tuned else { continue };
                for i in 0..t.gradients.len() {
                    let critical: Vec<&str> = [("bending", t.critical_bending), ("shear", t.critical_shear), ("torque", t.critical_torque)].iter().filter(|c| c.1 == i).map(|c| c.0).collect();
                    let _ = writeln!(
                        s,
                        "{},{:.0},{},{},{},{},{},{},{},{},{},{},{}",
                        csv_escape(&g.mass_name),
                        g.altitude,
                        g.speed_name,
                        num(g.veas * u.speed),
                        num(t.u_ref * u.speed),
                        num(t.fg),
                        num(t.gradients[i] * u.length),
                        num(t.u_ds[i] * u.speed),
                        num(t.dn[i]),
                        num(t.root_shear[i] * u.force),
                        num(t.root_bending[i] * u.moment),
                        num(t.root_torque[i] * u.moment),
                        critical.join(" ")
                    );
                }
            }
            let p = dir.join("gust_tuned.csv");
            write_file(&p, &s)?;
            files.push(p);
        }
    }

    s.clear();
    let _ = writeln!(s, "severity,category,title,detail,case_id");
    for i in &res.issues {
        let _ = writeln!(s, "{:?},{},{},{},{}", i.severity, csv_escape(&i.category), csv_escape(&i.title), csv_escape(&i.detail), i.case_id.map(|v| v.to_string()).unwrap_or_default());
    }
    let p = dir.join("issues.csv");
    write_file(&p, &s)?;
    files.push(p);
    Ok(ExportSummary { files, main_file })
}

/// Self-describing neutral exchange file (schema `flexloads.loads/1`, SI units).
pub fn export_json(res: &AnalysisResults, path: &Path) -> Result<(), String> {
    if res.rotor.is_some() {
        return export_rotor_json(res, path);
    }
    let mesh = res.mesh();
    let p = res.project();
    let n = mesh.n;
    let critical = critical_case_ids(res);
    let cases: Vec<serde_json::Value> = res
        .cases
        .iter()
        .map(|c| {
            json!({
                "id": c.case.id, "label": c.case.label, "type": format!("{:?}", c.case.case_type),
                "mass_case": c.case.mass_name, "gross_mass": c.case.gross_mass, "wing_fuel": c.case.wing_fuel, "cg_frac_mac": c.case.cg_frac,
                "altitude": c.case.altitude, "veas": c.case.veas, "vtas": c.vtas, "mach": c.mach, "dynamic_pressure": c.q,
                "nz": c.case.nz, "aileron_deg": c.case.aileron_deg, "gust_ude": c.case.gust_ude,
                "alpha_deg": c.alpha_deg, "CL": c.cl, "tail_load": c.tail_load,
                "stall_limited": c.stall_limited, "critical": critical.binary_search(&c.case.id).is_ok(),
                "strip_lift": c.lift, "strip_cl": c.cl_section, "strip_elastic_twist": c.twist_elastic,
                "shear": c.shear, "bending": c.bending, "torque": c.torque,
                "deflection": c.deflection, "twist": c.node_twist, "margin": c.margin,
                "min_margin": c.min_margin, "min_margin_station": c.min_margin_node, "min_margin_mode": c.min_margin_mode,
            })
        })
        .collect();
    let e = &res.envelope;
    let stability: Vec<serde_json::Value> = res
        .stability
        .iter()
        .map(|s| {
            json!({
                "mass_case": s.mass_name, "altitude": s.altitude, "vd_eas": s.vd_eas,
                "flutter_eas": s.flutter_eas, "flutter_freq_hz": s.flutter_freq_hz, "flutter_mode": s.flutter_mode + 1,
                "divergence_eas": s.divergence_eas, "reversal_eas": s.reversal_eas, "aileron_effectiveness_at_vd": s.aileron_eff_at_vd,
                "mode_frequencies_hz": s.mode_freq_hz,
            })
        })
        .collect();
    // About 200 points of each history are enough to draw it; the peaks are in the increments.
    let thin = |v: &[f64]| -> Vec<f64> { v.iter().step_by((v.len() / 200).max(1)).cloned().collect() };
    let gust: Vec<serde_json::Value> = res
        .gust
        .iter()
        .map(|g| {
            json!({
                "mass_case": g.mass_name, "altitude": g.altitude, "speed": g.speed_name, "veas": g.veas,
                "gust_ude": g.ude, "gradient": g.gradient, "modes": g.modes,
                "dn_pratt": g.dn_pratt, "dn_dynamic": g.dn_dynamic, "root_bending_factor": g.root_bending_factor,
                "level": {"shear": g.level_shear, "bending": g.level_bending, "torque": g.level_torque},
                "static_increment": {"shear": g.static_shear, "bending": g.static_bending, "torque": g.static_torque},
                "dynamic_increment": {"shear": g.peak_shear, "bending": g.peak_bending, "torque": g.peak_torque},
                "history": {
                    "time": thin(&g.history.t), "gust_velocity_tas": thin(&g.history.gust), "dn": thin(&g.history.dn),
                    "root_shear": thin(&g.history.root_shear), "root_bending": thin(&g.history.root_bending), "root_torque": thin(&g.history.root_torque),
                    "tip_deflection": thin(&g.history.tip_deflection), "pitch": thin(&g.history.pitch),
                },
                "pitch": g.pitch.as_ref().map(|pm| json!({
                    "neutral_point_mac": pm.neutral_point, "centre_of_gravity_mac": pm.cg, "static_margin_mac": pm.neutral_point - pm.cg,
                    "short_period": pm.short_period, "inertia": pm.inertia, "fuselage_moment_per_q": pm.body_moment,
                    "tail": pm.tail.as_ref().map(|t| json!({"x": t.x, "area": t.area, "lift_slope": t.lift_slope, "downwash_gradient": t.downwash})),
                })),
                "tuned_gust": g.tuned.as_ref().map(|t| json!({
                    "reference_gust": t.u_ref, "flight_profile_factor": t.fg,
                    "gradient": t.gradients, "design_gust": t.u_ds, "dn": t.dn,
                    "root_shear": t.root_shear, "root_bending": t.root_bending, "root_torque": t.root_torque,
                    "critical_gradient": {"bending": t.gradients[t.critical_bending], "shear": t.gradients[t.critical_shear], "torque": t.gradients[t.critical_torque]},
                    "increment": {"shear": t.peak_shear, "bending": t.peak_bending, "torque": t.peak_torque},
                })),
            })
        })
        .collect();
    let issues: Vec<serde_json::Value> =
        res.issues.iter().map(|i| json!({"severity": format!("{:?}", i.severity), "category": i.category, "title": i.title, "detail": i.detail, "case_id": i.case_id})).collect();
    let doc = json!({
        "schema": "flexloads.loads/1",
        "generated_by": format!("FlexLoads {}", env!("CARGO_PKG_VERSION")),
        "units": {"force": "N", "moment": "N*m", "length": "m", "speed": "m/s", "mass": "kg", "angle": "rad unless _deg"},
        "conventions": {
            "axes": "x aft, y out the right wing, z up; origin at the wing root leading edge",
            "shear": "net vertical force outboard of the station, positive up",
            "bending": "about the axis normal to the elastic axis, positive tip-up",
            "torque": "about the elastic axis, positive nose-up",
            "loads": "limit loads, right semi-wing, air plus inertia",
            "dynamic_gust_cases": "cases of type DynamicGust, present when the dynamic gust loads are part of the envelope, hold 1 g flight plus (+) or minus (-) the largest dynamic increment of shear, bending and torque at every station, for the design gust (DYN) and the sweep of gust lengths (TUN); the three need not peak at the same instant, and every other result of such a case is that of 1 g flight",
            "gust_pitch": "pitch of a gust point is null when the aircraft was free in heave only; otherwise the rigid aircraft's neutral point and centre of gravity as fractions of the MAC, the short period estimate in s, the pitch inertia in kg*m2 and the fuselage moment per radian and unit dynamic pressure in m3; history.pitch is the nose-up pitch angle in rad",
            "gust_response": "increments about 1 g flight; dynamic_increment is the largest value in either gust direction; history is thinned to about 200 points; tuned_gust is the sweep of gust lengths of 14 CFR / CS 25.341(a), null when switched off, with one entry per gradient distance and the largest increment over all of them at each station"
        },
        "aircraft": {
            "name": p.name, "span": p.wing.span, "reference_area": mesh.area, "mac": mesh.mac,
            "elastic_axis_sweep_deg": mesh.sweep_ea.to_degrees(), "ultimate_factor": p.criteria.ultimate_factor,
        },
        "stations": {
            "eta": (0..=n).map(|k| k as f64 / n as f64).collect::<Vec<_>>(),
            "y": mesh.y_node, "x_elastic_axis": mesh.x_ea_node, "chord": mesh.chord_node,
            "EI": mesh.sec_node.iter().map(|s| s.ei).collect::<Vec<_>>(),
            "GJ": mesh.sec_node.iter().map(|s| s.gj).collect::<Vec<_>>(),
        },
        "strips": {"y": mesh.y_mid, "chord": mesh.chord_mid, "x_aerodynamic_centre": mesh.x_ac_mid},
        "cases": cases,
        "envelope": {
            "max_shear": e.max_shear, "max_shear_case": e.max_shear_case, "min_shear": e.min_shear, "min_shear_case": e.min_shear_case,
            "max_bending": e.max_bending, "max_bending_case": e.max_bending_case, "min_bending": e.min_bending, "min_bending_case": e.min_bending_case,
            "max_torque": e.max_torque, "max_torque_case": e.max_torque_case, "min_torque": e.min_torque, "min_torque_case": e.min_torque_case,
            "min_margin": e.min_margin, "min_margin_case": e.min_margin_case, "min_margin_mode": e.min_margin_mode,
        },
        "stability": stability,
        "gust_response": gust,
        "issues": issues,
    });
    write_file(path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)
}

/// Formats a real number into a NASTRAN small-field (8 characters).
fn nf(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return "0.0".into();
    }
    let ax = x.abs();
    if (1e-2..1e6).contains(&ax) {
        for prec in (0..=6).rev() {
            let mut s = format!("{:.*}", prec, x);
            if !s.contains('.') {
                s.push('.');
            }
            if s.len() <= 8 {
                return s;
            }
        }
    }
    for prec in (0..=4).rev() {
        let s = format!("{:.*e}", prec, x);
        if let Some((m, e)) = s.split_once('e') {
            let ev: i32 = e.parse().unwrap_or(0);
            let m = if m.contains('.') { m.to_string() } else { format!("{}.", m) };
            let out = format!("{}{}{}", m, if ev < 0 { '-' } else { '+' }, ev.abs());
            if out.len() <= 8 {
                return out;
            }
        }
    }
    "0.0".into()
}

fn card(out: &mut String, fields: &[String]) {
    for (i, f) in fields.iter().enumerate() {
        if i > 0 && i % 9 == 0 {
            out.push_str("\n        ");
        }
        let _ = write!(out, "{:<8}", f);
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
}

macro_rules! fields {
    ($($x:expr),* $(,)?) => { vec![$($x.to_string()),*] };
}

/// NASTRAN stick model with one static subcase per load case (air loads as FORCE/MOMENT, inertia via GRAV).
pub fn export_nastran(res: &AnalysisResults, path: &Path, case_ids: &[usize]) -> Result<(), String> {
    if res.rotor.is_some() {
        return Err("The NASTRAN stick-model export covers fixed-wing projects only. Use the JSON or CSV export for rotor loads.".into());
    }
    let mesh = res.mesh();
    let p = res.project();
    let n = mesh.n;
    let mut s = String::new();
    let _ = writeln!(s, "$ FlexLoads {} - stick model and limit loads for '{}'", env!("CARGO_PKG_VERSION"), p.name);
    // A dynamic gust case holds peaks that need not occur together, so there is no set of
    // applied loads that gives it.
    let balanced: Vec<usize> = case_ids.iter().cloned().filter(|&id| res.case(id).map_or(true, |c| c.case.case_type != CaseType::DynamicGust)).collect();
    if balanced.len() < case_ids.len() {
        let _ = writeln!(s, "$ {} dynamic gust case(s) are left out: they hold peak loads that need not occur at the same", case_ids.len() - balanced.len());
        let _ = writeln!(s, "$ instant, so no set of applied loads gives them. Their loads are in the CSV and JSON exports.");
    }
    let case_ids = &balanced[..];
    let _ = writeln!(s, "$ Units: N, m, kg. Right semi-wing, root clamped. Axes: x aft, y outboard, z up.");
    let _ = writeln!(s, "$ Each subcase = applied air loads (FORCE/MOMENT) + inertia relief (GRAV on CONM2).");
    let _ = writeln!(s, "SOL 101\nCEND\nTITLE = FlexLoads - {}\nECHO = NONE\nSPC = 1\nDISPLACEMENT = ALL\nFORCE = ALL", p.name);
    for &id in case_ids {
        if let Some(c) = res.case(id) {
            let _ = writeln!(s, "SUBCASE {}\n  LABEL = LC{} {} | {} | {:.0} m | n={:.2}\n  LOAD = {}", id, id, c.case.label, c.case.mass_name, c.case.altitude, c.case.nz, id);
        }
    }
    let _ = writeln!(s, "BEGIN BULK");
    let (e_mod, g_mod) = if p.structure.mode == StructureMode::WingBox { (p.structure.e, p.structure.g) } else { (7.0e10, 2.7e10) };
    card(&mut s, &fields!["MAT1", 1, nf(e_mod), nf(g_mod), "", "0.0"]);
    for k in 0..=n {
        card(&mut s, &fields!["GRID", k + 1, "", nf(mesh.x_ea_node[k]), nf(mesh.y_node[k]), "0.0"]);
    }
    for el in 0..n {
        let sec = &mesh.sec_mid[el];
        let i1 = sec.ei / e_mod;
        let area = if sec.has_box { 2.0 * sec.box_width * sec.skin_t + 2.0 * sec.box_height * sec.web_t } else { 1.0e-2 };
        card(&mut s, &fields!["PBAR", el + 1, 1, nf(area), nf(i1), nf(i1 * 50.0), nf(sec.gj / g_mod)]);
        card(&mut s, &fields!["CBAR", el + 1, el + 1, el + 1, el + 2, "0.0", "0.0", "1.0"]);
    }
    card(&mut s, &fields!["SPC1", 1, 123456, 1]);

    // Masses are fuel-state dependent; write the set of the first exported case's fuel state per
    // distinct fuel load as separate, commented blocks would bloat the deck, so the heaviest
    // fuel state among the exported cases is used and noted here.
    let fuel = case_ids.iter().filter_map(|&id| res.case(id)).map(|c| c.case.wing_fuel).fold(0.0_f64, f64::max);
    let mass = res.solver.mass(fuel);
    let _ = writeln!(s, "$ CONM2 set built for wing fuel = {:.0} kg (largest among exported cases).", fuel);
    let mut node_m = vec![0.0; n + 1];
    let mut node_mx = vec![0.0; n + 1];
    for j in 0..mass.lump_m.len() {
        let k = ((mass.lump_y[j] / mesh.dy).round() as usize).min(n);
        node_m[k] += mass.lump_m[j];
        node_mx[k] += mass.lump_m[j] * (mass.lump_x[j] - mesh.x_ea_node[k]);
    }
    for k in 0..=n {
        if node_m[k] > 0.0 {
            card(&mut s, &fields!["CONM2", 1000 + k + 1, k + 1, "", nf(node_m[k]), nf(node_mx[k] / node_m[k]), "0.0", "0.0"]);
        }
    }

    for &id in case_ids {
        let c = match res.case(id) {
            Some(c) => c,
            None => continue,
        };
        let _ = writeln!(s, "$ ---- LC{} {} ({}, {:.0} m, {:.1} m/s EAS, n = {:.3})", id, c.case.label, c.case.mass_name, c.case.altitude, c.case.veas, c.case.nz);
        card(&mut s, &fields!["LOAD", id, "1.0", "1.0", 100000 + id, "1.0", 200000 + id]);
        card(&mut s, &fields!["GRAV", 200000 + id, "", nf(c.case.nz * G0), "0.0", "0.0", "-1.0"]);
        let delta = c.case.aileron_deg.to_radians();
        let (mut fz, mut mx, mut my) = (vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
        for i in 0..n {
            let mom = c.q * mesh.mcm[i] + c.q * mesh.ail_cm * mesh.chord_mid[i] * mesh.chord_mid[i] * mesh.dy * mesh.ail_frac[i] * delta;
            for &k in &[i, i + 1] {
                let f = 0.5 * c.lift[i];
                fz[k] += f;
                mx[k] += (mesh.y_mid[i] - mesh.y_node[k]) * f;
                my[k] += -(mesh.x_ac_mid[i] - mesh.x_ea_node[k]) * f + 0.5 * mom;
            }
        }
        for k in 0..=n {
            card(&mut s, &fields!["FORCE", 100000 + id, k + 1, "", nf(fz[k]), "0.0", "0.0", "1.0"]);
            let mag = mx[k].hypot(my[k]);
            if mag > 1e-9 {
                card(&mut s, &fields!["MOMENT", 100000 + id, k + 1, "", nf(mag), nf(mx[k] / mag), nf(my[k] / mag), "0.0"]);
            }
        }
    }
    let _ = writeln!(s, "ENDDATA");
    write_file(path, &s)
}

/// Exports the results for one connector profile into `dir`.
pub fn export_connector(res: &AnalysisResults, profile: &ConnectorProfile, dir: &Path) -> Result<ExportSummary, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
    let stem: String = profile.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let mut summary = match profile.format {
        ConnectorFormat::NeutralJson => {
            let f = dir.join(format!("{}_loads.json", stem));
            export_json(res, &f)?;
            ExportSummary { files: vec![f.clone()], main_file: f }
        }
        ConnectorFormat::CsvTables => export_csv(res, dir, profile.units)?,
        ConnectorFormat::NastranBulk => {
            let f = dir.join(format!("{}_loads.bdf", stem));
            export_nastran(res, &f, &critical_case_ids(res))?;
            ExportSummary { files: vec![f.clone()], main_file: f }
        }
    };
    // Manifest so the receiving side (or a wrapper script) knows what it was given.
    let manifest = json!({
        "tool": profile.name, "format": format!("{:?}", profile.format), "units": format!("{:?}", profile.units),
        "format_verified": profile.format_verified, "project": res.project().name,
        "cases": res.cases.len(), "critical_cases": critical_case_ids(res),
        "files": summary.files.iter().map(|f| f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect::<Vec<_>>(),
    });
    let mf = dir.join("flexloads_manifest.json");
    write_file(&mf, &serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?)?;
    summary.files.push(mf);
    Ok(summary)
}

/// Launches the connector's executable (if configured) on the exported main file.
pub fn launch_connector(profile: &ConnectorProfile, summary: &ExportSummary, dir: &Path) -> Result<String, String> {
    if profile.executable.trim().is_empty() {
        return Ok(String::new());
    }
    let args = profile.arguments.replace("{file}", &summary.main_file.to_string_lossy()).replace("{dir}", &dir.to_string_lossy());
    // Split on spaces while honouring double quotes.
    let (mut list, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    for ch in args.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !cur.is_empty() {
                    list.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        list.push(cur);
    }
    std::process::Command::new(profile.executable.trim())
        .args(&list)
        .current_dir(dir)
        .spawn()
        .map(|c| format!("Started {} (process {})", profile.executable.trim(), c.id()))
        .map_err(|e| format!("Could not start '{}': {}", profile.executable.trim(), e))
}

/// Reads a station table: `eta, EI, GJ, mass_per_length [, cg_frac, rg_frac, mb_allow, t_allow]`.
/// A header line and `#` comments are allowed; separators may be comma, semicolon or tab.
pub fn import_station_csv(path: &Path) -> Result<Vec<StationProp>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    let mut out = Vec::new();
    for (ln, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('$') {
            continue;
        }
        let vals: Vec<Option<f64>> = line.split(|c| c == ',' || c == ';' || c == '\t').map(|t| t.trim().parse::<f64>().ok()).collect();
        if vals.first().map_or(true, |v| v.is_none()) {
            if out.is_empty() {
                continue; // header row
            }
            return Err(format!("Line {}: expected numbers, found '{}'", ln + 1, line));
        }
        if vals.len() < 4 || vals[..4].iter().any(|v| v.is_none()) {
            return Err(format!("Line {}: need at least eta, EI, GJ, mass_per_length", ln + 1));
        }
        let get = |i: usize, default: f64| vals.get(i).copied().flatten().unwrap_or(default);
        out.push(StationProp {
            eta: get(0, 0.0),
            ei: get(1, 0.0),
            gj: get(2, 0.0),
            mass_per_length: get(3, 0.0),
            cg_frac: get(4, 0.42),
            rg_frac: get(5, 0.25),
            mb_allow: get(6, 0.0),
            t_allow: get(7, 0.0),
        });
    }
    if out.len() < 2 {
        return Err("The table needs at least two stations.".into());
    }
    out.sort_by(|a, b| a.eta.partial_cmp(&b.eta).unwrap());
    if out[0].eta < -1e-9 || out[out.len() - 1].eta > 1.0 + 1e-9 {
        return Err("eta must run from 0 (root) to 1 (tip).".into());
    }
    Ok(out)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn svg_chart(title: &str, x_label: &str, y_label: &str, x: &[f64], series: &[(&str, &str, Vec<f64>)]) -> String {
    let (w, h, ml, mr, mt, mb) = (560.0, 300.0, 70.0, 16.0, 34.0, 44.0);
    let (x0, x1) = (x.iter().cloned().fold(f64::MAX, f64::min), x.iter().cloned().fold(f64::MIN, f64::max));
    let (mut y0, mut y1) = (0.0_f64, 0.0_f64);
    for (_, _, ys) in series {
        for &v in ys.iter().filter(|v| v.is_finite()) {
            y0 = y0.min(v);
            y1 = y1.max(v);
        }
    }
    if (y1 - y0).abs() < 1e-12 {
        y1 = y0 + 1.0;
    }
    let pad = 0.06 * (y1 - y0);
    y0 -= pad;
    y1 += pad;
    let px = |v: f64| ml + (v - x0) / (x1 - x0).max(1e-12) * (w - ml - mr);
    let py = |v: f64| h - mb - (v - y0) / (y1 - y0) * (h - mt - mb);
    let mut s = format!("<svg viewBox='0 0 {w} {h}' width='{w}' height='{h}' xmlns='http://www.w3.org/2000/svg' font-family='Segoe UI,Arial' font-size='11'>");
    let _ = write!(s, "<rect x='{ml}' y='{mt}' width='{}' height='{}' fill='#fafbfc' stroke='#c8ced6'/>", w - ml - mr, h - mt - mb);
    let _ = write!(s, "<text x='{}' y='18' font-size='13' font-weight='600' fill='#1f2933'>{}</text>", ml, esc(title));
    for i in 0..=4 {
        let yv = y0 + (y1 - y0) * i as f64 / 4.0;
        let _ = write!(s, "<line x1='{ml}' x2='{}' y1='{y:.1}' y2='{y:.1}' stroke='#e3e7ec'/><text x='{}' y='{:.1}' text-anchor='end' fill='#52606d'>{:.3e}</text>", w - mr, ml - 6.0, py(yv) + 4.0, yv, y = py(yv));
        let xv = x0 + (x1 - x0) * i as f64 / 4.0;
        let _ = write!(s, "<text x='{:.1}' y='{}' text-anchor='middle' fill='#52606d'>{:.2}</text>", px(xv), h - mb + 16.0, xv);
    }
    if y0 < 0.0 && y1 > 0.0 {
        let _ = write!(s, "<line x1='{ml}' x2='{}' y1='{y:.1}' y2='{y:.1}' stroke='#9aa5b1'/>", w - mr, y = py(0.0));
    }
    let _ = write!(s, "<text x='{}' y='{}' text-anchor='middle' fill='#323f4b'>{}</text>", (ml + w - mr) / 2.0, h - 8.0, esc(x_label));
    let _ = write!(s, "<text transform='translate(14,{}) rotate(-90)' text-anchor='middle' fill='#323f4b'>{}</text>", (mt + h - mb) / 2.0, esc(y_label));
    for (i, (name, color, ys)) in series.iter().enumerate() {
        let pts: Vec<String> = x.iter().zip(ys).filter(|(_, v)| v.is_finite()).map(|(xv, yv)| format!("{:.1},{:.1}", px(*xv), py(*yv))).collect();
        let _ = write!(s, "<polyline fill='none' stroke='{}' stroke-width='2' points='{}'/>", color, pts.join(" "));
        let _ = write!(s, "<rect x='{}' y='{}' width='10' height='3' fill='{}'/><text x='{}' y='{}' fill='#323f4b'>{}</text>", ml + 8.0 + 120.0 * i as f64, mt + 9.0, color, ml + 22.0 + 120.0 * i as f64, mt + 14.0, esc(name));
    }
    s.push_str("</svg>");
    s
}

/// Stand-alone HTML loads report (summary, issues, envelopes, critical cases, stability).
pub fn html_report(res: &AnalysisResults) -> String {
    if res.rotor.is_some() {
        return rotor_report(res);
    }
    let p = res.project();
    let mesh = res.mesh();
    let n = mesh.n;
    let e = &res.envelope;
    let eta: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
    let mut h = String::new();
    h.push_str("<!DOCTYPE html><html><head><meta charset='utf-8'><title>FlexLoads report</title><style>
body{font-family:'Segoe UI',Arial,sans-serif;color:#1f2933;margin:32px auto;max-width:1180px;padding:0 24px;line-height:1.45}
h1{font-size:24px;margin-bottom:2px}h2{font-size:17px;margin-top:30px;border-bottom:2px solid #2563a8;padding-bottom:4px}
.sub{color:#52606d;margin-top:0}table{border-collapse:collapse;width:100%;font-size:12.5px;margin:8px 0}
th{background:#eef2f6;text-align:left;padding:6px 8px;border-bottom:1px solid #c8ced6}td{padding:5px 8px;border-bottom:1px solid #e3e7ec;vertical-align:top}
.kpi{display:flex;flex-wrap:wrap;gap:12px}.kpi div{border:1px solid #d5dbe2;border-radius:6px;padding:10px 14px;min-width:150px}
.kpi b{display:block;font-size:19px}.kpi span{color:#52606d;font-size:12px}
.Error{color:#b42318;font-weight:600}.Warning{color:#b54708;font-weight:600}.Ok{color:#18794e;font-weight:600}.Info{color:#2563a8;font-weight:600}
.charts{display:flex;flex-wrap:wrap;gap:10px}.note{color:#52606d;font-size:12px}
</style></head><body>");
    let _ = write!(h, "<h1>Aeroelastic loads report: {}</h1><p class='sub'>{}</p>", esc(&p.name), esc(&p.description));
    let worst_ms = res.cases.iter().filter(|c| !c.stall_limited && !c.min_margin.is_nan()).map(|c| c.min_margin).fold(f64::NAN, |a, b| if a.is_nan() || b < a { b } else { a });
    let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
    let warnings = res.issues.iter().filter(|i| i.severity == Severity::Warning).count();
    let _ = write!(
        h,
        "<div class='kpi'><div><b>{}</b><span>load cases</span></div><div><b>{}</b><span>critical cases</span></div><div><b>{}</b><span>minimum margin of safety</span></div><div><b>{:.2} m</b><span>max tip deflection</span></div><div><b>{:.0} kg</b><span>wing mass, no fuel</span></div><div><b class='{}'>{} / {}</b><span>errors / warnings</span></div></div>",
        res.cases.len(),
        critical_case_ids(res).len(),
        if worst_ms.is_nan() { "n/a".to_string() } else { format!("{:+.2}", worst_ms) },
        res.max_tip_deflection,
        res.wing_mass,
        if errors > 0 { "Error" } else if warnings > 0 { "Warning" } else { "Ok" },
        errors,
        warnings
    );

    h.push_str("<h2>Findings</h2><table><tr><th>Severity</th><th>Area</th><th>Finding</th><th>Detail</th></tr>");
    for i in &res.issues {
        let _ = write!(h, "<tr><td class='{:?}'>{:?}</td><td>{}</td><td>{}</td><td>{}</td></tr>", i.severity, i.severity, esc(&i.category), esc(&i.title), esc(&i.detail));
    }
    h.push_str("</table>");

    h.push_str("<h2>Limit load envelopes (right semi-wing)</h2><div class='charts'>");
    h.push_str(&svg_chart("Shear", "eta = y / semi-span", "N", &eta, &[("max", "#2563a8", e.max_shear.clone()), ("min", "#d9480f", e.min_shear.clone())]));
    h.push_str(&svg_chart("Bending moment", "eta = y / semi-span", "N m", &eta, &[("max", "#2563a8", e.max_bending.clone()), ("min", "#d9480f", e.min_bending.clone())]));
    h.push_str(&svg_chart("Torque about the elastic axis", "eta = y / semi-span", "N m", &eta, &[("max", "#2563a8", e.max_torque.clone()), ("min", "#d9480f", e.min_torque.clone())]));
    if e.min_margin.iter().any(|v| !v.is_nan()) {
        h.push_str(&svg_chart("Minimum margin of safety", "eta = y / semi-span", "MS", &eta, &[("MS", "#18794e", e.min_margin.iter().map(|v| v.min(3.0)).collect())]));
    }
    h.push_str("</div><p class='note'>Margins are plotted capped at +3. Stall-limited cases are excluded from the envelopes.</p>");

    h.push_str("<h2>Critical load cases</h2><table><tr><th>LC</th><th>Condition</th><th>Mass case</th><th>Alt [m]</th><th>EAS [m/s]</th><th>Mach</th><th>n</th><th>alpha [deg]</th><th>Tail load [kN]</th><th>Root shear [kN]</th><th>Root BM [kN m]</th><th>Root torque [kN m]</th><th>Tip defl [m]</th><th>Min MS</th></tr>");
    for id in critical_case_ids(res) {
        if let Some(c) = res.case(id) {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.0}</td><td>{:.1}</td><td>{:.3}</td><td>{:.2}</td><td>{:.2}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{:.3}</td><td>{}</td></tr>",
                id,
                esc(&c.case.label),
                esc(&c.case.mass_name),
                c.case.altitude,
                c.case.veas,
                c.mach,
                c.case.nz,
                c.alpha_deg,
                c.tail_load / 1e3,
                c.shear[0] / 1e3,
                c.bending[0] / 1e3,
                c.torque[0] / 1e3,
                c.tip_deflection,
                if c.min_margin.is_nan() { "n/a".to_string() } else { format!("{:+.2}", c.min_margin) }
            );
        }
    }
    h.push_str("</table>");

    if !res.stability.is_empty() {
        let fmt = |v: f64| if v.is_nan() { "none".to_string() } else { format!("{:.0}", v) };
        h.push_str("<h2>Aeroelastic stability</h2><table><tr><th>Mass case</th><th>Alt [m]</th><th>VD [m/s EAS]</th><th>Flutter [m/s EAS]</th><th>Flutter freq [Hz]</th><th>Divergence [m/s EAS]</th><th>Reversal [m/s EAS]</th><th>Aileron eff. at VD</th><th>Lowest / VD</th></tr>");
        for s in &res.stability {
            let lowest = [s.flutter_eas, s.divergence_eas, s.reversal_eas].iter().cloned().filter(|v| !v.is_nan()).fold(f64::NAN, |a, b| if a.is_nan() || b < a { b } else { a });
            let ratio = lowest / s.vd_eas;
            let cls = if ratio.is_nan() { "Ok" } else if ratio < p.criteria.aeroelastic_margin { "Error" } else { "Ok" };
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.0}</td><td>{:.0}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class='{}'>{}</td></tr>",
                esc(&s.mass_name),
                s.altitude,
                s.vd_eas,
                fmt(s.flutter_eas),
                if s.flutter_freq_hz.is_nan() { "-".to_string() } else { format!("{:.2}", s.flutter_freq_hz) },
                fmt(s.divergence_eas),
                fmt(s.reversal_eas),
                if s.aileron_eff_at_vd.is_nan() { "-".to_string() } else { format!("{:.0} %", 100.0 * s.aileron_eff_at_vd) },
                cls,
                if ratio.is_nan() { format!("> {:.1}", p.settings.flutter_vmax_factor) } else { format!("{:.2}", ratio) }
            );
        }
        let _ = write!(h, "</table><p class='note'>Required: no instability below {:.2} x VD. 'none' means nothing was found up to {:.1} x VD.</p>", p.criteria.aeroelastic_margin, p.settings.flutter_vmax_factor);
    }
    if !res.gust.is_empty() {
        let in_envelope = res.dynamic_cases > 0;
        let pitch_note = match res.gust.iter().filter_map(|g| g.pitch).min_by(|a, b| (a.neutral_point - a.cg).total_cmp(&(b.neutral_point - b.cg))) {
            Some(pm) => format!("The aircraft heaves and pitches; smallest static margin {:.0} % MAC, with the neutral point of the rigid aircraft at {:.0} % MAC and a short period of about {:.1} s.", 100.0 * (pm.neutral_point - pm.cg), 100.0 * pm.neutral_point, pm.short_period),
            None => "The aircraft heaves but does not pitch. Pitch would lower the first peak of a long gust and add a rebound, so treat the loads of the longest gusts with caution.".to_string(),
        };
        h.push_str("<h2>Dynamic gust response</h2><table><tr><th>Mass case</th><th>Alt [m]</th><th>Speed</th><th>[m/s EAS]</th><th>Gust [m/s EAS]</th><th>Gradient [m]</th><th>&Delta;n Pratt</th><th>&Delta;n dynamic</th><th>Root bending, quasi-steady [kN m]</th><th>Root bending, dynamic [kN m]</th><th>Dynamic / quasi-steady</th></tr>");
        for g in &res.gust {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.0}</td><td>{}</td><td>{:.0}</td><td>{:.1}</td><td>{:.1}</td><td>{:.2}</td><td>{:.2}</td><td>{:.0}</td><td>{:.0}</td><td class='{}'>{}</td></tr>",
                esc(&g.mass_name),
                g.altitude,
                g.speed_name,
                g.veas,
                g.ude,
                g.gradient,
                g.dn_pratt,
                g.dn_dynamic,
                g.static_bending[0].abs() / 1000.0,
                g.peak_bending[0] / 1000.0,
                if g.root_bending_factor > 1.02 { "Warning" } else { "Ok" },
                if g.root_bending_factor.is_nan() { "-".to_string() } else { format!("{:.2}", g.root_bending_factor) }
            );
        }
        let _ = write!(h, "</table><p class='note'>Increments about 1 g flight, at limit load. 'Dynamic' is the largest value while the aircraft flies through a 1 - cosine gust with the wing free to vibrate; 'quasi-steady' is the gust case of the load envelope, which uses Pratt's formula. {}{}</p>", if in_envelope { "The envelope and the margins of safety above include the dynamic values as the DYN cases: 1 g flight plus and minus the largest increment at every station." } else { "The envelope and the margins of safety above do not include the dynamic values." }, if res.gust.iter().any(|g| g.pitch.is_some()) { format!(" {}", pitch_note) } else { String::new() });
        if let Some(g) = res.gust.iter().filter(|g| !g.root_bending_factor.is_nan()).max_by(|a, b| a.root_bending_factor.partial_cmp(&b.root_bending_factor).unwrap()) {
            let _ = write!(h, "<p class='note'>The charts show the flight point with the largest ratio: {}, {:.0} m, {}.</p>", esc(&g.mass_name), g.altitude, g.speed_name);
            h.push_str(&svg_chart("Root bending increment during the gust", "time [s]", "N m", &g.history.t, &[("dynamic", "#2563a8", g.history.root_bending.clone()), ("quasi-steady", "#d9480f", vec![g.static_bending[0]; g.history.t.len()])]));
            h.push_str(&svg_chart("Bending increment along the span", "eta = y / semi-span", "N m", &eta, &[("dynamic", "#2563a8", g.peak_bending.clone()), ("quasi-steady", "#d9480f", g.static_bending.iter().map(|v| v.abs()).collect())]));
        }
        if res.gust.iter().any(|g| g.tuned.is_some()) {
            h.push_str("<h2>Tuned discrete gusts</h2><table><tr><th>Mass case</th><th>Alt [m]</th><th>Speed</th><th>[m/s EAS]</th><th>Reference gust [m/s EAS]</th><th>Profile factor</th><th>Critical gradient [m]</th><th>Design gust [m/s EAS]</th><th>&Delta;n</th><th>Root bending, quasi-steady [kN m]</th><th>Root bending, tuned [kN m]</th><th>Tuned / quasi-steady</th></tr>");
            let mut worst: Option<(f64, &crate::gust::GustPoint)> = None;
            for g in &res.gust {
                let Some(t) = &g.tuned else { continue };
                let i = t.critical_bending;
                let ratio = t.root_bending[i] / g.static_bending[0].abs().max(1e-9);
                let _ = write!(
                    h,
                    "<tr><td>{}</td><td>{:.0}</td><td>{}</td><td>{:.0}</td><td>{:.1}</td><td>{:.2}</td><td>{:.0}</td><td>{:.1}</td><td>{:.2}</td><td>{:.0}</td><td>{:.0}</td><td class='{}'>{:.2}</td></tr>",
                    esc(&g.mass_name),
                    g.altitude,
                    g.speed_name,
                    g.veas,
                    t.u_ref,
                    t.fg,
                    t.gradients[i],
                    t.u_ds[i],
                    t.dn[i],
                    g.static_bending[0].abs() / 1000.0,
                    t.root_bending[i] / 1000.0,
                    if ratio > 1.02 { "Warning" } else { "Ok" },
                    ratio
                );
                let total = g.level_bending[0].abs() + t.root_bending[i];
                if worst.map_or(true, |w| total > w.0) {
                    worst = Some((total, g));
                }
            }
            let _ = write!(h, "</table><p class='note'>The sweep of gust lengths of 14 CFR / CS 25.341(a): 1 - cosine gusts with gradient distances from 30 ft to 350 ft, each with its own design gust velocity. The row shows the gust length that gives the largest root bending increment. {} {}</p>", pitch_note, if in_envelope { "The envelope and the margins of safety above include these values as the TUN cases." } else { "The envelope and the margins of safety above do not include these values." });
            if let Some((_, g)) = worst {
                let t = g.tuned.as_ref().unwrap();
                let _ = write!(h, "<p class='note'>The chart shows the flight point with the largest root bending in the gust: {}, {:.0} m, {}.</p>", esc(&g.mass_name), g.altitude, g.speed_name);
                h.push_str(&svg_chart("Root bending increment against gust length", "gradient distance [m]", "N m", &t.gradients, &[("tuned gust", "#2563a8", t.root_bending.clone()), ("quasi-steady", "#d9480f", vec![g.static_bending[0].abs(); t.gradients.len()])]));
            }
        }
    }
    let _ = write!(
        h,
        "<h2>Method and limits</h2><p class='note'>Static aeroelastic trim with a {} model ({} strips) coupled to an Euler-Bernoulli bending / St Venant torsion beam along the elastic axis; Prandtl-Glauert compressibility capped at Mach {:.2}; discrete gusts by the Pratt formula with the flexible lift-curve slope, and as a time simulation of the heaving aircraft with its wing modes, Wagner and Kussner lift lags; flutter by the p-k method on {} normal modes with Theodorsen strip aerodynamics. This is a preliminary-design loads model: it does not replace certification loads, transonic CFD or a detailed finite-element stress analysis. Generated by FlexLoads {} in {:.2} s.</p></body></html>",
        if p.settings.aero == AeroMethod::VortexLattice { "vortex-lattice" } else { "strip-theory" },
        n,
        p.settings.max_mach_pg,
        p.settings.modes,
        env!("CARGO_PKG_VERSION"),
        res.elapsed_seconds
    );
    h
}
