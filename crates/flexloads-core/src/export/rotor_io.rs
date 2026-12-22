//! Rotor and multi-rotor exports: neutral JSON (`flexloads.rotorloads/1`), CSV tables and the
//! HTML report.

use super::{csv_escape, esc, num, svg_chart, write_file, ExportSummary};
use crate::envelope::{AnalysisResults, Severity};
use crate::rotor::{RotorCase, RotorControl, RotorResults};
use serde_json::json;
use std::fmt::Write as _;
use std::path::Path;

fn parts(res: &AnalysisResults) -> Result<&RotorResults, String> {
    res.rotor.as_ref().ok_or_else(|| "This project has no rotor results.".to_string())
}

pub fn export_rotor_json(res: &AnalysisResults, path: &Path) -> Result<(), String> {
    let (r, p) = (parts(res)?, res.project());
    let sys = &p.rotor;
    let critical = r.critical_case_ids();
    let case = |c: &RotorCase| {
        json!({
            "id": c.id, "label": c.def.label, "type": c.def.kind.name(), "mass_case": c.def.mass_name, "gross_mass": c.def.gross_mass,
            "altitude": c.def.altitude, "airspeed": c.def.speed, "nz": c.def.nz, "gust": c.def.gust, "rotor": c.def.rotor,
            "rpm": c.rpm, "collective_deg": c.collective_deg, "cyclic_1c_deg": c.cyclic_1c_deg, "cyclic_1s_deg": c.cyclic_1s_deg,
            "thrust": c.thrust, "thrust_demand": c.thrust_demand, "torque": c.torque, "power": c.power, "h_force": c.h_force,
            "hub_moment": c.hub_moment, "vibratory_thrust_blade_passing": c.vib_thrust, "advance_ratio": c.mu, "tip_mach": c.tip_mach,
            "ct_over_sigma": c.ct_sigma, "coning_deg": c.coning_deg, "tip_deflection": c.tip_deflection, "centrifugal_force_root": c.cf_root,
            "flap_bending_max": c.bend_max, "flap_bending_min": c.bend_min, "strain_max": c.strain, "strain_alternating": c.alt_strain,
            "margin_of_safety": c.margin, "lift_per_span_mean": c.lift, "root_bending_vs_azimuth": c.root_bend_psi,
            "min_margin": c.min_margin, "stalled_disc_fraction": c.stall_frac, "achievable": !c.limited, "rotor_limited": c.capped, "nz_reached": c.nz_reached, "critical": critical.contains(&c.id),
            "arm": c.arm.as_ref().map(|a| json!({
                "length": a.length, "root_shear": a.shear, "root_bending_vertical": a.bend_vertical, "root_bending_inplane": a.bend_inplane,
                "torsion": a.torsion, "stress": a.stress, "margin_of_safety": a.margin, "tip_deflection": a.tip_deflection })),
        })
    };
    let doc = json!({
        "schema": "flexloads.rotorloads/1",
        "generator": format!("FlexLoads {}", env!("CARGO_PKG_VERSION")),
        "units": "SI (N, N*m, m, kg, s, W); strain dimensionless; loads are limit loads",
        "conventions": {
            "azimuth": "0 over the tail, increasing in the direction of rotation",
            "flap_bending": "positive bends the tip up; per blade, at the radial stations",
            "thrust_torque_power": "per rotor",
            "h_force": "in the disc plane, positive aft",
        },
        "project": { "name": p.name, "description": p.description, "vehicle": format!("{:?}", p.kind) },
        "rotor": {
            "control": format!("{:?}", sys.control), "blades": sys.blade.n_blades, "radius": sys.blade.radius, "hub": format!("{:?}", sys.blade.hub),
            "solidity": r.solidity, "blade_mass": r.blade_mass, "lock_number": r.lock_number, "nominal_rpm": sys.rpm,
            "flap_frequencies_per_rev": r.freq_per_rev, "flap_frequencies_nonrotating_hz": r.nonrotating_hz,
            "rotors": sys.rotors.iter().map(|m| json!({ "name": m.name, "x": m.x, "y": m.y, "z": m.z, "clockwise": m.clockwise })).collect::<Vec<_>>(),
        },
        "stations": { "r_nodes": r.r_node, "r_mid": r.r_mid },
        "envelope": {
            "flap_bending_max": r.env_bend_max, "flap_bending_min": r.env_bend_min, "max_case": r.env_bend_max_case, "min_case": r.env_bend_min_case,
            "min_margin": r.env_margin, "min_margin_case": r.env_margin_case, "max_alternating_strain": r.env_alt_strain,
        },
        "fan_plot": { "rpm": r.fan.rpm, "flap_frequency_hz": r.fan.freq_hz,
            "crossings": r.fan.crossings.iter().map(|x| json!({ "mode": x.0 + 1, "per_rev": x.1, "rpm": x.2 })).collect::<Vec<_>>() },
        "arm": { "length": r.arm_length, "mass": r.arm_mass, "first_bending_hz": r.arm_freq_hz },
        "findings": res.issues.iter().map(|i| json!({ "severity": format!("{:?}", i.severity), "category": i.category, "title": i.title, "detail": i.detail, "case_id": i.case_id })).collect::<Vec<_>>(),
        "cases": r.cases.iter().map(case).collect::<Vec<_>>(),
    });
    write_file(path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)
}

