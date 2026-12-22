//! Scripted UI smoke test (`FlexLoads.exe --selfcheck <dir>`).
//!
//! Replays the same [`Action`]s a user triggers from the ribbon, waits for the solver, and saves
//! a screenshot of every page. It proves that each page renders with real results, and gives
//! reviewers pictures to compare between versions.

use crate::app::{Action, App, BottomTab, CenterTab, Contour, Node, RibbonTab, ViewPreset};
use eframe::egui;
use flexloads_core::envelope::Severity;
use std::path::PathBuf;

pub enum Step {
    Do(Action),
    /// Changes the model directly, the way a user would through the editors.
    Edit(fn(&mut App)),
    Ribbon(RibbonTab),
    Shot(&'static str),
    Quit,
}

pub struct Script {
    dir: PathBuf,
    steps: Vec<Step>,
    index: usize,
    wait: u32,
    pending: Option<&'static str>,
    pub shots: usize,
}

impl Script {
    pub fn new(dir: PathBuf) -> Script {
        use Step::*;
        let steps = vec![
            Shot("01_start"),
            Do(Action::Run),
            Ribbon(RibbonTab::Results),
            Do(Action::WorstCase),
            Do(Action::View(ViewPreset::Iso)),
            Shot("02_3d_bending"),
            Do(Action::SetContour(Contour::Margin)),
            Do(Action::View(ViewPreset::Front)),
            Do(Action::ShowBottom(BottomTab::Cases)),
            Shot("03_3d_front_margin"),
            Do(Action::Show(CenterTab::Vn)),
            Shot("04_vn"),
            Do(Action::Show(CenterTab::Spanwise)),
            Do(Action::ShowBottom(BottomTab::Findings)),
            Shot("05_spanwise"),
            Do(Action::Show(CenterTab::Envelope)),
            Shot("06_envelope"),
            Do(Action::Show(CenterTab::Stability)),
            Ribbon(RibbonTab::Analysis),
            Shot("07_stability"),
            Do(Action::Show(CenterTab::Margins)),
            Do(Action::Select(Node::Structure)),
            Ribbon(RibbonTab::Model),
            Shot("08_margins"),
            Do(Action::Show(CenterTab::Mission)),
            Do(Action::Select(Node::Mission)),
            Shot("09_mission"),
            Do(Action::Select(Node::Connectors)),
            Ribbon(RibbonTab::Interfaces),
            Do(Action::LearnTopic(crate::learn::INTERFACES_TOPIC)),
            Shot("10_interfaces"),
            Do(Action::RunValidation),
            Ribbon(RibbonTab::Learn),
            Shot("11_validation"),
            Do(Action::StartTutorial(1)),
            Shot("12_tutorial"),
            Do(Action::ToggleTheme),
            Do(Action::SetContour(Contour::Mode)),
            Do(Action::View(ViewPreset::Iso)),
            Ribbon(RibbonTab::View),
            Do(Action::Select(Node::Criteria)),
            Shot("13_dark_mode_shape"),
            Do(Action::Show(CenterTab::Stability)),
            Shot("14_dark_stability"),
            Do(Action::NewFromTemplate(2)),
            Do(Action::Run),
            Do(Action::View(ViewPreset::Iso)),
            Do(Action::SetContour(Contour::Deflection)),
            Shot("15_dark_hale_deflection"),
            // Rotorcraft. Close the tutorial coach first so it does not cover the pages.
            Do(Action::LearnTopic(0)),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::ToggleTheme),
            Do(Action::NewFromTemplate(5)),
            Ribbon(RibbonTab::Model),
            Do(Action::Select(Node::Blade)),
            Do(Action::View(ViewPreset::Iso)),
            Shot("16_quad_geometry"),
            Do(Action::Run),
            Ribbon(RibbonTab::Results),
            Do(Action::WorstCase),
            Do(Action::ShowBottom(BottomTab::Cases)),
            Shot("17_quad_3d_bending"),
            Do(Action::Show(CenterTab::RotorPerf)),
            Shot("18_quad_performance"),
            Do(Action::Show(CenterTab::BladeLoads)),
            Do(Action::ShowBottom(BottomTab::Findings)),
            Shot("19_quad_blade_loads"),
            Do(Action::Show(CenterTab::FanPlot)),
            Shot("20_quad_fan_plot"),
            Do(Action::Show(CenterTab::Airframe)),
            Do(Action::Select(Node::Arms)),
            Shot("21_quad_airframe"),
            Do(Action::NewFromTemplate(4)),
            Do(Action::Run),
            Do(Action::WorstCase),
            Do(Action::View(ViewPreset::Iso)),
            Ribbon(RibbonTab::View),
            Do(Action::ToggleTheme),
            Shot("22_heli_3d"),
            Do(Action::Show(CenterTab::BladeLoads)),
            Do(Action::Select(Node::BladeStructure)),
            Shot("23_heli_blade_loads"),
            Do(Action::Show(CenterTab::Airframe)),
            Do(Action::Select(Node::RotorEnvelope)),
            Shot("24_heli_hub_loads"),
            Do(Action::Show(CenterTab::FanPlot)),
            Shot("25_heli_fan_plot"),
            Do(Action::NewFromTemplate(6)),
            Do(Action::Run),
            Do(Action::WorstCase),
            Do(Action::View(ViewPreset::Top)),
            Do(Action::Select(Node::Layout)),
            Ribbon(RibbonTab::Learn),
            Shot("26_hexa_top"),
            // Free configuration: a tandem with an offset centre of gravity and a user case,
            // built from the single-rotor template.
            Do(Action::NewFromTemplate(4)),
            Edit(|a| {
                use flexloads_core::rotor::RotorMount;
                a.project.name = "Tandem (user layout)".into();
                a.project.rotor.rotors = vec![RotorMount { name: "Front rotor".into(), x: -5.5, ..Default::default() }, RotorMount { name: "Rear rotor".into(), x: 5.5, clockwise: true, ..Default::default() }];
                for m in &mut a.project.mass_cases {
                    m.gross_mass *= 2.0;
                    m.cg_x = -0.6;
                }
                let mass_case = a.project.mass_cases[0].name.clone();
                a.project.custom_cases.push(flexloads_core::model::UserCase { name: "Pull-up at 40 m/s".into(), mass_case, altitude: 1000.0, speed: 40.0, nz: 1.8, ..Default::default() });
                a.touch();
            }),
            Do(Action::Run),
            Do(Action::WorstCase),
            Do(Action::View(ViewPreset::Iso)),
            Do(Action::Select(Node::CustomCases)),
            Ribbon(RibbonTab::Model),
            Shot("28_tandem_user_cases"),
            Do(Action::Show(CenterTab::Airframe)),
            Do(Action::Select(Node::Layout)),
            Shot("29_tandem_layout"),
            // A cranked wing with a forward-swept outer panel, entered as a station table.
            Edit(|a| a.dirty = false),
            Do(Action::NewFromTemplate(1)),
            Edit(|a| {
                use flexloads_core::model::PlanformStation;
                let w = &mut a.project.wing;
                a.project.name = "Cranked wing (user planform)".into();
                w.planform_table = true;
                w.stations = vec![
                    PlanformStation { eta: 0.0, chord: 1.9, x_le: 0.0, twist_deg: 2.0 },
                    PlanformStation { eta: 0.35, chord: 1.5, x_le: 0.45, twist_deg: 1.0 },
                    PlanformStation { eta: 1.0, chord: 0.8, x_le: 0.15, twist_deg: -1.5 },
                ];
                a.touch();
            }),
            Do(Action::Run),
            Do(Action::WorstCase),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::View(ViewPreset::Top)),
            Do(Action::Select(Node::Wing)),
            Shot("30_cranked_wing"),
            Do(Action::Select(Node::Project)),
            Shot("31_project_vehicle_type"),
            Do(Action::CheckUpdates),
            Shot("27_update_dialog"),
            Quit,
        ];
        let _ = std::fs::create_dir_all(&dir);
        Script { dir, steps, index: 0, wait: 12, pending: None, shots: 0 }
    }
}

