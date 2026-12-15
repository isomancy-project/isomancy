//! `isomancy-subsys` - the engine's layer-1 crate: one module per subsystem.
//! Each may use `core`, but never another subsystem. The `isomancy` facade
//! re-exports it as `isomancy::subsys`.
//!
//! Modules: [`assets`], [`input`], [`mesh`].

#![warn(missing_docs)]

pub mod assets;
pub mod input;
pub mod mesh;