pub fn export_rotor_csv(res: &AnalysisResults, dir: &Path) -> Result<ExportSummary, String> {
    let r = parts(res)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
    let critical = r.critical_case_ids();
    let mut s = String::from("case_id,label,type,mass_case,gross_mass_kg,altitude_m,airspeed_m_s,nz,gust_m_s,rotor,rpm,collective_deg,cyclic_1c_deg,cyclic_1s_deg,thrust_N,thrust_demand_N,torque_Nm,power_W,h_force_N,hub_moment_Nm,vib_thrust_N,advance_ratio,tip_mach,ct_sigma,coning_deg,tip_deflection_m,cf_root_N,min_margin,min_margin_r_m,stalled_fraction,achievable,critical,arm_root_bending_Nm,arm_stress_Pa,arm_margin,rotor_limited,nz_reached\n");
    for c in &r.cases {
        let d = &c.def;
        let arm = c.arm.as_ref().map(|a| format!("{},{},{}", num(a.bend_vertical), num(a.stress), num(a.margin))).unwrap_or_else(|| ",,".into());
        let _ = writeln!(
            s,
            "{},{},{},{},{},{},{},{:.3},{:.2},{},{:.1},{:.3},{:.3},{:.3},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.3},{},{},{},{},{:.4},{},{},{},{},{:.3}",
            c.id,
            csv_escape(&d.label),
            d.kind.name(),
            csv_escape(&d.mass_name),
            num(d.gross_mass),
            num(d.altitude),
            num(d.speed),
            d.nz,
            d.gust,
            csv_escape(&d.rotor),
            c.rpm,
            c.collective_deg,
            c.cyclic_1c_deg,
            c.cyclic_1s_deg,
            num(c.thrust),
            num(c.thrust_demand),
            num(c.torque),
            num(c.power),
            num(c.h_force),
            num(c.hub_moment),
            num(c.vib_thrust),
            c.mu,
            c.tip_mach,
            c.ct_sigma,
            c.coning_deg,
            num(c.tip_deflection),
            num(c.cf_root),
            num(c.min_margin),
            num(r.r_node[c.min_margin_node]),
            c.stall_frac,
            !c.limited,
            critical.contains(&c.id),
            arm,
            c.capped,
            c.nz_reached
        );
    }
    let cases = dir.join("rotor_cases.csv");
    write_file(&cases, &s)?;

    let mut s = String::from("case_id,r_m,flap_bending_max_Nm,flap_bending_min_Nm,strain_max,strain_alternating,margin\n");
    for c in r.cases.iter().filter(|c| critical.contains(&c.id)) {
        for k in 0..r.r_node.len() {
            let _ = writeln!(s, "{},{},{},{},{},{},{}", c.id, num(r.r_node[k]), num(c.bend_max[k]), num(c.bend_min[k]), num(c.strain[k]), num(c.alt_strain[k]), num(c.margin[k]));
        }
    }
    let blade = dir.join("blade_loads_critical.csv");
    write_file(&blade, &s)?;

    let mut s = String::from("r_m,flap_bending_max_Nm,max_case,flap_bending_min_Nm,min_case,min_margin,min_margin_case,max_alternating_strain\n");
    for k in 0..r.r_node.len() {
        let _ = writeln!(s, "{},{},{},{},{},{},{},{}", num(r.r_node[k]), num(r.env_bend_max[k]), r.env_bend_max_case[k], num(r.env_bend_min[k]), r.env_bend_min_case[k], num(r.env_margin[k]), r.env_margin_case[k], num(r.env_alt_strain[k]));
    }
    let env = dir.join("blade_envelope.csv");
    write_file(&env, &s)?;

    let mut s = String::from("rpm");
    for j in 0..r.fan.freq_hz.len() {
        let _ = write!(s, ",flap_mode_{}_hz", j + 1);
    }
    s.push('\n');
    for (i, rpm) in r.fan.rpm.iter().enumerate() {
        let _ = write!(s, "{:.1}", rpm);
        for m in &r.fan.freq_hz {
            let _ = write!(s, ",{}", num(m[i]));
        }
        s.push('\n');
    }
    let fan = dir.join("fan_plot.csv");
    write_file(&fan, &s)?;

    let mut s = String::from("severity,category,title,detail,case_id\n");
    for i in &res.issues {
        let _ = writeln!(s, "{:?},{},{},{},{}", i.severity, csv_escape(&i.category), csv_escape(&i.title), csv_escape(&i.detail), i.case_id.map(|c| c.to_string()).unwrap_or_default());
    }
    let findings = dir.join("findings.csv");
    write_file(&findings, &s)?;
    Ok(ExportSummary { files: vec![cases.clone(), blade, env, fan, findings], main_file: cases })
}

