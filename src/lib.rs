//! # Isomancy
//!
//! A small 2.5D **isometric**, hex-grid game engine built on `wgpu` + `winit` -
//! and the umbrella facade over its layered crates. Depend on this one crate
//! and reach each engine layer by name:
//!
//! - [`setup`] - the world space and view settings (`isomancy-setup`, a
//!   separate project). Each game has its own copy, used through Cargo's
//!   `[patch]`.
//! - [`math`] - vectors, matrices and transforms with compile-time checked
//!   spaces (`isomancy-math`, a separate project).
//! - [`core`] - layer 0: ECS, world-space vectors and timing
//!   (`isomancy-core`).
//! - [`subsys`] - layer 1: engine subsystems; today `assets` (image decoding)
//!   and `input`, later `physics` and `persistence` (`isomancy-subsys`).
//! - [`render`] - layer 2: `wgpu` drawing - flat-shaded 3D meshes seen through
//!   a pan/zoom isometric camera (`isomancy-renderer`).
//! - [`app`] - layer 3: the window and game loop, so a game only implements
//!   `Game` (`isomancy-app`).
//!
//! New subsystems appear under [`subsys`] as they are built (see
//! `docs/architecture.md`).
//!
//! ```
//! use isomancy::math::{HexSpace3D, Vector};
//!
//! // One step along q plus one along r is a single unit hex step.
//! let step = Vector::<HexSpace3D, 3>::new(1.0, 1.0, 0.0);
//! assert!((step.length() - 1.0).abs() < 1e-6);
//! ```
//!
//! ## Not the way engine crates talk to each other
//!
//! This facade is a convenience for *consumers* (games). Engine
//! crates depend on one another **directly** - e.g. `renderer` → `isomancy-core`,
//! not `renderer` → `isomancy`. The facade sits just below the games in
//! the layering; routing an engine crate through it would form a dependency cycle.

#![warn(missing_docs)]

pub use isomancy_setup as setup;

pub use isomancy_math as math;

pub use isomancy_core as core;

pub use isomancy_subsys as subsys;

pub use isomancy_renderer as render;

pub use isomancy_app as app;
