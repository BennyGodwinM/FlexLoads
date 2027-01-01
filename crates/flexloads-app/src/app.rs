//! Application state, the command layer and the frame layout (ribbon, panels, dialogs).
//!
//! Every button, shortcut and tutorial step funnels through one [`Action`] enum, so the same
//! command can be triggered from the ribbon, the keyboard or the guided tutorials.

use crate::theme::{self, icon, Theme};
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, RichText, Rounding, Sense, Stroke, Vec2};
use flexloads_core::envelope::{self, AnalysisResults, Severity};
use flexloads_core::model::{self, Project};
use flexloads_core::validation::TestResult;
use flexloads_core::{export, validation};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RibbonTab {
    Home,
    Model,
    Analysis,
    Results,
    Interfaces,
    View,
    Learn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Node {
    Project,
    Wing,
    Structure,
    Fuel,
    Masses,
    Aileron,
    Tail,
    Criteria,
    MassCases,
    Mission,
    Settings,
    Connectors,
    // rotorcraft
    Rotor,
    Blade,
    BladeStructure,
    Layout,
    Arms,
    RotorEnvelope,
    /// The user's own load cases (both vehicle types).
    CustomCases,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CenterTab {
    View3D,
    Vn,
    Spanwise,
    Envelope,
    Stability,
    Gust,
    Margins,
    Mission,
    Learn,
    // rotorcraft
    RotorPerf,
    BladeLoads,
    FanPlot,
    Airframe,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BottomTab {
    Messages,
    Findings,
    Cases,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contour {
    None,
    Deflection,
    Twist,
    Lift,
    Shear,
    Bending,
    Torque,
    Margin,
    Mode,
}

impl Contour {
    pub const ALL: [Contour; 9] =
        [Contour::None, Contour::Deflection, Contour::Twist, Contour::Lift, Contour::Shear, Contour::Bending, Contour::Torque, Contour::Margin, Contour::Mode];
    pub fn label(self) -> &'static str {
        match self {
            Contour::None => "None (shaded)",
            Contour::Deflection => "Deflection [m]",
            Contour::Twist => "Elastic twist [deg]",
            Contour::Lift => "Section lift coefficient",
            Contour::Shear => "Shear force [kN]",
            Contour::Bending => "Bending moment [kN m]",
            Contour::Torque => "Torque [kN m]",
            Contour::Margin => "Margin of safety",
            Contour::Mode => "Normal mode shape",
        }
    }
    /// Contours that apply to rotor blades.
    pub const ROTOR: [Contour; 5] = [Contour::None, Contour::Bending, Contour::Shear, Contour::Lift, Contour::Margin];
    pub fn rotor_label(self) -> &'static str {
        match self {
            Contour::Bending => "Flap bending, peak [N m]",
            Contour::Shear => "Peak strain [microstrain]",
            Contour::Lift => "Mean lift [N/m]",
            other => other.label(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ViewPreset {
    Iso,
    Top,
    Front,
    Side,
    Fit,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    NewDialog,
    NewFromTemplate(usize),
    Open,
    Save,
    SaveAs,
    Run,
    Stop,
    Report,
    ToggleTheme,
    Select(Node),
    Show(CenterTab),
    ShowBottom(BottomTab),
    ExportJson,
    ExportCsv,
    ExportNastran,
    ExportConnector(usize),
    ImportStations,
    RunValidation,
    ValidateModel,
    View(ViewPreset),
    SetContour(Contour),
    StepCritical(i32),
    WorstCase,
    SelectCase(usize),
    About,
    LearnTopic(usize),
    StartTutorial(usize),
    SetStringerPitch(f64),
    CheckUpdates,
    Exit,
}

pub struct ViewState {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: Vec2,
    pub contour: Contour,
    pub deform: bool,
    pub deform_scale: f32,
    pub ghost: bool,
    pub arrows: bool,
    pub edges: bool,
    pub animate: bool,
    pub mode_index: usize,
    pub fit: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        ViewState {
            yaw: -0.65,
            pitch: 0.42,
            zoom: 1.0,
            pan: Vec2::ZERO,
            contour: Contour::None,
            deform: true,
            deform_scale: 1.0,
            ghost: true,
            arrows: false,
            edges: true,
            animate: false,
            mode_index: 0,
            fit: true,
        }
    }
}

pub enum JobMsg {
    Progress(f64, String),
    Done(Box<Result<AnalysisResults, String>>),
}

pub struct Job {
    pub rx: Receiver<JobMsg>,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, PartialEq)]
pub enum Pending {
    New(usize),
    Open,
    Exit,
}

pub struct LogLine {
    pub time: f32,
    pub severity: Severity,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Id,
    Altitude,
    Veas,
    Nz,
    RootShear,
    RootBending,
    RootTorque,
    TipDeflection,
    Margin,
}

pub struct App {
    pub th: Theme,
    #[allow(dead_code)]
    pub has_icons: bool,
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub results: Option<Arc<AnalysisResults>>,
    pub stale: bool,
    pub job: Option<Job>,
    pub progress: f32,
    pub status: String,
    pub log: Vec<LogLine>,
    pub started: Instant,
    pub actions: Vec<Action>,
    // navigation
    pub ribbon_tab: RibbonTab,
    pub node: Node,
    pub center: CenterTab,
    pub bottom: BottomTab,
    pub current_case: Option<usize>,
    /// Selection the V-n and stability pages last followed.
    pub followed_case: Option<usize>,
    pub view: ViewState,
    pub update: crate::update::UpdateState,
    // page state
    pub vn_index: usize,
    pub stab_index: usize,
    pub gust_index: usize,
    pub station: usize,
    pub case_filter: String,
    pub critical_only: bool,
    pub sort_key: SortKey,
    pub sort_desc: bool,
    pub case_order: Vec<usize>,
    pub case_order_dirty: bool,
    // dialogs
    pub show_new: bool,
    pub show_about: bool,
    pub pending: Option<Pending>,
    pub allow_close: bool,
    pub connector_index: usize,
    // training
    pub learn_topic: usize,
    pub tutorial: Option<(usize, usize)>,
    pub validation: Option<Vec<TestResult>>,
    /// Scripted UI smoke test (`--selfcheck`), see `selfcheck.rs`.
    pub script: Option<crate::selfcheck::Script>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let has_icons = theme::install_fonts(&cc.egui_ctx);
        let th = Theme::new(crate::settings::Settings::load().dark);
        th.apply(&cc.egui_ctx);
        let mut app = App {
            th,
            has_icons,
            project: model::regional_transport(),
            path: None,
            dirty: false,
            results: None,
            stale: false,
            job: None,
            progress: 0.0,
            status: "Ready".into(),
            log: Vec::new(),
            started: Instant::now(),
            actions: Vec::new(),
            ribbon_tab: RibbonTab::Home,
            node: Node::Wing,
            center: CenterTab::View3D,
            bottom: BottomTab::Messages,
            current_case: None,
            followed_case: None,
            view: ViewState::default(),
            update: crate::update::UpdateState::default(),
            vn_index: 0,
            stab_index: 0,
            gust_index: 0,
            station: 0,
            case_filter: String::new(),
            critical_only: false,
            sort_key: SortKey::Id,
            sort_desc: false,
            case_order: Vec::new(),
            case_order_dirty: true,
            show_new: false,
            show_about: false,
            pending: None,
            allow_close: false,
            connector_index: 0,
            learn_topic: 0,
            tutorial: None,
            validation: None,
            script: None,
        };
        app.log(Severity::Info, format!("FlexLoads {} started. Example project 'Regional transport' loaded - press F5 or Run Envelope to analyse it.", flexloads_core::VERSION));
        if !has_icons {
            app.log(Severity::Warning, "Icon font 'Segoe MDL2 Assets' was not found; toolbar icons are unavailable.".into());
        }
        app
    }

    pub fn log(&mut self, severity: Severity, text: String) {
        self.status = text.lines().next().unwrap_or("").to_string();
        self.log.push(LogLine { time: self.started.elapsed().as_secs_f32(), severity, text });
    }

    pub fn act(&mut self, a: Action) {
        self.actions.push(a);
    }

    /// Call after any edit of the model: results become out of date.
    pub fn touch(&mut self) {
        self.dirty = true;
        if self.results.is_some() {
            self.stale = true;
        }
    }

    pub fn current(&self) -> Option<(Arc<AnalysisResults>, usize)> {
        let res = self.results.clone()?;
        let id = self.current_case?;
        if res.case(id).is_some() {
            Some((res, id))
        } else {
            None
        }
    }

    fn set_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.project = p;
        self.path = path;
        self.dirty = false;
        self.results = None;
        self.stale = false;
        self.current_case = None;
        self.case_order_dirty = true;
        self.vn_index = 0;
        self.stab_index = 0;
        self.gust_index = 0;
        self.station = 0;
        self.view.fit = true;
        self.view.contour = Contour::None;
        self.node = if self.is_rotor() { Node::Blade } else { Node::Wing };
        if self.center != CenterTab::Learn {
            self.center = CenterTab::View3D;
        }
    }

    pub fn is_rotor(&self) -> bool {
        self.project.kind != model::VehicleKind::FixedWing
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        if self.job.is_some() {
            return;
        }
        let errors = self.project.validate();
        if !errors.is_empty() {
            self.log(Severity::Error, format!("The model cannot be analysed:\n - {}", errors.join("\n - ")));
            self.bottom = BottomTab::Messages;
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (project, cancel2, ctx2) = (self.project.clone(), cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx3 = ctx2.clone();
            let progress = move |f: f64, m: &str| {
                let _ = tx2.send(JobMsg::Progress(f, m.to_string()));
                ctx3.request_repaint();
            };
            let r = envelope::run(&project, &progress, &cancel2, true);
            let _ = tx.send(JobMsg::Done(Box::new(r)));
            ctx2.request_repaint();
        });
        self.job = Some(Job { rx, cancel });
        self.progress = 0.0;
        self.log(Severity::Info, "Analysis started: full flight envelope with aeroelastic stability sweeps.".into());
    }

    fn poll_job(&mut self) {
        let mut finished: Option<Result<AnalysisResults, String>> = None;
        if let Some(job) = &self.job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    JobMsg::Progress(f, m) => {
                        self.progress = self.progress.max(f as f32);
                        self.status = m;
                    }
                    JobMsg::Done(r) => finished = Some(*r),
                }
            }
        }
        if let Some(r) = finished {
            self.job = None;
            self.progress = 0.0;
            match r {
                Ok(res) if res.rotor.is_some() => {
                    let rotor = res.rotor.as_ref().unwrap();
                    let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
                    let warnings = res.issues.iter().filter(|i| i.severity == Severity::Warning).count();
                    let msg = format!("Analysis complete: {} rotor load cases in {:.2} s. {} error(s), {} warning(s) - see Findings.", rotor.cases.len(), res.elapsed_seconds, errors, warnings);
                    let worst = rotor.cases.iter().filter(|c| !c.limited && c.min_margin.is_finite()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap());
                    self.current_case = worst.map(|c| c.id);
                    self.station = worst.map(|c| c.min_margin_node).unwrap_or(0);
                    self.results = Some(Arc::new(res));
                    self.stale = false;
                    self.case_order_dirty = true;
                    self.bottom = BottomTab::Findings;
                    if self.view.contour == Contour::None {
                        self.view.contour = Contour::Bending;
                    }
                    self.log(if errors > 0 { Severity::Error } else if warnings > 0 { Severity::Warning } else { Severity::Ok }, msg);
                }
                Ok(res) => {
                    let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
                    let warnings = res.issues.iter().filter(|i| i.severity == Severity::Warning).count();
                    let msg = format!(
                        "Analysis complete: {} load cases and {} stability sweeps in {:.2} s. {} error(s), {} warning(s) - see Findings.",
                        res.cases.len(),
                        res.stability.len(),
                        res.elapsed_seconds,
                        errors,
                        warnings
                    );
                    // Start on the governing case so the first picture is the interesting one.
                    self.current_case = res
                        .cases
                        .iter()
                        .filter(|c| !c.stall_limited && !c.min_margin.is_nan())
                        .min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap())
                        .or_else(|| res.cases.iter().filter(|c| !c.stall_limited).max_by(|a, b| a.bending[0].partial_cmp(&b.bending[0]).unwrap()))
                        .map(|c| c.case.id);
                    self.station = 0;
                    self.results = Some(Arc::new(res));
                    self.stale = false;
                    self.case_order_dirty = true;
                    self.bottom = BottomTab::Findings;
                    if self.view.contour == Contour::None {
                        self.view.contour = Contour::Bending;
                    }
                    self.log(if errors > 0 { Severity::Error } else if warnings > 0 { Severity::Warning } else { Severity::Ok }, msg);
                }
                Err(e) => self.log(Severity::Error, e),
            }
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        match self.project.save(&path) {
            Ok(()) => {
                self.log(Severity::Ok, format!("Saved {}", path.display()));
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.log(Severity::Error, e),
        }
    }

    fn save(&mut self, force_dialog: bool) -> bool {
        let path = if force_dialog || self.path.is_none() {
            rfd::FileDialog::new()
                .add_filter("FlexLoads project", &["json"])
                .set_file_name(format!("{}.flexloads.json", self.project.name.to_lowercase().replace(' ', "_")))
                .save_file()
        } else {
            self.path.clone()
        };
        match path {
            Some(p) => {
                self.save_to(p);
                !self.dirty
            }
            None => false,
        }
    }

    fn open(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("FlexLoads project", &["json"]).pick_file() {
            self.open_path(path);
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        match Project::load(&path) {
            Ok(p) => {
                self.log(Severity::Ok, format!("Opened {}", path.display()));
                self.set_project(p, Some(path));
            }
            Err(e) => self.log(Severity::Error, e),
        }
    }

    fn need_results(&mut self) -> Option<Arc<AnalysisResults>> {
        if self.results.is_none() {
            self.log(Severity::Warning, "No results yet: run the envelope first (F5).".into());
        } else if self.stale {
            self.log(Severity::Warning, "Note: the model changed after the last run, so the exported results describe the previous model.".into());
        }
        self.results.clone()
    }

    fn open_in_shell(path: &std::path::Path) {
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).spawn();
    }

    fn perform(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::NewDialog => self.show_new = true,
            Action::NewFromTemplate(i) => {
                if self.dirty {
                    self.pending = Some(Pending::New(i));
                } else {
                    self.set_project(model::template(i), None);
                    self.show_new = false;
                    self.log(Severity::Info, format!("New project from template '{}'.", model::TEMPLATE_NAMES.get(i).copied().unwrap_or("example")));
                }
            }
            Action::Open => {
                if self.dirty {
                    self.pending = Some(Pending::Open);
                } else {
                    self.open();
                }
            }
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
            }
            Action::Run => self.start_run(ctx),
            Action::Stop => {
                if let Some(job) = &self.job {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.status = "Stopping...".into();
                }
            }
            Action::Report => {
                if let Some(res) = self.need_results() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("HTML report", &["html"]).set_file_name("flexloads_report.html").save_file() {
                        match std::fs::write(&path, export::html_report(&res)) {
                            Ok(()) => {
                                self.log(Severity::Ok, format!("Report written to {}", path.display()));
                                Self::open_in_shell(&path);
                            }
                            Err(e) => self.log(Severity::Error, format!("Cannot write report: {}", e)),
                        }
                    }
                }
            }
            Action::ToggleTheme => {
                self.th = Theme::new(!self.th.dark);
                self.th.apply(ctx);
                if self.script.is_none() {
                    let mut s = crate::settings::Settings::load();
                    s.dark = self.th.dark;
                    s.save();
                }
            }
            Action::Select(n) => {
                self.node = n;
            }
            Action::Show(t) => self.center = t,
            Action::ShowBottom(t) => self.bottom = t,
            Action::ExportJson => {
                if let Some(res) = self.need_results() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("FlexLoads neutral loads", &["json"]).set_file_name("loads.json").save_file() {
                        match export::export_json(&res, &path) {
                            Ok(()) => self.log(Severity::Ok, format!("Neutral JSON loads written to {}", path.display())),
                            Err(e) => self.log(Severity::Error, e),
                        }
                    }
                }
            }
            Action::ExportCsv => {
                if let Some(res) = self.need_results() {
                    if let Some(dir) = rfd::FileDialog::new().set_title("Folder for the CSV tables").pick_folder() {
                        match export::export_csv(&res, &dir, model::UnitSystem::SI) {
                            Ok(s) => self.log(Severity::Ok, format!("{} CSV tables written to {}", s.files.len(), dir.display())),
                            Err(e) => self.log(Severity::Error, e),
                        }
                    }
                }
            }
            Action::ExportNastran => {
                if let Some(res) = self.need_results() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("NASTRAN bulk data", &["bdf", "dat"]).set_file_name("loads.bdf").save_file() {
                        let ids = export::critical_case_ids(&res);
                        match export::export_nastran(&res, &path, &ids) {
                            Ok(()) => self.log(Severity::Ok, format!("NASTRAN deck with {} critical subcases written to {}", ids.len(), path.display())),
                            Err(e) => self.log(Severity::Error, e),
                        }
                    }
                }
            }
            Action::ExportConnector(i) => self.export_connector(i),
            Action::ImportStations => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Station table", &["csv", "txt"]).pick_file() {
                    match export::import_station_csv(&path) {
                        Ok(st) => {
                            self.log(Severity::Ok, format!("Imported {} stations from {}; wing structure now uses the station table.", st.len(), path.display()));
                            self.project.structure.stations = st;
                            self.project.structure.mode = model::StructureMode::StationTable;
                            self.node = Node::Structure;
                            self.touch();
                        }
                        Err(e) => self.log(Severity::Error, e),
                    }
                }
            }
            Action::RunValidation => {
                let results = validation::run();
                let pass = results.iter().filter(|t| t.pass).count();
                self.log(if pass == results.len() { Severity::Ok } else { Severity::Error }, format!("Validation suite: {} of {} checks passed.", pass, results.len()));
                self.validation = Some(results);
                self.center = CenterTab::Learn;
                self.learn_topic = crate::learn::VALIDATION_TOPIC;
                self.tutorial = None;
            }
            Action::ValidateModel => {
                let errors = self.project.validate();
                if errors.is_empty() {
                    self.log(Severity::Ok, "Model check passed: the inputs are consistent and ready to run.".into());
                } else {
                    self.log(Severity::Error, format!("Model check found {} problem(s):\n - {}", errors.len(), errors.join("\n - ")));
                }
                self.bottom = BottomTab::Messages;
            }
            Action::View(p) => {
                let v = &mut self.view;
                match p {
                    ViewPreset::Iso => {
                        v.yaw = -0.65;
                        v.pitch = 0.42;
                    }
                    ViewPreset::Top => {
                        v.yaw = 0.0;
                        v.pitch = std::f32::consts::FRAC_PI_2;
                    }
                    ViewPreset::Front => {
                        v.yaw = -std::f32::consts::FRAC_PI_2;
                        v.pitch = 0.0;
                    }
                    ViewPreset::Side => {
                        v.yaw = 0.0;
                        v.pitch = 0.0;
                    }
                    ViewPreset::Fit => {}
                }
                v.fit = true;
                self.center = CenterTab::View3D;
            }
            Action::SetContour(c) => {
                self.view.contour = c;
                self.center = CenterTab::View3D;
            }
            Action::StepCritical(step) => {
                if let Some(res) = self.results.clone() {
                    let ids = export::critical_case_ids(&res);
                    if !ids.is_empty() {
                        let pos = self.current_case.and_then(|c| ids.iter().position(|&i| i == c));
                        let next = match pos {
                            Some(p) => (p as i32 + step).rem_euclid(ids.len() as i32) as usize,
                            None => 0,
                        };
                        self.current_case = Some(ids[next]);
                    }
                }
            }
            Action::WorstCase => {
                if let Some(res) = self.results.clone() {
                    if let Some(r) = &res.rotor {
                        if let Some(c) = r.cases.iter().filter(|c| !c.limited && c.min_margin.is_finite()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap()) {
                            self.current_case = Some(c.id);
                            self.station = c.min_margin_node;
                        }
                    }
                    if let Some(c) = res.cases.iter().filter(|c| !c.stall_limited && !c.min_margin.is_nan()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap()) {
                        self.current_case = Some(c.case.id);
                        self.station = c.min_margin_node;
                    }
                }
            }
            Action::SelectCase(id) => self.current_case = Some(id),
            Action::About => self.show_about = true,
            Action::CheckUpdates => {
                self.update.show = true;
                if self.update.status == crate::update::UpdateStatus::Idle && self.script.is_none() {
                    self.update.start_check(ctx);
                }
            }
            Action::LearnTopic(i) => {
                self.learn_topic = i;
                self.tutorial = None;
                self.center = CenterTab::Learn;
            }
            Action::StartTutorial(i) => {
                // The coach panel floats above the workbench, so the current page stays visible.
                self.tutorial = Some((i, 0));
            }
            Action::SetStringerPitch(v) => {
                self.project.structure.stringer_pitch = v;
                self.node = Node::Structure;
                self.touch();
                self.log(Severity::Info, format!("Stringer pitch set to {:.0} mm.", v * 1000.0));
            }
            Action::Exit => {
                if self.dirty {
                    self.pending = Some(Pending::Exit);
                } else {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn export_connector(&mut self, i: usize) {
        let Some(profile) = self.project.connectors.get(i).cloned() else { return };
        let Some(res) = self.need_results() else { return };
        let dir = if profile.exchange_folder.trim().is_empty() {
            match rfd::FileDialog::new().set_title(format!("Exchange folder for {}", profile.name)).pick_folder() {
                Some(d) => d,
                None => return,
            }
        } else {
            PathBuf::from(profile.exchange_folder.trim())
        };
        match export::export_connector(&res, &profile, &dir) {
            Ok(summary) => {
                self.log(Severity::Ok, format!("{}: {} file(s) written to {} ({:?}).", profile.name, summary.files.len(), dir.display(), profile.format));
                if !profile.format_verified {
                    self.log(
                        Severity::Warning,
                        format!("{}: this connector's file layout has not been verified against the real tool. It contains FlexLoads' neutral schema.", profile.name),
                    );
                }
                match export::launch_connector(&profile, &summary, &dir) {
                    Ok(m) if !m.is_empty() => self.log(Severity::Info, m),
                    Err(e) => self.log(Severity::Error, e),
                    _ => {}
                }
            }
            Err(e) => self.log(Severity::Error, e),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::CTRL | Modifiers::SHIFT, Key::S) {
            self.act(Action::SaveAs);
        }
        if hit(Modifiers::CTRL, Key::S) {
            self.act(Action::Save);
        }
        if hit(Modifiers::CTRL, Key::O) {
            self.act(Action::Open);
        }
        if hit(Modifiers::CTRL, Key::N) {
            self.act(Action::NewDialog);
        }
        if hit(Modifiers::NONE, Key::F5) {
            self.act(Action::Run);
        }
        if hit(Modifiers::NONE, Key::F1) {
            self.act(Action::LearnTopic(0));
        }
        if hit(Modifiers::NONE, Key::F6) {
            self.act(Action::StepCritical(1));
        }
        if self.job.is_some() && hit(Modifiers::NONE, Key::Escape) {
            self.act(Action::Stop);
        }
    }

    fn ribbon(&mut self, ctx: &egui::Context) {
        let th = self.th;
        // Tab strip
        egui::TopBottomPanel::top("ribbon_tabs").exact_height(30.0).frame(egui::Frame::none().fill(th.title_bar)).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(26.0, 30.0), Sense::hover());
                let logo = crate::winicon::texture(ctx);
                ui.painter().image(logo.id(), egui::Rect::from_center_size(r.center(), Vec2::splat(22.0)), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                let tabs = [
                    (RibbonTab::Home, "Home"),
                    (RibbonTab::Model, "Model"),
                    (RibbonTab::Analysis, "Analysis"),
                    (RibbonTab::Results, "Results"),
                    (RibbonTab::Interfaces, "Interfaces"),
                    (RibbonTab::View, "View"),
                    (RibbonTab::Learn, "Learn"),
                ];
                for (tab, name) in tabs {
                    let w = ui.painter().layout_no_wrap(name.to_owned(), FontId::proportional(13.5), th.text).size().x + 26.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                    let active = self.ribbon_tab == tab;
                    if active {
                        ui.painter().rect_filled(rect.shrink2(Vec2::new(0.0, 0.0)).with_min_y(rect.min.y + 3.0), Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 }, th.panel);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect.with_min_y(rect.min.y + 3.0), Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 }, th.title_text.gamma_multiply(0.14));
                    }
                    ui.painter().text(rect.center() + Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, name, FontId::proportional(13.5), if active { th.accent } else { th.title_text });
                    if resp.clicked() {
                        self.ribbon_tab = tab;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(12.0);
                    let file = self.path.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "unsaved".into());
                    ui.label(RichText::new(format!("{}{}   -   {}", self.project.name, if self.dirty { " *" } else { "" }, file)).color(th.title_text.gamma_multiply(0.85)).size(12.5));
                });
            });
        });

        // Ribbon body
        let frame = egui::Frame::none().fill(th.panel).inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 3.0, bottom: 2.0 });
        egui::TopBottomPanel::top("ribbon_body").exact_height(90.0).frame(frame).show(ctx, |ui| {
            let running = self.job.is_some();
            let has = self.results.is_some();
            // Shared by the button helper below and the few buttons drawn directly.
            let acts = std::cell::RefCell::new(Vec::<Action>::new());
            egui::ScrollArea::horizontal().id_salt("ribbon_scroll").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let b = |ui: &mut egui::Ui, glyph: &str, label: &str, tip: &str, enabled: bool, action: Action| {
                        if theme::ribbon_button(ui, &th, glyph, label, tip, enabled, false) {
                            acts.borrow_mut().push(action);
                        }
                    };
                    match self.ribbon_tab {
                        RibbonTab::Home => {
                            theme::ribbon_group(ui, &th, "Project", |ui| {
                                b(ui, icon::NEW, "New", "Start from one of the example aircraft (Ctrl+N)", !running, Action::NewDialog);
                                b(ui, icon::OPEN, "Open", "Open a .flexloads.json project (Ctrl+O)", !running, Action::Open);
                                b(ui, icon::SAVE, "Save", "Save the project (Ctrl+S)", true, Action::Save);
                                b(ui, icon::SAVE_AS, "Save As", "Save under a new name (Ctrl+Shift+S)", true, Action::SaveAs);
                            });
                            theme::ribbon_group(ui, &th, "Solve", |ui| {
                                if theme::ribbon_button(ui, &th, icon::PLAY, "Run\nEnvelope", "Solve every load case of the flight envelope and the flutter / divergence sweeps (F5)", !running, true) {
                                    acts.borrow_mut().push(Action::Run);
                                }
                                b(ui, icon::STOP, "Stop", "Cancel the running analysis (Esc)", running, Action::Stop);
                            });
                            theme::ribbon_group(ui, &th, "Review", |ui| {
                                b(ui, icon::DIAGNOSTIC, "Findings", "Structural and aeroelastic issues found in the last run", has, Action::ShowBottom(BottomTab::Findings));
                                b(ui, icon::TARGET, "Governing\nCase", "Jump to the load case with the lowest margin of safety", has, Action::WorstCase);
                                b(ui, icon::REPORT, "Report", "Write the HTML loads report and open it in the browser", has, Action::Report);
                            });
                            theme::ribbon_group(ui, &th, "Get started", |ui| {
                                b(ui, icon::LEARN, "Tutorials", "Guided, click-through tutorials", true, Action::StartTutorial(0));
                                b(ui, icon::HELP, "Help", "Getting started guide (F1)", true, Action::LearnTopic(0));
                            });
                        }
                        RibbonTab::Model if self.is_rotor() => {
                            theme::ribbon_group(ui, &th, "Rotorcraft", |ui| {
                                b(ui, icon::SETTINGS, "Rotor", "Control type, rotor speed, discretisation", true, Action::Select(Node::Rotor));
                                b(ui, icon::WING, "Blade", "Blade planform, twist and section aerodynamics", true, Action::Select(Node::Blade));
                                b(ui, icon::STRUCTURE, "Blade\nStructure", "Blade mass, stiffness and strain allowables", true, Action::Select(Node::BladeStructure));
                                b(ui, icon::VIEW3D, "Rotor\nLayout", "Number and position of the rotors", true, Action::Select(Node::Layout));
                                b(ui, icon::AILERON, "Arms", "Arm tube, motor mass and allowable (multi-rotor)", true, Action::Select(Node::Arms));
                            });
                            theme::ribbon_group(ui, &th, "Flight envelope", |ui| {
                                b(ui, icon::CRITERIA, "Envelope", "Speeds, load factors, gust, control demand", true, Action::Select(Node::RotorEnvelope));
                                b(ui, icon::TABLE, "Mass\nCases", "Gross weights", true, Action::Select(Node::MassCases));
                            });
                            theme::ribbon_group(ui, &th, "Data", |ui| {
                                b(ui, icon::VALIDATE, "Check\nModel", "Check the inputs for consistency", true, Action::ValidateModel);
                            });
                        }
                        RibbonTab::Results if self.is_rotor() => {
                            theme::ribbon_group(ui, &th, "Plots", |ui| {
                                b(ui, icon::VIEW3D, "3D View", "Rotorcraft with blade load contours", true, Action::Show(CenterTab::View3D));
                                b(ui, icon::CHART, "Rotor\nPerformance", "Thrust, power and speed sweeps", has, Action::Show(CenterTab::RotorPerf));
                                b(ui, icon::LAYERS, "Blade\nLoads", "Flap bending, strain and margins along the blade and around the azimuth", has, Action::Show(CenterTab::BladeLoads));
                                b(ui, icon::FLUTTER, "Fan\nPlot", "Blade frequencies against rotor speed and per-rev lines", has, Action::Show(CenterTab::FanPlot));
                                b(ui, icon::STRUCTURE, "Airframe", "Rotor thrust distribution and arm loads", has, Action::Show(CenterTab::Airframe));
                            });
                            theme::ribbon_group(ui, &th, "Cases", |ui| {
                                b(ui, icon::TABLE, "Case\nTable", "Sortable table of all load cases", has, Action::ShowBottom(BottomTab::Cases));
                                b(ui, icon::PREV, "Previous\nCritical", "Previous envelope-governing case", has, Action::StepCritical(-1));
                                b(ui, icon::NEXT, "Next\nCritical", "Next envelope-governing case (F6)", has, Action::StepCritical(1));
                                b(ui, icon::TARGET, "Governing\nCase", "Case with the lowest blade margin of safety", has, Action::WorstCase);
                            });
                            theme::ribbon_group(ui, &th, "Document", |ui| {
                                b(ui, icon::DIAGNOSTIC, "Findings", "Issue list", has, Action::ShowBottom(BottomTab::Findings));
                                b(ui, icon::REPORT, "Report", "HTML rotor loads report", has, Action::Report);
                            });
                        }
                        RibbonTab::Model => {
                            theme::ribbon_group(ui, &th, "Aircraft", |ui| {
                                b(ui, icon::WING, "Wing", "Planform and section aerodynamics", true, Action::Select(Node::Wing));
                                b(ui, icon::STRUCTURE, "Structure", "Wing box, material, stiffness and allowables", true, Action::Select(Node::Structure));
                                b(ui, icon::FUEL, "Fuel", "Wing tank extent", true, Action::Select(Node::Fuel));
                                b(ui, icon::MASS, "Masses", "Engines, pods and other wing-mounted masses", true, Action::Select(Node::Masses));
                                b(ui, icon::AILERON, "Aileron", "Roll control surface", true, Action::Select(Node::Aileron));
                                b(ui, icon::TAIL, "Tail", "Horizontal tail arm and fuselage dimensions", true, Action::Select(Node::Tail));
                            });
                            theme::ribbon_group(ui, &th, "Flight envelope", |ui| {
                                b(ui, icon::CRITERIA, "Criteria", "Certification basis, design speeds, gusts", true, Action::Select(Node::Criteria));
                                b(ui, icon::TABLE, "Mass\nCases", "Weights, fuel states and CG positions", true, Action::Select(Node::MassCases));
                                b(ui, icon::MISSION, "Mission", "Mission profile segments", true, Action::Select(Node::Mission));
                            });
                            theme::ribbon_group(ui, &th, "Data", |ui| {
                                b(ui, icon::IMPORT, "Import\nStations", "Read an EI / GJ / mass station table (CSV) from a structural tool", !running, Action::ImportStations);
                                b(ui, icon::VALIDATE, "Check\nModel", "Check the inputs for consistency", true, Action::ValidateModel);
                            });
                        }
                        RibbonTab::Analysis => {
                            theme::ribbon_group(ui, &th, "Solve", |ui| {
                                if theme::ribbon_button(ui, &th, icon::PLAY, "Run\nEnvelope", "Trim, loads, margins, flutter, divergence and reversal over the whole envelope (F5)", !running, true) {
                                    acts.borrow_mut().push(Action::Run);
                                }
                                b(ui, icon::STOP, "Stop", "Cancel the running analysis (Esc)", running, Action::Stop);
                            });
                            theme::ribbon_group(ui, &th, "Set-up", |ui| {
                                b(ui, icon::SETTINGS, "Solver\nSettings", "Discretisation, aerodynamic method, flutter sweep", true, Action::Select(Node::Settings));
                                b(ui, icon::CRITERIA, "Criteria", "Load factors, speeds, gust velocities, margins", true, Action::Select(Node::Criteria));
                                b(ui, icon::VALIDATE, "Check\nModel", "Check the inputs for consistency", true, Action::ValidateModel);
                            });
                            theme::ribbon_group(ui, &th, "Quality", |ui| {
                                b(ui, icon::CHECKLIST, "Validation\nSuite", "Re-run the solver benchmarks against closed-form and published results", !running, Action::RunValidation);
                            });
                        }
                        RibbonTab::Results => {
                            theme::ribbon_group(ui, &th, "Plots", |ui| {
                                b(ui, icon::VIEW3D, "3D View", "Deformed aircraft with result contours", true, Action::Show(CenterTab::View3D));
                                b(ui, icon::CHART, "V-n\nDiagram", "Manoeuvre and gust envelope with the solved cases", has, Action::Show(CenterTab::Vn));
                                b(ui, icon::LAYERS, "Spanwise\nLoads", "Lift, shear, bending and torque of the selected case", has, Action::Show(CenterTab::Spanwise));
                                b(ui, icon::ENVELOPE, "Loads\nEnvelope", "Max / min loads over all cases and bending-torque potato plot", has, Action::Show(CenterTab::Envelope));
                                b(ui, icon::FLUTTER, "Stability", "Flutter V-g / V-f, divergence and reversal boundaries", has, Action::Show(CenterTab::Stability));
                                b(ui, icon::DIAGNOSTIC, "Gust\nResponse", "The flexible aircraft flown through the design gust, against the quasi-steady gust case", has, Action::Show(CenterTab::Gust));
                                b(ui, icon::MARGIN, "Margins", "Margins of safety along the span", has, Action::Show(CenterTab::Margins));
                                b(ui, icon::MISSION, "Mission", "Loads along the mission profile", has, Action::Show(CenterTab::Mission));
                            });
                            theme::ribbon_group(ui, &th, "Cases", |ui| {
                                b(ui, icon::TABLE, "Case\nTable", "Sortable table of all load cases", has, Action::ShowBottom(BottomTab::Cases));
                                b(ui, icon::PREV, "Previous\nCritical", "Previous envelope-governing case", has, Action::StepCritical(-1));
                                b(ui, icon::NEXT, "Next\nCritical", "Next envelope-governing case (F6)", has, Action::StepCritical(1));
                                b(ui, icon::TARGET, "Governing\nCase", "Case with the lowest margin of safety", has, Action::WorstCase);
                            });
                            theme::ribbon_group(ui, &th, "Document", |ui| {
                                b(ui, icon::DIAGNOSTIC, "Findings", "Issue list", has, Action::ShowBottom(BottomTab::Findings));
                                b(ui, icon::REPORT, "Report", "HTML loads report", has, Action::Report);
                            });
                        }
                        RibbonTab::Interfaces => {
                            theme::ribbon_group(ui, &th, "Tool connectors", |ui| {
                                for (i, c) in self.project.connectors.iter().enumerate().take(6) {
                                    let tip = format!("Export for {} as {:?}{}", c.name, c.format, if c.format_verified { "" } else { " - format NOT verified against the real tool" });
                                    let label = c.name.split(' ').next().unwrap_or("Tool").to_string();
                                    if theme::ribbon_button(ui, &th, if c.format_verified { icon::EXPORT } else { icon::CONNECT }, &label, &tip, has, false) {
                                        acts.borrow_mut().push(Action::ExportConnector(i));
                                    }
                                }
                                b(ui, icon::SETTINGS, "Manage", "Edit connector profiles: format, units, exchange folder, executable", true, Action::Select(Node::Connectors));
                            });
                            theme::ribbon_group(ui, &th, "Export", |ui| {
                                b(ui, icon::CODE, "Neutral\nJSON", "Self-describing loads file (schema flexloads.loads/1)", has, Action::ExportJson);
                                b(ui, icon::TABLE, "CSV\nTables", "Cases, spanwise loads, envelope, stability and findings as CSV", has, Action::ExportCsv);
                                b(ui, icon::STRUCTURE, "NASTRAN\nDeck", "Stick model with FORCE / MOMENT / GRAV subcases for the critical cases (fixed-wing projects)", has && !self.is_rotor(), Action::ExportNastran);
                                b(ui, icon::REPORT, "Report", "HTML loads report", has, Action::Report);
                            });
                            theme::ribbon_group(ui, &th, "Import", |ui| {
                                b(ui, icon::IMPORT, "Station\nTable", "EI / GJ / mass per station from a structural tool (CSV)", !running, Action::ImportStations);
                            });
                            theme::ribbon_group(ui, &th, "Reference", |ui| {
                                b(ui, icon::BOOK, "Interface\nGuide", "File formats, schema and command-line use", true, Action::LearnTopic(crate::learn::INTERFACES_TOPIC));
                            });
                        }
                        RibbonTab::View => {
                            theme::ribbon_group(ui, &th, "Orientation", |ui| {
                                b(ui, icon::VIEW3D, "Iso", "Isometric view", true, Action::View(ViewPreset::Iso));
                                b(ui, icon::WING, "Top", "Plan view", true, Action::View(ViewPreset::Top));
                                b(ui, icon::AIRPLANE, "Front", "Front view: best for deflections", true, Action::View(ViewPreset::Front));
                                b(ui, icon::TAIL, "Side", "Side view", true, Action::View(ViewPreset::Side));
                                b(ui, icon::FIT, "Fit", "Fit the aircraft to the window (double-click in the view)", true, Action::View(ViewPreset::Fit));
                            });
                            theme::ribbon_group(ui, &th, "Display", |ui| {
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.checkbox(&mut self.view.deform, "Deformed shape");
                                    ui.checkbox(&mut self.view.ghost, "Undeformed outline");
                                    ui.checkbox(&mut self.view.edges, "Panel edges");
                                });
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.checkbox(&mut self.view.arrows, "Air-load vectors");
                                    ui.checkbox(&mut self.view.animate, "Animate");
                                    ui.add(egui::Slider::new(&mut self.view.deform_scale, 0.1..=20.0).logarithmic(true).text("scale"));
                                });
                            });
                            theme::ribbon_group(ui, &th, "Contour", |ui| {
                                ui.vertical(|ui| {
                                    ui.add_space(6.0);
                                    let rotor = self.is_rotor();
                                    let name = |c: Contour| if rotor { c.rotor_label() } else { c.label() };
                                    egui::ComboBox::from_id_salt("contour_combo").width(190.0).selected_text(name(self.view.contour)).show_ui(ui, |ui| {
                                        let list: &[Contour] = if rotor { &Contour::ROTOR } else { &Contour::ALL };
                                        for &c in list {
                                            ui.selectable_value(&mut self.view.contour, c, name(c));
                                        }
                                    });
                                    if self.view.contour == Contour::Mode && !rotor {
                                        ui.add(egui::Slider::new(&mut self.view.mode_index, 0..=self.project.settings.modes.saturating_sub(1)).text("mode").custom_formatter(|v, _| format!("{}", v as usize + 1)));
                                    }
                                });
                            });
                            theme::ribbon_group(ui, &th, "Appearance", |ui| {
                                b(ui, icon::THEME, if th.dark { "Light\nTheme" } else { "Dark\nTheme" }, "Switch between the light theme and the OLED dark theme (true black)", true, Action::ToggleTheme);
                            });
                        }
                        RibbonTab::Learn => {
                            theme::ribbon_group(ui, &th, "Guides", |ui| {
                                b(ui, icon::HELP, "Getting\nStarted", "What FlexLoads does and the five-minute workflow (F1)", true, Action::LearnTopic(0));
                                b(ui, icon::REPORT, "User\nGuide", "The full user guide, followed by the theory chapters with every equation", true, Action::LearnTopic(crate::learn::GUIDE_TOPIC));
                                b(ui, icon::BOOK, "Theory", "The aeroelastic model in brief, written for engineers new to loads", true, Action::LearnTopic(crate::learn::THEORY_TOPIC));
                                b(ui, icon::INFO, "Limits", "What the model does not cover", true, Action::LearnTopic(crate::learn::LIMITS_TOPIC));
                            });
                            theme::ribbon_group(ui, &th, "Guided tutorials", |ui| {
                                for (i, t) in crate::learn::TUTORIALS.iter().enumerate() {
                                    b(ui, icon::LEARN, t.short, t.title, true, Action::StartTutorial(i));
                                }
                            });
                            theme::ribbon_group(ui, &th, "Quality", |ui| {
                                b(ui, icon::CHECKLIST, "Validation\nSuite", "Run the benchmarks and see reference versus computed values", !running, Action::RunValidation);
                                b(ui, icon::IMPORT, "Check for\nUpdates", "Look for a newer FlexLoads release on GitHub", true, Action::CheckUpdates);
                                b(ui, icon::INFO, "About", "Version, license and method summary", true, Action::About);
                            });
                        }
                    }
                });
            });
            self.actions.extend(acts.into_inner());
        });
        egui::TopBottomPanel::top("ribbon_edge").exact_height(1.0).frame(egui::Frame::none().fill(th.border)).show(ctx, |_| {});
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let th = self.th;
        let frame = egui::Frame::none().fill(th.title_bar).inner_margin(egui::Margin::symmetric(10.0, 3.0));
        egui::TopBottomPanel::bottom("status").exact_height(26.0).frame(frame).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let c = th.title_text;
                if self.job.is_some() {
                    ui.add(egui::Spinner::new().size(14.0).color(c));
                }
                ui.label(RichText::new(&self.status).color(c).size(12.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let summary = if self.is_rotor() {
                        let r = &self.project.rotor;
                        format!("SI units   |   {} rotor(s)   {} blades   R = {:.2} m", r.rotors.len(), r.blade.n_blades, r.blade.radius)
                    } else {
                        let w = &self.project.wing;
                        format!("SI units   |   S = {:.1} m2   AR = {:.1}   b = {:.1} m", w.area(), w.aspect_ratio(), w.span)
                    };
                    ui.label(RichText::new(summary).color(c.gamma_multiply(0.8)).size(12.0));
                    if let Some(v) = self.update.available().map(str::to_string) {
                        ui.label(RichText::new("|").color(c.gamma_multiply(0.4)));
                        if ui.add(egui::Label::new(RichText::new(format!("Update {} available", v)).color(Color32::from_rgb(0xff, 0xc1, 0x4d)).size(12.0)).sense(Sense::click())).on_hover_text("Open Check for Updates").clicked() {
                            self.update.show = true;
                        }
                    }
                    if let Some(res) = &self.results {
                        ui.label(RichText::new("|").color(c.gamma_multiply(0.4)));
                        if self.stale {
                            ui.label(RichText::new("Results out of date - press F5").color(Color32::from_rgb(0xff, 0xc1, 0x4d)).size(12.0));
                        } else {
                            ui.label(RichText::new(format!("{} cases solved in {:.2} s", res.rotor.as_ref().map(|r| r.cases.len()).unwrap_or(res.cases.len()), res.elapsed_seconds)).color(c.gamma_multiply(0.8)).size(12.0));
                        }
                    }
                    if self.job.is_some() {
                        ui.add(egui::ProgressBar::new(self.progress).desired_width(180.0).desired_height(10.0));
                    }
                });
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let th = self.th;
        if self.show_new {
            let mut open = true;
            let mut chosen = None;
            egui::Window::new("New project").open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label("Start from an example aircraft, helicopter or multi-rotor. Every value can be edited afterwards.");
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 220.0).show(ui, |ui| {
                for (i, name) in model::TEMPLATE_NAMES.iter().enumerate() {
                    let p = model::template(i);
                    egui::Frame::none().fill(th.panel_alt).stroke(Stroke::new(1.0_f32, th.border)).rounding(Rounding::same(5.0)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::AIRPLANE).font(theme::icon_font(24.0)).color(th.accent));
                            ui.vertical(|ui| {
                                ui.set_width(380.0);
                                ui.label(RichText::new(*name).font(theme::bold(14.0)));
                                ui.label(RichText::new(&p.description).color(th.muted).size(12.5));
                                let facts = if p.kind == model::VehicleKind::FixedWing {
                                    format!("span {:.1} m, AR {:.1}, sweep {:.0} deg, {} mass cases", p.wing.span, p.wing.aspect_ratio(), p.wing.sweep_qc_deg, p.mass_cases.len())
                                } else {
                                    format!("{} rotor(s), {} blades, radius {:.2} m, {} mass cases", p.rotor.rotors.len(), p.rotor.blade.n_blades, p.rotor.blade.radius, p.mass_cases.len())
                                };
                                ui.label(RichText::new(facts).size(12.0));
                            });
                            if ui.button("Create").clicked() {
                                chosen = Some(i);
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                });
            });
            self.show_new = open;
            if let Some(i) = chosen {
                self.act(Action::NewFromTemplate(i));
            }
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new("About FlexLoads").open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.horizontal(|ui| {
                    let logo = crate::winicon::texture(ui.ctx());
                    ui.image((logo.id(), Vec2::splat(52.0)));
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("FlexLoads {}", flexloads_core::VERSION)).font(theme::bold(18.0)));
                });
                ui.label("Aeroelastic loads workbench for preliminary design of aircraft, helicopters and multi-rotors.");
                ui.add_space(6.0);
                ui.label("Fixed wing: static aeroelastic trim (vortex lattice + beam), flight-envelope loads, margins, flutter (p-k), divergence and aileron reversal. Rotors: rotating-blade flap dynamics with blade-element air loads, trim, blade and arm margins, fan plot.");
                ui.add_space(6.0);
                ui.label(RichText::new("Preliminary-design fidelity. Not a substitute for certification loads, transonic CFD or detailed FE stress analysis.").color(th.warn));
                ui.add_space(6.0);
                ui.label(RichText::new("Solver core in Rust, no external numerical libraries. Run Learn > Validation Suite to compare it with published benchmarks.").color(th.muted).size(12.5));
                ui.add_space(6.0);
                ui.label(RichText::new("Released under the MIT License. Source and releases: github.com/BennyGodwinM/FlexLoads").color(th.muted).size(12.5));
            });
            self.show_about = open;
        }
        if let Some(p) = self.pending.clone() {
            let mut decision = None;
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("'{}' has unsaved changes.", self.project.name));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        decision = Some(0);
                    }
                    if ui.button("Discard").clicked() {
                        decision = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        decision = Some(2);
                    }
                });
            });
            if let Some(d) = decision {
                self.pending = None;
                let proceed = match d {
                    0 => self.save(false),
                    1 => true,
                    _ => false,
                };
                if proceed {
                    self.dirty = false;
                    match p {
                        Pending::New(i) => self.act(Action::NewFromTemplate(i)),
                        Pending::Open => self.act(Action::Open),
                        Pending::Exit => self.act(Action::Exit),
                    }
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Window close with unsaved changes -> ask first.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Exit);
        }
        self.shortcuts(ctx);
        self.poll_job();
        self.run_script(ctx);

        self.ribbon(ctx);
        self.status_bar(ctx);
        self.bottom_panel(ctx);
        self.left_panel(ctx);
        self.right_panel(ctx);
        self.center_panel(ctx);
        self.tutorial_window(ctx);
        self.dialogs(ctx);
        self.poll_update(ctx);
        self.update_dialog(ctx);

        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.perform(a, ctx);
        }
        if self.job.is_some() || (self.view.animate && self.center == CenterTab::View3D) {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}
