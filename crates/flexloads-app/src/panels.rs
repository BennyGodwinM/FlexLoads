//! Docked panels: model browser (left), property editors (right), messages / findings /
//! load-case table (bottom).

use crate::app::{Action, App, BottomTab, CenterTab, Node, SortKey};
use crate::theme::{self, icon, Theme};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use egui_extras::{Column, TableBuilder};
use flexloads_core::envelope::Severity;
use flexloads_core::model::*;
use flexloads_core::solver::CaseType;

pub(crate) mod rotor_panels;
mod user_cases;

// ---------------------------------------------------------------------------------------------
// Small editor widgets
// ---------------------------------------------------------------------------------------------

/// Two-column property grid. Every editor returns `true` when the value changed.
struct Props<'a> {
    ui: &'a mut Ui,
    th: Theme,
    changed: bool,
}

impl<'a> Props<'a> {
    fn label(&mut self, label: &str, tip: &str) {
        let r = self.ui.label(label);
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
    }

    /// Number stored in SI, shown as `value * scale` with `unit`.
    fn num(&mut self, label: &str, v: &mut f64, scale: f64, unit: &str, decimals: usize, tip: &str) {
        self.label(label, tip);
        let mut shown = *v * scale;
        let speed = (shown.abs() * 0.01).max(10f64.powi(-(decimals as i32)));
        let suffix = if unit.is_empty() { String::new() } else { format!(" {}", unit) };
        if self.ui.add(egui::DragValue::new(&mut shown).speed(speed).max_decimals(decimals).suffix(suffix)).changed() {
            *v = shown / scale;
            self.changed = true;
        }
        self.ui.end_row();
    }

    /// Large engineering quantity (stiffness, allowable) edited in scientific notation.
    fn sci(&mut self, label: &str, v: &mut f64, unit: &str, tip: &str) {
        self.label(label, tip);
        let speed = (v.abs() * 0.01).max(1.0);
        let suffix = format!(" {}", unit);
        let w = egui::DragValue::new(v).speed(speed).suffix(suffix).custom_formatter(|x, _| format!("{:.3e}", x)).custom_parser(|s| s.trim().parse::<f64>().ok());
        if self.ui.add(w).changed() {
            self.changed = true;
        }
        self.ui.end_row();
    }

    fn int(&mut self, label: &str, v: &mut usize, range: std::ops::RangeInclusive<usize>, tip: &str) {
        self.label(label, tip);
        if self.ui.add(egui::DragValue::new(v).range(range).speed(0.2)).changed() {
            self.changed = true;
        }
        self.ui.end_row();
    }

    fn check(&mut self, label: &str, v: &mut bool, tip: &str) {
        self.label(label, tip);
        if self.ui.checkbox(v, "").changed() {
            self.changed = true;
        }
        self.ui.end_row();
    }

    fn text(&mut self, label: &str, v: &mut String, tip: &str) {
        self.label(label, tip);
        if self.ui.add(egui::TextEdit::singleline(v).desired_width(170.0)).changed() {
            self.changed = true;
        }
        self.ui.end_row();
    }

    fn info(&mut self, label: &str, value: String) {
        self.ui.label(RichText::new(label).color(self.th.muted));
        self.ui.label(RichText::new(value).color(self.th.muted));
        self.ui.end_row();
    }
}

fn grid(ui: &mut Ui, th: &Theme, id: &str, add: impl FnOnce(&mut Props)) -> bool {
    let mut changed = false;
    egui::Grid::new(id).num_columns(2).spacing([10.0, 5.0]).min_col_width(138.0).show(ui, |ui| {
        let mut p = Props { ui, th: *th, changed: false };
        add(&mut p);
        changed = p.changed;
    });
    changed
}

fn combo<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    let current = options.iter().find(|(v, _)| v == value).map(|(_, n)| *n).unwrap_or("?");
    egui::ComboBox::from_id_salt(id).width(190.0).selected_text(current).show_ui(ui, |ui| {
        for (v, name) in options {
            if ui.selectable_label(value == v, *name).clicked() && value != v {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

fn note(ui: &mut Ui, th: &Theme, color: Color32, glyph: &str, text: &str) {
    egui::Frame::none().fill(th.panel_alt).stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6))).rounding(Rounding::same(4.0)).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(glyph).font(theme::icon_font(15.0)).color(color));
            ui.add(egui::Label::new(RichText::new(text).size(12.5)).wrap());
        });
    });
}

fn tree_row(ui: &mut Ui, th: &Theme, depth: usize, glyph: &str, label: &str, badge: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, Rounding::same(3.0), th.accent_soft);
        p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), Rounding::same(1.0), th.accent);
    } else if resp.hovered() {
        p.rect_filled(rect, Rounding::same(3.0), th.hover);
    }
    let x = rect.min.x + 8.0 + 16.0 * depth as f32;
    p.text(egui::pos2(x + 8.0, rect.center().y), Align2::CENTER_CENTER, glyph, theme::icon_font(14.0), if selected { th.accent } else { th.muted });
    let font = if depth == 0 { theme::bold(13.0) } else { FontId::proportional(13.5) };
    p.text(egui::pos2(x + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, th.text);
    if !badge.is_empty() {
        p.text(egui::pos2(rect.max.x - 8.0, rect.center().y), Align2::RIGHT_CENTER, badge, FontId::proportional(12.0), th.muted);
    }
    resp.clicked()
}

