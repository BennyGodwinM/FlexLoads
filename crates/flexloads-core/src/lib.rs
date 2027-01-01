//! FlexLoads solver core: static and dynamic aeroelasticity of a flexible wing, flight-envelope
//! load generation and data exchange. No GUI dependencies, so it can be driven from the
//! workbench, the command line or another Rust program.
//!
//! Layering (each module only depends on the ones above it):
//! ```text
//!   numerics    dense linear algebra, eigen-solvers, Theodorsen function
//!   model       aircraft/project data, example aircraft
//!   solver      mesh, mass, vortex lattice, static aeroelastic trim, internal loads, margins
//!   stability   flutter (p-k), divergence, aileron reversal
//!   rotor       rotating blade, blade-element rotor loads, trim, multi-rotor arms, fan plot
//!   gust        time response of the flexible aircraft to a discrete gust
//!   envelope    V-n diagrams, load-case generation, parallel run, envelopes, findings
//!   export      JSON / CSV / NASTRAN / tool connectors / HTML report
//!   validation  benchmark suite
//! ```

// The neutral JSON documents are built with one large `json!` literal each.
#![recursion_limit = "512"]

pub mod envelope;
pub mod examples;
pub mod export;
pub mod gust;
pub mod logo;
pub mod model;
pub mod numerics;
pub mod rotor;
pub mod rotor_cases;
pub mod solver;
pub mod stability;
pub mod validation;
pub mod winres;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What to tell the user when a window could not be opened and the error is about OpenGL. Shared
/// by the workbench and the installer, which draw their windows the same way.
pub fn opengl_advice(error: &str) -> Option<&'static str> {
    error.to_ascii_lowercase().contains("opengl").then_some("FlexLoads needs a graphics driver with OpenGL 2.0 or newer. A missing one is common on virtual machines and in remote desktop sessions. Update the graphics driver and try again.")
}
