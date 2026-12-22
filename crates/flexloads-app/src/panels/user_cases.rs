//! Editors that hand the configuration to the user: the vehicle type, the free-form wing
//! planform table and the user's own load cases.

use super::{combo, grid, icon_text, note};
use crate::app::{App, Node};
use crate::theme::{self, icon};
use eframe::egui::{self, RichText, Ui};
use flexloads_core::model::{PlanformStation, UserCase, VehicleKind};
use flexloads_core::rotor::RotorControl;

impl App {
    /// Vehicle type selector. Any template is only a starting point; the type can be changed
    /// afterwards and every input of the new type is free.
    pub(super) fn edit_vehicle_type(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        theme::section(ui, &th, "Vehicle");
        let before = self.project.kind;
        ui.horizontal(|ui| {
            ui.label("Type");
            combo(
                ui,
                "c_vehicle_type",
                &mut self.project.kind,
                &[(VehicleKind::FixedWing, "Fixed wing"), (VehicleKind::Helicopter, "Rotorcraft, drawn with a fuselage"), (VehicleKind::Multirotor, "Rotorcraft, drawn with a frame")],
            );
        });
        let changed = self.project.kind != before;
        if changed {
            let was_rotor = before != VehicleKind::FixedWing;
            if was_rotor != self.is_rotor() {
                // Results of the other vehicle type no longer describe this model.
                self.results = None;
                self.node = Node::Project;
                self.center = crate::app::CenterTab::View3D;
            }
        }
        ui.add_space(4.0);
        note(ui, &th, th.info, icon::INFO, "A template is only a starting point. Every value in the model browser can be changed, rotors and planform stations can be added or removed, and the generated load cases can be replaced by your own.");
        changed
    }

