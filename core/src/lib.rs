//! `isomancy-core` - the engine's layer-0 crate: the shared vocabulary every
//! higher layer points toward. The `isomancy` facade re-exports it as
//! `isomancy::core`.
//!
//! Modules: [`ecs`], [`time`]. The world-space aliases [`WorldPoint`],
//! [`WorldVector`] and [`WorldToWorld`] sit at the root, because every layer
//! and every game uses them:
//!
//! ```
//! use isomancy_core::{WorldPoint, WorldVector};
//!
//! let above = WorldPoint::new(1.0, 2.0, 0.0) + WorldVector::Z;
//! assert_eq!(1.0, above.z());
//! ```

#![warn(missing_docs)]

pub mod ecs;
mod space;
pub mod time;

pub use space::{WorldPoint, WorldToWorld, WorldVector};
