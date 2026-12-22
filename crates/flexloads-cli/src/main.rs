//! FlexLoads command line: validation, batch envelope runs and exports.
//! Lets scripts and other tools drive the solver without the workbench.

use flexloads_core::envelope::{self, Severity};
use flexloads_core::model::{self, ConnectorFormat, Project, UnitSystem};
use flexloads_core::{export, validation};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

mod docs;

fn usage() {
    println!("FlexLoads {} command line", flexloads_core::VERSION);
    println!("  flexloads-cli selftest                      run the validation suite");
    println!("  flexloads-cli examples <folder>             write the example projects");
    println!("  flexloads-cli run <project> --out <folder>  run the full envelope and export");
    println!("        [--format json|csv|nastran|all] [--connector <name>] [--report] [--no-stability] [--us-units]");
    println!("  flexloads-cli docs <chapters> <site>        turn the Markdown guide into an HTML site");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {}", e);
            1
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<i32, String> {
    match args.first().map(|s| s.as_str()) {
        None | Some("help") | Some("--help") | Some("-h") => {
            usage();
            Ok(0)
        }
        Some("selftest") => {
            let results = validation::run();
            print!("{}", validation::format(&results));
            Ok(if results.iter().all(|t| t.pass) { 0 } else { 1 })
        }
        Some("examples") => {
            let dir = PathBuf::from(args.get(1).map(|s| s.as_str()).unwrap_or("examples"));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for i in 0..model::TEMPLATE_NAMES.len() {
                let p = model::template(i);
                let file = dir.join(format!("{}.flexloads.json", p.name.to_lowercase().replace(' ', "_")));
                p.save(&file)?;
                println!("wrote {}", file.display());
            }
            Ok(0)
        }
        Some("run") => run_project(&args[1..]),
        Some("docs") => {
            let src = PathBuf::from(args.get(1).map(|s| s.as_str()).unwrap_or("docs"));
            let out = PathBuf::from(args.get(2).map(|s| s.as_str()).unwrap_or("site"));
            let n = docs::build(&src, &out)?;
            println!("wrote {} pages to {}", n, out.display());
            Ok(0)
        }
        Some(other) => {
            usage();
            Err(format!("unknown command '{}'", other))
        }
    }
}

fn run_project(args: &[String]) -> Result<i32, String> {
    let mut project_path: Option<&str> = None;
    let (mut out, mut format, mut connector, mut report, mut stability, mut units) = (PathBuf::from("flexloads_out"), "all".to_string(), None, false, true, UnitSystem::SI);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = PathBuf::from(args.get(i).ok_or("--out needs a folder")?);
            }
            "--format" => {
                i += 1;
                format = args.get(i).ok_or("--format needs a value")?.to_lowercase();
            }
            "--connector" => {
                i += 1;
                connector = Some(args.get(i).ok_or("--connector needs a name")?.clone());
            }
            "--report" => report = true,
            "--no-stability" => stability = false,
            "--us-units" => units = UnitSystem::USCustomary,
            a if a.starts_with("--") => return Err(format!("unknown option '{}'", a)),
            a => project_path = Some(a),
        }
        i += 1;
    }
    let project_path = project_path.ok_or("no project file given")?;
    let project = Project::load(Path::new(project_path))?;
    println!("Project: {}", project.name);
    let cancel = AtomicBool::new(false);
    let last = std::sync::Mutex::new(-1i32);
    let progress = |f: f64, msg: &str| {
        let step = (f * 20.0) as i32;
        let mut l = last.lock().unwrap();
        if step != *l {
            *l = step;
            println!("  [{:>3.0} %] {}", f * 100.0, msg);
        }
    };
    let res = envelope::run(&project, &progress, &cancel, stability)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    if let Some(name) = connector {
        let profile = project.connectors.iter().find(|c| c.name.eq_ignore_ascii_case(&name)).ok_or_else(|| format!("no connector named '{}' in the project", name))?;
        let summary = export::export_connector(&res, profile, &out)?;
        println!("Connector '{}' ({:?}): {} file(s) in {}", profile.name, profile.format, summary.files.len(), out.display());
        if !profile.format_verified {
            println!("  NOTE: this connector's format is not verified against the real tool.");
        }
    } else {
        if format == "json" || format == "all" {
            export::export_json(&res, &out.join("loads.json"))?;
        }
        if format == "csv" || format == "all" {
            export::export_csv(&res, &out, units)?;
        }
        if (format == "nastran" || format == "all") && res.rotor.is_none() {
            export::export_nastran(&res, &out.join("loads.bdf"), &export::critical_case_ids(&res))?;
        } else if format == "nastran" {
            return Err("the NASTRAN stick-model export covers fixed-wing projects only".into());
        }
        let _ = ConnectorFormat::NeutralJson;
    }
    if report {
        std::fs::write(out.join("report.html"), export::html_report(&res)).map_err(|e| e.to_string())?;
    }

    let count = res.rotor.as_ref().map(|r| r.cases.len()).unwrap_or(res.cases.len());
    println!("\n{} load cases, {} critical, {:.2} s. Findings:", count, export::critical_case_ids(&res).len(), res.elapsed_seconds);
    for issue in &res.issues {
        let tag = match issue.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
            Severity::Info => "info ",
            Severity::Ok => "ok   ",
        };
        println!("  [{}] {}: {}", tag, issue.category, issue.title);
    }
    println!("Output written to {}", out.display());
    Ok(if res.issues.iter().any(|i| i.severity == Severity::Error) { 3 } else { 0 })
}
