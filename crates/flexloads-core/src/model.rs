//! Aircraft project data model. All quantities are SI (m, kg, s, N, Pa); angles carry
//! `_deg` in the name when they are degrees. The same structs are the project file (JSON).

pub use crate::rotor::{RotorSystem, VehicleKind};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructureMode {
    WingBox,
    RootTipProperties,
    StationTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AeroMethod {
    VortexLattice,
    StripTheory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CertBasis {
    Part25Transport,
    Part23Normal,
    Part23Utility,
    Part23Aerobatic,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorFormat {
    NeutralJson,
    CsvTables,
    NastranBulk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitSystem {
    SI,
    USCustomary,
}

/// Beam and stress-recovery properties of one wing cross-section.
#[derive(Clone, Copy, Debug, Default)]
pub struct SectionProps {
    pub ei: f64,
    pub gj: f64,
    pub mass_per_length: f64,
    pub cg_frac: f64,
    pub rg: f64,
    pub has_box: bool,
    pub inertia: f64,
    pub box_height: f64,
    pub box_width: f64,
    pub enclosed_area: f64,
    pub skin_t: f64,
    pub web_t: f64,
    pub mb_allow: f64,
    pub t_allow: f64,
}

/// One station of a user-defined planform (see `WingGeometry::planform_table`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanformStation {
    /// Span fraction, 0 at the centre line and 1 at the tip.
    pub eta: f64,
    pub chord: f64,
    /// Leading edge aft of the root leading edge [m].
    pub x_le: f64,
    /// Jig incidence of the section [deg].
    pub twist_deg: f64,
}

impl Default for PlanformStation {
    fn default() -> Self {
        PlanformStation { eta: 0.5, chord: 1.0, x_le: 0.0, twist_deg: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WingGeometry {
    /// Use `stations` (any number of straight panels: cranks, kinks, forward or aft sweep per
    /// panel) instead of the single trapezoid described by the chords, sweep and twist below.
    pub planform_table: bool,
    pub stations: Vec<PlanformStation>,
    pub span: f64,
    pub root_chord: f64,
    pub tip_chord: f64,
    pub sweep_qc_deg: f64,
    pub root_incidence_deg: f64,
    pub tip_twist_deg: f64,
    pub cl_alpha: f64,
    pub cm0: f64,
    pub cl_max_section: f64,
    pub elastic_axis_frac: f64,
}

impl Default for WingGeometry {
    fn default() -> Self {
        WingGeometry {
            planform_table: false,
            stations: Vec::new(),
            span: 28.0,
            root_chord: 5.0,
            tip_chord: 1.6,
            sweep_qc_deg: 25.0,
            root_incidence_deg: 0.0,
            tip_twist_deg: -3.0,
            cl_alpha: 2.0 * PI,
            cm0: -0.05,
            cl_max_section: 1.6,
            elastic_axis_frac: 0.38,
        }
    }
}

impl WingGeometry {
    /// The station table, when it is switched on and usable.
    pub fn table(&self) -> Option<&[PlanformStation]> {
        (self.planform_table && self.stations.len() >= 2).then_some(&self.stations[..])
    }

    /// Piecewise-linear value from the station table; constant beyond its ends.
    fn from_table(t: &[PlanformStation], eta: f64, f: impl Fn(&PlanformStation) -> f64) -> f64 {
        let mut i = 0;
        while i + 2 < t.len() && eta > t[i + 1].eta {
            i += 1;
        }
        let (a, b) = (&t[i], &t[i + 1]);
        let d = b.eta - a.eta;
        let w = if d > 1e-12 { ((eta - a.eta) / d).clamp(0.0, 1.0) } else { 0.0 };
        f(a) + (f(b) - f(a)) * w
    }

    /// Integral of `f(eta)` from root to tip, exact for the piecewise-quadratic integrands
    /// that arise between planform stations.
    fn integrate(&self, f: impl Fn(f64) -> f64) -> f64 {
        let mut knots = vec![0.0, 1.0];
        if let Some(t) = self.table() {
            knots.extend(t.iter().map(|s| s.eta).filter(|e| *e > 1e-9 && *e < 1.0 - 1e-9));
        }
        knots.sort_by(|a, b| a.partial_cmp(b).unwrap());
        knots.windows(2).map(|w| (w[1] - w[0]) / 6.0 * (f(w[0]) + 4.0 * f(0.5 * (w[0] + w[1])) + f(w[1]))).sum()
    }

    /// A two-station table that reproduces the trapezoid, as a starting point for editing.
    pub fn stations_from_trapezoid(&self) -> Vec<PlanformStation> {
        let tip_le = 0.25 * self.root_chord + self.semi_span() * (self.sweep_qc_deg * PI / 180.0).tan() - 0.25 * self.tip_chord;
        vec![
            PlanformStation { eta: 0.0, chord: self.root_chord, x_le: 0.0, twist_deg: self.root_incidence_deg },
            PlanformStation { eta: 1.0, chord: self.tip_chord, x_le: tip_le, twist_deg: self.root_incidence_deg + self.tip_twist_deg },
        ]
    }

    pub fn semi_span(&self) -> f64 {
        0.5 * self.span
    }
    pub fn area(&self) -> f64 {
        if self.table().is_some() {
            return self.span * self.integrate(|e| self.chord(e));
        }
        0.5 * self.span * (self.root_chord + self.tip_chord)
    }
    pub fn aspect_ratio(&self) -> f64 {
        self.span * self.span / self.area()
    }
    pub fn taper(&self) -> f64 {
        self.chord(1.0) / self.chord(0.0)
    }
    pub fn mac(&self) -> f64 {
        if self.table().is_some() {
            return self.span / self.area() * self.integrate(|e| self.chord(e).powi(2));
        }
        let l = self.taper();
        (2.0 / 3.0) * self.root_chord * (1.0 + l + l * l) / (1.0 + l)
    }
    pub fn y_mac(&self) -> f64 {
        if self.table().is_some() {
            return self.span / self.area() * self.integrate(|e| self.chord(e) * e * self.semi_span());
        }
        let l = self.taper();
        (self.span / 6.0) * (1.0 + 2.0 * l) / (1.0 + l)
    }
    pub fn x_le_mac(&self) -> f64 {
        if self.table().is_some() {
            return self.span / self.area() * self.integrate(|e| self.chord(e) * self.x_le(e));
        }
        self.x_le(self.y_mac() / self.semi_span())
    }
    pub fn chord(&self, eta: f64) -> f64 {
        match self.table() {
            Some(t) => Self::from_table(t, eta, |s| s.chord),
            None => self.root_chord + (self.tip_chord - self.root_chord) * eta,
        }
    }
    pub fn x_qc(&self, eta: f64) -> f64 {
        match self.table() {
            Some(t) => Self::from_table(t, eta, |s| s.x_le) + 0.25 * self.chord(eta),
            None => 0.25 * self.root_chord + eta * self.semi_span() * (self.sweep_qc_deg * PI / 180.0).tan(),
        }
    }
    pub fn x_le(&self, eta: f64) -> f64 {
        self.x_qc(eta) - 0.25 * self.chord(eta)
    }
    pub fn x_ea(&self, eta: f64) -> f64 {
        self.x_le(eta) + self.elastic_axis_frac * self.chord(eta)
    }
    pub fn twist_rad(&self, eta: f64) -> f64 {
        match self.table() {
            Some(t) => Self::from_table(t, eta, |s| s.twist_deg) * PI / 180.0,
            None => (self.root_incidence_deg + self.tip_twist_deg * eta) * PI / 180.0,
        }
    }
    /// Quarter-chord sweep of the whole wing, root to tip [deg].
    pub fn mean_sweep_deg(&self) -> f64 {
        ((self.x_qc(1.0) - self.x_qc(0.0)) / self.semi_span()).atan() * 180.0 / PI
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StationProp {
    pub eta: f64,
    pub ei: f64,
    pub gj: f64,
    pub mass_per_length: f64,
    pub cg_frac: f64,
    pub rg_frac: f64,
    pub mb_allow: f64,
    pub t_allow: f64,
}

impl Default for StationProp {
    fn default() -> Self {
        StationProp { eta: 0.0, ei: 1e7, gj: 1e6, mass_per_length: 30.0, cg_frac: 0.42, rg_frac: 0.25, mb_allow: 0.0, t_allow: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WingStructure {
    pub mode: StructureMode,
    pub box_chord_frac: f64,
    pub box_height_factor: f64,
    pub thickness_ratio_root: f64,
    pub thickness_ratio_tip: f64,
    pub skin_thickness_root: f64,
    pub skin_thickness_tip: f64,
    pub web_thickness_root: f64,
    pub web_thickness_tip: f64,
    pub non_optimum_factor: f64,
    pub material_name: String,
    pub e: f64,
    pub g: f64,
    pub density: f64,
    pub ftu: f64,
    pub fcy: f64,
    pub fsu: f64,
    pub check_skin_buckling: bool,
    pub stringer_pitch: f64,
    pub buckling_k: f64,
    pub ei_root: f64,
    pub ei_tip: f64,
    pub gj_root: f64,
    pub gj_tip: f64,
    pub mass_root: f64,
    pub mass_tip: f64,
    pub mb_allow_root: f64,
    pub mb_allow_tip: f64,
    pub t_allow_root: f64,
    pub t_allow_tip: f64,
    pub section_cg_frac: f64,
    pub radius_gyration_frac: f64,
    pub stations: Vec<StationProp>,
}

impl Default for WingStructure {
    fn default() -> Self {
        WingStructure {
            mode: StructureMode::WingBox,
            box_chord_frac: 0.45,
            box_height_factor: 0.85,
            thickness_ratio_root: 0.14,
            thickness_ratio_tip: 0.11,
            skin_thickness_root: 0.006,
            skin_thickness_tip: 0.0025,
            web_thickness_root: 0.005,
            web_thickness_tip: 0.0025,
            non_optimum_factor: 2.0,
            material_name: "Al 7075-T6".into(),
            e: 71e9,
            g: 27e9,
            density: 2800.0,
            ftu: 510e6,
            fcy: 440e6,
            fsu: 300e6,
            check_skin_buckling: true,
            stringer_pitch: 0.15,
            buckling_k: 3.62,
            ei_root: 1e7,
            ei_tip: 1e7,
            gj_root: 1e6,
            gj_tip: 1e6,
            mass_root: 35.0,
            mass_tip: 35.0,
            mb_allow_root: 0.0,
            mb_allow_tip: 0.0,
            t_allow_root: 0.0,
            t_allow_tip: 0.0,
            section_cg_frac: 0.42,
            radius_gyration_frac: 0.26,
            stations: Vec::new(),
        }
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl WingStructure {
    /// Section properties at span fraction `eta` (0 root, 1 tip).
    pub fn section_at(&self, g: &WingGeometry, eta: f64) -> SectionProps {
        let c = g.chord(eta);
        let mut p = SectionProps { cg_frac: self.section_cg_frac, rg: self.radius_gyration_frac * c, ..Default::default() };
        let table = self.mode == StructureMode::StationTable && self.stations.len() >= 2;
        if self.mode == StructureMode::WingBox {
            let w = self.box_chord_frac * c;
            let h = lerp(self.thickness_ratio_root, self.thickness_ratio_tip, eta) * c * self.box_height_factor;
            let ts = lerp(self.skin_thickness_root, self.skin_thickness_tip, eta);
            let tw = lerp(self.web_thickness_root, self.web_thickness_tip, eta);
            let inertia = 2.0 * w * ts * (h / 2.0) * (h / 2.0) + 2.0 * tw * h * h * h / 12.0;
            let enclosed = w * h;
            let j = 4.0 * enclosed * enclosed / (2.0 * w / ts + 2.0 * h / tw);
            let area = 2.0 * w * ts + 2.0 * h * tw;
            p.has_box = true;
            p.inertia = inertia;
            p.box_height = h;
            p.box_width = w;
            p.enclosed_area = enclosed;
            p.skin_t = ts;
            p.web_t = tw;
            p.ei = self.e * inertia;
            p.gj = self.g * j;
            p.mass_per_length = self.density * area * self.non_optimum_factor;
        } else if !table {
            p.ei = lerp(self.ei_root, self.ei_tip, eta);
            p.gj = lerp(self.gj_root, self.gj_tip, eta);
            p.mass_per_length = lerp(self.mass_root, self.mass_tip, eta);
            p.mb_allow = lerp(self.mb_allow_root, self.mb_allow_tip, eta);
            p.t_allow = lerp(self.t_allow_root, self.t_allow_tip, eta);
        } else {
            let s = &self.stations;
            let mut i = 0;
            while i + 2 < s.len() && eta > s[i + 1].eta {
                i += 1;
            }
            let (a, b) = (&s[i], &s[(i + 1).min(s.len() - 1)]);
            let span = b.eta - a.eta;
            let t = if span > 1e-9 { ((eta - a.eta) / span).clamp(0.0, 1.0) } else { 0.0 };
            p.ei = lerp(a.ei, b.ei, t);
            p.gj = lerp(a.gj, b.gj, t);
            p.mass_per_length = lerp(a.mass_per_length, b.mass_per_length, t);
            p.cg_frac = lerp(a.cg_frac, b.cg_frac, t);
            p.rg = lerp(a.rg_frac, b.rg_frac, t) * c;
            p.mb_allow = lerp(a.mb_allow, b.mb_allow, t);
            p.t_allow = lerp(a.t_allow, b.t_allow, t);
        }
        p
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelSystem {
    pub eta_inboard: f64,
    pub eta_outboard: f64,
    pub fuel_cg_frac: f64,
}

impl Default for FuelSystem {
    fn default() -> Self {
        FuelSystem { eta_inboard: 0.05, eta_outboard: 0.75, fuel_cg_frac: 0.40 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointMass {
    pub name: String,
    pub eta: f64,
    /// Mass on one wing (mirrored on the other) [kg].
    pub mass: f64,
    /// Streamwise offset of the CG from the elastic axis, positive aft [m].
    pub x_offset: f64,
    pub pitch_inertia: f64,
}

impl Default for PointMass {
    fn default() -> Self {
        PointMass { name: "Mass".into(), eta: 0.3, mass: 100.0, x_offset: 0.0, pitch_inertia: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSurface {
    pub enabled: bool,
    pub eta_inboard: f64,
    pub eta_outboard: f64,
    pub chord_frac: f64,
    pub max_deflection_deg: f64,
}

impl Default for ControlSurface {
    fn default() -> Self {
        ControlSurface { enabled: true, eta_inboard: 0.72, eta_outboard: 0.95, chord_frac: 0.25, max_deflection_deg: 20.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TailGeometry {
    /// Wing MAC quarter-chord to tail aerodynamic centre [m].
    pub arm: f64,
    pub area: f64,
    pub fuselage_length: f64,
    pub fuselage_diameter: f64,
    /// Fuselage nose to wing root leading edge [m] (display only).
    pub wing_apex_x: f64,
    /// A balancing surface exists. A negative arm puts it ahead of the wing (canard). Switched
    /// off, the wing carries the whole load and pitch is left untrimmed (flying wing).
    pub enabled: bool,
    /// Lift-curve slope of the balancing surface on its own area at low speed [1/rad]. Used
    /// by the pitch freedom of the gust response.
    pub lift_slope: f64,
    /// Radius of gyration of the aircraft in pitch as a fraction of the fuselage length. Used
    /// by the pitch freedom of the gust response.
    pub pitch_gyration: f64,
    /// Neutral point of the rigid aircraft as a fraction of the MAC, for the pitch freedom of
    /// the gust response. Zero has it estimated from the wing, the balancing surface and the
    /// fuselage.
    pub neutral_point: f64,
}

impl Default for TailGeometry {
    fn default() -> Self {
        TailGeometry { arm: 15.0, area: 22.0, fuselage_length: 30.0, fuselage_diameter: 2.9, wing_apex_x: 10.5, enabled: true, lift_slope: 4.0, pitch_gyration: 0.18, neutral_point: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MassCase {
    pub name: String,
    pub gross_mass: f64,
    /// Total fuel in both wing tanks [kg].
    pub wing_fuel: f64,
    pub cg_frac_mac: f64,
    pub enabled: bool,
    /// Rotorcraft: centre of gravity in the rotor layout axes, x aft and y right [m].
    pub cg_x: f64,
    pub cg_y: f64,
}

impl Default for MassCase {
    fn default() -> Self {
        MassCase { name: "Mass case".into(), gross_mass: 30000.0, wing_fuel: 0.0, cg_frac_mac: 0.25, enabled: true, cg_x: 0.0, cg_y: 0.0 }
    }
}

impl MassCase {
    pub fn new(name: &str, gross: f64, fuel: f64, cg: f64) -> MassCase {
        MassCase { name: name.into(), gross_mass: gross, wing_fuel: fuel, cg_frac_mac: cg, enabled: true, cg_x: 0.0, cg_y: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MissionSegment {
    pub name: String,
    pub altitude: f64,
    pub mach: f64,
    pub gross_mass: f64,
    pub wing_fuel: f64,
    pub duration_min: f64,
}

impl Default for MissionSegment {
    fn default() -> Self {
        MissionSegment { name: "Segment".into(), altitude: 3000.0, mach: 0.3, gross_mass: 30000.0, wing_fuel: 0.0, duration_min: 10.0 }
    }
}

impl MissionSegment {
    pub fn new(name: &str, altitude: f64, mach: f64, gross_mass: f64, wing_fuel: f64, duration_min: f64) -> Self {
        MissionSegment { name: name.into(), altitude, mach, gross_mass, wing_fuel, duration_min }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignCriteria {
    pub basis: CertBasis,
    pub n_max_custom: f64,
    pub n_min_custom: f64,
    pub ultimate_factor: f64,
    pub vc_eas: f64,
    pub vd_eas: f64,
    pub mc: f64,
    pub md: f64,
    pub cl_max: f64,
    pub cl_min: f64,
    pub max_altitude: f64,
    pub altitude_stations: usize,
    pub include_gust_cases: bool,
    pub gust_vb: f64,
    pub gust_vc: f64,
    pub gust_vd: f64,
    pub aeroelastic_margin: f64,
    pub include_roll_cases: bool,
    /// Manoeuvre corner points of the V-n diagram and the level-flight case.
    pub include_maneuver_cases: bool,
    /// Flight points taken from the mission profile.
    pub include_mission_cases: bool,
    /// Time response of the flexible aircraft to the design gust at VB, VC and VD.
    pub include_dynamic_gust: bool,
    /// Gradient distance of that gust in mean aerodynamic chords. Pratt's formula is built on 12.5.
    pub gust_gradient_chords: f64,
    /// Tuned discrete gusts of 14 CFR / CS 25.341(a): a sweep of gust lengths from 30 ft to
    /// 350 ft at each gust speed, flown in time like the dynamic gust above.
    pub include_tuned_gust: bool,
    /// Maximum landing weight over maximum take-off weight (R1 of 25.341). 1 gives no relief.
    pub gust_mlw_ratio: f64,
    /// Maximum zero-fuel weight over maximum take-off weight (R2 of 25.341). 1 gives no relief.
    pub gust_mzfw_ratio: f64,
    /// The aircraft is free to pitch, as well as heave, in the dynamic gust response.
    pub gust_pitch: bool,
    /// The peak loads of the dynamic gust response join the load envelope and the margins of
    /// safety as load cases of their own.
    pub gust_loads_in_envelope: bool,
}

impl Default for DesignCriteria {
    fn default() -> Self {
        DesignCriteria {
            basis: CertBasis::Part25Transport,
            n_max_custom: 2.5,
            n_min_custom: -1.0,
            ultimate_factor: 1.5,
            vc_eas: 150.0,
            vd_eas: 185.0,
            mc: 0.74,
            md: 0.80,
            cl_max: 1.5,
            cl_min: -0.8,
            max_altitude: 11000.0,
            altitude_stations: 5,
            include_gust_cases: true,
            gust_vb: 20.12,
            gust_vc: 15.24,
            gust_vd: 7.62,
            aeroelastic_margin: 1.15,
            include_roll_cases: true,
            include_maneuver_cases: true,
            include_mission_cases: true,
            include_dynamic_gust: true,
            gust_gradient_chords: 12.5,
            include_tuned_gust: false,
            gust_mlw_ratio: 1.0,
            gust_mzfw_ratio: 1.0,
            gust_pitch: false,
            gust_loads_in_envelope: false,
        }
    }
}

impl DesignCriteria {
    /// Positive limit manoeuvring load factor (14 CFR 25.337 / 23.337 style).
    pub fn n_max(&self, mass_kg: f64) -> f64 {
        let w_lb = mass_kg * 2.20462;
        let n = 2.1 + 24000.0 / (w_lb + 10000.0);
        match self.basis {
            CertBasis::Part25Transport => n.clamp(2.5, 3.8),
            CertBasis::Part23Normal => n.min(3.8),
            CertBasis::Part23Utility => 4.4,
            CertBasis::Part23Aerobatic => 6.0,
            CertBasis::Custom => self.n_max_custom,
        }
    }

    pub fn n_min(&self, mass_kg: f64) -> f64 {
        match self.basis {
            CertBasis::Part25Transport => -1.0,
            CertBasis::Part23Normal => -0.4 * self.n_max(mass_kg),
            CertBasis::Part23Utility => -0.4 * 4.4,
            CertBasis::Part23Aerobatic => -3.0,
            CertBasis::Custom => self.n_min_custom,
        }
    }

    /// Negative limit load factor at VD (the envelope is cut back between VC and VD).
    pub fn n_min_at_vd(&self, mass_kg: f64) -> f64 {
        match self.basis {
            CertBasis::Part25Transport => 0.0,
            CertBasis::Part23Normal | CertBasis::Part23Utility => -1.0,
            _ => self.n_min(mass_kg),
        }
    }
}

/// A load case written by the user. It is analysed exactly as entered, next to (or instead
/// of) the cases FlexLoads generates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserCase {
    pub enabled: bool,
    pub name: String,
    /// Name of the mass case to fly; the first enabled mass case when it matches none.
    pub mass_case: String,
    pub altitude: f64,
    /// Fixed-wing: equivalent airspeed. Rotorcraft: true airspeed. [m/s]
    pub speed: f64,
    pub nz: f64,
    /// Vertical gust, positive upward [m/s]. Fixed-wing: derived equivalent gust velocity,
    /// whose Pratt increment is added to `nz`.
    pub gust: f64,
    /// Fixed-wing: aileron deflection [deg].
    pub aileron_deg: f64,
    /// Rotorcraft with collective control: rotor speed as a factor on nominal.
    pub rpm_factor: f64,
}

impl Default for UserCase {
    fn default() -> Self {
        UserCase { enabled: true, name: "User case".into(), mass_case: String::new(), altitude: 0.0, speed: 50.0, nz: 1.0, gust: 0.0, aileron_deg: 0.0, rpm_factor: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalysisSettings {
    pub strips: usize,
    pub modes: usize,
    pub aero: AeroMethod,
    pub max_mach_pg: f64,
    pub structural_damping: f64,
    pub flutter_speed_steps: usize,
    pub flutter_vmax_factor: f64,
    /// How fast the lift builds up in the dynamic gust response.
    pub gust_lift: GustLift,
}

/// Lift build-up after a change of incidence or on entering a gust (the Wagner and Kussner
/// functions) in the dynamic gust response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GustLift {
    /// The functions of a two-dimensional aerofoil, counted in each strip's own semi-chords.
    #[default]
    TwoDimensional,
    /// R. T. Jones' functions for a finite wing, interpolated by aspect ratio and counted in
    /// semi-chords of the centre-line chord.
    AspectRatio,
}

impl Default for AnalysisSettings {
    fn default() -> Self {
        AnalysisSettings {
            strips: 24,
            modes: 6,
            aero: AeroMethod::VortexLattice,
            max_mach_pg: 0.85,
            structural_damping: 0.0,
            flutter_speed_steps: 90,
            flutter_vmax_factor: 2.5,
            gust_lift: GustLift::TwoDimensional,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectorProfile {
    pub name: String,
    pub format: ConnectorFormat,
    pub units: UnitSystem,
    pub exchange_folder: String,
    pub executable: String,
    /// Command-line template: `{file}` = main exported file, `{dir}` = exchange folder.
    pub arguments: String,
    pub format_verified: bool,
    pub notes: String,
}

impl Default for ConnectorProfile {
    fn default() -> Self {
        ConnectorProfile {
            name: "Tool".into(),
            format: ConnectorFormat::NeutralJson,
            units: UnitSystem::SI,
            exchange_folder: String::new(),
            executable: String::new(),
            arguments: "\"{file}\"".into(),
            format_verified: false,
            notes: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub schema: String,
    pub name: String,
    pub description: String,
    pub wing: WingGeometry,
    pub structure: WingStructure,
    pub fuel: FuelSystem,
    pub aileron: ControlSurface,
    pub tail: TailGeometry,
    pub criteria: DesignCriteria,
    pub settings: AnalysisSettings,
    pub point_masses: Vec<PointMass>,
    pub mass_cases: Vec<MassCase>,
    pub mission: Vec<MissionSegment>,
    pub connectors: Vec<ConnectorProfile>,
    /// Fixed-wing aircraft, helicopter or multi-rotor. Rotorcraft use `rotor` and the mass cases.
    pub kind: VehicleKind,
    pub rotor: RotorSystem,
    /// Load cases written by the user.
    pub custom_cases: Vec<UserCase>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            schema: "flexloads.project/1".into(),
            name: "Untitled".into(),
            description: String::new(),
            wing: WingGeometry::default(),
            structure: WingStructure::default(),
            fuel: FuelSystem::default(),
            aileron: ControlSurface::default(),
            tail: TailGeometry::default(),
            criteria: DesignCriteria::default(),
            settings: AnalysisSettings::default(),
            point_masses: Vec::new(),
            mass_cases: Vec::new(),
            mission: Vec::new(),
            connectors: Vec::new(),
            kind: VehicleKind::FixedWing,
            rotor: RotorSystem::default(),
            custom_cases: Vec::new(),
        }
    }
}

impl Project {
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
    }

    pub fn load(path: &std::path::Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
        // Editors on Windows often put a byte-order mark in front of the text.
        let mut p: Project = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{} is not a valid FlexLoads project: {}", path.display(), e))?;
        if p.connectors.is_empty() {
            p.connectors = default_connectors();
        }
        Ok(p)
    }

    /// Checks the inputs; returns human-readable problems (empty when the model is runnable).
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        if self.kind != VehicleKind::FixedWing {
            self.rotor.validate(&mut e);
            let enabled: Vec<&MassCase> = self.mass_cases.iter().filter(|m| m.enabled).collect();
            if enabled.is_empty() {
                e.push("At least one mass case must be enabled.".into());
            }
            for m in enabled {
                if m.gross_mass <= 0.0 {
                    e.push(format!("Mass case '{}' has no gross mass.", m.name));
                }
            }
            if self.rotor.envelope.max_altitude > 20000.0 {
                e.push("The atmosphere model is valid up to 20 000 m.".into());
            }
            return e;
        }
        let (w, s, c) = (&self.wing, &self.structure, &self.criteria);
        if w.planform_table {
            if w.stations.len() < 2 {
                e.push("A planform table needs at least two stations.".into());
            } else {
                if w.stations.iter().any(|s| s.chord <= 0.0) {
                    e.push("Every planform station needs a positive chord.".into());
                }
                if w.stations.windows(2).any(|p| p[1].eta <= p[0].eta) || w.stations.iter().any(|s| !(0.0..=1.0).contains(&s.eta)) {
                    e.push("Planform stations must run outboard in increasing span fraction between 0 and 1.".into());
                }
            }
            if w.span <= 0.0 {
                e.push("Wing span must be positive.".into());
            }
        } else {
            if w.span <= 0.0 || w.root_chord <= 0.0 || w.tip_chord <= 0.0 {
                e.push("Wing span and chords must be positive.".to_string());
            }
            if w.sweep_qc_deg.abs() >= 85.0 {
                e.push("Quarter-chord sweep must be below 85 degrees.".into());
            }
        }
        if w.elastic_axis_frac <= 0.0 || w.elastic_axis_frac >= 1.0 {
            e.push("Elastic axis must lie inside the chord.".into());
        }
        if w.cl_alpha <= 0.0 {
            e.push("Section lift-curve slope must be positive.".into());
        }
        if self.settings.strips < 6 || self.settings.strips > 80 {
            e.push("Spanwise strips must be between 6 and 80.".into());
        }
        if self.settings.modes < 2 || self.settings.modes > 12 {
            e.push("Structural modes must be between 2 and 12.".into());
        }
        match s.mode {
            StructureMode::WingBox => {
                if s.skin_thickness_root <= 0.0 || s.skin_thickness_tip <= 0.0 || s.web_thickness_root <= 0.0 || s.web_thickness_tip <= 0.0 {
                    e.push("Wing-box skin and web thicknesses must be positive.".into());
                }
                if s.e <= 0.0 || s.g <= 0.0 || s.density <= 0.0 {
                    e.push("Material E, G and density must be positive.".into());
                }
                if s.box_chord_frac <= 0.0 || s.thickness_ratio_root <= 0.0 || s.thickness_ratio_tip <= 0.0 {
                    e.push("Wing-box width and thickness ratios must be positive.".into());
                }
            }
            StructureMode::RootTipProperties => {
                if s.ei_root <= 0.0 || s.ei_tip <= 0.0 || s.gj_root <= 0.0 || s.gj_tip <= 0.0 || s.mass_root <= 0.0 || s.mass_tip <= 0.0 {
                    e.push("EI, GJ and mass per length must be positive at root and tip.".into());
                }
            }
            StructureMode::StationTable => {
                if s.stations.len() < 2 {
                    e.push("Station-table structure needs at least two stations (import a table or switch the property source).".into());
                } else if s.stations.iter().any(|st| st.ei <= 0.0 || st.gj <= 0.0 || st.mass_per_length <= 0.0) {
                    e.push("Every station needs positive EI, GJ and mass per length.".into());
                }
            }
        }
        let enabled: Vec<&MassCase> = self.mass_cases.iter().filter(|m| m.enabled).collect();
        if enabled.is_empty() {
            e.push("At least one mass case must be enabled.".into());
        }
        for m in enabled {
            if m.gross_mass <= 0.0 {
                e.push(format!("Mass case '{}' has no gross mass.", m.name));
            }
        }
        if c.vc_eas <= 0.0 || c.vd_eas <= 0.0 {
            e.push("VC and VD must be positive.".into());
        }
        if c.ultimate_factor <= 0.0 {
            e.push("Ultimate factor must be positive.".into());
        }
        if c.cl_max <= 0.0 || c.cl_min >= 0.0 {
            e.push("CL max must be positive and CL min negative.".into());
        }
        if c.max_altitude > 20000.0 {
            e.push("The atmosphere model is valid up to 20 000 m.".into());
        }
        if c.include_tuned_gust && !(c.gust_mlw_ratio > 0.0 && c.gust_mlw_ratio <= 1.0 && c.gust_mzfw_ratio > 0.0 && c.gust_mzfw_ratio <= 1.0) {
            e.push("The weight ratios of the tuned gust must be above 0 and at most 1.".into());
        }
        if c.gust_pitch && !(self.tail.pitch_gyration > 0.0 && self.tail.pitch_gyration < 1.0 && self.tail.fuselage_length > 0.0) {
            e.push("Pitch freedom in the gust response needs a fuselage length and a radius of gyration between 0 and 1 of it.".into());
        }
        if c.gust_pitch && self.tail.enabled && self.tail.lift_slope <= 0.0 {
            e.push("The lift-curve slope of the balancing surface must be positive.".into());
        }
        if self.tail.neutral_point < 0.0 {
            e.push("The neutral point cannot be negative. Enter 0 to have it estimated.".into());
        }
        if self.tail.enabled && self.tail.arm.abs() < 1e-6 {
            e.push("The balancing surface needs an arm: positive for a tail, negative for a canard. Switch it off for a tailless aircraft.".into());
        }
        if self.fuel.eta_outboard <= self.fuel.eta_inboard {
            e.push("Fuel tank outboard end must be outboard of the inboard end.".into());
        }
        e
    }
}

impl Project {
    /// Inputs that can be analysed but deserve a second look. They never stop a run; each is
    /// reported as a finding: (title, explanation).
    pub fn advisories(&self) -> Vec<(String, String)> {
        let mut a: Vec<(String, String)> = Vec::new();
        let mut note = |t: &str, d: &str| a.push((t.to_string(), d.to_string()));
        if self.kind != VehicleKind::FixedWing {
            let (r, v) = (&self.rotor, &self.rotor.envelope);
            if v.n_max < 1.0 || v.n_min > 1.0 {
                note("Load factors do not bracket 1 g", "The manoeuvre range leaves out level flight. That is allowed; check it is what you intend.");
            }
            if v.ultimate_factor < 1.0 {
                note("Ultimate factor below 1", "Margins are checked at less than limit load.");
            }
            if r.blade.n_blades == 1 {
                note("Single-bladed rotor", "The loads are those of the one blade; the unbalanced hub forces of a single-bladed rotor and its counterweight are not modelled.");
            }
            if r.blade.root_cutout > 0.5 {
                note("Root cut-out beyond 50 % radius", "Momentum theory assumes the whole disc carries thrust; with so little blade the inflow estimate is poor.");
            }
            if r.control == crate::rotor::RotorControl::FixedPitchRpm && r.rpm > r.rpm_max {
                note("Nominal rotor speed above the drive limit", "The nominal speed is higher than the maximum the drive can reach; trimmed cases stop at the drive limit.");
            }
            return a;
        }
        let (w, c) = (&self.wing, &self.criteria);
        if c.vd_eas <= c.vc_eas {
            note("VD is not above VC", "The dive speed is taken as 1.02 VC so the envelope stays closed. Enter the real dive speed for a meaningful VD case and flutter clearance.");
        }
        if c.ultimate_factor < 1.0 {
            note("Ultimate factor below 1", "Margins are checked at less than limit load.");
        }
        if c.include_tuned_gust && !c.include_dynamic_gust {
            note("Tuned gust lengths are switched on without the dynamic gust response", "The sweep of gust lengths is part of the dynamic gust response, so it is not run. Switch the dynamic gust response on under Design Criteria > Gusts.");
        }
        if c.gust_pitch && !c.include_dynamic_gust {
            note("Pitch freedom is switched on without the dynamic gust response", "Pitch freedom belongs to the dynamic gust response, so it has no effect. Switch the dynamic gust response on under Design Criteria > Gusts.");
        }
        if c.gust_loads_in_envelope && !c.include_dynamic_gust {
            note("Gust loads in the envelope without the dynamic gust response", "There are no dynamic gust loads to add to the envelope. Switch the dynamic gust response on under Design Criteria > Gusts.");
        }
        if c.include_tuned_gust && c.basis != CertBasis::Part25Transport {
            note("Tuned gust lengths with a basis other than Part 25", "The reference gust velocities and the flight profile factor are those of 14 CFR / CS 25.341(a) for transport aircraft. Check that they are what your basis asks for.");
        }
        if c.basis == CertBasis::Custom && (c.n_max_custom < 1.0 || c.n_min_custom > 1.0) {
            note("Load factors do not bracket 1 g", "The manoeuvre range leaves out level flight. That is allowed; check it is what you intend.");
        }
        if !self.tail.enabled {
            note("No balancing surface: pitch is not trimmed", "The wing carries the whole load and the pitching moment about the centre of gravity is left unbalanced. Elevon or reflex trim loads of a tailless aircraft are not computed.");
        } else if self.tail.arm < 0.0 {
            note("Balancing surface ahead of the wing (canard)", "Its balancing load is included; its downwash on the wing is not.");
        }
        if w.mean_sweep_deg().abs() > 45.0 {
            note("Sweep beyond 45 degrees", "A single row of lifting vortices and a straight beam lose accuracy on highly swept wings; treat the loads as indicative.");
        }
        if w.span > 0.0 && w.area() > 0.0 && w.aspect_ratio() < 3.0 {
            note("Aspect ratio below 3", "Beam theory and lifting-line aerodynamics assume a slender wing; a low-aspect-ratio wing needs a surface (plate/shell) model.");
        }
        if let Some(t) = w.table() {
            if t[0].eta > 1e-6 || t[t.len() - 1].eta < 1.0 - 1e-6 {
                note("Planform table does not span root to tip", "Inboard of the first station and outboard of the last, chord, leading edge and twist are held constant.");
            }
        }
        a
    }
}

pub const TEMPLATE_NAMES: [&str; 10] = [
    "Regional transport (swept wing)",
    "Light aircraft (Part 23)",
    "HALE UAV (high aspect ratio)",
    "Goland wing (flutter validation)",
    "Light helicopter (hingeless rotor)",
    "Quadcopter (fixed-pitch props)",
    "Hexacopter (heavy lift)",
    "Worked example: ATR 72-600 class turboprop",
    "Worked example: Bo 105 class helicopter",
    "Worked example: Matrice 600 Pro class hexacopter",
];

/// Templates from this index on are the worked examples of `examples.rs`.
pub const FIRST_EXAMPLE: usize = 7;

pub fn template(index: usize) -> Project {
    match index {
        1 => light_aircraft(),
        2 => hale_uav(),
        3 => goland_wing(),
        4 => light_helicopter(),
        5 => quadcopter(),
        6 => hexacopter(),
        7 => crate::examples::turboprop_transport(),
        8 => crate::examples::hingeless_helicopter(),
        9 => crate::examples::heavy_hexacopter(),
        _ => regional_transport(),
    }
}

fn rotorcraft(name: &str, description: &str, kind: VehicleKind, rotor: RotorSystem, masses: &[(&str, f64)]) -> Project {
    let mut p = Project::default();
    p.name = name.into();
    p.description = description.into();
    p.kind = kind;
    p.rotor = rotor;
    p.mass_cases = masses.iter().map(|(n, m)| MassCase::new(n, *m, 0.0, 0.25)).collect();
    p.connectors = default_connectors();
    p
}

pub fn light_helicopter() -> Project {
    rotorcraft(
        "Light helicopter",
        "2.3 t class utility helicopter with a four-blade hingeless main rotor at constant speed, controlled by collective and cyclic pitch.",
        VehicleKind::Helicopter,
        crate::rotor::helicopter_system(),
        &[("Maximum gross", 2300.0), ("Light", 1600.0)],
    )
}

pub fn quadcopter() -> Project {
    rotorcraft(
        "Quadcopter",
        "3.4 kg camera quadcopter: four fixed-pitch 15 inch propellers on carbon tube arms, thrust controlled by rotor speed.",
        VehicleKind::Multirotor,
        RotorSystem::default(),
        &[("Take-off", 3.4), ("No payload", 2.6)],
    )
}

pub fn hexacopter() -> Project {
    rotorcraft(
        "Hexacopter",
        "24 kg heavy-lift hexacopter: six fixed-pitch 30 inch propellers; includes the one-rotor-out case.",
        VehicleKind::Multirotor,
        crate::rotor::hexacopter_system(),
        &[("Maximum payload", 24.0), ("Empty", 14.0)],
    )
}

pub fn default_connectors() -> Vec<ConnectorProfile> {
    let unverified = "No public interface specification was available for this tool when the profile was created, so it exports \
        FlexLoads' neutral schema. Confirm the expected file layout with the tool owner, adjust the format, then tick 'Format verified'.";
    let mk = |name: &str, format: ConnectorFormat, notes: &str, verified: bool| ConnectorProfile {
        name: name.into(),
        format,
        notes: notes.into(),
        format_verified: verified,
        ..Default::default()
    };
    vec![
        mk("AVIDES", ConnectorFormat::NeutralJson, unverified, false),
        mk("ORION", ConnectorFormat::CsvTables, unverified, false),
        mk("ALDER", ConnectorFormat::NeutralJson, unverified, false),
        mk(
            "NASTRAN (bulk data)",
            ConnectorFormat::NastranBulk,
            "Stick model (GRID/CBAR/PBAR/MAT1/CONM2) with one FORCE/MOMENT load set and SUBCASE per load case. Small-field format, SI units.",
            true,
        ),
        mk("Spreadsheet (CSV)", ConnectorFormat::CsvTables, "Flat CSV tables for Excel, MATLAB or Python post-processing.", true),
    ]
}

pub fn regional_transport() -> Project {
    let mut p = Project::default();
    p.name = "Regional transport".into();
    p.description = "70-seat class twin with a 25 degree swept, tapered aluminium wing and wing-mounted engines.".into();
    p.point_masses.push(PointMass { name: "Engine + nacelle".into(), eta: 0.30, mass: 1600.0, x_offset: -2.2, pitch_inertia: 900.0 });
    p.mass_cases = vec![
        MassCase::new("MTOW", 38000.0, 6000.0, 0.25),
        MassCase::new("MZFW (no wing fuel)", 33000.0, 0.0, 0.22),
        MassCase::new("MLW", 35500.0, 2500.0, 0.30),
        MassCase::new("Light / forward CG", 26500.0, 1200.0, 0.15),
    ];
    // Tuned discrete gusts with the weight ratios of the mass cases above.
    p.criteria.include_tuned_gust = true;
    p.criteria.gust_mlw_ratio = 35500.0 / 38000.0;
    p.criteria.gust_mzfw_ratio = 33000.0 / 38000.0;
    // The long gusts of that family need the aircraft free to pitch.
    p.criteria.gust_pitch = true;
    p.mission = vec![
        MissionSegment::new("Initial climb", 1500.0, 0.35, 37800.0, 5850.0, 4.0),
        MissionSegment::new("Climb", 5000.0, 0.52, 37300.0, 5400.0, 12.0),
        MissionSegment::new("Cruise start", 10000.0, 0.72, 36800.0, 4900.0, 40.0),
        MissionSegment::new("Cruise end", 10500.0, 0.72, 34600.0, 2700.0, 40.0),
        MissionSegment::new("Descent", 6000.0, 0.60, 34300.0, 2400.0, 14.0),
        MissionSegment::new("Hold", 1800.0, 0.34, 34000.0, 2100.0, 15.0),
        MissionSegment::new("Approach", 600.0, 0.24, 33700.0, 1800.0, 6.0),
    ];
    p.connectors = default_connectors();
    p
}

pub fn light_aircraft() -> Project {
    let mut p = Project::default();
    p.name = "Light aircraft".into();
    p.description = "Four-seat single-engine tourer with an unswept cantilever metal wing, Part 23 utility category.".into();
    p.wing = WingGeometry {
        planform_table: false,
        stations: Vec::new(),
        span: 10.9,
        root_chord: 1.63,
        tip_chord: 1.13,
        sweep_qc_deg: 0.0,
        root_incidence_deg: 1.5,
        tip_twist_deg: -2.5,
        cl_alpha: 6.1,
        cm0: -0.06,
        cl_max_section: 1.6,
        elastic_axis_frac: 0.35,
    };
    p.structure = WingStructure {
        box_chord_frac: 0.40,
        thickness_ratio_root: 0.12,
        thickness_ratio_tip: 0.12,
        skin_thickness_root: 0.0030,
        skin_thickness_tip: 0.0008,
        web_thickness_root: 0.0016,
        web_thickness_tip: 0.0008,
        non_optimum_factor: 1.8,
        material_name: "Al 2024-T3".into(),
        e: 73e9,
        g: 28e9,
        density: 2780.0,
        ftu: 440e6,
        fcy: 290e6,
        fsu: 280e6,
        stringer_pitch: 0.09,
        section_cg_frac: 0.41,
        radius_gyration_frac: 0.25,
        ..Default::default()
    };
    p.fuel = FuelSystem { eta_inboard: 0.08, eta_outboard: 0.45, fuel_cg_frac: 0.35 };
    p.aileron = ControlSurface { enabled: true, eta_inboard: 0.58, eta_outboard: 0.96, chord_frac: 0.22, max_deflection_deg: 20.0 };
    p.tail = TailGeometry { arm: 4.3, area: 3.1, fuselage_length: 8.2, fuselage_diameter: 1.2, wing_apex_x: 2.1, enabled: true, ..Default::default() };
    p.criteria = DesignCriteria {
        basis: CertBasis::Part23Utility,
        vc_eas: 62.0,
        vd_eas: 87.0,
        mc: 0.30,
        md: 0.40,
        cl_max: 1.5,
        cl_min: -0.9,
        max_altitude: 4000.0,
        altitude_stations: 3,
        ..Default::default()
    };
    p.mass_cases = vec![MassCase::new("MTOW", 1100.0, 150.0, 0.27), MassCase::new("Solo / low fuel", 780.0, 30.0, 0.20)];
    p.mission = vec![
        MissionSegment::new("Climb", 600.0, 0.12, 1095.0, 146.0, 8.0),
        MissionSegment::new("Cruise", 2400.0, 0.19, 1070.0, 122.0, 120.0),
        MissionSegment::new("Descent", 900.0, 0.17, 1000.0, 55.0, 10.0),
        MissionSegment::new("Pattern", 300.0, 0.11, 990.0, 48.0, 6.0),
    ];
    p.connectors = default_connectors();
    p
}

pub fn hale_uav() -> Project {
    let mut p = Project::default();
    p.name = "HALE UAV".into();
    p.description =
        "High-altitude long-endurance UAV with a very flexible aspect-ratio 29 composite wing. Shows large deflections and reduced aeroelastic margins.".into();
    p.wing = WingGeometry {
        planform_table: false,
        stations: Vec::new(),
        span: 35.0,
        root_chord: 1.6,
        tip_chord: 0.8,
        sweep_qc_deg: 0.0,
        root_incidence_deg: 2.0,
        tip_twist_deg: -2.0,
        cl_alpha: 6.2,
        cm0: -0.10,
        cl_max_section: 1.5,
        elastic_axis_frac: 0.36,
    };
    p.structure = WingStructure {
        box_chord_frac: 0.50,
        thickness_ratio_root: 0.17,
        thickness_ratio_tip: 0.15,
        skin_thickness_root: 0.0060,
        skin_thickness_tip: 0.0012,
        web_thickness_root: 0.0030,
        web_thickness_tip: 0.0012,
        non_optimum_factor: 1.6,
        material_name: "CFRP quasi-isotropic".into(),
        e: 60e9,
        g: 21e9,
        density: 1600.0,
        ftu: 520e6,
        fcy: 380e6,
        fsu: 150e6,
        check_skin_buckling: false,
        section_cg_frac: 0.43,
        radius_gyration_frac: 0.25,
        ..Default::default()
    };
    p.fuel = FuelSystem { eta_inboard: 0.03, eta_outboard: 0.55, fuel_cg_frac: 0.40 };
    p.aileron = ControlSurface { enabled: true, eta_inboard: 0.75, eta_outboard: 0.97, chord_frac: 0.25, max_deflection_deg: 15.0 };
    p.tail = TailGeometry { arm: 7.5, area: 5.5, fuselage_length: 13.0, fuselage_diameter: 1.1, wing_apex_x: 4.6, enabled: true, ..Default::default() };
    p.criteria = DesignCriteria {
        basis: CertBasis::Custom,
        n_max_custom: 2.5,
        n_min_custom: -1.0,
        vc_eas: 52.0,
        vd_eas: 66.0,
        mc: 0.55,
        md: 0.62,
        cl_max: 1.4,
        cl_min: -0.7,
        max_altitude: 18000.0,
        altitude_stations: 5,
        // Reduced design gusts: at this wing loading the transport-category values would give
        // gust load factors near 5 g, which no HALE airframe is designed for.
        gust_vb: 10.0,
        gust_vc: 7.6,
        gust_vd: 3.8,
        ..Default::default()
    };
    p.point_masses.push(PointMass { name: "Sensor pod".into(), eta: 0.45, mass: 60.0, x_offset: -0.25, pitch_inertia: 6.0 });
    p.mass_cases = vec![
        MassCase::new("Take-off", 3200.0, 1200.0, 0.28),
        MassCase::new("Mid mission", 2600.0, 600.0, 0.27),
        MassCase::new("End of mission", 2050.0, 60.0, 0.26),
    ];
    p.mission = vec![
        MissionSegment::new("Climb", 6000.0, 0.22, 3150.0, 1150.0, 60.0),
        MissionSegment::new("Outbound cruise", 15000.0, 0.45, 3000.0, 1000.0, 240.0),
        MissionSegment::new("Loiter", 17500.0, 0.50, 2500.0, 500.0, 900.0),
        MissionSegment::new("Return", 15000.0, 0.42, 2150.0, 150.0, 240.0),
        MissionSegment::new("Descent", 5000.0, 0.18, 2080.0, 85.0, 50.0),
    ];
    p.connectors = default_connectors();
    p
}

/// Goland wing: the classic cantilever flutter benchmark. With 2-D strip aerodynamics the
/// reference flutter speed is 137.2 m/s at 70.7 rad/s and divergence is at 252 m/s (sea level).
pub fn goland_wing() -> Project {
    let mut p = Project::default();
    p.name = "Goland wing".into();
    p.description = "Uniform cantilever wing used world-wide to validate flutter codes. Strip-theory aerodynamics, sea level.".into();
    p.wing = WingGeometry {
        planform_table: false,
        stations: Vec::new(),
        span: 12.192,
        root_chord: 1.8288,
        tip_chord: 1.8288,
        sweep_qc_deg: 0.0,
        root_incidence_deg: 0.0,
        tip_twist_deg: 0.0,
        cl_alpha: 2.0 * PI,
        cm0: 0.0,
        cl_max_section: 1.5,
        elastic_axis_frac: 0.33,
    };
    // I_alpha about the elastic axis is 8.64 kg m; remove the parallel-axis term to get the CG value.
    let d = 0.10 * 1.8288;
    p.structure = WingStructure {
        mode: StructureMode::RootTipProperties,
        ei_root: 9.77e6,
        ei_tip: 9.77e6,
        gj_root: 0.987e6,
        gj_tip: 0.987e6,
        mass_root: 35.71,
        mass_tip: 35.71,
        section_cg_frac: 0.43,
        radius_gyration_frac: ((8.64 - 35.71 * d * d) / 35.71_f64).sqrt() / 1.8288,
        check_skin_buckling: false,
        ..Default::default()
    };
    p.fuel = FuelSystem { eta_inboard: 0.05, eta_outboard: 0.6, fuel_cg_frac: 0.4 };
    p.aileron = ControlSurface { enabled: true, eta_inboard: 0.65, eta_outboard: 0.95, chord_frac: 0.25, max_deflection_deg: 15.0 };
    p.tail = TailGeometry { arm: 6.5, area: 4.5, fuselage_length: 11.0, fuselage_diameter: 1.3, wing_apex_x: 3.6, enabled: true, ..Default::default() };
    p.criteria = DesignCriteria {
        basis: CertBasis::Custom,
        n_max_custom: 3.0,
        n_min_custom: -1.2,
        vc_eas: 90.0,
        vd_eas: 115.0,
        mc: 0.40,
        md: 0.48,
        cl_max: 1.4,
        cl_min: -0.8,
        max_altitude: 6000.0,
        altitude_stations: 3,
        ..Default::default()
    };
    p.settings.aero = AeroMethod::StripTheory;
    p.settings.strips = 30;
    p.mass_cases = vec![MassCase::new("Design mass", 2600.0, 0.0, 0.28)];
    p.mission = vec![MissionSegment::new("Cruise", 3000.0, 0.25, 2600.0, 0.0, 60.0)];
    p.connectors = default_connectors();
    p
}

#[cfg(test)]
mod planform_tests {
    use super::*;

    /// A station table that describes the trapezoid must give the trapezoid's numbers.
    #[test]
    fn table_reproduces_the_trapezoid() {
        let a = WingGeometry::default();
        let mut b = a.clone();
        b.stations = a.stations_from_trapezoid();
        b.planform_table = true;
        let close = |x: f64, y: f64| (x - y).abs() <= 1e-9 * (1.0 + y.abs());
        assert!(close(b.area(), a.area()) && close(b.mac(), a.mac()) && close(b.y_mac(), a.y_mac()) && close(b.x_le_mac(), a.x_le_mac()));
        for k in 0..=20 {
            let e = k as f64 / 20.0;
            assert!(close(b.chord(e), a.chord(e)) && close(b.x_qc(e), a.x_qc(e)) && close(b.x_ea(e), a.x_ea(e)) && close(b.twist_rad(e), a.twist_rad(e)), "eta {}", e);
        }
    }

    /// Area and mean chord of a cranked planform against hand integration.
    #[test]
    fn cranked_planform_integrals() {
        let mut w = WingGeometry { span: 10.0, planform_table: true, ..Default::default() };
        w.stations = vec![
            PlanformStation { eta: 0.0, chord: 2.0, x_le: 0.0, twist_deg: 0.0 },
            PlanformStation { eta: 0.4, chord: 2.0, x_le: 0.0, twist_deg: 0.0 },
            PlanformStation { eta: 1.0, chord: 1.0, x_le: 0.5, twist_deg: -2.0 },
        ];
        // Half wing: 2 m x 2 m rectangle plus a 3 m trapezoid from 2 m to 1 m chord.
        assert!((w.area() - 2.0 * (4.0 + 4.5)).abs() < 1e-12);
        // Integral of c^2 dy over the half wing: 8 + 3 * (4 + 2 + 1) / 3 = 15.
        assert!((w.mac() - 2.0 * 15.0 / 17.0).abs() < 1e-12);
        assert!((w.chord(0.7) - 1.5).abs() < 1e-12 && (w.x_le(0.7) - 0.25).abs() < 1e-12);
    }
}