    /// Planform definition: one trapezoid, or a table of stations for cranked wings.
    pub(super) fn edit_planform(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let w = &mut self.project.wing;
        let mut changed = false;
        theme::section(ui, &th, "Planform");
        ui.horizontal(|ui| {
            ui.label("Definition");
            let mut table = w.planform_table;
            if combo(ui, "c_planform", &mut table, &[(false, "Single trapezoid"), (true, "Station table (any panels)")]) {
                if table && w.stations.len() < 2 {
                    w.stations = w.stations_from_trapezoid();
                }
                w.planform_table = table;
                changed = true;
            }
        });
        let table = w.planform_table;
        changed |= grid(ui, &th, "g_wing", |g| {
            g.num("Span", &mut w.span, 1.0, "m", 3, "Tip-to-tip span");
            if !table {
                g.num("Root chord", &mut w.root_chord, 1.0, "m", 3, "Chord on the aircraft centre line");
                g.num("Tip chord", &mut w.tip_chord, 1.0, "m", 3, "");
                g.num("Quarter-chord sweep", &mut w.sweep_qc_deg, 1.0, "deg", 2, "Positive aft, negative forward. Aft sweep couples bending into nose-down twist (wash-out)");
                g.num("Root incidence", &mut w.root_incidence_deg, 1.0, "deg", 2, "Jig incidence of the root section");
                g.num("Tip twist", &mut w.tip_twist_deg, 1.0, "deg", 2, "Jig twist of the tip relative to the root, negative = wash-out");
            }
        });
        if table {
            ui.horizontal(|ui| {
                if ui.button(format!("{}  Add station", icon::ADD)).on_hover_text("Inserts a station halfway along the last panel").clicked() {
                    let n = w.stations.len();
                    if n >= 2 {
                        let (a, b) = (w.stations[n - 2].clone(), w.stations[n - 1].clone());
                        let mid = PlanformStation { eta: 0.5 * (a.eta + b.eta), chord: 0.5 * (a.chord + b.chord), x_le: 0.5 * (a.x_le + b.x_le), twist_deg: 0.5 * (a.twist_deg + b.twist_deg) };
                        w.stations.insert(n - 1, mid);
                    } else {
                        w.stations = w.stations_from_trapezoid();
                    }
                    changed = true;
                }
                if ui.button("Rebuild from trapezoid").on_hover_text("Replaces the table by the two stations of the trapezoid definition").clicked() {
                    w.stations = w.stations_from_trapezoid();
                    changed = true;
                }
            });
            let mut remove = None;
            let count = w.stations.len();
            egui::Grid::new("g_planform").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                for h in ["Span fraction", "Chord [m]", "LE aft [m]", "Incidence [deg]", ""] {
                    ui.label(RichText::new(h).color(th.muted).size(12.0));
                }
                ui.end_row();
                for (i, st) in w.stations.iter_mut().enumerate() {
                    changed |= ui.add(egui::DragValue::new(&mut st.eta).speed(0.005).range(0.0..=1.0).max_decimals(3)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut st.chord).speed(0.01).max_decimals(3)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut st.x_le).speed(0.01).max_decimals(3)).on_hover_text("Leading edge behind the root leading edge; negative sweeps the panel forward").changed();
                    changed |= ui.add(egui::DragValue::new(&mut st.twist_deg).speed(0.05).max_decimals(2)).changed();
                    if count > 2 && ui.small_button(icon_text(icon::DELETE)).on_hover_text("Remove station").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                w.stations.remove(i);
                changed = true;
            }
            ui.label(RichText::new("Stations run from the centre line (0) to the tip (1). Chord, leading edge and incidence vary linearly between them, so each pair of stations is one straight panel.").color(th.muted).size(12.0));
        }
        changed
    }

    /// The user's own load cases, for either vehicle type.
    pub(super) fn edit_custom_cases(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let rotor = self.is_rotor();
        let collective = self.project.rotor.control == RotorControl::CollectiveCyclic;
        let names: Vec<String> = self.project.mass_cases.iter().map(|m| m.name.clone()).collect();
        let default_speed = if rotor { self.project.rotor.envelope.v_max } else { self.project.criteria.vc_eas };
        let mut changed = false;
        let mut remove = None;
        theme::section(ui, &th, "Your load cases");
        note(
            ui,
            &th,
            th.info,
            icon::INFO,
            if rotor {
                "Each case is solved exactly as entered, alongside the generated ones. To analyse only your own cases, switch off 'Generate the standard cases' under Envelope and criteria."
            } else {
                "Each case is solved exactly as entered, alongside the generated ones. To analyse only your own cases, switch off the case families under Design criteria."
            },
        );
        ui.add_space(4.0);
        for (i, c) in self.project.custom_cases.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({:+.2} g, {:.0} m/s, {:.0} m)", c.name, c.nz, c.speed, c.altitude)).id_salt(("uc", i)).default_open(true).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_uc{}", i), |g| {
                    g.check("Include", &mut c.enabled, "");
                    g.text("Name", &mut c.name, "Label shown in the case table and in exports");
                    g.num("Altitude", &mut c.altitude, 1.0, "m", 0, "Pressure altitude in the standard atmosphere");
                    if rotor {
                        g.num("True airspeed", &mut c.speed, 1.0, "m/s", 1, "0 = hover");
                    } else {
                        g.num("Equivalent airspeed", &mut c.speed, 1.0, "m/s EAS", 1, "");
                    }
                    g.num("Load factor", &mut c.nz, 1.0, "g", 2, "Normal load factor of the manoeuvre");
                    if rotor {
                        g.num("Vertical gust", &mut c.gust, 1.0, "m/s", 2, "Positive upward. Applied with the controls held at their trim position");
                        if collective {
                            g.num("Rotor speed", &mut c.rpm_factor, 1.0, "x nominal", 2, "1 = nominal speed");
                        }
                    } else {
                        g.num("Gust velocity Ude", &mut c.gust, 1.0, "m/s EAS", 2, "Positive upward. Its Pratt load-factor increment is added to the load factor above; 0 = no gust");
                        g.num("Aileron", &mut c.aileron_deg, 1.0, "deg", 1, "Positive = trailing edge down on this wing");
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Mass case");
                    let shown = if names.contains(&c.mass_case) { c.mass_case.clone() } else { "First enabled mass case".to_string() };
                    egui::ComboBox::from_id_salt(("uc_mass", i)).width(190.0).selected_text(shown).show_ui(ui, |ui| {
                        for n in &names {
                            if ui.selectable_label(c.mass_case == *n, n).clicked() && c.mass_case != *n {
                                c.mass_case = n.clone();
                                changed = true;
                            }
                        }
                    });
                });
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.project.custom_cases.remove(i);
            changed = true;
        }
        if ui.button(format!("{}  Add load case", icon::ADD)).clicked() {
            let n = self.project.custom_cases.len() + 1;
            self.project.custom_cases.push(UserCase { name: format!("User case {}", n), mass_case: names.first().cloned().unwrap_or_default(), speed: default_speed, ..Default::default() });
            changed = true;
        }
        changed
    }
}
