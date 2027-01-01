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
    /// A line of explanation drawn over the window (walkthrough frames). Empty clears it.
    Caption(&'static str),
    /// A full-window title card with the logo. Cleared by the next caption.
    Card(&'static str, &'static str),
    Quit,
}

pub struct Script {
    dir: PathBuf,
    steps: Vec<Step>,
    index: usize,
    wait: u32,
    pending: Option<&'static str>,
    pub shots: usize,
    caption: &'static str,
    card: Option<(&'static str, &'static str)>,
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
            Do(Action::Show(CenterTab::Gust)),
            Shot("07b_gust"),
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
            Do(Action::LearnTopic(crate::learn::GUIDE_TOPIC)),
            Ribbon(RibbonTab::Learn),
            Shot("32_learn_user_guide"),
            Do(Action::LearnTopic(crate::learn::GUIDE_TOPIC + 2)),
            Shot("33_learn_rotor_theory"),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::CheckUpdates),
            Shot("27_update_dialog"),
            Quit,
        ];
        let _ = std::fs::create_dir_all(&dir);
        Script { dir, steps, index: 0, wait: 12, pending: None, shots: 0, caption: "", card: None }
    }

    /// The frames of the worked-examples video (`FlexLoads.exe --walkthrough <dir>`): each of the
    /// three examples is opened, shown, run and read, with a caption on every frame.
    pub fn walkthrough(dir: PathBuf) -> Script {
        use Step::*;
        let steps = vec![
            Card("FlexLoads worked examples", "Three real vehicles, modelled from published data and run through the whole envelope"),
            Shot("f01_card"),
            Card("1. Regional turboprop", "ATR 72-600 class wing: span 27.05 m, area 61 m2, 23,000 kg"),
            Shot("f02_card"),
            Do(Action::NewFromTemplate(flexloads_core::model::FIRST_EXAMPLE)),
            Ribbon(RibbonTab::Model),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::Select(Node::Wing)),
            Do(Action::View(ViewPreset::Top)),
            Caption("Home > New > Worked example. The planform reproduces the published span and wing area."),
            Shot("f03"),
            Do(Action::Select(Node::Structure)),
            Do(Action::View(ViewPreset::Iso)),
            Caption("The wing box is an estimate: published data does not include skin gauges, so the covers were sized here."),
            Shot("f04"),
            Do(Action::Select(Node::Masses)),
            Caption("Five mass cases from the published weights, with engines and fuel on the wing."),
            Shot("f05"),
            Do(Action::Run),
            Ribbon(RibbonTab::Results),
            Do(Action::WorstCase),
            Do(Action::ShowBottom(BottomTab::Cases)),
            Caption("Run (F5): 410 load cases in under a second. The worst is a gust at cruise speed with empty tanks."),
            Shot("f06"),
            Do(Action::SetContour(Contour::Margin)),
            Caption("Margin of safety on the deformed wing: lowest +0.12, cover compression at the root."),
            Shot("f07"),
            Do(Action::Show(CenterTab::Vn)),
            Caption("The V-n diagram: manoeuvre and gust envelopes with every solved case on it."),
            Shot("f08"),
            Do(Action::Show(CenterTab::Spanwise)),
            Do(Action::ShowBottom(BottomTab::Findings)),
            Caption("Shear, bending and torque along the span for the critical case, with the findings below."),
            Shot("f09"),
            Do(Action::Show(CenterTab::Envelope)),
            Caption("The loads envelope: the largest and smallest value at every station over all cases."),
            Shot("f10"),
            Do(Action::Show(CenterTab::Stability)),
            Ribbon(RibbonTab::Analysis),
            Caption("Flutter at 1.59 x VD; divergence and aileron reversal are further out still."),
            Shot("f11"),
            Card("2. Light helicopter", "Bo 105 class hingeless rotor: radius 4.91 m, four blades, 2,500 kg"),
            Shot("f12_card"),
            Do(Action::NewFromTemplate(flexloads_core::model::FIRST_EXAMPLE + 1)),
            Ribbon(RibbonTab::Model),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::Select(Node::Blade)),
            Do(Action::View(ViewPreset::Iso)),
            Caption("Radius, chord, twist and tip speed come from NASA reports. Pre-cone holds the blades 2.5 degrees up."),
            Shot("f13"),
            Do(Action::Select(Node::BladeStructure)),
            Caption("Blade mass follows from the published Lock number, stiffness from the first flap frequency, 1.12 per rev."),
            Shot("f14"),
            Do(Action::Run),
            Ribbon(RibbonTab::Results),
            Do(Action::WorstCase),
            Do(Action::ShowBottom(BottomTab::Cases)),
            Caption("52 cases. The critical one is -1 g at 131 kt: lowest blade margin +0.07 at the root."),
            Shot("f15"),
            Do(Action::Show(CenterTab::RotorPerf)),
            Caption("Hover at 2,500 kg: 390 kW, collective 14 degrees, figure of merit 0.72."),
            Shot("f16"),
            Do(Action::Show(CenterTab::BladeLoads)),
            Do(Action::ShowBottom(BottomTab::Findings)),
            Caption("Flap bending along the blade and round the azimuth. 12 cases are rotor-limited: the blades stall first."),
            Shot("f17"),
            Do(Action::Show(CenterTab::FanPlot)),
            Caption("Fan plot: the second flap mode sits at 2.92 per rev, close to the 3 per rev harmonic."),
            Shot("f18"),
            Do(Action::Show(CenterTab::Airframe)),
            Do(Action::Select(Node::RotorEnvelope)),
            Caption("Hub loads for the airframe, and the envelope the cases were built from."),
            Shot("f19"),
            Card("3. Heavy hexacopter", "Matrice 600 Pro class: six 21 inch propellers, 15.5 kg"),
            Shot("f20_card"),
            Do(Action::NewFromTemplate(flexloads_core::model::FIRST_EXAMPLE + 2)),
            Ribbon(RibbonTab::Model),
            Do(Action::Show(CenterTab::View3D)),
            Do(Action::Select(Node::Layout)),
            Do(Action::View(ViewPreset::Top)),
            Caption("Six fixed-pitch rotors on the published 1,133 mm wheelbase, controlled by rotor speed."),
            Shot("f21"),
            Do(Action::Run),
            Ribbon(RibbonTab::Results),
            Do(Action::WorstCase),
            Do(Action::View(ViewPreset::Iso)),
            Do(Action::ShowBottom(BottomTab::Cases)),
            Caption("61 cases, including full control input and one rotor stopped."),
            Shot("f22"),
            Do(Action::Show(CenterTab::RotorPerf)),
            Caption("Hover at 15.5 kg: 3,940 rpm and 242 W per rotor. The drive tops out at 1.77 g."),
            Shot("f23"),
            Do(Action::Show(CenterTab::FanPlot)),
            Do(Action::ShowBottom(BottomTab::Findings)),
            Caption("A fixed-pitch rotor changes speed all the time, so blade frequencies cross harmonics in the range."),
            Shot("f24"),
            Do(Action::Show(CenterTab::Airframe)),
            Do(Action::Select(Node::Arms)),
            Caption("Strength is no issue here. The arm bends at 72 Hz, close to once per rev in hover: the finding to act on."),
            Shot("f25"),
            Do(Action::LearnTopic(crate::learn::EXAMPLES_TOPIC)),
            Ribbon(RibbonTab::Learn),
            Caption("Every input, its source and every result is written up under Learn > Worked examples."),
            Shot("f26"),
            Card("FlexLoads", "Independent engineering models for preliminary design. Not manufacturer data."),
            Shot("f27_card"),
            Quit,
        ];
        let _ = std::fs::create_dir_all(&dir);
        Script { dir, steps, index: 0, wait: 12, pending: None, shots: 0, caption: "", card: None }
    }

    /// Draws the caption or the title card over everything else in the window.
    fn overlay(&self, ctx: &egui::Context) {
        use egui::{vec2, Align2, Color32, FontId};
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("walkthrough_overlay")));
        if let Some((title, sub)) = self.card {
            painter.rect_filled(screen, 0.0, Color32::BLACK);
            let c = screen.center();
            let logo = crate::winicon::texture(ctx);
            let r = egui::Rect::from_center_size(c - vec2(0.0, 130.0), egui::Vec2::splat(170.0));
            painter.image(logo.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            painter.text(c + vec2(0.0, 20.0), Align2::CENTER_CENTER, title, crate::theme::bold(42.0), Color32::WHITE);
            painter.text(c + vec2(0.0, 78.0), Align2::CENTER_CENTER, sub, FontId::proportional(21.0), Color32::from_rgb(150, 170, 196));
        } else if !self.caption.is_empty() {
            let galley = painter.layout_no_wrap(self.caption.to_string(), FontId::proportional(20.0), Color32::WHITE);
            let size = galley.size();
            let r = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 60.0), size + vec2(44.0, 24.0));
            painter.rect_filled(r, 8.0, Color32::from_rgba_unmultiplied(0, 0, 0, 240));
            painter.rect_stroke(r, 8.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(34, 211, 238)));
            painter.galley(r.center() - size / 2.0, galley, Color32::WHITE);
        }
    }
}

impl App {
    pub fn run_script(&mut self, ctx: &egui::Context) {
        let Some(mut script) = self.script.take() else { return };
        ctx.request_repaint();
        script.overlay(ctx);

        // A screenshot requested on an earlier frame arrives as an input event.
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let (Some(name), Some(image)) = (script.pending, image) {
            let path = script.dir.join(format!("{}.png", name));
            match crate::png::write_png(&path, &image) {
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
                    Step::Caption(text) => {
                        script.caption = *text;
                        script.card = None;
                        script.wait = 3;
                    }
                    Step::Card(title, sub) => {
                        script.card = Some((*title, *sub));
                        script.wait = 3;
                    }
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
