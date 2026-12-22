//! Rotor and multi-rotor loads.
//!
//! One blade is modelled as a rotating Euler-Bernoulli beam in flap (centrifugal stiffening
//! included) and driven by blade-element aerodynamics: annular momentum theory with Prandtl
//! tip loss in axial flight, Glauert momentum inflow with the Drees linear distribution in
//! forward flight. The modal equations are marched around the azimuth until the response is
//! periodic; section loads come from force summation over that last revolution.
//!
//! Limits (see the training notes): flap bending only - no lead-lag, no blade torsion, no
//! free wake, no dynamic stall, no ground or air resonance.

use crate::envelope::{par_map, Issue, Severity};
use crate::model::Project;
use crate::numerics::{generalized_eig, Lu, Mat};
use crate::solver::{isa, G0};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub use crate::rotor_cases::{build_cases, trim_shares};

// ---------------------------------------------------------------------------------------------
// Input model
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleKind {
    #[default]
    FixedWing,
    Helicopter,
    Multirotor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HubType {
    /// Blade clamped to the hub at the root cut-out.
    Hingeless,
    /// Flap hinge at the root cut-out.
    Articulated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotorControl {
    /// Constant rotor speed; thrust and tip-path plane set by collective and cyclic pitch.
    CollectiveCyclic,
    /// Fixed-pitch propeller; thrust set by rotor speed.
    FixedPitchRpm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BladeMode {
    /// Solid aerofoil section of one material.
    SolidSection,
    /// Mass, EI and EA per length given at root and tip.
    Direct,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blade {
    pub radius: f64,
    /// Radius (fraction of R) where the blade proper starts: clamp or flap hinge.
    pub root_cutout: f64,
    pub n_blades: usize,
    pub chord_root: f64,
    pub chord_tip: f64,
    pub twist_root_deg: f64,
    pub twist_tip_deg: f64,
    /// Geometric pitch / diameter. When positive the blade has constant geometric pitch
    /// (propeller convention) and the linear twist is ignored.
    pub pitch_ratio: f64,
    pub cl_alpha: f64,
    pub cl_max: f64,
    pub cd0: f64,
    pub cd2: f64,
    pub tip_loss: bool,
    pub hub: HubType,
    pub mode: BladeMode,
    pub thickness_ratio_root: f64,
    pub thickness_ratio_tip: f64,
    pub e_modulus: f64,
    pub density: f64,
    pub mass_root: f64,
    pub mass_tip: f64,
    pub ei_root: f64,
    pub ei_tip: f64,
    pub ea_root: f64,
    pub ea_tip: f64,
    /// Ultimate allowable strain.
    pub strain_allow: f64,
    /// Allowable alternating strain for unlimited life.
    pub strain_endurance: f64,
    pub damping: f64,
    /// Pre-cone: the unloaded blade axis is tilted up out of the hub plane by this angle [deg].
    /// Flap deflection is measured from that line. Centrifugal force then relieves the steady
    /// bending of a hingeless blade.
    pub precone_deg: f64,
}

impl Default for Blade {
    fn default() -> Self {
        Blade {
            radius: 0.19,
            root_cutout: 0.15,
            n_blades: 2,
            chord_root: 0.032,
            chord_tip: 0.014,
            twist_root_deg: 0.0,
            twist_tip_deg: 0.0,
            pitch_ratio: 0.36,
            cl_alpha: 5.7,
            cl_max: 1.2,
            cd0: 0.015,
            cd2: 0.4,
            tip_loss: true,
            hub: HubType::Hingeless,
            mode: BladeMode::SolidSection,
            thickness_ratio_root: 0.14,
            thickness_ratio_tip: 0.09,
            e_modulus: 30.0e9,
            density: 1500.0,
            mass_root: 6.0,
            mass_tip: 5.0,
            ei_root: 1.2e5,
            ei_tip: 6.0e4,
            ea_root: 1.5e8,
            ea_tip: 8.0e7,
            strain_allow: 4500e-6,
            strain_endurance: 1500e-6,
            damping: 0.01,
            precone_deg: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BladeSection {
    pub chord: f64,
    pub twist: f64,
    pub mass: f64,
    pub ei: f64,
    pub ea: f64,
    /// Distance of the extreme fibre from the flap neutral axis.
    pub z: f64,
}

impl Blade {
    pub fn section(&self, r: f64) -> BladeSection {
        let x = r / self.radius;
        let s = ((x - self.root_cutout) / (1.0 - self.root_cutout).max(1e-6)).clamp(0.0, 1.0);
        let lerp = |a: f64, b: f64| a + (b - a) * s;
        let chord = lerp(self.chord_root, self.chord_tip);
        let t = lerp(self.thickness_ratio_root, self.thickness_ratio_tip) * chord;
        let twist = if self.pitch_ratio > 0.0 {
            (self.pitch_ratio * 2.0 * self.radius / (2.0 * PI * r.max(0.05 * self.radius))).atan()
        } else {
            lerp(self.twist_root_deg, self.twist_tip_deg).to_radians()
        };
        let (mass, ei, ea) = match self.mode {
            // Area and flap inertia of a typical aerofoil section: A = 0.685 c t, I = 0.036 c t^3.
            BladeMode::SolidSection => (self.density * 0.685 * chord * t, self.e_modulus * 0.036 * chord * t.powi(3), self.e_modulus * 0.685 * chord * t),
            BladeMode::Direct => (lerp(self.mass_root, self.mass_tip), lerp(self.ei_root, self.ei_tip), lerp(self.ea_root, self.ea_tip)),
        };
        BladeSection { chord, twist, mass, ei, ea, z: 0.5 * t }
    }

    pub fn solidity(&self) -> f64 {
        self.n_blades as f64 * 0.5 * (self.chord_root + self.chord_tip) / (PI * self.radius)
    }

    pub fn disc_area(&self) -> f64 {
        PI * self.radius * self.radius
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotorMount {
    pub name: String,
    /// Position of the rotor hub, x aft and y to the right of the centre of gravity [m].
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub clockwise: bool,
}

impl Default for RotorMount {
    fn default() -> Self {
        RotorMount { name: "Rotor".into(), x: 0.0, y: 0.0, z: 0.0, clockwise: false }
    }
}

/// Tubular arm carrying one rotor (multi-rotor airframes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArmSpec {
    pub outer_diameter: f64,
    pub wall_thickness: f64,
    pub e_modulus: f64,
    pub density: f64,
    pub allowable_stress: f64,
    /// Motor, propeller and speed controller at the arm tip [kg].
    pub motor_mass: f64,
    /// Radius of the centre body; the arm is clamped there.
    pub hub_radius: f64,
    /// The rotors sit on arms that are checked for strength and resonance. Switch off for a
    /// rotor carried on a mast or directly on the body.
    pub enabled: bool,
}

impl Default for ArmSpec {
    fn default() -> Self {
        ArmSpec { outer_diameter: 0.020, wall_thickness: 0.0015, e_modulus: 70.0e9, density: 1600.0, allowable_stress: 600.0e6, motor_mass: 0.16, hub_radius: 0.06, enabled: true }
    }
}

impl ArmSpec {
    pub fn inertia(&self) -> f64 {
        let d = (self.outer_diameter - 2.0 * self.wall_thickness).max(0.0);
        PI / 64.0 * (self.outer_diameter.powi(4) - d.powi(4))
    }
    pub fn mass_per_length(&self) -> f64 {
        let d = (self.outer_diameter - 2.0 * self.wall_thickness).max(0.0);
        self.density * PI / 4.0 * (self.outer_diameter.powi(2) - d.powi(2))
    }
    /// First bending frequency of a clamped arm of length `l` with the motor at its tip [Hz].
    pub fn frequency(&self, l: f64) -> f64 {
        let m = self.motor_mass + 0.2357 * self.mass_per_length() * l;
        (3.0 * self.e_modulus * self.inertia() / (m * l.powi(3))).sqrt() / (2.0 * PI)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotorEnvelope {
    /// Maximum level-flight true airspeed [m/s].
    pub v_max: f64,
    pub n_max: f64,
    pub n_min: f64,
    /// Design vertical gust [m/s].
    pub gust_w: f64,
    pub max_altitude: f64,
    pub altitude_stations: usize,
    /// Thrust change demanded from one rotor by full roll, pitch or yaw control, as a
    /// fraction of its trim thrust (multi-rotor).
    pub control_fraction: f64,
    /// Equivalent flat-plate drag area of the airframe [m^2].
    pub drag_area: f64,
    pub ultimate_factor: f64,
    /// Rotor overspeed as a factor on nominal speed (collective-controlled rotors).
    pub overspeed: f64,
    /// Add the one-rotor-inoperative case wherever the remaining rotors can balance it.
    pub rotor_out: bool,
    /// Never-exceed speed as a factor on the maximum level speed; 1 or less adds no VNE case.
    pub vne_factor: f64,
    /// Generate the standard case set. Switch off to analyse only the user's own cases.
    pub standard_cases: bool,
}

impl Default for RotorEnvelope {
    fn default() -> Self {
        RotorEnvelope { v_max: 20.0, n_max: 2.0, n_min: 0.3, gust_w: 6.0, max_altitude: 3000.0, altitude_stations: 2, control_fraction: 0.4, drag_area: 0.04, ultimate_factor: 1.5, overspeed: 1.1, rotor_out: false, vne_factor: 1.0, standard_cases: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotorSystem {
    pub control: RotorControl,
    pub blade: Blade,
    /// Nominal rotor speed [rpm]. Collective-controlled rotors run at this speed.
    pub rpm: f64,
    /// Highest speed the drive can reach [rpm] (fixed-pitch rotors).
    pub rpm_max: f64,
    pub rotors: Vec<RotorMount>,
    pub arm: ArmSpec,
    pub envelope: RotorEnvelope,
    pub elements: usize,
    pub modes: usize,
    pub azimuth_steps: usize,
}

impl Default for RotorSystem {
    fn default() -> Self {
        RotorSystem {
            control: RotorControl::FixedPitchRpm,
            blade: Blade::default(),
            rpm: 4500.0,
            rpm_max: 8000.0,
            rotors: quad_layout(0.25),
            arm: ArmSpec::default(),
            envelope: RotorEnvelope::default(),
            elements: 20,
            modes: 4,
            azimuth_steps: 72,
        }
    }
}

/// `n` rotors evenly spaced on a circle of radius `l`, alternating spin direction.
pub fn ring_layout(n: usize, l: f64, offset_deg: f64) -> Vec<RotorMount> {
    (0..n)
        .map(|i| {
            let a = (offset_deg + 360.0 * i as f64 / n as f64).to_radians();
            RotorMount { name: format!("Rotor {}", i + 1), x: -l * a.cos(), y: l * a.sin(), z: 0.0, clockwise: i % 2 == 1 }
        })
        .collect()
}

pub fn quad_layout(l: f64) -> Vec<RotorMount> {
    ring_layout(4, l, 45.0)
}

impl RotorSystem {
    pub fn arm_length(&self, rotor: usize) -> f64 {
        self.rotors.get(rotor).map(|m| (m.x.hypot(m.y) - self.arm.hub_radius).max(0.0)).unwrap_or(0.0)
    }
    pub fn longest_arm(&self) -> (usize, f64) {
        (0..self.rotors.len()).map(|i| (i, self.arm_length(i))).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
    }
    /// Arms are checked when the user keeps them switched on and at least one rotor sits away
    /// from the body. The vehicle type plays no part in it.
    pub fn has_arms(&self) -> bool {
        self.arm.enabled && self.longest_arm().1 > 1e-3
    }

    pub fn validate(&self, e: &mut Vec<String>) {
        let b = &self.blade;
        if b.radius <= 0.0 || b.chord_root <= 0.0 || b.chord_tip <= 0.0 {
            e.push("Rotor radius and blade chords must be positive.".into());
        }
        if b.n_blades < 1 {
            e.push("The rotor needs at least one blade.".into());
        }
        if !(0.0..0.95).contains(&b.root_cutout) {
            e.push("Blade root cut-out must lie between 0 and 95 % radius.".into());
        }
        if b.cl_alpha <= 0.0 || b.cl_max <= 0.0 {
            e.push("Blade lift-curve slope and CL max must be positive.".into());
        }
        if b.thickness_ratio_root <= 0.0 || b.thickness_ratio_tip <= 0.0 {
            e.push("Blade thickness ratios must be positive.".into());
        }
        match b.mode {
            BladeMode::SolidSection if b.e_modulus <= 0.0 || b.density <= 0.0 => e.push("Blade material modulus and density must be positive.".into()),
            BladeMode::Direct if b.mass_root <= 0.0 || b.mass_tip <= 0.0 || b.ei_root <= 0.0 || b.ei_tip <= 0.0 || b.ea_root <= 0.0 || b.ea_tip <= 0.0 => {
                e.push("Blade mass, EI and EA per length must be positive at root and tip.".into())
            }
            _ => {}
        }
        if self.rpm <= 0.0 {
            e.push("Nominal rotor speed must be positive.".into());
        }
        if self.control == RotorControl::FixedPitchRpm && self.rpm_max <= 0.0 {
            e.push("Maximum rotor speed must be positive.".into());
        }
        if self.rotors.is_empty() {
            e.push("At least one rotor is required.".into());
        }
        if !(6..=60).contains(&self.elements) {
            e.push("Blade elements must be between 6 and 60.".into());
        }
        if !(1..=8).contains(&self.modes) {
            e.push("Blade flap modes must be between 1 and 8.".into());
        }
        if self.azimuth_steps < 24 || self.azimuth_steps > 360 {
            e.push("Azimuth steps per revolution must be between 24 and 360.".into());
        }
        let v = &self.envelope;
        if v.n_max < v.n_min {
            e.push("Maximum load factor must not be below the minimum load factor.".into());
        }
        if v.ultimate_factor <= 0.0 {
            e.push("Ultimate factor must be positive.".into());
        }
        if self.arm.enabled && (self.arm.outer_diameter <= 0.0 || self.arm.wall_thickness <= 0.0 || 2.0 * self.arm.wall_thickness > self.arm.outer_diameter) {
            e.push("Arm tube needs a positive diameter and a wall no thicker than its radius.".into());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Rotating beam
// ---------------------------------------------------------------------------------------------

pub struct BladeModel {
    pub n: usize,
    pub radius: f64,
    pub dr: f64,
    pub r_node: Vec<f64>,
    pub r_mid: Vec<f64>,
    pub chord: Vec<f64>,
    pub twist: Vec<f64>,
    pub mass: Vec<f64>,
    pub ei_node: Vec<f64>,
    pub ea_node: Vec<f64>,
    pub z_node: Vec<f64>,
    /// Centrifugal tension at the nodes for a rotor speed of 1 rad/s.
    pub tension1: Vec<f64>,
    pub blade_mass: f64,
    /// Flap inertia about the rotor axis.
    pub flap_inertia: f64,
    k0: Mat,
    kg1: Mat,
    mm: Mat,
    first: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ModeSet {
    pub omega: Vec<f64>,
    /// Displacement at the nodes, [mode][node].
    pub node: Vec<Vec<f64>>,
    /// Displacement and slope at the element mid-points, [mode][element].
    pub mid: Vec<Vec<f64>>,
    pub slope: Vec<Vec<f64>>,
}

impl BladeModel {
    pub fn new(b: &Blade, n: usize) -> BladeModel {
        let r0 = b.root_cutout * b.radius;
        let dr = (b.radius - r0) / n as f64;
        let r_node: Vec<f64> = (0..=n).map(|i| r0 + dr * i as f64).collect();
        let r_mid: Vec<f64> = (0..n).map(|i| r0 + dr * (i as f64 + 0.5)).collect();
        let sec: Vec<BladeSection> = r_mid.iter().map(|&r| b.section(r)).collect();
        let nsec: Vec<BladeSection> = r_node.iter().map(|&r| b.section(r)).collect();
        let mass: Vec<f64> = sec.iter().map(|s| s.mass).collect();
        // Tension at the outboard end of each element, then at the nodes (speed 1 rad/s).
        let mut t_end = vec![0.0; n + 1];
        for e in (0..n).rev() {
            t_end[e] = t_end[e + 1] + mass[e] * (r_node[e + 1].powi(2) - r_node[e].powi(2)) / 2.0;
        }
        let nd = 2 * (n + 1);
        let (mut k0, mut kg, mut mm) = (Mat::zeros(nd, nd), Mat::zeros(nd, nd), Mat::zeros(nd, nd));
        let l = dr;
        let gauss = [(0.5 - 0.5 * 0.861_136_311_594_052_6, 0.5 * 0.347_854_845_137_453_85), (0.5 - 0.5 * 0.339_981_043_584_856_3, 0.5 * 0.652_145_154_862_546_1), (0.5 + 0.5 * 0.339_981_043_584_856_3, 0.5 * 0.652_145_154_862_546_1), (0.5 + 0.5 * 0.861_136_311_594_052_6, 0.5 * 0.347_854_845_137_453_85)];
        for e in 0..n {
            let ei = sec[e].ei;
            let ke = [[12.0, 6.0 * l, -12.0, 6.0 * l], [6.0 * l, 4.0 * l * l, -6.0 * l, 2.0 * l * l], [-12.0, -6.0 * l, 12.0, -6.0 * l], [6.0 * l, 2.0 * l * l, -6.0 * l, 4.0 * l * l]];
            let me = [[156.0, 22.0 * l, 54.0, -13.0 * l], [22.0 * l, 4.0 * l * l, 13.0 * l, -3.0 * l * l], [54.0, 13.0 * l, 156.0, -22.0 * l], [-13.0 * l, -3.0 * l * l, -22.0 * l, 4.0 * l * l]];
            let mut ge = [[0.0; 4]; 4];
            for (xi, wt) in gauss {
                let r = r_node[e] + xi * l;
                let t = t_end[e + 1] + mass[e] * (r_node[e + 1].powi(2) - r * r) / 2.0;
                let d = [(-6.0 * xi + 6.0 * xi * xi) / l, 1.0 - 4.0 * xi + 3.0 * xi * xi, (6.0 * xi - 6.0 * xi * xi) / l, -2.0 * xi + 3.0 * xi * xi];
                for i in 0..4 {
                    for j in 0..4 {
                        ge[i][j] += wt * l * t * d[i] * d[j];
                    }
                }
            }
            for i in 0..4 {
                for j in 0..4 {
                    let (a, c) = (2 * e + i, 2 * e + j);
                    k0[(a, c)] += ei / l.powi(3) * ke[i][j];
                    mm[(a, c)] += mass[e] * l / 420.0 * me[i][j];
                    kg[(a, c)] += ge[i][j];
                }
            }
        }
        let first = if b.hub == HubType::Hingeless { 2 } else { 1 };
        let cut = |m: &Mat| {
            let k = nd - first;
            let mut o = Mat::zeros(k, k);
            for i in 0..k {
                for j in 0..k {
                    o[(i, j)] = m[(i + first, j + first)];
                }
            }
            o
        };
        BladeModel {
            n,
            radius: b.radius,
            dr,
            chord: sec.iter().map(|s| s.chord).collect(),
            twist: sec.iter().map(|s| s.twist).collect(),
            ei_node: nsec.iter().map(|s| s.ei).collect(),
            ea_node: nsec.iter().map(|s| s.ea).collect(),
            z_node: nsec.iter().map(|s| s.z).collect(),
            tension1: t_end,
            blade_mass: mass.iter().sum::<f64>() * dr,
            flap_inertia: mass.iter().zip(&r_mid).map(|(m, r)| m * r * r * dr).sum(),
            mass,
            r_node,
            r_mid,
            k0: cut(&k0),
            kg1: cut(&kg),
            mm: cut(&mm),
            first,
        }
    }

    /// Flap modes at rotor speed `rot` [rad/s], mass-normalised, tip deflection positive.
    pub fn modes(&self, rot: f64, n_modes: usize) -> Result<ModeSet, String> {
        let mut k = self.k0.clone();
        for (a, b) in k.d.iter_mut().zip(&self.kg1.d) {
            *a += rot * rot * b;
        }
        let (omega, phi) = generalized_eig(&k, &self.mm, n_modes)?;
        let (n, l) = (self.n, self.dr);
        let mut ms = ModeSet { omega, ..Default::default() };
        for j in 0..ms.omega.len() {
            let full = |d: usize| if d < self.first { 0.0 } else { phi[(d - self.first, j)] };
            let sign = if full(2 * n) < 0.0 { -1.0 } else { 1.0 };
            ms.node.push((0..=n).map(|k| sign * full(2 * k)).collect());
            ms.mid.push((0..n).map(|e| sign * (0.5 * full(2 * e) + l / 8.0 * full(2 * e + 1) + 0.5 * full(2 * e + 2) - l / 8.0 * full(2 * e + 3))).collect());
            ms.slope.push((0..n).map(|e| sign * (-1.5 * full(2 * e) - 0.25 * l * full(2 * e + 1) + 1.5 * full(2 * e + 2) - 0.25 * l * full(2 * e + 3)) / l).collect());
        }
        Ok(ms)
    }
}

// ---------------------------------------------------------------------------------------------
// Aerodynamics and periodic response
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub omega: f64,
    pub theta0: f64,
    pub theta1c: f64,
    pub theta1s: f64,
}

/// Air relative to the rotor disc: `vx` in the disc plane, `vz` through it (positive in the
/// direction of the induced flow, i.e. climb).
#[derive(Clone, Copy, Debug, Default)]
pub struct Flow {
    pub rho: f64,
    pub a: f64,
    pub vx: f64,
    pub vz: f64,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub q: Vec<f64>,
    pub qd: Vec<f64>,
    pub vi0: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
    pub thrust: f64,
    pub torque: f64,
    pub h_force: f64,
    pub hub_moment: f64,
    pub vib_thrust: f64,
    pub tip_mean: f64,
    pub tip_max: f64,
    pub tip_1c: f64,
    pub tip_1s: f64,
    pub bend_max: Vec<f64>,
    pub bend_min: Vec<f64>,
    pub root_bend_psi: Vec<f64>,
    pub tip_psi: Vec<f64>,
    pub lift_mean: Vec<f64>,
    pub aoa_max: Vec<f64>,
    pub stall_frac: f64,
    pub inflow: f64,
    pub converged: bool,
}

/// Induced velocity from momentum theory for thrust `t` (Glauert). Signed like the thrust.
pub fn momentum_inflow(t: f64, rho: f64, area: f64, vx: f64, vz: f64) -> f64 {
    if t == 0.0 {
        return 0.0;
    }
    let s = t.signum();
    let (k, vzs) = (t.abs() / (2.0 * rho * area), s * vz);
    let mut v = k.sqrt();
    for _ in 0..60 {
        let f = k / (vx * vx + (vzs + v).powi(2)).sqrt().max(1e-9);
        let next = 0.5 * (v + f);
        if (next - v).abs() < 1e-10 * (1.0 + v) {
            v = next;
            break;
        }
        v = next;
    }
    s * v
}

struct Rig<'a> {
    blade: &'a Blade,
    bm: &'a BladeModel,
    ms: &'a ModeSet,
    flow: Flow,
    c: Controls,
    axial: bool,
    vi_axial: Vec<f64>,
    tip: Vec<f64>,
    vi0: f64,
    kx: f64,
    ky: f64,
    /// Pre-cone angle [rad].
    precone: f64,
}

impl Rig<'_> {
    /// Annular momentum theory with Prandtl tip loss: induced velocity at each station.
    fn bemt(&mut self) {
        let (b, bm) = (self.blade, self.bm);
        let tip_speed = self.c.omega * bm.radius;
        let lc = self.flow.vz / tip_speed;
        let nb = b.n_blades as f64;
        self.vi_axial = (0..bm.n)
            .map(|e| {
                let x = bm.r_mid[e] / bm.radius;
                let mach = (self.c.omega * bm.r_mid[e] / self.flow.a).min(0.85);
                let sa = nb * bm.chord[e] / (PI * bm.radius) * b.cl_alpha / (1.0 - mach * mach).sqrt();
                let theta = self.c.theta0 + bm.twist[e];
                // Negative lift mirrors the flow: solve the mirrored problem and flip the sign.
                let s = if theta * x - lc >= 0.0 { 1.0 } else { -1.0 };
                let (th, l0) = (s * theta, s * lc);
                let mut f = 1.0;
                let mut lam = 0.0;
                for _ in 0..6 {
                    let p = sa / (16.0 * f) - l0 / 2.0;
                    lam = (p * p + sa * th * x / (8.0 * f)).max(0.0).sqrt() - p;
                    if !b.tip_loss {
                        break;
                    }
                    let phi = (lam.abs() / x).max(1e-4);
                    f = (2.0 / PI * (-(nb / 2.0) * (1.0 - x) / (x * phi)).exp().min(1.0).acos()).max(0.05);
                }
                s * lam * tip_speed - self.flow.vz
            })
            .collect();
    }

    fn set_inflow(&mut self, vi0: f64, thrust: f64) {
        self.vi0 = vi0;
        let (b, bm) = (self.blade, self.bm);
        let tip_speed = self.c.omega * bm.radius;
        let mu = self.flow.vx / tip_speed;
        let chi = self.flow.vx.atan2((self.flow.vz + vi0).abs().max(1e-9));
        self.kx = if chi.sin().abs() > 1e-6 { (4.0 / 3.0) * (1.0 - chi.cos() - 1.8 * mu * mu) / chi.sin() } else { 0.0 };
        self.ky = -2.0 * mu;
        let ct = thrust.abs() / (self.flow.rho * b.disc_area() * tip_speed * tip_speed);
        let bfac = if b.tip_loss { (1.0 - (2.0 * ct).sqrt() / b.n_blades as f64).clamp(0.85, 1.0) } else { 1.0 };
        self.tip = (0..bm.n).map(|e| ((bfac * bm.radius - bm.r_node[e]) / bm.dr).clamp(0.0, 1.0)).collect();
    }

    /// Flap (fz) and in-plane (fx) air load per unit span at every station. Returns the number
    /// of stalled stations.
    fn loads(&self, psi: f64, q: &[f64], qd: &[f64], fz: &mut [f64], fx: &mut [f64], mut aoa: Option<&mut [f64]>) -> usize {
        let (b, bm, ms) = (self.blade, self.bm, self.ms);
        let (sp, cp) = psi.sin_cos();
        let pitch = self.c.theta0 + self.c.theta1c * cp + self.c.theta1s * sp;
        let mut stalled = 0;
        for e in 0..bm.n {
            let r = bm.r_mid[e];
            let x = r / bm.radius;
            let (mut wd, mut ws) = (0.0, 0.0);
            for j in 0..q.len() {
                wd += ms.mid[j][e] * qd[j];
                ws += ms.slope[j][e] * q[j];
            }
            let (vi, tip) = if self.axial { (self.vi_axial[e], 1.0) } else { (self.vi0 * (1.0 + self.kx * x * cp + self.ky * x * sp), self.tip[e]) };
            let ut = self.c.omega * r + self.flow.vx * sp;
            let up = self.flow.vz + vi + wd + self.flow.vx * (ws + self.precone) * cp;
            if ut <= 1e-6 {
                // Reverse-flow region: no useful section data, treated as unloaded.
                fz[e] = 0.0;
                fx[e] = 0.0;
                continue;
            }
            let phi = up.atan2(ut);
            let alpha = pitch + bm.twist[e] - phi;
            let u2 = ut * ut + up * up;
            let mach = (u2.sqrt() / self.flow.a).min(0.85);
            let mut cl = b.cl_alpha / (1.0 - mach * mach).sqrt() * alpha;
            if cl.abs() > b.cl_max {
                cl = b.cl_max * cl.signum();
                stalled += 1;
            }
            let ae = alpha.clamp(-0.6, 0.6);
            let cd = b.cd0 + b.cd2 * ae * ae;
            let qc = 0.5 * self.flow.rho * u2 * bm.chord[e];
            let (lift, drag) = (qc * cl * tip, qc * cd);
            let (s, c) = phi.sin_cos();
            fz[e] = lift * c - drag * s;
            fx[e] = lift * s + drag * c;
            if let Some(a) = aoa.as_deref_mut() {
                a[e] = a[e].max(alpha.abs());
            }
        }
        stalled
    }
}

/// Marches one blade around the azimuth until its response is periodic. With `record` the last
/// revolution is stored: bending-moment range, lift distribution, root and tip histories.
pub fn respond(blade: &Blade, bm: &BladeModel, ms: &ModeSet, flow: Flow, c: Controls, n_az: usize, st: &mut State, record: bool) -> Response {
    let (n, nm, nb) = (bm.n, ms.omega.len(), blade.n_blades as f64);
    if st.q.len() != nm {
        st.q = vec![0.0; nm];
        st.qd = vec![0.0; nm];
    }
    let tip_speed = c.omega * bm.radius;
    let axial = flow.vx.abs() < 0.03 * tip_speed;
    let precone = blade.precone_deg.to_radians();
    let mut rig = Rig { blade, bm, ms, flow, c, axial, vi_axial: Vec::new(), tip: Vec::new(), vi0: st.vi0, kx: 0.0, ky: 0.0, precone };
    // On a pre-coned blade the centrifugal force has a component across the blade axis,
    // -m W^2 r beta_p per unit span, pulling the blade back toward the hub plane. It bends the
    // blade and drives the modes, but it is not a hub force: the blade tension carries an equal
    // and opposite vertical component into the hub, so thrust is unchanged.
    let pc: Vec<f64> = (0..n).map(|e| -bm.mass[e] * c.omega * c.omega * bm.r_mid[e] * precone).collect();
    if axial {
        rig.bemt();
    }
    let dpsi = 2.0 * PI / n_az as f64;
    let h = dpsi / c.omega;
    // Exact propagator of each modal oscillator over one step with constant forcing.
    let prop: Vec<[f64; 4]> = ms
        .omega
        .iter()
        .map(|&w| {
            let w = w.max(1e-6);
            let (s, co) = (w * h).sin_cos();
            [co, s / w, (1.0 - co) / (w * w), w * s]
        })
        .collect();
    // A mode that swings through more than about a sixth of a cycle per step cannot be marched
    // with air loads sampled once per step; it is taken as responding statically (q = Q / w^2).
    let dynamic: Vec<bool> = ms.omega.iter().map(|&w| w * h <= 1.0).collect();
    let (mut fz, mut fx, mut fz2, mut fx2) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let (mut qf, mut qf2, mut qp, mut qdp, mut qdd) = (vec![0.0; nm], vec![0.0; nm], vec![0.0; nm], vec![0.0; nm], vec![0.0; nm]);
    let mut out = Response { bend_max: vec![f64::MIN; n + 1], bend_min: vec![f64::MAX; n + 1], lift_mean: vec![0.0; n], aoa_max: vec![0.0; n], ..Default::default() };
    let (mut shear_hist, mut hub_hist) = (Vec::new(), Vec::new());
    let mut prev = (f64::NAN, f64::NAN, f64::NAN);
    let mut thrust_est = 0.0;
    let max_revs = if record { 24 } else { 10 };
    let mut recording = false;
    let mut w_mid = vec![0.0; n];
    for rev in 0..max_revs {
        if !axial {
            rig.set_inflow(st.vi0, thrust_est);
        }
        let (mut s_sum, mut q_sum, mut h_sum, mut t_sum, mut t1c, mut t1s, mut tmax, mut stalled) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, f64::MIN, 0usize);
        for i in 0..n_az {
            let psi = dpsi * i as f64;
            stalled += rig.loads(psi, &st.q, &st.qd, &mut fz, &mut fx, if recording { Some(&mut out.aoa_max) } else { None });
            for j in 0..nm {
                let g: f64 = (0..n).map(|e| (fz[e] + pc[e]) * ms.mid[j][e]).sum::<f64>() * bm.dr;
                if dynamic[j] {
                    qf[j] = g - 2.0 * blade.damping * ms.omega[j] * st.qd[j];
                    qdd[j] = qf[j] - ms.omega[j].powi(2) * st.q[j];
                } else {
                    qf[j] = g;
                    qdd[j] = 0.0;
                }
            }
            let (mut shear, mut torque, mut inplane) = (0.0, 0.0, 0.0);
            for e in 0..n {
                let acc: f64 = (0..nm).map(|j| ms.mid[j][e] * qdd[j]).sum();
                fz2[e] = (fz[e] - bm.mass[e] * acc) * bm.dr; // net flap force on the element
                shear += fz2[e];
                torque += fx[e] * bm.r_mid[e] * bm.dr;
                inplane += fx[e] * bm.dr;
            }
            let tip: f64 = (0..nm).map(|j| ms.node[j][n] * st.q[j]).sum();
            s_sum += shear;
            q_sum += torque;
            h_sum += inplane * psi.sin();
            t_sum += tip;
            t1c += tip * psi.cos();
            t1s += tip * psi.sin();
            tmax = tmax.max(tip.abs());
            if recording {
                for e in 0..n {
                    w_mid[e] = (0..nm).map(|j| ms.mid[j][e] * st.q[j]).sum();
                    out.lift_mean[e] += fz[e] / n_az as f64;
                }
                // Force summation from the tip inboard.
                let (mut a, mut b, mut cc, mut d) = (0.0, 0.0, 0.0, 0.0);
                let mut root = 0.0;
                for k in (0..=n).rev() {
                    if k < n {
                        let cf = bm.mass[k] * c.omega * c.omega * bm.r_mid[k] * bm.dr;
                        let f = fz2[k] + pc[k] * bm.dr;
                        a += f;
                        b += f * bm.r_mid[k];
                        cc += cf;
                        d += cf * w_mid[k];
                    }
                    let wk: f64 = (0..nm).map(|j| ms.node[j][k] * st.q[j]).sum();
                    let m = b - bm.r_node[k] * a - (d - wk * cc);
                    out.bend_max[k] = out.bend_max[k].max(m);
                    out.bend_min[k] = out.bend_min[k].min(m);
                    root = m;
                }
                out.root_bend_psi.push(root);
                out.tip_psi.push(tip);
                shear_hist.push(shear);
                hub_hist.push(root + shear * bm.r_node[0]);
            }
            // Heun step: predictor with the forces at the start, corrector with the average.
            for j in 0..nm {
                let p = prop[j];
                if dynamic[j] {
                    qp[j] = st.q[j] * p[0] + st.qd[j] * p[1] + qf[j] * p[2];
                    qdp[j] = -st.q[j] * p[3] + st.qd[j] * p[0] + qf[j] * p[1];
                } else {
                    qp[j] = qf[j] / ms.omega[j].powi(2);
                    qdp[j] = 0.0;
                }
            }
            rig.loads(psi + dpsi, &qp, &qdp, &mut fz2, &mut fx2, None);
            for j in 0..nm {
                let g: f64 = (0..n).map(|e| (fz2[e] + pc[e]) * ms.mid[j][e]).sum::<f64>() * bm.dr;
                if !dynamic[j] {
                    st.q[j] = g / ms.omega[j].powi(2);
                    st.qd[j] = 0.0;
                    continue;
                }
                qf2[j] = 0.5 * (qf[j] + g - 2.0 * blade.damping * ms.omega[j] * qdp[j]);
                let p = prop[j];
                let (q0, qd0) = (st.q[j], st.qd[j]);
                st.q[j] = q0 * p[0] + qd0 * p[1] + qf2[j] * p[2];
                st.qd[j] = -q0 * p[3] + qd0 * p[0] + qf2[j] * p[1];
            }
        }
        let k = 1.0 / n_az as f64;
        out.thrust = nb * s_sum * k;
        out.torque = nb * q_sum * k;
        out.h_force = nb * h_sum * k;
        out.tip_mean = t_sum * k;
        out.tip_1c = 2.0 * t1c * k;
        out.tip_1s = 2.0 * t1s * k;
        out.tip_max = tmax;
        out.stall_frac = stalled as f64 / (n * n_az) as f64;
        thrust_est = out.thrust;
        if axial {
            out.inflow = rig.vi_axial.iter().zip(&bm.r_mid).map(|(v, r)| v * r).sum::<f64>() / bm.r_mid.iter().sum::<f64>();
        } else {
            let target = momentum_inflow(out.thrust, flow.rho, blade.disc_area(), flow.vx, flow.vz);
            st.vi0 += 0.6 * (target - st.vi0);
            out.inflow = st.vi0;
        }
        if recording {
            break;
        }
        let scale = out.thrust.abs().max(1e-9);
        let tip_scale = bm.radius * 1e-4;
        let conv = (out.thrust - prev.0).abs() < 2e-5 * scale && (out.tip_1c - prev.1).abs() < tip_scale && (out.tip_1s - prev.2).abs() < tip_scale;
        prev = (out.thrust, out.tip_1c, out.tip_1s);
        out.converged = conv;
        if conv || rev + 2 >= max_revs {
            if record {
                recording = true;
            } else {
                break;
            }
        }
    }
    if record && !shear_hist.is_empty() {
        let harm = |v: &[f64], k: f64| {
            let (mut a, mut b) = (0.0, 0.0);
            for (i, x) in v.iter().enumerate() {
                let psi = dpsi * i as f64;
                a += x * (k * psi).cos();
                b += x * (k * psi).sin();
            }
            (2.0 * a / v.len() as f64).hypot(2.0 * b / v.len() as f64)
        };
        out.hub_moment = nb / 2.0 * harm(&hub_hist, 1.0);
        out.vib_thrust = if n_az as f64 > 2.5 * nb { nb * harm(&shear_hist, nb) } else { f64::NAN };
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Trim
// ---------------------------------------------------------------------------------------------

pub struct Trimmed {
    pub controls: Controls,
    pub modes: ModeSet,
    pub response: Response,
    pub state: State,
    /// The target thrust could not be reached (speed limit, pitch limit or blade stall).
    pub limited: bool,
}

/// Fixed-pitch rotor: finds the speed that gives `target` thrust.
pub fn trim_rpm(sys: &RotorSystem, bm: &BladeModel, flow: Flow, target: f64) -> Result<Trimmed, String> {
    let (lo, hi) = (0.05 * sys.rpm_max * PI / 30.0, sys.rpm_max * PI / 30.0);
    let mut omega = (sys.rpm * PI / 30.0).clamp(lo, hi);
    let mut st = State::default();
    let mut limited = false;
    for it in 0..14 {
        let ms = bm.modes(omega, sys.modes)?;
        let c = Controls { omega, ..Default::default() };
        let r = respond(&sys.blade, bm, &ms, flow, c, sys.azimuth_steps, &mut st, false);
        let err = (r.thrust - target) / target.abs().max(1e-9);
        if err.abs() < 2e-4 || it == 13 || limited {
            let r = respond(&sys.blade, bm, &ms, flow, c, sys.azimuth_steps, &mut st, true);
            limited |= (r.thrust - target).abs() > 0.03 * target.abs();
            return Ok(Trimmed { controls: c, modes: ms, response: r, state: st, limited });
        }
        let next = if r.thrust > 0.02 * target { omega * (target / r.thrust).sqrt() } else { omega * 1.5 };
        if next >= hi && omega >= hi * 0.9999 {
            limited = true;
        }
        omega = next.clamp(lo, hi);
    }
    unreachable!()
}

/// Collective-controlled rotor at constant speed: collective for `target` thrust and, in
/// forward flight, cyclic for a level tip-path plane (no first-harmonic flapping).
pub fn trim_collective(sys: &RotorSystem, bm: &BladeModel, flow: Flow, omega: f64, target: f64, t_ref: f64) -> Result<Trimmed, String> {
    let ms = bm.modes(omega, sys.modes)?;
    let (blade, n_az) = (&sys.blade, sys.azimuth_steps);
    let forward = flow.vx.abs() >= 0.03 * omega * bm.radius;
    let scale = t_ref.abs().max(target.abs()).max(1e-9);
    let mut st = State::default();
    let eval = |x: &[f64; 3], st: &mut State| {
        let c = Controls { omega, theta0: x[0], theta1c: x[1], theta1s: x[2] };
        let r = respond(blade, bm, &ms, flow, c, n_az, st, false);
        [(r.thrust - target) / scale, r.tip_1c / bm.radius, r.tip_1s / bm.radius]
    };
    let mut x = [8.0f64.to_radians(), 0.0, 0.0];
    let nv = if forward { 3 } else { 1 };
    let mut f = eval(&x, &mut st);
    let mut jac = Mat::zeros(nv, nv);
    for it in 0..14 {
        if (0..nv).all(|i| f[i].abs() < 2e-4) {
            break;
        }
        if it % 2 == 0 {
            let dx = 0.004;
            for j in 0..nv {
                let mut xp = x;
                xp[j] += dx;
                let fp = eval(&xp, &mut st.clone());
                for i in 0..nv {
                    jac[(i, j)] = (fp[i] - f[i]) / dx;
                }
            }
        }
        let rhs: Vec<f64> = (0..nv).map(|i| -f[i]).collect();
        let step = Lu::new(&jac).solve(&rhs);
        if step.iter().any(|v| !v.is_finite()) {
            break;
        }
        let big = step.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        let relax = if big > 0.06 { 0.06 / big } else { 1.0 };
        for j in 0..nv {
            x[j] += relax * step[j];
        }
        x[0] = x[0].clamp(-0.26, 0.62);
        x[1] = x[1].clamp(-0.35, 0.35);
        x[2] = x[2].clamp(-0.35, 0.35);
        f = eval(&x, &mut st);
    }
    let c = Controls { omega, theta0: x[0], theta1c: x[1], theta1s: x[2] };
    let r = respond(blade, bm, &ms, flow, c, n_az, &mut st, true);
    // Pitch can be raised until the thrust is met on paper, but with a third of the disc at
    // CL max the real rotor is past its lifting limit.
    let limited = (r.thrust - target).abs() > 0.03 * scale || r.stall_frac > 0.3;
    Ok(Trimmed { controls: c, modes: ms, response: r, state: st, limited })
}

// ---------------------------------------------------------------------------------------------
// Load cases
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RotorCaseKind {
    #[default]
    Hover,
    Maneuver,
    Forward,
    Gust,
    Control,
    RotorOut,
    Overspeed,
    /// A case entered by the user.
    Custom,
}

impl RotorCaseKind {
    pub fn name(self) -> &'static str {
        match self {
            RotorCaseKind::Hover => "Hover",
            RotorCaseKind::Maneuver => "Maneuver",
            RotorCaseKind::Forward => "Forward flight",
            RotorCaseKind::Gust => "Gust",
            RotorCaseKind::Control => "Control",
            RotorCaseKind::RotorOut => "Rotor out",
            RotorCaseKind::Overspeed => "Overspeed",
            RotorCaseKind::Custom => "Custom",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CaseDef {
    pub label: String,
    pub kind: RotorCaseKind,
    pub mass_name: String,
    pub gross_mass: f64,
    pub altitude: f64,
    pub speed: f64,
    pub nz: f64,
    /// Vertical gust, positive upward [m/s]. Controls stay at their trimmed values.
    pub gust: f64,
    pub rotor: String,
    /// Index of the rotor whose arm is checked (the longest arm when the case covers all).
    pub rotor_index: usize,
    /// Share of the total rotor thrust carried by this rotor.
    pub share: f64,
    /// Rotor speed as a factor on nominal (collective) or maximum (fixed pitch) speed.
    pub rpm_factor: f64,
    /// Run at the given speed without trimming (fixed-pitch static run at maximum speed).
    pub untrimmed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ArmLoads {
    pub length: f64,
    pub shear: f64,
    pub bend_vertical: f64,
    pub bend_inplane: f64,
    pub torsion: f64,
    pub stress: f64,
    pub margin: f64,
    pub tip_deflection: f64,
}

#[derive(Clone, Debug, Default)]
pub struct RotorCase {
    pub id: usize,
    pub def: CaseDef,
    pub rpm: f64,
    pub collective_deg: f64,
    pub cyclic_1c_deg: f64,
    pub cyclic_1s_deg: f64,
    pub thrust_target: f64,
    pub thrust: f64,
    pub torque: f64,
    pub power: f64,
    pub h_force: f64,
    pub hub_moment: f64,
    pub vib_thrust: f64,
    pub mu: f64,
    pub tip_mach: f64,
    pub ct_sigma: f64,
    pub figure_of_merit: f64,
    pub inflow: f64,
    pub coning_deg: f64,
    pub tip_deflection: f64,
    pub cf_root: f64,
    pub bend_max: Vec<f64>,
    pub bend_min: Vec<f64>,
    pub strain: Vec<f64>,
    pub alt_strain: Vec<f64>,
    pub margin: Vec<f64>,
    pub lift: Vec<f64>,
    pub aoa_max_deg: Vec<f64>,
    pub root_bend_psi: Vec<f64>,
    pub tip_psi: Vec<f64>,
    pub min_margin: f64,
    pub min_margin_node: usize,
    pub max_alt_strain: f64,
    pub stall_frac: f64,
    /// The demanded thrust cannot be produced; the case is outside the achievable envelope.
    pub limited: bool,
    /// The demanded thrust is beyond what the rotor can deliver, so the case was solved at the
    /// highest thrust it reaches; `nz_reached` is the load factor that corresponds to it.
    pub capped: bool,
    pub nz_reached: f64,
    /// Thrust the case asked for before any cap.
    pub thrust_demand: f64,
    pub arm: Option<ArmLoads>,
}

pub(crate) fn altitudes(v: &RotorEnvelope) -> Vec<f64> {
    let n = v.altitude_stations.max(1);
    (0..n).map(|i| if n == 1 { 0.0 } else { v.max_altitude * i as f64 / (n - 1) as f64 }).collect()
}

fn arm_loads(sys: &RotorSystem, rotor: usize, nz: f64, thrust: f64, torque: f64, h_force: f64, hub_moment: f64) -> ArmLoads {
    let (arm, l) = (&sys.arm, sys.arm_length(rotor));
    let (i, m_arm) = (arm.inertia(), arm.mass_per_length() * l);
    let tip = thrust - nz * G0 * arm.motor_mass;
    let bend_vertical = tip * l - nz * G0 * m_arm * l / 2.0;
    // Direction of the hub moment and the in-plane force relative to the arm changes with
    // heading, so each is taken where it hurts most.
    let bv = bend_vertical.abs() + hub_moment.abs();
    let bend_inplane = torque.abs() + h_force.abs() * l;
    let torsion = hub_moment.abs();
    let r = arm.outer_diameter / 2.0;
    let sigma = bv.hypot(bend_inplane) * r / i;
    let tau = torsion * r / (2.0 * i);
    let stress = (sigma * sigma + 3.0 * tau * tau).sqrt();
    ArmLoads {
        length: l,
        shear: thrust - nz * G0 * (arm.motor_mass + m_arm),
        bend_vertical,
        bend_inplane,
        torsion,
        stress,
        margin: if stress > 0.0 { arm.allowable_stress / (sys.envelope.ultimate_factor * stress) - 1.0 } else { f64::NAN },
        tip_deflection: tip * l.powi(3) / (3.0 * arm.e_modulus * i) - nz * G0 * m_arm * l.powi(3) / (8.0 * arm.e_modulus * i),
    }
}

pub fn solve_case(p: &Project, bm: &BladeModel, def: &CaseDef, id: usize) -> Result<RotorCase, String> {
    let sys = &p.rotor;
    let (blade, v) = (&sys.blade, &sys.envelope);
    let (rho, a) = isa(def.altitude);
    let weight = def.gross_mass * G0;
    let drag = 0.5 * rho * def.speed * def.speed * v.drag_area;
    let lift = def.nz * weight;
    let tilt = drag.atan2(lift.abs().max(0.1 * weight));
    let total = lift.signum() * lift.hypot(drag);
    let mut target = def.share * total;
    let flow = Flow { rho, a, vx: def.speed * tilt.cos(), vz: def.speed * tilt.sin() };
    let hover_share = weight / sys.rotors.len().max(1) as f64;
    let mut tr = match sys.control {
        RotorControl::FixedPitchRpm => {
            // A fixed-pitch rotor cannot push: demands below a small positive thrust are held there.
            target = target.max(0.05 * hover_share);
            if def.untrimmed {
                let omega = sys.rpm_max * def.rpm_factor * PI / 30.0;
                let ms = bm.modes(omega, sys.modes)?;
                let c = Controls { omega, ..Default::default() };
                let mut st = State::default();
                let r = respond(blade, bm, &ms, flow, c, sys.azimuth_steps, &mut st, true);
                target = r.thrust;
                Trimmed { controls: c, modes: ms, response: r, state: st, limited: false }
            } else {
                trim_rpm(sys, bm, flow, target)?
            }
        }
        RotorControl::CollectiveCyclic => trim_collective(sys, bm, flow, sys.rpm * def.rpm_factor * PI / 30.0, target, hover_share)?,
    };
    let demand = target;
    let mut capped = false;
    if tr.limited && !def.untrimmed {
        match sys.control {
            RotorControl::CollectiveCyclic => {
                // Beyond the lifting limit. Bisect for the highest thrust the rotor trims at
                // with less than 30 % of the disc stalled: that state can be flown, and it is
                // the one that loads the blades when the pilot asks for more.
                let omega = sys.rpm * def.rpm_factor * PI / 30.0;
                let (mut lo, mut hi) = (0.0f64, 1.0f64);
                let mut best: Option<(f64, Trimmed)> = None;
                for _ in 0..7 {
                    let f = 0.5 * (lo + hi);
                    let t = trim_collective(sys, bm, flow, omega, f * demand, hover_share)?;
                    if t.limited {
                        hi = f;
                    } else {
                        lo = f;
                        best = Some((f, t));
                    }
                }
                if let Some((f, t)) = best {
                    target = f * demand;
                    tr = t;
                    capped = true;
                }
            }
            RotorControl::FixedPitchRpm => {
                // At maximum drive speed the rotor is in a state it can really be in: keep it.
                if tr.controls.omega >= 0.999 * sys.rpm_max * PI / 30.0 && tr.response.thrust > 0.0 && tr.response.thrust < demand {
                    target = tr.response.thrust;
                    tr.limited = false;
                    capped = true;
                }
            }
        }
    }
    let nz_reached = if capped && demand.abs() > 1e-9 { def.nz * target / demand } else { def.nz };
    if def.gust != 0.0 {
        // The gust arrives faster than the controls react: same controls, changed through-flow.
        let gf = Flow { vz: flow.vz - def.gust, ..flow };
        tr.response = respond(blade, bm, &tr.modes, gf, tr.controls, sys.azimuth_steps, &mut tr.state, true);
        tr.limited = false;
    }
    let (c, r) = (tr.controls, &tr.response);
    let tip_speed = c.omega * blade.radius;
    let n = bm.n;
    let mut case = RotorCase {
        id,
        def: def.clone(),
        rpm: c.omega * 30.0 / PI,
        collective_deg: c.theta0.to_degrees(),
        cyclic_1c_deg: c.theta1c.to_degrees(),
        cyclic_1s_deg: c.theta1s.to_degrees(),
        thrust_target: target,
        thrust: r.thrust,
        torque: r.torque,
        power: r.torque * c.omega,
        h_force: r.h_force,
        hub_moment: r.hub_moment,
        vib_thrust: r.vib_thrust,
        mu: flow.vx / tip_speed,
        tip_mach: (tip_speed + flow.vx) / a,
        ct_sigma: r.thrust / (rho * blade.disc_area() * tip_speed * tip_speed) / blade.solidity(),
        figure_of_merit: f64::NAN,
        inflow: r.inflow,
        coning_deg: blade.precone_deg + (r.tip_mean / (blade.radius * (1.0 - blade.root_cutout))).atan().to_degrees(),
        tip_deflection: r.tip_max,
        cf_root: c.omega * c.omega * bm.tension1[0],
        bend_max: r.bend_max.clone(),
        bend_min: r.bend_min.clone(),
        lift: r.lift_mean.clone(),
        aoa_max_deg: r.aoa_max.iter().map(|x| x.to_degrees()).collect(),
        root_bend_psi: r.root_bend_psi.clone(),
        tip_psi: r.tip_psi.clone(),
        stall_frac: r.stall_frac,
        limited: tr.limited,
        capped,
        nz_reached,
        thrust_demand: demand,
        min_margin: f64::MAX,
        ..Default::default()
    };
    if def.speed == 0.0 && def.gust == 0.0 && case.power > 0.0 && case.thrust > 0.0 {
        case.figure_of_merit = case.thrust.powf(1.5) / (2.0 * rho * blade.disc_area()).sqrt() / case.power;
    }
    for k in 0..=n {
        let bend = case.bend_max[k].abs().max(case.bend_min[k].abs());
        let per_moment = bm.z_node[k] / bm.ei_node[k];
        let strain = bend * per_moment + c.omega * c.omega * bm.tension1[k] / bm.ea_node[k];
        let alt = 0.5 * (case.bend_max[k] - case.bend_min[k]) * per_moment;
        let margin = if strain > 0.0 { blade.strain_allow / (v.ultimate_factor * strain) - 1.0 } else { f64::NAN };
        if margin < case.min_margin {
            case.min_margin = margin;
            case.min_margin_node = k;
        }
        case.max_alt_strain = case.max_alt_strain.max(alt);
        case.strain.push(strain);
        case.alt_strain.push(alt);
        case.margin.push(margin);
    }
    if sys.has_arms() {
        case.arm = Some(arm_loads(sys, def.rotor_index, nz_reached, case.thrust, case.torque, case.h_force, case.hub_moment));
    }
    Ok(case)
}

// ---------------------------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct FanPlot {
    pub rpm: Vec<f64>,
    /// Rotating flap frequencies [Hz], [mode][speed].
    pub freq_hz: Vec<Vec<f64>>,
    /// (mode, harmonic, rpm) where a flap frequency crosses a multiple of the rotor speed.
    pub crossings: Vec<(usize, usize, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct SweepPoint {
    pub x: f64,
    pub thrust: f64,
    pub power: f64,
    pub rpm: f64,
    pub collective_deg: f64,
    pub figure_of_merit: f64,
    pub hub_moment: f64,
    pub vib_bending: f64,
    pub limited: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RotorResults {
    pub r_node: Vec<f64>,
    pub r_mid: Vec<f64>,
    pub cases: Vec<RotorCase>,
    pub fan: FanPlot,
    /// Thrust sweep in hover (x = thrust per rotor) and speed sweep at 1 g (x = airspeed).
    pub hover_sweep: Vec<SweepPoint>,
    pub speed_sweep: Vec<SweepPoint>,
    pub env_bend_max: Vec<f64>,
    pub env_bend_min: Vec<f64>,
    pub env_bend_max_case: Vec<usize>,
    pub env_bend_min_case: Vec<usize>,
    pub env_margin: Vec<f64>,
    pub env_margin_case: Vec<usize>,
    pub env_alt_strain: Vec<f64>,
    pub blade_mass: f64,
    pub lock_number: f64,
    pub solidity: f64,
    /// Rotating flap frequencies at nominal speed, per revolution.
    pub freq_per_rev: Vec<f64>,
    pub nonrotating_hz: Vec<f64>,
    pub arm_length: f64,
    pub arm_mass: f64,
    pub arm_freq_hz: f64,
    /// Rotor speeds used by the achievable cases [rpm].
    pub rpm_min: f64,
    pub rpm_max: f64,
}

impl RotorResults {
    pub fn case(&self, id: usize) -> Option<&RotorCase> {
        if id >= 1 {
            self.cases.get(id - 1)
        } else {
            None
        }
    }
    /// Cases that set the bending envelope or the lowest margin at some station.
    pub fn critical_case_ids(&self) -> Vec<usize> {
        let mut ids: Vec<usize> = self.env_bend_max_case.iter().chain(&self.env_bend_min_case).chain(&self.env_margin_case).copied().filter(|&i| i > 0).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

fn fan_plot(sys: &RotorSystem, bm: &BladeModel) -> Result<FanPlot, String> {
    let top = 1.2 * if sys.control == RotorControl::FixedPitchRpm { sys.rpm_max } else { sys.rpm * sys.envelope.overspeed.max(1.0) };
    let steps = 30;
    let mut fan = FanPlot { rpm: (0..=steps).map(|i| top * i as f64 / steps as f64).collect(), ..Default::default() };
    let sets: Result<Vec<ModeSet>, String> = fan.rpm.iter().map(|rpm| bm.modes(rpm * PI / 30.0, sys.modes)).collect();
    let sets = sets?;
    let nm = sets[0].omega.len();
    fan.freq_hz = (0..nm).map(|j| sets.iter().map(|s| s.omega[j] / (2.0 * PI)).collect()).collect();
    for j in 0..nm {
        for k in 1..=(2 * sys.blade.n_blades).max(8) {
            for i in 1..fan.rpm.len() {
                let d = |i: usize| fan.freq_hz[j][i] - k as f64 * fan.rpm[i] / 60.0;
                if d(i - 1) > 0.0 && d(i) <= 0.0 {
                    let t = d(i - 1) / (d(i - 1) - d(i));
                    fan.crossings.push((j, k, fan.rpm[i - 1] + t * (fan.rpm[i] - fan.rpm[i - 1])));
                }
            }
        }
    }
    Ok(fan)
}

fn sweep_point(x: f64, c: &RotorCase) -> SweepPoint {
    let vib = c.bend_max.iter().zip(&c.bend_min).map(|(a, b)| 0.5 * (a - b)).fold(0.0, f64::max);
    SweepPoint { x, thrust: c.thrust, power: c.power, rpm: c.rpm, collective_deg: c.collective_deg, figure_of_merit: c.figure_of_merit, hub_moment: c.hub_moment, vib_bending: vib, limited: c.limited || c.capped }
}

/// Solves every rotor load case, envelopes the blade loads and lists the findings.
pub fn run(p: &Project, progress: &(dyn Fn(f64, &str) + Sync), cancel: &AtomicBool) -> Result<(RotorResults, Vec<Issue>), String> {
    let sys = &p.rotor;
    let blade = &sys.blade;
    progress(0.03, "Building the rotating blade model");
    let bm = BladeModel::new(blade, sys.elements);
    let defs = build_cases(p);
    if defs.is_empty() {
        return Err("No load cases: enable at least one mass case, and either keep the standard cases on or add a case of your own.".into());
    }
    // Performance sweeps ride along as extra cases.
    let base = &crate::rotor_cases::reference_case(p).unwrap_or_else(|| defs[0].clone());
    let n_sweep = 9;
    let mut extra = Vec::new();
    for i in 0..n_sweep {
        let f = 0.3 + 1.5 * i as f64 / (n_sweep - 1) as f64;
        extra.push(CaseDef { label: "sweep".into(), share: base.share * f, ..base.clone() });
    }
    for i in 0..n_sweep {
        let speed = 1.1 * sys.envelope.v_max * i as f64 / (n_sweep - 1) as f64;
        extra.push(CaseDef { label: "sweep".into(), speed, kind: RotorCaseKind::Forward, ..base.clone() });
    }
    let total = defs.len() + extra.len();
    let done = AtomicUsize::new(0);
    let solved = par_map(total, cancel, |i| {
        let r = if i < defs.len() { solve_case(p, &bm, &defs[i], i + 1) } else { solve_case(p, &bm, &extra[i - defs.len()], 0) };
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        progress(0.05 + 0.85 * d as f64 / total as f64, &format!("Solving rotor load cases {} / {}", d, total));
        r
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Analysis cancelled.".into());
    }
    let mut all = Vec::with_capacity(total);
    for r in solved.into_iter().flatten() {
        all.push(r?);
    }
    let sweeps = all.split_off(defs.len());
    let cases = all;
    progress(0.92, "Blade frequencies and resonance check");
    let nominal = sys.rpm * PI / 30.0;
    let rot = bm.modes(nominal, sys.modes)?;
    let still = bm.modes(0.0, sys.modes)?;
    let weight_share = base.gross_mass * G0 * base.share;
    let n = bm.n;
    let mut res = RotorResults {
        r_node: bm.r_node.clone(),
        r_mid: bm.r_mid.clone(),
        fan: fan_plot(sys, &bm)?,
        hover_sweep: sweeps[..n_sweep].iter().map(|c| sweep_point(c.thrust_target / weight_share.max(1e-9), c)).collect(),
        speed_sweep: sweeps[n_sweep..].iter().map(|c| sweep_point(c.def.speed, c)).collect(),
        env_bend_max: vec![f64::MIN; n + 1],
        env_bend_min: vec![f64::MAX; n + 1],
        env_bend_max_case: vec![0; n + 1],
        env_bend_min_case: vec![0; n + 1],
        env_margin: vec![f64::MAX; n + 1],
        env_margin_case: vec![0; n + 1],
        env_alt_strain: vec![0.0; n + 1],
        blade_mass: bm.blade_mass,
        lock_number: 1.225 * blade.cl_alpha * 0.5 * (blade.chord_root + blade.chord_tip) * blade.radius.powi(4) / bm.flap_inertia,
        solidity: blade.solidity(),
        freq_per_rev: rot.omega.iter().map(|w| w / nominal).collect(),
        nonrotating_hz: still.omega.iter().map(|w| w / (2.0 * PI)).collect(),
        rpm_min: f64::MAX,
        rpm_max: 0.0,
        ..Default::default()
    };
    for c in cases.iter().filter(|c| !c.limited) {
        res.rpm_min = res.rpm_min.min(c.rpm);
        res.rpm_max = res.rpm_max.max(c.rpm);
        for k in 0..=n {
            if c.bend_max[k] > res.env_bend_max[k] {
                res.env_bend_max[k] = c.bend_max[k];
                res.env_bend_max_case[k] = c.id;
            }
            if c.bend_min[k] < res.env_bend_min[k] {
                res.env_bend_min[k] = c.bend_min[k];
                res.env_bend_min_case[k] = c.id;
            }
            if c.margin[k] < res.env_margin[k] {
                res.env_margin[k] = c.margin[k];
                res.env_margin_case[k] = c.id;
            }
            res.env_alt_strain[k] = res.env_alt_strain[k].max(c.alt_strain[k]);
        }
    }
    if res.rpm_min > res.rpm_max {
        res.rpm_min = sys.rpm;
        res.rpm_max = sys.rpm;
    }
    if sys.has_arms() {
        let (_, l) = sys.longest_arm();
        res.arm_length = l;
        res.arm_mass = sys.arm.mass_per_length() * l;
        res.arm_freq_hz = sys.arm.frequency(l);
    }
    res.cases = cases;
    let issues = build_issues(p, &res);
    Ok((res, issues))
}

fn build_issues(p: &Project, res: &RotorResults) -> Vec<Issue> {
    let sys = &p.rotor;
    let (blade, v) = (&sys.blade, &sys.envelope);
    let mut out = Vec::new();
    let mut add = |severity, category: &str, title: String, detail: String, case_id: Option<usize>| out.push(Issue { severity, category: category.into(), title, detail, case_id });
    let flyable: Vec<&RotorCase> = res.cases.iter().filter(|c| !c.limited).collect();
    let name = |c: &RotorCase| format!("LC{} '{}', {}, {:.0} m", c.id, c.def.label, c.def.mass_name, c.def.altitude);

    // Blade static strength.
    if let Some(c) = flyable.iter().filter(|c| c.min_margin.is_finite()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap()) {
        let k = c.min_margin_node;
        let where_ = format!("Station r/R = {:.2}, case {}. Flap bending {:.3} N m with {:.0} N centrifugal tension gives {:.0} microstrain at limit load; checked at {:.2} x limit against {:.0} microstrain.", res.r_node[k] / blade.radius, name(c), c.bend_max[k].abs().max(c.bend_min[k].abs()), tension_at(c, res, k, sys), c.strain[k] * 1e6, v.ultimate_factor, blade.strain_allow * 1e6);
        if c.min_margin < 0.0 {
            add(Severity::Error, "Blade strength", format!("Negative blade margin, MS = {:+.2}", c.min_margin), where_, Some(c.id));
        } else if c.min_margin < 0.15 {
            add(Severity::Warning, "Blade strength", format!("Low blade margin, MS = {:+.2}", c.min_margin), where_, Some(c.id));
        } else {
            add(Severity::Ok, "Blade strength", format!("Blade strain positive throughout the envelope, lowest MS = {:+.2}", c.min_margin), where_, Some(c.id));
        }
    }
    // Vibratory strain.
    if let Some(c) = flyable.iter().max_by(|a, b| a.max_alt_strain.partial_cmp(&b.max_alt_strain).unwrap()) {
        let ratio = c.max_alt_strain / blade.strain_endurance.max(1e-12);
        let detail = format!("Case {}. Alternating flap strain {:.0} microstrain against an endurance allowable of {:.0}. The bending cycles once per revolution or faster, so this is a fatigue driver, not a static one.", name(c), c.max_alt_strain * 1e6, blade.strain_endurance * 1e6);
        if ratio > 1.0 {
            add(Severity::Warning, "Blade fatigue", format!("Vibratory blade strain is {:.1} x the endurance allowable", ratio), detail, Some(c.id));
        } else if ratio > 0.5 {
            add(Severity::Info, "Blade fatigue", format!("Vibratory blade strain uses {:.0} % of the endurance allowable", 100.0 * ratio), detail, Some(c.id));
        }
    }
    // Achievability.
    let limited: Vec<&RotorCase> = res.cases.iter().filter(|c| c.limited).collect();
    if !limited.is_empty() {
        let c = limited[0];
        let why = if sys.control == RotorControl::FixedPitchRpm { "the drive reaches its maximum speed first" } else { "the blades stall or the pitch range runs out first" };
        add(
            Severity::Warning,
            "Envelope",
            format!("{} case(s) demand more thrust than the rotor can produce", limited.len()),
            format!("First: {} asks for {:.1} N per rotor and gets {:.1} N; {}. These cases stay in the table but are excluded from the loads envelope. Either the load factor is not reachable in flight, or the rotor is too small for it.", name(c), c.thrust_demand, c.thrust, why),
            Some(c.id),
        );
    }
    let capped: Vec<&RotorCase> = res.cases.iter().filter(|c| c.capped && !c.limited).collect();
    if let Some(c) = capped.iter().min_by(|a, b| (a.nz_reached / a.def.nz).partial_cmp(&(b.nz_reached / b.def.nz)).unwrap()) {
        let why = if sys.control == RotorControl::FixedPitchRpm { "the drive is at its maximum speed" } else { "about 30 % of the disc is at section CL max, taken here as the lifting limit" };
        add(
            Severity::Warning,
            "Envelope",
            format!("{} case(s) are rotor-limited: the rotor reaches {:+.2} g where {:+.2} g is asked", capped.len(), c.nz_reached, c.def.nz),
            format!("Largest shortfall: {} asks for {:.1} N per rotor and the rotor delivers {:.1} N; {}. These cases are solved at the thrust the rotor reaches and stay in the loads envelope, because that is the hardest the blades can be loaded in that condition. If the load factor must be met, the rotor needs more blade area, speed or diameter.", name(c), c.thrust_demand, c.thrust, why),
            Some(c.id),
        );
    }
    if let Some(c) = flyable.iter().max_by(|a, b| a.stall_frac.partial_cmp(&b.stall_frac).unwrap()) {
        if c.stall_frac > 0.1 {
            add(Severity::Warning, "Aerodynamics", format!("{:.0} % of the disc is stalled in the worst case", 100.0 * c.stall_frac), format!("Case {}. Blade loading CT/sigma = {:.3}. Lift is capped at section CL max, so loads beyond this point are optimistic about thrust and say nothing about stall flutter.", name(c), c.ct_sigma), Some(c.id));
        }
    }
    if let Some(c) = flyable.iter().max_by(|a, b| a.tip_mach.partial_cmp(&b.tip_mach).unwrap()) {
        if c.tip_mach > 0.9 {
            add(Severity::Warning, "Aerodynamics", format!("Advancing-tip Mach number reaches {:.2}", c.tip_mach), format!("Case {}. The section model uses a Prandtl-Glauert correction capped at Mach 0.85; drag rise and shock effects are not modelled.", name(c)), Some(c.id));
        }
    }
    if let Some(c) = flyable.iter().max_by(|a, b| a.mu.partial_cmp(&b.mu).unwrap()) {
        if c.mu > 0.4 {
            add(Severity::Info, "Method", format!("Advance ratio reaches {:.2}", c.mu), format!("Case {}. Above about 0.4 the reverse-flow region and the linear inflow model limit the accuracy of forward-flight loads.", name(c)), Some(c.id));
        }
    }
    // Deflection.
    if let Some(c) = flyable.iter().max_by(|a, b| a.tip_deflection.partial_cmp(&b.tip_deflection).unwrap()) {
        let ratio = c.tip_deflection / blade.radius;
        if ratio > 0.1 {
            add(Severity::Info, "Deformation", format!("Blade tip flaps {:.0} % of the radius", 100.0 * ratio), format!("Case {}, coning {:.1} deg. Beyond about 10 % the small-angle flap model becomes approximate.", name(c), c.coning_deg), Some(c.id));
        }
    }
    // Blade resonance.
    let fixed = sys.control == RotorControl::FixedPitchRpm;
    if fixed {
        let inside: Vec<&(usize, usize, f64)> = res.fan.crossings.iter().filter(|x| x.2 >= 0.97 * res.rpm_min && x.2 <= 1.03 * res.rpm_max).collect();
        if !inside.is_empty() {
            let list: Vec<String> = inside.iter().take(6).map(|x| format!("flap mode {} = {}/rev at {:.0} rpm", x.0 + 1, x.1, x.2)).collect();
            let hover = flyable.iter().find(|c| c.def.kind == RotorCaseKind::Hover).map(|c| c.rpm).unwrap_or(sys.rpm);
            let dwell = inside.iter().any(|x| (x.2 / hover - 1.0).abs() < 0.05 && x.1 <= sys.blade.n_blades);
            add(
                if dwell { Severity::Warning } else { Severity::Info },
                "Blade resonance",
                format!("{} blade resonance crossing(s) inside the operating speed range", inside.len()),
                format!("Operating range {:.0} to {:.0} rpm, hover near {:.0} rpm: {}. A crossing passed through quickly is usually harmless; one at the speed the rotor dwells at is not.", res.rpm_min, res.rpm_max, hover, list.join("; ")),
                None,
            );
        }
    } else {
        for (j, nu) in res.freq_per_rev.iter().enumerate() {
            let k = nu.round();
            let rigid_flap = j == 0 && *nu < 1.25;
            if !rigid_flap && k >= 1.0 && (nu - k).abs() < 0.1 {
                add(Severity::Warning, "Blade resonance", format!("Flap mode {} sits at {:.2}/rev, close to {:.0}/rev", j + 1, nu, k), format!("At {:.0} rpm. A blade frequency within about 0.1/rev of a rotor harmonic is forced at resonance in forward flight; move it with stiffness or mass tuning.", sys.rpm), None);
            }
        }
    }
    // Arms.
    if sys.has_arms() {
        if let Some((c, a)) = flyable.iter().filter_map(|c| c.arm.as_ref().map(|a| (*c, a))).filter(|x| x.1.margin.is_finite()).min_by(|a, b| a.1.margin.partial_cmp(&b.1.margin).unwrap()) {
            let detail = format!("Case {}, rotor thrust {:.1} N. Root bending {:.2} N m vertical and {:.2} N m in-plane, torsion {:.2} N m, combined stress {:.0} MPa at limit; checked at {:.2} x limit against {:.0} MPa. Tip deflection {:.1} mm.", name(c), c.thrust, a.bend_vertical, a.bend_inplane, a.torsion, a.stress / 1e6, v.ultimate_factor, sys.arm.allowable_stress / 1e6, a.tip_deflection * 1000.0);
            if a.margin < 0.0 {
                add(Severity::Error, "Arm strength", format!("Negative arm margin, MS = {:+.2}", a.margin), detail, Some(c.id));
            } else if a.margin < 0.15 {
                add(Severity::Warning, "Arm strength", format!("Low arm margin, MS = {:+.2}", a.margin), detail, Some(c.id));
            } else {
                add(Severity::Ok, "Arm strength", format!("Arm stress positive throughout the envelope, lowest MS = {:+.2}", a.margin), detail, Some(c.id));
            }
        }
        let f = res.arm_freq_hz;
        let nb = blade.n_blades as f64;
        let (lo, hi) = (res.rpm_min / 60.0, res.rpm_max / 60.0);
        let hit1 = f >= 0.9 * lo && f <= 1.1 * hi;
        let hitn = f >= 0.9 * nb * lo && f <= 1.1 * nb * hi;
        let detail = format!("Arm length {:.3} m with {:.3} kg at the tip. Rotor speed in the achievable cases runs from {:.0} to {:.0} rpm, so 1/rev covers {:.0} to {:.0} Hz and blade-passing ({:.0}/rev) {:.0} to {:.0} Hz.", res.arm_length, sys.arm.motor_mass, res.rpm_min, res.rpm_max, lo, hi, nb, nb * lo, nb * hi);
        if hit1 || hitn {
            add(Severity::Warning, "Arm resonance", format!("Arm bending frequency {:.0} Hz lies inside the rotor {} range", f, if hit1 { "1/rev (imbalance)" } else { "blade-passing" }), detail, None);
        } else {
            add(Severity::Ok, "Arm resonance", format!("Arm bending frequency {:.0} Hz is clear of 1/rev and blade-passing forcing", f), detail, None);
        }
    }
    // Hover summary.
    if let Some(c) = res.cases.iter().find(|c| c.def.kind == RotorCaseKind::Hover) {
        add(
            Severity::Info,
            "Performance",
            format!("Hover: {:.1} N per rotor at {:.0} rpm, {:.0} W per rotor, figure of merit {:.2}", c.thrust, c.rpm, c.power, c.figure_of_merit),
            format!("Case {}. Disc loading {:.1} N/m2, CT/sigma {:.3}, tip Mach {:.2}, coning {:.2} deg. Total shaft power {:.0} W for {} rotor(s).", name(c), c.thrust / blade.disc_area(), c.ct_sigma, c.tip_mach, c.coning_deg, c.power * sys.rotors.len() as f64, sys.rotors.len()),
            Some(c.id),
        );
    }
    let has_out_case = res.cases.iter().any(|c| c.def.kind == RotorCaseKind::RotorOut);
    if v.rotor_out && v.standard_cases && sys.rotors.len() >= 2 && !has_out_case {
        add(Severity::Info, "Envelope", "No rotor-out case: no single failure can be balanced".into(), "With this layout the remaining rotors cannot hold thrust, roll and pitch together after any single rotor failure without a rotor being asked for negative thrust, so no surviving-rotor load case is generated.".into(), None);
    } else if has_out_case {
        add(Severity::Info, "Envelope", "The rotor-out case balances thrust, roll and pitch only".into(), "Yaw is not part of the balance. With few rotors the surviving set usually cannot hold heading as well, so read the case as a load condition, not as proof that the vehicle stays controllable.".into(), None);
    }
    for mc in p.mass_cases.iter().filter(|m| m.enabled) {
        let a = trim_shares(&sys.rotors, (mc.cg_x, mc.cg_y), None);
        if !a.balanced {
            add(Severity::Warning, "Layout", format!("Rotor thrust alone cannot balance mass case '{}' about its centre of gravity", mc.name), "All rotors sit on one point or one line that does not pass through the centre of gravity. The remaining moment has to come from hub moment (cyclic pitch), a tail rotor or another surface, none of which this model computes. Blade loads are solved for the thrust shares that balance what can be balanced.".into(), None);
        } else if !a.all_lifting {
            add(Severity::Warning, "Layout", format!("Mass case '{}' needs negative thrust from at least one rotor", mc.name), "The centre of gravity lies outside the area the rotors can balance with all of them lifting. Move the centre of gravity or the rotors; the affected cases show up as thrust-limited.".into(), None);
        }
    }
    for (title, detail) in p.advisories() {
        add(Severity::Warning, "Inputs", title, detail, None);
    }
    out.sort_by(|a, b| b.severity.cmp(&a.severity));
    out
}

fn tension_at(c: &RotorCase, res: &RotorResults, k: usize, sys: &RotorSystem) -> f64 {
    // Centrifugal tension at node k scales with the root value by the strain bookkeeping:
    // strain = bending part + tension / EA, so recover it from the stored strain.
    let sec = sys.blade.section(res.r_node[k]);
    let bend = c.bend_max[k].abs().max(c.bend_min[k].abs());
    (c.strain[k] - bend * sec.z / sec.ei) * sec.ea
}

// ---------------------------------------------------------------------------------------------
// Example models
// ---------------------------------------------------------------------------------------------

pub fn helicopter_system() -> RotorSystem {
    RotorSystem {
        control: RotorControl::CollectiveCyclic,
        blade: Blade {
            radius: 4.9,
            root_cutout: 0.12,
            n_blades: 4,
            chord_root: 0.27,
            chord_tip: 0.27,
            twist_root_deg: 4.0,
            twist_tip_deg: -4.0,
            pitch_ratio: 0.0,
            cl_alpha: 5.73,
            cl_max: 1.3,
            cd0: 0.009,
            cd2: 0.3,
            tip_loss: true,
            hub: HubType::Hingeless,
            mode: BladeMode::Direct,
            thickness_ratio_root: 0.12,
            thickness_ratio_tip: 0.10,
            e_modulus: 45.0e9,
            density: 1900.0,
            mass_root: 7.5,
            mass_tip: 5.0,
            ei_root: 1.5e5,
            ei_tip: 5.0e4,
            ea_root: 1.6e8,
            ea_tip: 9.0e7,
            strain_allow: 4500e-6,
            strain_endurance: 1200e-6,
            damping: 0.01,
            precone_deg: 0.0,
        },
        rpm: 424.0,
        rpm_max: 424.0,
        rotors: vec![RotorMount { name: "Main rotor".into(), ..Default::default() }],
        arm: ArmSpec { enabled: false, ..Default::default() },
        envelope: RotorEnvelope { v_max: 65.0, n_max: 2.5, n_min: 0.0, gust_w: 9.1, max_altitude: 3000.0, altitude_stations: 2, control_fraction: 0.0, drag_area: 1.3, ultimate_factor: 1.5, overspeed: 1.08, rotor_out: false, vne_factor: 1.1, standard_cases: true },
        elements: 24,
        modes: 4,
        azimuth_steps: 72,
    }
}

pub fn hexacopter_system() -> RotorSystem {
    RotorSystem {
        control: RotorControl::FixedPitchRpm,
        blade: Blade { radius: 0.38, root_cutout: 0.14, chord_root: 0.062, chord_tip: 0.026, pitch_ratio: 0.33, thickness_ratio_root: 0.13, thickness_ratio_tip: 0.085, e_modulus: 55.0e9, density: 1550.0, ..Default::default() },
        rpm: 2400.0,
        rpm_max: 4200.0,
        rotors: ring_layout(6, 0.72, 30.0),
        arm: ArmSpec { outer_diameter: 0.030, wall_thickness: 0.0015, e_modulus: 90.0e9, density: 1600.0, allowable_stress: 600.0e6, motor_mass: 0.62, hub_radius: 0.14, enabled: true },
        envelope: RotorEnvelope { v_max: 18.0, n_max: 1.8, n_min: 0.4, gust_w: 7.0, max_altitude: 3000.0, altitude_stations: 2, control_fraction: 0.3, drag_area: 0.22, ultimate_factor: 1.5, overspeed: 1.0, rotor_out: true, vne_factor: 1.0, standard_cases: true },
        ..Default::default()
    }
}
