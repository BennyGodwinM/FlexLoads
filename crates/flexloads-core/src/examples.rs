//! Worked examples modelled on real vehicles.
//!
//! Each model is built from figures the manufacturer or a research report has published
//! (dimensions, weights, speeds, rotor data). What is not published - skin gauges, blade
//! stiffness, arm tubes - is estimated, and the comments say which is which:
//!
//!   [P]  published figure
//!   [D]  derived from published figures
//!   [E]  estimate
//!
//! The same classification, with the sources, is in `docs/examples.md`. These are independent
//! engineering models. They are not manufacturer data and say nothing about the airworthiness
//! of the real vehicles.

use crate::model::*;
use crate::rotor::*;

const KT: f64 = 0.514444;

/// Regional turboprop with the outer dimensions, weights and speeds of the ATR 72-600.
pub fn turboprop_transport() -> Project {
    let mut p = Project::default();
    p.name = "ATR 72-600 class turboprop".into();
    p.description = "Worked example: a 70-seat turboprop with the published span, wing area, weights and speed limits of the ATR 72-600. \
        Planform break, wing box and engine installation are estimates. Independent model, not manufacturer data."
        .into();
    let span = 27.05; // [P]
    // Constant-chord centre section and tapered outer panels. The chords and the break are
    // chosen to give the published 61.0 m2 [D]; outer-panel sweep and twist are estimates.
    let (c_root, c_tip, y_break) = (2.57, 1.59, 4.83);
    p.wing = WingGeometry {
        planform_table: true,
        stations: vec![
            PlanformStation { eta: 0.0, chord: c_root, x_le: 0.0, twist_deg: 2.0 },
            PlanformStation { eta: y_break / (0.5 * span), chord: c_root, x_le: 0.0, twist_deg: 2.0 },
            PlanformStation { eta: 1.0, chord: c_tip, x_le: 0.72, twist_deg: -1.0 },
        ],
        span,
        root_chord: c_root,
        tip_chord: c_tip,
        sweep_qc_deg: 2.0,
        root_incidence_deg: 2.0,
        tip_twist_deg: -3.0,
        cl_alpha: 6.2,
        cm0: -0.02,
        cl_max_section: 1.6,
        elastic_axis_frac: 0.38,
    };
    // Aluminium two-spar box [E]. (The real outer wing box is reported to be carbon fibre.)
    p.structure = WingStructure {
        box_chord_frac: 0.45,
        thickness_ratio_root: 0.18,
        thickness_ratio_tip: 0.13,
        // Cover thickness is the skin with its stringers smeared in. Sized with the program
        // until the lowest margin of safety was a little above zero.
        skin_thickness_root: 0.0110,
        skin_thickness_tip: 0.0016,
        web_thickness_root: 0.0045,
        web_thickness_tip: 0.0016,
        non_optimum_factor: 2.0,
        material_name: "Al 7075-T6 (estimate)".into(),
        stringer_pitch: 0.12,
        ..Default::default()
    };
    // Tanks outboard of the nacelles; 5,000 kg in all [P], extent [E].
    p.fuel = FuelSystem { eta_inboard: 0.30, eta_outboard: 0.80, fuel_cg_frac: 0.40 };
    // Engine, propeller and nacelle on each wing at 4.05 m from the centre line [E].
    p.point_masses = vec![PointMass { name: "Engine, propeller, nacelle".into(), eta: 4.05 / (0.5 * span), mass: 1000.0, x_offset: -2.0, pitch_inertia: 600.0 }];
    p.aileron = ControlSurface { enabled: true, eta_inboard: 0.74, eta_outboard: 0.98, chord_frac: 0.25, max_deflection_deg: 14.0 };
    // Fuselage length 27.17 m [P]; tail arm and area [E].
    p.tail = TailGeometry { arm: 13.5, area: 11.7, fuselage_length: 27.17, fuselage_diameter: 2.87, wing_apex_x: 11.3, enabled: true, ..Default::default() };
    p.criteria = DesignCriteria {
        basis: CertBasis::Part25Transport,
        vc_eas: 250.0 * KT, // VMO 250 kt [P]
        vd_eas: 300.0 * KT, // [E] 1.2 VMO
        mc: 0.55,           // MMO [P]
        md: 0.62,           // [E]
        cl_max: 1.6,        // clean [E]
        cl_min: -0.8,
        max_altitude: 7620.0, // 25,000 ft [P]
        altitude_stations: 4,
        include_tuned_gust: true,
        gust_pitch: true,
        gust_mlw_ratio: 22350.0 / 23000.0,
        gust_mzfw_ratio: 21000.0 / 23000.0,
        ..Default::default()
    };
    // MTOW 23,000 kg, MZFW 21,000 kg, maximum fuel 5,000 kg [P]; MLW 22,350 kg and the light
    // case are typical figures [E]; centre-of-gravity positions [E].
    p.mass_cases = vec![
        MassCase::new("MTOW, maximum payload", 23000.0, 2000.0, 0.26),
        MassCase::new("MTOW, maximum fuel", 23000.0, 5000.0, 0.24),
        MassCase::new("MZFW (no wing fuel)", 21000.0, 0.0, 0.28),
        MassCase::new("MLW", 22350.0, 1350.0, 0.27),
        MassCase::new("Light, forward CG", 14500.0, 800.0, 0.16),
    ];
    // A 300 nautical mile sector [E].
    p.mission = vec![
        MissionSegment::new("Initial climb", 900.0, 0.26, 22950.0, 1960.0, 3.0),
        MissionSegment::new("Climb", 3500.0, 0.33, 22800.0, 1810.0, 14.0),
        MissionSegment::new("Cruise start", 7000.0, 0.45, 22650.0, 1660.0, 25.0),
        MissionSegment::new("Cruise end", 7000.0, 0.45, 22300.0, 1310.0, 25.0),
        MissionSegment::new("Descent", 3500.0, 0.40, 22230.0, 1240.0, 12.0),
        MissionSegment::new("Approach", 600.0, 0.20, 22150.0, 1160.0, 6.0),
    ];
    p.connectors = default_connectors();
    p
}