pub(crate) fn tab_strip<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, current: &mut T, tabs: &[(T, &str, String)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (tab, glyph, label) in tabs {
            let active = current == tab;
            let text_w = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(13.0), th.text).size().x;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w + 40.0, 26.0), Sense::click());
            let p = ui.painter();
            if active {
                p.rect_filled(rect, Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 }, th.panel_alt);
                p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(2.0_f32, th.accent));
            } else if resp.hovered() {
                p.rect_filled(rect, Rounding::same(4.0), th.hover);
            }
            p.text(rect.left_center() + Vec2::new(14.0, 0.0), Align2::CENTER_CENTER, *glyph, theme::icon_font(13.0), if active { th.accent } else { th.muted });
            p.text(rect.left_center() + Vec2::new(28.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), if active { th.text } else { th.muted });
            if resp.clicked() {
                *current = *tab;
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Left: model browser
// ---------------------------------------------------------------------------------------------

impl App {
    pub fn left_panel(&mut self, ctx: &egui::Context) {
        let th = self.th;
        let frame = egui::Frame::none().fill(th.panel).inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 0.0, bottom: 6.0 });
        egui::SidePanel::left("model_browser").default_width(250.0).width_range(200.0..=380.0).frame(frame).show(ctx, |ui| {
            theme::panel_title(ui, &th, icon::LAYERS, "Model Browser");
            ui.add_space(4.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if self.is_rotor() {
                    self.rotor_tree(ui);
                    return;
                }
                let p = &self.project;
                let mut pick: Option<Node> = None;
                let mut row = |ui: &mut Ui, depth: usize, glyph: &str, label: &str, badge: String, node: Node| {
                    if tree_row(ui, &th, depth, glyph, label, &badge, self.node == node) {
                        pick = Some(node);
                    }
                };
                row(ui, 0, icon::AIRPLANE, &p.name, String::new(), Node::Project);
                row(ui, 1, icon::WING, "Wing planform", format!("{:.1} m", p.wing.span), Node::Wing);
                let mode = match p.structure.mode {
                    StructureMode::WingBox => "box",
                    StructureMode::RootTipProperties => "EI/GJ",
                    StructureMode::StationTable => "table",
                };
                row(ui, 1, icon::STRUCTURE, "Wing structure", mode.into(), Node::Structure);
                row(ui, 1, icon::FUEL, "Fuel tanks", String::new(), Node::Fuel);
                row(ui, 1, icon::MASS, "Point masses", format!("{}", p.point_masses.len()), Node::Masses);
                row(ui, 1, icon::AILERON, "Aileron", if p.aileron.enabled { "on".into() } else { "off".into() }, Node::Aileron);
                row(ui, 1, icon::TAIL, "Tail and fuselage", String::new(), Node::Tail);
                ui.add_space(6.0);
                row(ui, 0, icon::CRITERIA, "Flight envelope", String::new(), Node::Criteria);
                row(ui, 1, icon::CRITERIA, "Design criteria", String::new(), Node::Criteria);
                row(ui, 1, icon::TABLE, "Mass cases", format!("{}", p.mass_cases.iter().filter(|m| m.enabled).count()), Node::MassCases);
                row(ui, 1, icon::MISSION, "Mission profile", format!("{}", p.mission.len()), Node::Mission);
                row(ui, 1, icon::ADD, "User load cases", format!("{}", p.custom_cases.iter().filter(|c| c.enabled).count()), Node::CustomCases);
                ui.add_space(6.0);
                row(ui, 0, icon::SETTINGS, "Analysis", String::new(), Node::Settings);
                row(ui, 1, icon::SETTINGS, "Solver settings", format!("{} strips", p.settings.strips), Node::Settings);
                row(ui, 1, icon::CONNECT, "Tool connectors", format!("{}", p.connectors.len()), Node::Connectors);
                if let Some(n) = pick {
                    self.node = n;
                }

                // Results branch: shortcuts into the result pages.
                if let Some(res) = self.results.clone() {
                    ui.add_space(6.0);
                    let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
                    let warnings = res.issues.iter().filter(|i| i.severity == Severity::Warning).count();
                    tree_row(ui, &th, 0, icon::CHART, "Results", if self.stale { "out of date" } else { "" }, false);
                    let pages = [
                        (icon::VIEW3D, "3D deformation", String::new(), CenterTab::View3D),
                        (icon::CHART, "V-n diagrams", format!("{}", res.vn.len()), CenterTab::Vn),
                        (icon::LAYERS, "Spanwise loads", format!("{} cases", res.cases.len()), CenterTab::Spanwise),
                        (icon::ENVELOPE, "Loads envelope", String::new(), CenterTab::Envelope),
                        (icon::FLUTTER, "Aeroelastic stability", format!("{}", res.stability.len()), CenterTab::Stability),
                        (icon::DIAGNOSTIC, "Gust response", format!("{}", res.gust.len()), CenterTab::Gust),
                        (icon::MARGIN, "Margins of safety", String::new(), CenterTab::Margins),
                        (icon::MISSION, "Mission loads", String::new(), CenterTab::Mission),
                    ];
                    for (glyph, label, badge, tab) in pages {
                        if tree_row(ui, &th, 1, glyph, label, &badge, false) {
                            self.center = tab;
                        }
                    }
                    let badge = format!("{} err, {} warn", errors, warnings);
                    if tree_row(ui, &th, 1, icon::DIAGNOSTIC, "Findings", &badge, false) {
                        self.bottom = BottomTab::Findings;
                    }
                }
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Right: properties
    // -----------------------------------------------------------------------------------------

    pub fn right_panel(&mut self, ctx: &egui::Context) {
        let th = self.th;
        let frame = egui::Frame::none().fill(th.panel).inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 0.0, bottom: 6.0 });
        egui::SidePanel::right("properties").default_width(350.0).width_range(300.0..=520.0).frame(frame).show(ctx, |ui| {
            let title = match self.node {
                Node::Project => "Project",
                Node::Wing => "Wing Planform",
                Node::Structure => "Wing Structure",
                Node::Fuel => "Fuel Tanks",
                Node::Masses => "Point Masses",
                Node::Aileron => "Aileron",
                Node::Tail => "Tail and Fuselage",
                Node::Criteria => "Design Criteria",
                Node::MassCases => "Mass Cases",
                Node::Mission => "Mission Profile",
                Node::Settings => "Solver Settings",
                Node::Connectors => "Tool Connectors",
                Node::Rotor => "Rotor System",
                Node::Blade => "Blade Geometry",
                Node::BladeStructure => "Blade Structure",
                Node::Layout => "Rotor Layout",
                Node::Arms => "Arms",
                Node::RotorEnvelope => "Flight Envelope",
                Node::CustomCases => "User Load Cases",
            };
            theme::panel_title(ui, &th, icon::SETTINGS, &format!("Properties - {}", title));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_enabled_ui(self.job.is_none(), |ui| {
                    let changed = match self.node {
                        Node::Project => self.edit_project(ui),
                        Node::Wing => self.edit_wing(ui),
                        Node::Structure => self.edit_structure(ui),
                        Node::Fuel => self.edit_fuel(ui),
                        Node::Masses => self.edit_masses(ui),
                        Node::Aileron => self.edit_aileron(ui),
                        Node::Tail => self.edit_tail(ui),
                        Node::Criteria => self.edit_criteria(ui),
                        Node::MassCases => self.edit_mass_cases(ui),
                        Node::Mission => self.edit_mission(ui),
                        Node::Settings => self.edit_settings(ui),
                        Node::Connectors => self.edit_connectors(ui),
                        Node::CustomCases => self.edit_custom_cases(ui),
                        Node::Rotor | Node::Blade | Node::BladeStructure | Node::Layout | Node::Arms | Node::RotorEnvelope => self.edit_rotor(ui),
                    };
                    if changed {
                        self.touch();
                    }
                });
                self.case_card(ui);
            });
        });
    }

    fn edit_project(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        theme::section(ui, &th, "Identification");
        changed |= grid(ui, &th, "g_project", |g| {
            g.text("Name", &mut self.project.name, "Shown in the title bar, reports and exported files");
        });
        ui.label("Description");
        changed |= ui.add(egui::TextEdit::multiline(&mut self.project.description).desired_rows(4).desired_width(f32::INFINITY)).changed();
        changed |= self.edit_vehicle_type(ui);
        theme::section(ui, &th, "Summary");
        let p = &self.project;
        if p.kind != VehicleKind::FixedWing {
            grid(ui, &th, "g_project_info_r", |g| {
                g.info("Vehicle", format!("{:?}", p.kind));
                g.info("Rotors", format!("{}", p.rotor.rotors.len()));
                g.info("Disc area (each)", format!("{:.3} m2", p.rotor.blade.disc_area()));
                g.info("Solidity", format!("{:.4}", p.rotor.blade.solidity()));
                g.info("Mass cases", format!("{}", p.mass_cases.len()));
                g.info("File format", p.schema.clone());
            });
            return changed;
        }
        grid(ui, &th, "g_project_info", |g| {
            g.info("Wing area", format!("{:.2} m2", p.wing.area()));
            g.info("Aspect ratio", format!("{:.2}", p.wing.aspect_ratio()));
            g.info("Mean aerodynamic chord", format!("{:.3} m", p.wing.mac()));
            g.info("Mass cases", format!("{}", p.mass_cases.len()));
            g.info("Mission segments", format!("{}", p.mission.len()));
            g.info("File format", p.schema.clone());
        });
        changed
    }

    fn edit_wing(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = self.edit_planform(ui);
        let w = &mut self.project.wing;
        theme::section(ui, &th, "Section aerodynamics");
        changed |= grid(ui, &th, "g_wing_aero", |g| {
            g.num("Lift-curve slope", &mut w.cl_alpha, 1.0, "/rad", 3, "Two-dimensional section value; 2 pi = 6.283 for a thin aerofoil");
            g.num("Cm0", &mut w.cm0, 1.0, "", 4, "Section pitching-moment coefficient about the aerodynamic centre");
            g.num("Section CL max", &mut w.cl_max_section, 1.0, "", 2, "Cases whose peak section CL exceeds this are flagged stall-limited");
            g.num("Elastic axis", &mut w.elastic_axis_frac, 100.0, "% chord", 1, "Chordwise position of the shear centre line");
        });
        theme::section(ui, &th, "Derived");
        grid(ui, &th, "g_wing_info", |g| {
            g.info("Area", format!("{:.2} m2", w.area()));
            g.info("Aspect ratio", format!("{:.2}", w.aspect_ratio()));
            g.info("Taper ratio", format!("{:.3}", w.taper()));
            g.info("Mean aerodynamic chord", format!("{:.3} m", w.mac()));
            g.info("Quarter-chord sweep, root to tip", format!("{:.1} deg", w.mean_sweep_deg()));
        });
        changed
    }

    fn edit_structure(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let mut import = false;
        {
            let s = &mut self.project.structure;
            theme::section(ui, &th, "Definition");
            ui.horizontal(|ui| {
                ui.label("Stiffness from");
                changed |= combo(
                    ui,
                    "structure_mode",
                    &mut s.mode,
                    &[(StructureMode::WingBox, "Wing-box sizing"), (StructureMode::RootTipProperties, "Root / tip EI, GJ"), (StructureMode::StationTable, "Station table")],
                );
            });
            match s.mode {
                StructureMode::WingBox => {
                    theme::section(ui, &th, "Box geometry");
                    changed |= grid(ui, &th, "g_box", |g| {
                        g.num("Box chord", &mut s.box_chord_frac, 100.0, "% chord", 1, "Distance between front and rear spar");
                        g.num("Box height factor", &mut s.box_height_factor, 1.0, "", 2, "Effective box height / maximum section thickness");
                        g.num("Thickness ratio, root", &mut s.thickness_ratio_root, 100.0, "%", 1, "Section t/c at the root");
                        g.num("Thickness ratio, tip", &mut s.thickness_ratio_tip, 100.0, "%", 1, "");
                        g.num("Skin thickness, root", &mut s.skin_thickness_root, 1000.0, "mm", 2, "Smeared cover thickness (skin + stringers)");
                        g.num("Skin thickness, tip", &mut s.skin_thickness_tip, 1000.0, "mm", 2, "");
                        g.num("Spar web, root", &mut s.web_thickness_root, 1000.0, "mm", 2, "");
                        g.num("Spar web, tip", &mut s.web_thickness_tip, 1000.0, "mm", 2, "");
                        g.num("Non-optimum factor", &mut s.non_optimum_factor, 1.0, "", 2, "Wing mass / ideal box mass (ribs, joints, leading and trailing edge)");
                    });
                    theme::section(ui, &th, "Material");
                    changed |= grid(ui, &th, "g_mat", |g| {
                        g.text("Name", &mut s.material_name, "");
                        g.num("Young's modulus E", &mut s.e, 1e-9, "GPa", 1, "");
                        g.num("Shear modulus G", &mut s.g, 1e-9, "GPa", 1, "");
                        g.num("Density", &mut s.density, 1.0, "kg/m3", 0, "");
                        g.num("Ftu", &mut s.ftu, 1e-6, "MPa", 0, "Ultimate tensile strength");
                        g.num("Fcy", &mut s.fcy, 1e-6, "MPa", 0, "Compressive yield strength");
                        g.num("Fsu", &mut s.fsu, 1e-6, "MPa", 0, "Ultimate shear strength");
                    });
                    theme::section(ui, &th, "Skin buckling");
                    changed |= grid(ui, &th, "g_buck", |g| {
                        g.check("Check skin buckling", &mut s.check_skin_buckling, "Limits cover compression to the panel buckling stress between stringers");
                        g.num("Stringer pitch", &mut s.stringer_pitch, 1000.0, "mm", 0, "Panel width between stringers. A smaller pitch raises the buckling stress with the square of the ratio");
                        g.num("Buckling coefficient k", &mut s.buckling_k, 1.0, "", 2, "3.62 for a simply supported long plate");
                    });
                }
                StructureMode::RootTipProperties => {
                    theme::section(ui, &th, "Stiffness and mass (linear root to tip)");
                    changed |= grid(ui, &th, "g_rt", |g| {
                        g.sci("EI root", &mut s.ei_root, "N m2", "Bending stiffness about the chordwise axis");
                        g.sci("EI tip", &mut s.ei_tip, "N m2", "");
                        g.sci("GJ root", &mut s.gj_root, "N m2", "Torsional stiffness");
                        g.sci("GJ tip", &mut s.gj_tip, "N m2", "");
                        g.num("Mass per length, root", &mut s.mass_root, 1.0, "kg/m", 2, "");
                        g.num("Mass per length, tip", &mut s.mass_tip, 1.0, "kg/m", 2, "");
                    });
                    theme::section(ui, &th, "Allowables (ultimate, 0 = not checked)");
                    changed |= grid(ui, &th, "g_rt_allow", |g| {
                        g.sci("Bending allowable, root", &mut s.mb_allow_root, "N m", "");
                        g.sci("Bending allowable, tip", &mut s.mb_allow_tip, "N m", "");
                        g.sci("Torque allowable, root", &mut s.t_allow_root, "N m", "");
                        g.sci("Torque allowable, tip", &mut s.t_allow_tip, "N m", "");
                    });
                }
                StructureMode::StationTable => {
                    theme::section(ui, &th, "Stations");
                    ui.horizontal(|ui| {
                        if ui.button(format!("{}  Import CSV", icon::IMPORT)).on_hover_text("Columns: eta, EI, GJ, mass per length [, cg, rg, Mb allowable, T allowable]").clicked() {
                            import = true;
                        }
                        if ui.button("Add station").clicked() {
                            let mut st = s.stations.last().cloned().unwrap_or_default();
                            st.eta = (st.eta + 0.1).min(1.0);
                            s.stations.push(st);
                            changed = true;
                        }
                    });
                    let mut remove = None;
                    egui::Grid::new("g_stations").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                        for h in ["eta", "EI [N m2]", "GJ [N m2]", "m' [kg/m]", ""] {
                            ui.label(RichText::new(h).color(th.muted).size(12.0));
                        }
                        ui.end_row();
                        for (i, st) in s.stations.iter_mut().enumerate() {
                            changed |= ui.add(egui::DragValue::new(&mut st.eta).speed(0.005).range(0.0..=1.0).max_decimals(3)).changed();
                            for v in [&mut st.ei, &mut st.gj] {
                                let speed = (v.abs() * 0.01).max(1.0);
                                changed |= ui.add(egui::DragValue::new(v).speed(speed).custom_formatter(|x, _| format!("{:.3e}", x)).custom_parser(|t| t.trim().parse::<f64>().ok())).changed();
                            }
                            changed |= ui.add(egui::DragValue::new(&mut st.mass_per_length).speed(0.5).max_decimals(1)).changed();
                            if ui.small_button(icon_text(icon::DELETE)).on_hover_text("Remove station").clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(i) = remove {
                        s.stations.remove(i);
                        changed = true;
                    }
                }
            }
            theme::section(ui, &th, "Section inertia");
            changed |= grid(ui, &th, "g_sec", |g| {
                g.num("Section CG", &mut s.section_cg_frac, 100.0, "% chord", 1, "Chordwise centre of gravity of the structure. Aft of the elastic axis is destabilising for flutter");
                g.num("Radius of gyration", &mut s.radius_gyration_frac, 100.0, "% chord", 1, "About the section CG");
            });
        }
        if import {
            self.act(Action::ImportStations);
        }
        // Live preview of what the solver will use.
        let (s, w) = (&self.project.structure, &self.project.wing);
        theme::section(ui, &th, "Resulting section properties");
        egui::Grid::new("g_preview").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in ["Station", "EI [N m2]", "GJ [N m2]", "m' [kg/m]"] {
                ui.label(RichText::new(h).color(th.muted).size(12.0));
            }
            ui.end_row();
            for (name, eta) in [("Root", 0.0), ("Mid", 0.5), ("Tip", 1.0)] {
                let sec = s.section_at(w, eta);
                ui.label(name);
                ui.label(format!("{:.3e}", sec.ei));
                ui.label(format!("{:.3e}", sec.gj));
                ui.label(format!("{:.1}", sec.mass_per_length));
                ui.end_row();
            }
        });
        changed
    }

    fn edit_fuel(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let f = &mut self.project.fuel;
        theme::section(ui, &th, "Wing tank");
        let changed = grid(ui, &th, "g_fuel", |g| {
            g.num("Inboard end", &mut f.eta_inboard, 100.0, "% semi-span", 1, "");
            g.num("Outboard end", &mut f.eta_outboard, 100.0, "% semi-span", 1, "");
            g.num("Fuel CG", &mut f.fuel_cg_frac, 100.0, "% chord", 1, "Chordwise centre of the fuel");
        });
        ui.add_space(6.0);
        note(ui, &th, th.info, icon::INFO, "Fuel is distributed along the tank in proportion to the chord squared. The amount per mass case is set under Mass Cases; wing fuel relieves bending, so zero-fuel cases are usually critical.");
        changed
    }

    fn edit_masses(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let mut remove = None;
        theme::section(ui, &th, "Wing-mounted masses (per side)");
        for (i, m) in self.project.point_masses.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({:.0} kg at {:.0} %)", m.name, m.mass, m.eta * 100.0)).id_salt(("pm", i)).default_open(true).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_pm{}", i), |g| {
                    g.text("Name", &mut m.name, "");
                    g.num("Spanwise position", &mut m.eta, 100.0, "% semi-span", 1, "");
                    g.num("Mass", &mut m.mass, 1.0, "kg", 1, "Mass on one wing");
                    g.num("Chordwise offset", &mut m.x_offset, 1.0, "m", 3, "CG position relative to the elastic axis, positive aft");
                    g.num("Pitch inertia", &mut m.pitch_inertia, 1.0, "kg m2", 1, "About its own CG");
                });
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.project.point_masses.remove(i);
            changed = true;
        }
        if ui.button(format!("{}  Add point mass", icon::ADD)).clicked() {
            self.project.point_masses.push(PointMass::default());
            changed = true;
        }
        changed
    }

    fn edit_aileron(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let a = &mut self.project.aileron;
        theme::section(ui, &th, "Roll control surface");
        let changed = grid(ui, &th, "g_ail", |g| {
            g.check("Enabled", &mut a.enabled, "Adds roll manoeuvre cases and the aileron-reversal check");
            g.num("Inboard end", &mut a.eta_inboard, 100.0, "% semi-span", 1, "");
            g.num("Outboard end", &mut a.eta_outboard, 100.0, "% semi-span", 1, "");
            g.num("Chord", &mut a.chord_frac, 100.0, "% chord", 1, "");
            g.num("Maximum deflection", &mut a.max_deflection_deg, 1.0, "deg", 1, "Applied at VA; reduced at VC and VD in the roll cases");
        });
        changed
    }

    fn edit_tail(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let t = &mut self.project.tail;
        theme::section(ui, &th, "Balance");
        let mut changed = grid(ui, &th, "g_tail", |g| {
            g.check("Balancing surface", &mut t.enabled, "Tail or canard that trims the aircraft in pitch. Switch off for a tailless aircraft: the wing then carries the whole load and pitch is left untrimmed");
            g.num("Arm", &mut t.arm, 1.0, "m", 2, "Wing quarter-MAC to the aerodynamic centre of the balancing surface. Positive = tail behind the wing, negative = canard ahead of it");
            g.num("Tail area", &mut t.area, 1.0, "m2", 2, "Used for display, and for the pitch freedom of the gust response");
        });
        theme::section(ui, &th, "Fuselage");
        changed |= grid(ui, &th, "g_fus", |g| {
            g.num("Length", &mut t.fuselage_length, 1.0, "m", 2, "Used for display, and with the diameter for the fuselage's moment in the pitch freedom of the gust response");
            g.num("Diameter", &mut t.fuselage_diameter, 1.0, "m", 2, "");
            g.num("Wing apex station", &mut t.wing_apex_x, 1.0, "m", 2, "Distance from the nose to the wing root leading edge");
        });
        theme::section(ui, &th, "Pitch in a gust");
        changed |= grid(ui, &th, "g_pitch", |g| {
            g.num("Radius of gyration", &mut t.pitch_gyration, 100.0, "% length", 1, "Radius of gyration of the aircraft in pitch, as a share of the fuselage length. It gives the pitch inertia: mass x radius squared. Transport aircraft lie near 17 to 19 %");
            g.num("Tail lift slope", &mut t.lift_slope, 1.0, "1/rad", 2, "Lift-curve slope of the balancing surface on its own area, at low speed. About 4 for a tail of aspect ratio 4 to 5");
            g.num("Neutral point", &mut t.neutral_point, 100.0, "% MAC", 1, "Neutral point of the rigid aircraft, if you have it from stability work. Leave 0 to have it estimated from the wing, the balancing surface and the fuselage. The Findings page reports the value used");
        });
        note(ui, &th, th.muted, icon::INFO, "Used only when pitch freedom is switched on under Design Criteria > Gusts.");
        changed
    }

    fn edit_criteria(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let ref_mass = self.project.mass_cases.iter().find(|m| m.enabled).map(|m| m.gross_mass).unwrap_or(0.0);
        let c = &mut self.project.criteria;
        let mut changed = false;
        theme::section(ui, &th, "Load factors");
        ui.horizontal(|ui| {
            ui.label("Certification basis");
            changed |= combo(
                ui,
                "cert_basis",
                &mut c.basis,
                &[
                    (CertBasis::Part25Transport, "Part 25 transport"),
                    (CertBasis::Part23Normal, "Part 23 normal"),
                    (CertBasis::Part23Utility, "Part 23 utility"),
                    (CertBasis::Part23Aerobatic, "Part 23 aerobatic"),
                    (CertBasis::Custom, "Custom"),
                ],
            );
        });
        let custom = c.basis == CertBasis::Custom;
        changed |= grid(ui, &th, "g_crit_n", |g| {
            if custom {
                g.num("Positive limit n", &mut c.n_max_custom, 1.0, "g", 2, "");
                g.num("Negative limit n", &mut c.n_min_custom, 1.0, "g", 2, "");
            }
            g.num("Ultimate factor", &mut c.ultimate_factor, 1.0, "", 2, "Margins are computed at limit load times this factor");
        });
        if ref_mass > 0.0 {
            grid(ui, &th, "g_crit_info", |g| {
                g.info("Limit n (first mass case)", format!("+{:.2} / {:.2} g", c.n_max(ref_mass), c.n_min(ref_mass)));
            });
        }
        theme::section(ui, &th, "Design speeds");
        changed |= grid(ui, &th, "g_crit_v", |g| {
            g.num("VC", &mut c.vc_eas, 1.0, "m/s EAS", 1, "Design cruise speed");
            g.num("VD", &mut c.vd_eas, 1.0, "m/s EAS", 1, "Design dive speed");
            g.num("MC", &mut c.mc, 1.0, "", 3, "Design cruise Mach number; cuts VC back at altitude");
            g.num("MD", &mut c.md, 1.0, "", 3, "Design dive Mach number");
            g.num("CL max (clean)", &mut c.cl_max, 1.0, "", 2, "Aircraft maximum lift coefficient: positive stall boundary");
            g.num("CL min", &mut c.cl_min, 1.0, "", 2, "Negative stall boundary");
        });
        theme::section(ui, &th, "Altitudes");
        changed |= grid(ui, &th, "g_crit_alt", |g| {
            g.num("Maximum altitude", &mut c.max_altitude, 1.0, "m", 0, "");
            g.int("Altitude stations", &mut c.altitude_stations, 1..=12, "Number of altitudes from sea level to the maximum at which the envelope is evaluated");
        });
        theme::section(ui, &th, "Gusts");
        changed |= grid(ui, &th, "g_crit_gust", |g| {
            g.check("Include gust cases", &mut c.include_gust_cases, "Pratt discrete gust at VB, VC and VD");
            g.num("Ude at VB", &mut c.gust_vb, 1.0, "m/s EAS", 2, "Sea-level derived gust velocity (66 ft/s = 20.1 m/s); reduced with altitude");
            g.num("Ude at VC", &mut c.gust_vc, 1.0, "m/s EAS", 2, "50 ft/s = 15.2 m/s");
            g.num("Ude at VD", &mut c.gust_vd, 1.0, "m/s EAS", 2, "25 ft/s = 7.6 m/s");
            g.check("Dynamic gust response", &mut c.include_dynamic_gust, "Flies the same gusts in time with the wing free to vibrate, and compares the loads with the quasi-steady cases");
            g.num("Gust gradient", &mut c.gust_gradient_chords, 1.0, "chords", 1, "Distance over which the gust builds up, in mean aerodynamic chords. Pratt's formula is built on 12.5");
            g.check("Tuned gust lengths", &mut c.include_tuned_gust, "14 CFR / CS 25.341(a): flies a family of gusts with gradient distances from 30 ft to 350 ft at each gust speed and reports the worst. Needs the dynamic gust response");
            g.num("Landing / take-off weight", &mut c.gust_mlw_ratio, 1.0, "-", 3, "Maximum landing weight divided by maximum take-off weight (R1 of 25.341). It lowers the design gust velocity at low altitude; 1 gives no relief");
            g.num("Zero-fuel / take-off weight", &mut c.gust_mzfw_ratio, 1.0, "-", 3, "Maximum zero-fuel weight divided by maximum take-off weight (R2 of 25.341). 1 gives no relief");
            g.check("Pitch freedom", &mut c.gust_pitch, "Lets the aircraft pitch as well as heave in the dynamic gust response, with the balancing surface meeting the gust later than the wing. Needs the dynamic gust response. The pitch data are under Tail and Fuselage");
            g.check("Gust loads in the envelope", &mut c.gust_loads_in_envelope, "Adds the peak loads of the dynamic gust response to the load envelope and the margins of safety, as DYN load cases (and TUN for the tuned gust lengths). Needs the dynamic gust response");
        });
        theme::section(ui, &th, "Generated case families");
        changed |= grid(ui, &th, "g_crit_fam", |g| {
            g.check("Manoeuvre and level-flight cases", &mut c.include_maneuver_cases, "Corner points of the V-n diagram. Switch every family off to analyse only your own load cases");
            g.check("Mission flight points", &mut c.include_mission_cases, "1 g, gust and manoeuvre at every mission segment");
        });
        theme::section(ui, &th, "Roll and aeroelastic clearance");
        changed |= grid(ui, &th, "g_crit_ae", |g| {
            g.check("Include roll cases", &mut c.include_roll_cases, "Two thirds of limit n combined with aileron input");
            g.num("Aeroelastic margin", &mut c.aeroelastic_margin, 1.0, "x VD", 2, "Flutter, divergence and reversal must lie above this multiple of VD (1.15 in Part 25.629)");
        });
        changed
    }

    fn edit_mass_cases(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let mut remove = None;
        let rotor = self.is_rotor();
        theme::section(ui, &th, if rotor { "Gross weights" } else { "Weights, fuel and CG" });
        for (i, m) in self.project.mass_cases.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({:.0} kg)", m.name, m.gross_mass)).id_salt(("mc", i)).default_open(i < 3).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_mc{}", i), |g| {
                    g.check("Include in envelope", &mut m.enabled, "");
                    g.text("Name", &mut m.name, "");
                    g.num("Gross mass", &mut m.gross_mass, 1.0, "kg", if rotor { 2 } else { 0 }, "");
                    if !rotor {
                        g.num("Wing fuel (total)", &mut m.wing_fuel, 1.0, "kg", 0, "Fuel carried in both wings. Part of the gross mass");
                        g.num("CG position", &mut m.cg_frac_mac, 100.0, "% MAC", 1, "Forward CG raises the balancing tail download and so the wing lift");
                    } else {
                        g.num("CG x (aft)", &mut m.cg_x, 1.0, "m", 3, "Centre of gravity in the rotor layout axes. The thrust is shared between the rotors so that it balances about this point");
                        g.num("CG y (right)", &mut m.cg_y, 1.0, "m", 3, "");
                    }
                });
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.project.mass_cases.remove(i);
            changed = true;
        }
        if ui.button(format!("{}  Add mass case", icon::ADD)).clicked() {
            let base = self.project.mass_cases.last().cloned().unwrap_or_default();
            self.project.mass_cases.push(MassCase { name: format!("Case {}", self.project.mass_cases.len() + 1), ..base });
            changed = true;
        }
        changed
    }

    fn edit_mission(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let mut remove = None;
        theme::section(ui, &th, "Segments");
        for (i, m) in self.project.mission.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}. {}  (M {:.2} at {:.0} m)", i + 1, m.name, m.mach, m.altitude)).id_salt(("ms", i)).default_open(false).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_ms{}", i), |g| {
                    g.text("Name", &mut m.name, "");
                    g.num("Altitude", &mut m.altitude, 1.0, "m", 0, "");
                    g.num("Mach number", &mut m.mach, 1.0, "", 3, "");
                    g.num("Gross mass", &mut m.gross_mass, 1.0, "kg", 0, "");
                    g.num("Wing fuel", &mut m.wing_fuel, 1.0, "kg", 0, "");
                    g.num("Duration", &mut m.duration_min, 1.0, "min", 1, "");
                });
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.project.mission.remove(i);
            changed = true;
        }
        if ui.button(format!("{}  Add segment", icon::ADD)).clicked() {
            let base = self.project.mission.last().cloned().unwrap_or_default();
            self.project.mission.push(MissionSegment { name: format!("Segment {}", self.project.mission.len() + 1), ..base });
            changed = true;
        }
        ui.add_space(6.0);
        note(ui, &th, th.info, icon::INFO, "Each segment adds five flight-point cases: 1 g, design gust up and down, and limit manoeuvre up and down, at the segment's weight, speed and altitude.");
        changed
    }

    fn edit_settings(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let s = &mut self.project.settings;
        let mut changed = false;
        theme::section(ui, &th, "Discretisation");
        changed |= grid(ui, &th, "g_set", |g| {
            g.int("Spanwise strips", &mut s.strips, 6..=80, "Beam elements and aerodynamic strips per semi-span. 20 to 30 is converged for loads");
            g.int("Normal modes", &mut s.modes, 2..=12, "Modes retained in the flutter analysis");
        });
        theme::section(ui, &th, "Aerodynamics");
        ui.horizontal(|ui| {
            ui.label("Method");
            changed |= combo(ui, "aero_method", &mut s.aero, &[(AeroMethod::VortexLattice, "Vortex lattice (finite wing)"), (AeroMethod::StripTheory, "Strip theory (2-D sections)")]);
        });
        changed |= grid(ui, &th, "g_set_aero", |g| {
            g.num("Compressibility limit", &mut s.max_mach_pg, 1.0, "Mach", 2, "The Prandtl-Glauert correction is frozen above this Mach number; affected cases are flagged");
        });
        theme::section(ui, &th, "Gust response");
        ui.horizontal(|ui| {
            ui.label("Lift build-up").on_hover_text("How fast the lift follows the gust and the motion in the dynamic gust response. Two-dimensional: the Wagner and Kussner functions of an aerofoil, in each strip's own chord. By aspect ratio: R. T. Jones' functions for a finite wing, in the centre-line chord");
            changed |= combo(ui, "gust_lift", &mut s.gust_lift, &[(GustLift::TwoDimensional, "Two-dimensional sections"), (GustLift::AspectRatio, "By aspect ratio (finite wing)")]);
        });
        theme::section(ui, &th, "Flutter sweep");
        changed |= grid(ui, &th, "g_set_fl", |g| {
            g.num("Structural damping g", &mut s.structural_damping, 1.0, "", 3, "Hysteretic damping added to every mode (0.02 to 0.03 is typical; 0 is conservative)");
            g.int("Speed steps", &mut s.flutter_speed_steps, 20..=400, "");
            g.num("Sweep to", &mut s.flutter_vmax_factor, 1.0, "x VD", 2, "Upper speed of the flutter and divergence search");
        });
        changed
    }

    fn edit_connectors(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let mut remove = None;
        let mut export = None;
        let has_results = self.results.is_some();
        note(
            ui,
            &th,
            th.warn,
            icon::WARNING,
            "AVIDES, ORION and ALDER have no published file specification that FlexLoads could be checked against. Their profiles write FlexLoads' documented neutral formats to an exchange folder. Set the format each tool actually reads, and tick 'Format verified' once you have confirmed a round trip.",
        );
        ui.add_space(4.0);
        for (i, c) in self.project.connectors.iter_mut().enumerate() {
            let title = format!("{}{}", c.name, if c.format_verified { "" } else { "  (unverified)" });
            egui::CollapsingHeader::new(title).id_salt(("conn", i)).default_open(i == self.connector_index).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_conn{}", i), |g| {
                    g.text("Name", &mut c.name, "");
                    g.label("Format", "File layout written for this tool");
                    g.changed |= combo(
                        g.ui,
                        &format!("conn_fmt{}", i),
                        &mut c.format,
                        &[(ConnectorFormat::NeutralJson, "Neutral JSON (flexloads.loads/1)"), (ConnectorFormat::CsvTables, "CSV tables"), (ConnectorFormat::NastranBulk, "NASTRAN bulk data")],
                    );
                    g.ui.end_row();
                    g.label("Units", "");
                    g.changed |= combo(g.ui, &format!("conn_units{}", i), &mut c.units, &[(UnitSystem::SI, "SI (N, m, kg)"), (UnitSystem::USCustomary, "US customary (lbf, in, slug)")]);
                    g.ui.end_row();
                    g.text("Exchange folder", &mut c.exchange_folder, "Folder the tool reads from. Leave empty to be asked at export time");
                    g.text("Executable", &mut c.executable, "Optional: program started after the export");
                    g.text("Arguments", &mut c.arguments, "Use {file} for the main exported file and {dir} for the folder");
                    g.check("Format verified", &mut c.format_verified, "Tick once a round trip with the real tool has been confirmed");
                });
                ui.label(RichText::new(&c.notes).color(th.muted).size(12.0));
                ui.horizontal(|ui| {
                    if ui.button(format!("{}  Browse folder", icon::FOLDER)).clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            c.exchange_folder = d.display().to_string();
                            changed = true;
                        }
                    }
                    if ui.add_enabled(has_results, egui::Button::new(format!("{}  Export now", icon::EXPORT))).clicked() {
                        export = Some(i);
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove {
            self.project.connectors.remove(i);
            changed = true;
        }
        if let Some(i) = export {
            self.connector_index = i;
            self.act(Action::ExportConnector(i));
        }
        ui.horizontal(|ui| {
            if ui.button(format!("{}  Add connector", icon::ADD)).clicked() {
                self.project.connectors.push(ConnectorProfile { name: format!("Tool {}", self.project.connectors.len() + 1), ..Default::default() });
                changed = true;
            }
            if ui.button("Restore defaults").clicked() {
                self.project.connectors = default_connectors();
                changed = true;
            }
        });
        changed
    }

    /// Summary of the selected load case, shown under every property page.
    fn case_card(&mut self, ui: &mut Ui) {
        let th = self.th;
        if self.is_rotor() {
            self.rotor_case_card(ui);
            return;
        }
        let Some((res, id)) = self.current() else { return };
        let Some(c) = res.case(id) else { return };
        theme::section(ui, &th, &format!("Selected load case  LC{}", c.case.id));
        ui.label(RichText::new(format!("{}  -  {}", c.case.label, c.case.mass_name)).font(theme::bold(13.0)));
        grid(ui, &th, "g_case", |g| {
            g.info("Altitude", format!("{:.0} m", c.case.altitude));
            g.info("Speed", format!("{:.1} m/s EAS, Mach {:.3}", c.case.veas, c.mach));
            g.info("Load factor", format!("{:+.2} g", c.case.nz));
            g.info("Dynamic pressure", format!("{:.2} kPa", c.q / 1000.0));
            g.info("Root angle of attack", format!("{:.2} deg", c.alpha_deg));
            g.info("Wing CL", format!("{:.3}", c.cl));
            g.info("Tail load", format!("{:.1} kN", c.tail_load / 1000.0));
            g.info("Lift slope flexible / rigid", format!("{:.3}", if c.cl_alpha_rigid.abs() > 1e-9 { c.cl_alpha_flex / c.cl_alpha_rigid } else { f64::NAN }));
            g.info("Root shear", format!("{:.1} kN", c.shear[0] / 1000.0));
            g.info("Root bending", format!("{:.1} kN m", c.bending[0] / 1000.0));
            g.info("Root torque", format!("{:.1} kN m", c.torque[0] / 1000.0));
            g.info("Tip deflection", format!("{:.3} m", c.tip_deflection));
            g.info("Tip twist", format!("{:.2} deg", c.tip_twist_deg));
            if !c.min_margin.is_nan() {
                g.info("Minimum margin", format!("{:+.2}  ({})", c.min_margin, c.min_margin_mode));
            }
        });
        if c.stall_limited {
            note(ui, &th, th.info, icon::INFO, "Stall-limited: the peak section CL exceeds the section maximum, so this point cannot be reached in steady flight. It is excluded from the envelope.");
        }
        if c.mach_clamped {
            note(ui, &th, th.warn, icon::WARNING, "Above the compressibility limit of the linear method: treat the loads at this point as indicative.");
        }
    }

    // -----------------------------------------------------------------------------------------
    // Bottom: messages, findings, load cases
    // -----------------------------------------------------------------------------------------

    pub fn bottom_panel(&mut self, ctx: &egui::Context) {
        let th = self.th;
        let frame = egui::Frame::none().fill(th.panel).inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 2.0, bottom: 4.0 });
        egui::TopBottomPanel::bottom("bottom_panel").resizable(true).default_height(215.0).height_range(110.0..=520.0).frame(frame).show(ctx, |ui| {
            let (n_find, n_cases) = self.results.as_ref().map(|r| (r.issues.len(), r.rotor.as_ref().map(|x| x.cases.len()).unwrap_or(r.cases.len()))).unwrap_or((0, 0));
            let tabs = [
                (BottomTab::Messages, icon::INFO, format!("Messages ({})", self.log.len())),
                (BottomTab::Findings, icon::DIAGNOSTIC, format!("Findings ({})", n_find)),
                (BottomTab::Cases, icon::TABLE, format!("Load Cases ({})", n_cases)),
            ];
            tab_strip(ui, &th, &mut self.bottom, &tabs);
            ui.add_space(2.0);
            match self.bottom {
                BottomTab::Messages => self.messages(ui),
                BottomTab::Findings => self.findings(ui),
                BottomTab::Cases if self.is_rotor() => self.rotor_case_table(ui),
                BottomTab::Cases => self.case_table(ui),
            }
        });
    }

    fn messages(&mut self, ui: &mut Ui) {
        let th = self.th;
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            for line in &self.log {
                let (color, glyph) = th.severity(line.severity);
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(format!("{:>7.1}s", line.time)).monospace().color(th.muted).size(11.5));
                    ui.label(RichText::new(glyph).font(theme::icon_font(13.0)).color(color));
                    ui.add(egui::Label::new(RichText::new(&line.text).size(12.5)).wrap());
                });
            }
        });
    }

    fn findings(&mut self, ui: &mut Ui) {
        let th = self.th;
        let Some(res) = self.results.clone() else {
            ui.add_space(12.0);
            ui.label(RichText::new("No findings yet. Run the envelope (F5) to check strength, deformation and aeroelastic stability.").color(th.muted));
            return;
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for issue in &res.issues {
                let (color, glyph) = th.severity(issue.severity);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rect, Rounding::same(3.0), th.hover);
                }
                p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height() - 2.0)), Rounding::same(1.0), color);
                p.text(rect.left_center() + Vec2::new(20.0, 0.0), Align2::CENTER_CENTER, glyph, theme::icon_font(16.0), color);
                p.text(rect.left_top() + Vec2::new(38.0, 3.0), Align2::LEFT_TOP, format!("{}:  {}", issue.category, issue.title), theme::bold(13.0), th.text);
                let detail = p.layout(issue.detail.clone(), FontId::proportional(12.0), th.muted, f32::INFINITY);
                p.with_clip_rect(rect).galley(rect.left_top() + Vec2::new(38.0, 20.0), detail, th.muted);
                let resp = resp.on_hover_text(format!("{}\n\nClick to show the governing case.", issue.detail));
                if resp.clicked() {
                    if let Some(id) = issue.case_id {
                        self.current_case = Some(id);
                    }
                    self.center = match issue.category.as_str() {
                        "Flutter" | "Divergence" | "Aileron reversal" => CenterTab::Stability,
                        "Gust response" => CenterTab::Gust,
                        "Strength" => CenterTab::Margins,
                        "Envelope" if res.rotor.is_some() => CenterTab::RotorPerf,
                        "Envelope" => CenterTab::Vn,
                        "Deformation" => CenterTab::View3D,
                        "Blade strength" | "Blade fatigue" | "Aerodynamics" => CenterTab::BladeLoads,
                        "Blade resonance" => CenterTab::FanPlot,
                        "Arm strength" | "Arm resonance" => CenterTab::Airframe,
                        "Performance" => CenterTab::RotorPerf,
                        _ => self.center,
                    };
                }
            }
        });
    }

    fn rebuild_case_order(&mut self) {
        self.case_order_dirty = false;
        self.case_order.clear();
        let Some(res) = self.results.clone() else { return };
        let critical: std::collections::HashSet<usize> = if self.critical_only { flexloads_core::export::critical_case_ids(&res).into_iter().collect() } else { Default::default() };
        let filter = self.case_filter.to_lowercase();
        for (i, c) in res.cases.iter().enumerate() {
            if self.critical_only && !critical.contains(&c.case.id) {
                continue;
            }
            if !filter.is_empty() {
                let hay = format!("lc{} {} {} {:?}", c.case.id, c.case.label, c.case.mass_name, c.case.case_type).to_lowercase();
                if !filter.split_whitespace().all(|t| hay.contains(t)) {
                    continue;
                }
            }
            self.case_order.push(i);
        }
        let key = self.sort_key;
        let value = |i: usize| -> f64 {
            let c = &res.cases[i];
            match key {
                SortKey::Id => c.case.id as f64,
                SortKey::Altitude => c.case.altitude,
                SortKey::Veas => c.case.veas,
                SortKey::Nz => c.case.nz,
                SortKey::RootShear => c.shear[0],
                SortKey::RootBending => c.bending[0],
                SortKey::RootTorque => c.torque[0],
                SortKey::TipDeflection => c.tip_deflection,
                SortKey::Margin => {
                    if c.min_margin.is_nan() {
                        f64::INFINITY
                    } else {
                        c.min_margin
                    }
                }
            }
        };
        self.case_order.sort_by(|&a, &b| value(a).partial_cmp(&value(b)).unwrap_or(std::cmp::Ordering::Equal));
        if self.sort_desc {
            self.case_order.reverse();
        }
    }

    fn case_table(&mut self, ui: &mut Ui) {
        let th = self.th;
        let Some(res) = self.results.clone() else {
            ui.add_space(12.0);
            ui.label(RichText::new("No load cases yet. Run the envelope (F5).").color(th.muted));
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::SEARCH).font(theme::icon_font(13.0)).color(th.muted));
            if ui.add(egui::TextEdit::singleline(&mut self.case_filter).hint_text("Filter: gust vc mzfw ...").desired_width(220.0)).changed() {
                self.case_order_dirty = true;
            }
            if ui.checkbox(&mut self.critical_only, "Envelope-governing cases only").changed() {
                self.case_order_dirty = true;
            }
            ui.label(RichText::new(format!("{} of {} shown.  Click a row to select the case, a column header to sort.", self.case_order.len(), res.cases.len())).color(th.muted).size(12.0));
        });
        if self.case_order_dirty {
            self.rebuild_case_order();
        }
        let order = self.case_order.clone();
        let current = self.current_case;
        let mut select = None;
        let mut sort_click = None;
        let (sort_key, sort_desc) = (self.sort_key, self.sort_desc);
        let columns: [(&str, f32, Option<SortKey>); 14] = [
            ("LC", 48.0, Some(SortKey::Id)),
            ("Case", 150.0, None),
            ("Type", 70.0, None),
            ("Mass case", 150.0, None),
            ("Alt [m]", 62.0, Some(SortKey::Altitude)),
            ("EAS [m/s]", 70.0, Some(SortKey::Veas)),
            ("Mach", 54.0, None),
            ("nz [g]", 56.0, Some(SortKey::Nz)),
            ("Root V [kN]", 82.0, Some(SortKey::RootShear)),
            ("Root M [kN m]", 96.0, Some(SortKey::RootBending)),
            ("Root T [kN m]", 92.0, Some(SortKey::RootTorque)),
            ("Tip defl [m]", 82.0, Some(SortKey::TipDeflection)),
            ("Min MS", 64.0, Some(SortKey::Margin)),
            ("Governing check / flags", 170.0, None),
        ];
        let mut table = TableBuilder::new(ui).striped(true).resizable(true).sense(Sense::click()).cell_layout(egui::Layout::left_to_right(egui::Align::Center)).min_scrolled_height(0.0);
        for (i, (_, w, _)) in columns.iter().enumerate() {
            table = table.column(if i + 1 == columns.len() { Column::remainder().at_least(*w) } else { Column::initial(*w).at_least(36.0) });
        }
        table
            .header(22.0, |mut header| {
                for (name, _, key) in columns {
                    header.col(|ui| {
                        let arrow = if key.is_some() && key == Some(sort_key) { if sort_desc { "  v" } else { "  ^" } } else { "" };
                        let text = RichText::new(format!("{}{}", name, arrow)).font(theme::bold(12.0));
                        if let Some(k) = key {
                            if ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_text("Sort by this column").clicked() {
                                sort_click = Some(k);
                            }
                        } else {
                            ui.label(text);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(20.0, order.len(), |mut row| {
                    let c = &res.cases[order[row.index()]];
                    row.set_selected(current == Some(c.case.id));
                    let kn = |v: f64| format!("{:.1}", v / 1000.0);
                    let type_name = match c.case.case_type {
                        CaseType::Maneuver => "Maneuver",
                        CaseType::Gust => "Gust",
                        CaseType::Roll => "Roll",
                        CaseType::Level => "Level",
                        CaseType::Mission => "Mission",
                        CaseType::Custom => "User",
                        CaseType::DynamicGust => "Dyn. gust",
                    };
                    let ms_color = if c.min_margin.is_nan() || c.stall_limited {
                        th.muted
                    } else if c.min_margin < 0.0 {
                        th.error
                    } else if c.min_margin < 0.1 {
                        th.warn
                    } else {
                        th.text
                    };
                    let mut flags = c.min_margin_mode.clone();
                    if c.stall_limited {
                        flags = "stall-limited (not flyable)".into();
                    } else if c.mach_clamped {
                        flags.push_str("  [Mach limit]");
                    }
                    let cells: [(String, Color32); 14] = [
                        (format!("{}", c.case.id), th.muted),
                        (c.case.label.clone(), th.text),
                        (type_name.into(), th.text),
                        (c.case.mass_name.clone(), th.text),
                        (format!("{:.0}", c.case.altitude), th.text),
                        (format!("{:.1}", c.case.veas), th.text),
                        (format!("{:.3}", c.mach), th.text),
                        (format!("{:+.2}", c.case.nz), th.text),
                        (kn(c.shear[0]), th.text),
                        (kn(c.bending[0]), th.text),
                        (kn(c.torque[0]), th.text),
                        (format!("{:.3}", c.tip_deflection), th.text),
                        (if c.min_margin.is_nan() { "-".into() } else { format!("{:+.2}", c.min_margin) }, ms_color),
                        (flags, th.muted),
                    ];
                    for (text, color) in cells {
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(text).color(color).size(12.5)).selectable(false).truncate());
                        });
                    }
                    if row.response().clicked() {
                        select = Some(c.case.id);
                    }
                });
            });
        if let Some(id) = select {
            self.current_case = Some(id);
        }
        if let Some(k) = sort_click {
            if self.sort_key == k {
                self.sort_desc = !self.sort_desc;
            } else {
                self.sort_key = k;
                self.sort_desc = matches!(k, SortKey::RootBending | SortKey::RootShear | SortKey::RootTorque | SortKey::TipDeflection | SortKey::Nz);
            }
            self.case_order_dirty = true;
        }
    }
}

fn icon_text(glyph: &str) -> RichText {
    RichText::new(glyph).font(theme::icon_font(12.0))
}