impl App {
    pub fn run_script(&mut self, ctx: &egui::Context) {
        let Some(mut script) = self.script.take() else { return };
        ctx.request_repaint();

        // A screenshot requested on an earlier frame arrives as an input event.
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let (Some(name), Some(image)) = (script.pending, image) {
            let path = script.dir.join(format!("{}.png", name));
            match write_png(&path, &image) {
                Ok(()) => script.shots += 1,
                Err(e) => self.log(Severity::Error, format!("Self-check: cannot write {}: {}", path.display(), e)),
            }
            script.pending = None;
        }

        let busy = script.pending.is_some() || self.job.is_some() || !self.actions.is_empty();
        if script.wait > 0 {
            script.wait -= 1;
        } else if !busy {
            if let Some(step) = script.steps.get(script.index) {
                script.index += 1;
                match step {
                    Step::Do(a) => {
                        self.act(a.clone());
                        script.wait = 3;
                    }
                    Step::Edit(f) => {
                        f(self);
                        script.wait = 3;
                    }
                    Step::Ribbon(t) => self.ribbon_tab = *t,
                    Step::Shot(name) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                        script.pending = Some(name);
                    }
                    Step::Quit => {
                        let errors = self.log.iter().filter(|l| l.text.starts_with("Self-check")).count();
                        let summary = format!("screenshots={} errors={}\n", script.shots, errors);
                        let _ = std::fs::write(script.dir.join("selfcheck.txt"), summary);
                        self.dirty = false;
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                }
            }
        }
        self.script = Some(script);
    }
}

/// Minimal PNG writer (8-bit RGB, uncompressed deflate blocks), so screenshots need no image library.
fn write_png(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = image.size;
    let mut raw = Vec::with_capacity(h * (1 + 3 * w));
    for row in image.pixels.chunks(w) {
        raw.push(0); // filter type: none
        for p in row {
            raw.extend_from_slice(&[p.r(), p.g(), p.b()]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let crc = |data: &[u8]| !data.iter().fold(!0u32, |c, &x| table[((c ^ x as u32) & 0xff) as usize] ^ (c >> 8));
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, out)
}