/// Light twin-engine helicopter with the published main rotor of the Bo 105.
pub fn hingeless_helicopter() -> Project {
    let mut p = Project::default();
    p.name = "Bo 105 class helicopter".into();
    p.description = "Worked example: the four-blade hingeless main rotor of the Bo 105 from published rotor data (radius, chord, twist, tip speed, \
        Lock number, first flap frequency). Blade stiffness is calibrated to the published flap frequency. Independent model, not manufacturer data."
        .into();
    p.kind = VehicleKind::Helicopter;
    let radius = 4.91; // [P]
    let cutout = 0.08; // [E] the uniform model blade is clamped here, 0.39 m from the shaft
    p.rotor = RotorSystem {
        control: RotorControl::CollectiveCyclic,
        blade: Blade {
            radius,
            root_cutout: cutout,
            n_blades: 4,      // [P]
            chord_root: 0.27, // [P]
            chord_tip: 0.27,
            // -8 deg of linear twist over the radius [P]; only the part outboard of the clamp
            // counts, and collective takes up the datum.
            twist_root_deg: 0.0,
            twist_tip_deg: -8.0 * (1.0 - cutout),
            pitch_ratio: 0.0,
            cl_alpha: 5.73,
            cl_max: 1.2, // NACA 23012 class section at blade Mach numbers [E]
            cd0: 0.009,
            cd2: 0.3,
            tip_loss: true,
            hub: HubType::Hingeless, // [P]
            mode: BladeMode::Direct,
            thickness_ratio_root: 0.12,
            thickness_ratio_tip: 0.12,
            e_modulus: 45.0e9,
            density: 1900.0,
            // Uniform mass that gives the published Lock number of 5.0 [D].
            mass_root: BO105_MASS,
            mass_tip: BO105_MASS,
            // Uniform flap stiffness calibrated so that the first flap mode sits at the
            // published 1.12 per rev at 100 % rotor speed [D].
            ei_root: BO105_EI,
            ei_tip: BO105_EI,
            ea_root: 1.2e8, // [E]
            ea_tip: 8.0e7,  // [E]
            // Glass-fibre roving: about half its failure strain as the static allowable and a
            // typical high-cycle value as the endurance limit [E].
            strain_allow: 10000e-6,
            strain_endurance: 3000e-6,
            damping: 0.01,
            precone_deg: 2.5, // [E] the value usually quoted for this hub
        },
        // Tip speed 218 m/s [P] with R = 4.91 m gives 424 rpm [D].
        rpm: 424.0,
        rpm_max: 424.0,
        rotors: vec![RotorMount { name: "Main rotor".into(), ..Default::default() }],
        arm: ArmSpec { enabled: false, ..Default::default() },
        envelope: RotorEnvelope {
            v_max: 131.0 * KT, // maximum cruise [E]
            n_max: 3.5,        // [P]
            n_min: -1.0,       // [P]
            gust_w: 9.1,       // 30 ft/s, the small-rotorcraft design gust
            max_altitude: 3000.0,
            altitude_stations: 2,
            control_fraction: 0.0,
            drag_area: 1.4, // [E]
            ultimate_factor: 1.5,
            overspeed: 1.08,           // [E]
            rotor_out: false,
            vne_factor: 145.0 / 131.0, // VNE 145 kt [P]
            standard_cases: true,
        },
        elements: 30,
        modes: 4,
        azimuth_steps: 72,
    };
    // Maximum take-off mass 2,500 kg [P]; the light case is empty mass 1,276 kg [P] plus crew
    // and some fuel [E].
    p.mass_cases = vec![MassCase::new("Maximum gross", 2500.0, 0.0, 0.25), MassCase::new("Light", 1600.0, 0.0, 0.25)];
    p.connectors = default_connectors();
    p
}

