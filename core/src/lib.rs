//! `isomancy-core` - the engine's layer-0 crate: the shared vocabulary every
//! higher layer points toward. The `isomancy` facade re-exports it as
//! `isomancy::core`.
//!
//! Modules: [`ecs`], [`time`].

#![warn(missing_docs)]

pub mod ecs;
pub mod time;