pub fn rotor_report(res: &AnalysisResults) -> String {
    let Some(r) = &res.rotor else { return String::new() };
    let p = res.project();
    let sys = &p.rotor;
    let mut h = String::from(
        "<!DOCTYPE html><html><head><meta charset='utf-8'><title>FlexLoads rotor report</title><style>
body{font-family:'Segoe UI',Arial,sans-serif;color:#1f2933;margin:32px auto;max-width:1180px;padding:0 24px;line-height:1.45}
h1{font-size:24px;margin-bottom:2px}h2{font-size:17px;margin-top:30px;border-bottom:2px solid #2563a8;padding-bottom:4px}
.sub{color:#52606d;margin-top:0}table{border-collapse:collapse;width:100%;font-size:12.5px;margin:8px 0}
th{background:#eef2f6;text-align:left;padding:6px 8px;border-bottom:1px solid #c8ced6}td{padding:5px 8px;border-bottom:1px solid #e3e7ec;vertical-align:top}
.kpi{display:flex;flex-wrap:wrap;gap:12px}.kpi div{border:1px solid #d5dbe2;border-radius:6px;padding:10px 14px;min-width:150px}
.kpi b{display:block;font-size:19px}.kpi span{color:#52606d;font-size:12px}
.Error{color:#b42318;font-weight:600}.Warning{color:#b54708;font-weight:600}.Ok{color:#18794e;font-weight:600}.Info{color:#2563a8;font-weight:600}
.charts{display:flex;flex-wrap:wrap;gap:10px}.note{color:#52606d;font-size:12px}
</style></head><body>",
    );
    let _ = write!(h, "<h1>Rotor loads report: {}</h1><p class='sub'>{}</p>", esc(&p.name), esc(&p.description));
    let flyable = r.cases.iter().filter(|c| !c.limited);
    let worst = flyable.clone().map(|c| c.min_margin).fold(f64::NAN, |a, b| if a.is_nan() || b < a { b } else { a });
    let arm = flyable.clone().filter_map(|c| c.arm.as_ref().map(|a| a.margin)).fold(f64::NAN, |a, b| if a.is_nan() || b < a { b } else { a });
    let hover = r.cases.iter().find(|c| c.def.label == "HOVER 1g");
    h.push_str("<div class='kpi'>");
    let mut kpi = |v: String, label: &str| {
        let _ = write!(h, "<div><b>{}</b><span>{}</span></div>", v, label);
    };
    kpi(format!("{}", r.cases.len()), "load cases");
    kpi(format!("{}", r.critical_case_ids().len()), "envelope-governing cases");
    kpi(format!("{:+.2}", worst), "lowest blade margin");
    if arm.is_finite() {
        kpi(format!("{:+.2}", arm), "lowest arm margin");
    }
    if let Some(c) = hover {
        kpi(format!("{:.0} rpm", c.rpm), "hover rotor speed");
        kpi(format!("{:.2}", c.figure_of_merit), "hover figure of merit");
        kpi(if c.power > 2000.0 { format!("{:.1} kW", c.power / 1000.0) } else { format!("{:.0} W", c.power) }, "hover power per rotor");
    }
    kpi(format!("{:.2} s", res.elapsed_seconds), "solve time");
    h.push_str("</div>");

    let _ = write!(
        h,
        "<h2>Rotor</h2><table><tr><th>Rotors</th><th>Blades</th><th>Radius</th><th>Solidity</th><th>Control</th><th>Hub</th><th>Blade mass</th><th>Lock number</th><th>Flap frequencies at nominal speed [/rev]</th></tr><tr><td>{}</td><td>{}</td><td>{:.3} m</td><td>{:.4}</td><td>{}</td><td>{:?}</td><td>{:.3} kg</td><td>{:.2}</td><td>{}</td></tr></table>",
        sys.rotors.len(),
        sys.blade.n_blades,
        sys.blade.radius,
        r.solidity,
        if sys.control == RotorControl::FixedPitchRpm { "fixed pitch, speed controlled" } else { "collective and cyclic pitch" },
        sys.blade.hub,
        r.blade_mass,
        r.lock_number,
        r.freq_per_rev.iter().map(|f| format!("{:.2}", f)).collect::<Vec<_>>().join(", ")
    );

    h.push_str("<h2>Findings</h2><table><tr><th>Severity</th><th>Area</th><th>Finding</th><th>Detail</th></tr>");
    for i in &res.issues {
        let _ = write!(h, "<tr><td class='{:?}'>{:?}</td><td>{}</td><td>{}</td><td>{}</td></tr>", i.severity, i.severity, esc(&i.category), esc(&i.title), esc(&i.detail));
    }
    h.push_str("</table>");

    h.push_str("<h2>Blade load envelope (limit loads)</h2><div class='charts'>");
    h.push_str(&svg_chart("Flap bending moment [N m]", "Radius [m]", "N m", &r.r_node, &[("max", "#c0392b", r.env_bend_max.clone()), ("min", "#2563a8", r.env_bend_min.clone())]));
    h.push_str(&svg_chart("Lowest margin of safety (capped at 3)", "Radius [m]", "MS", &r.r_node, &[("MS", "#18794e", r.env_margin.iter().map(|m| m.min(3.0)).collect())]));
    h.push_str(&svg_chart("Alternating strain [microstrain]", "Radius [m]", "ue", &r.r_node, &[("alternating", "#8e44ad", r.env_alt_strain.iter().map(|e| e * 1e6).collect())]));
    let colors = ["#2563a8", "#f28e2b", "#2ca06c", "#e15759", "#9467bd", "#17a2b8", "#b07aa1", "#8c8c8c"];
    let mut series: Vec<(&str, &str, Vec<f64>)> = r.fan.freq_hz.iter().enumerate().map(|(j, f)| ("flap mode", colors[j % 8], f.clone())).collect();
    for k in 1..=4usize {
        series.push(("n/rev", "#b8c0c8", r.fan.rpm.iter().map(|rpm| k as f64 * rpm / 60.0).collect()));
    }
    h.push_str(&svg_chart("Fan plot: flap frequencies and 1 to 4 per rev [Hz]", "Rotor speed [rpm]", "Hz", &r.fan.rpm, &series));
    h.push_str("</div>");

    h.push_str("<h2>Load cases</h2><table><tr><th>LC</th><th>Case</th><th>Mass case</th><th>Alt [m]</th><th>V [m/s]</th><th>n</th><th>Rotor</th><th>rpm</th><th>Thrust [N]</th><th>Power [W]</th><th>Root bending [N m]</th><th>Hub moment [N m]</th><th>Blade MS</th><th>Arm MS</th><th>Note</th></tr>");
    let critical = r.critical_case_ids();
    for c in &r.cases {
        let root = c.bend_max[0].abs().max(c.bend_min[0].abs());
        let note = if c.limited { "not achievable".to_string() } else if c.capped { format!("rotor-limited, {:+.2} g reached{}", c.nz_reached, if critical.contains(&c.id) { "; governs" } else { "" }) } else if critical.contains(&c.id) { "governs".to_string() } else { String::new() };
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.0}</td><td>{:.1}</td><td>{:+.2}</td><td>{}</td><td>{:.0}</td><td>{:.1}</td><td>{:.0}</td><td>{:.2}</td><td>{:.2}</td><td class='{}'>{:+.2}</td><td>{}</td><td>{}</td></tr>",
            c.id,
            esc(&c.def.label),
            esc(&c.def.mass_name),
            c.def.altitude,
            c.def.speed,
            c.def.nz,
            esc(&c.def.rotor),
            c.rpm,
            c.thrust,
            c.power,
            root,
            c.hub_moment,
            if c.min_margin < 0.0 { "Error" } else { "" },
            c.min_margin,
            c.arm.as_ref().map(|a| format!("{:+.2}", a.margin)).unwrap_or_default(),
            note
        );
    }
    h.push_str("</table>");
    let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
    let _ = write!(
        h,
        "<p class='note'>{} error finding(s). Method: one blade as a rotating beam in flap bending with blade-element air loads; annular momentum inflow with tip loss in axial flight, Glauert momentum inflow with a linear (Drees) distribution in forward flight. Not modelled: lead-lag and torsion, free wake, dynamic stall, ground and air resonance. Preliminary-design fidelity; confirm governing cases with a comprehensive rotor code and test before use for certification. Generated by FlexLoads {}.</p></body></html>",
        errors,
        env!("CARGO_PKG_VERSION")
    );
    h
}