/// Uniform flap stiffness of the Bo 105 class model blade [N m2]; see `hingeless_helicopter`.
pub const BO105_EI: f64 = 1.32e4;
/// Uniform running mass of the Bo 105 class model blade [kg/m].
pub const BO105_MASS: f64 = 5.59;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn turboprop_reproduces_the_published_wing_area() {
        let p = turboprop_transport();
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        assert!((p.wing.area() - 61.0).abs() < 0.05, "area {}", p.wing.area());
        assert!((p.wing.aspect_ratio() - 12.0).abs() < 0.05);
    }

    /// The helicopter blade is calibrated to two published rotor figures; this keeps it so.
    #[test]
    fn helicopter_blade_matches_published_lock_number_and_flap_frequency() {
        let p = hingeless_helicopter();
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let (r, _) = crate::rotor::run(&p, &|_, _| {}, &AtomicBool::new(false)).expect("rotor run");
        assert!((r.lock_number - 5.0).abs() < 0.03, "Lock number {}", r.lock_number);
        assert!((r.freq_per_rev[0] - 1.12).abs() < 0.005, "first flap {}", r.freq_per_rev[0]);
        assert!((r.solidity - 0.07).abs() < 0.0005);
        // Tip speed 218 m/s.
        assert!((p.rotor.rpm * std::f64::consts::PI / 30.0 * p.rotor.blade.radius - 218.0).abs() < 0.5);
    }

    #[test]
    fn hexacopter_layout_has_the_published_wheelbase() {
        let p = heavy_hexacopter();
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let m = &p.rotor.rotors;
        assert_eq!(m.len(), 6);
        let diagonal = (m[0].x - m[3].x).hypot(m[0].y - m[3].y);
        assert!((diagonal - 1.133).abs() < 1e-9);
    }
}

/// Six-rotor camera platform with the published dimensions and limits of the Matrice 600 Pro.
pub fn heavy_hexacopter() -> Project {
    let mut p = Project::default();
    p.name = "Matrice 600 Pro class hexacopter".into();
    p.description = "Worked example: a hexacopter with the published wheelbase, weights, propeller size and speed limits of the DJI Matrice 600 Pro. \
        Blade section, materials, drive speed and arm tubes are estimates. Independent model, not manufacturer data."
        .into();
    p.kind = VehicleKind::Multirotor;
    p.rotor = RotorSystem {
        control: RotorControl::FixedPitchRpm,
        blade: Blade {
            radius: 0.5 * 21.0 * 0.0254, // 21 inch propeller, from the 2170 designation [D]
            root_cutout: 0.14,
            n_blades: 2,
            chord_root: 0.046, // [E]
            chord_tip: 0.020,  // [E]
            // The designation gives 7 inch pitch on 21 inches (0.33), measured on the flat
            // lower surface. A cambered section lifts at that angle, so the pitch of the
            // zero-lift line is about 3 degrees higher [E].
            pitch_ratio: 0.46,
            thickness_ratio_root: 0.13,
            thickness_ratio_tip: 0.085,
            e_modulus: 40.0e9, // carbon-reinforced moulding [E]
            density: 1500.0,
            ..Default::default()
        },
        rpm: 3000.0,
        rpm_max: 5200.0, // [E] about 1.7 times the hover thrust at maximum weight
        rotors: ring_layout(6, 0.5 * 1.133, 30.0), // diagonal wheelbase 1,133 mm [P]
        arm: ArmSpec { outer_diameter: 0.040, wall_thickness: 0.002, e_modulus: 70.0e9, density: 1600.0, allowable_stress: 600.0e6, motor_mass: 0.50, hub_radius: 0.13, enabled: true }, // [E]
        envelope: RotorEnvelope {
            v_max: 65.0 / 3.6, // 65 km/h in still air [P]
            n_max: 2.0,        // [E]
            n_min: 0.3,        // [E]
            gust_w: 5.0,       // [E] vertical gust; the published limit is 8 m/s of steady wind
            max_altitude: 2500.0, // service ceiling with these propellers [P]
            altitude_stations: 2,
            control_fraction: 0.4, // [E]
            drag_area: 0.12,       // [E]
            ultimate_factor: 1.5,
            overspeed: 1.0,
            rotor_out: true,
            vne_factor: 1.0,
            standard_cases: true,
        },
        ..Default::default()
    };
    // 15.5 kg maximum take-off, 9.5 kg with batteries and no payload [P].
    p.mass_cases = vec![MassCase::new("Maximum take-off", 15.5, 0.0, 0.25), MassCase::new("No payload", 9.5, 0.0, 0.25)];
    p.connectors = default_connectors();
    p
}
