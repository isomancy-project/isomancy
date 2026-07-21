//! `assets` — the engine's layer-1 asset subsystem, a module of
//! `isomancy-subsys`: loading and decoding on-disk data into engine-ready
//! values.
//!
//! For now that is a single job — decoding image files into a CPU-side
//! [`Image`] (RGBA8) that the renderer uploads to the GPU. It deliberately does
//! **not** depend on `wgpu`: layer 1 hands the renderer plain pixels, and the
//! renderer owns everything GPU-side. Sprite atlases and hand-authored level
//! data (PRD R3 / R13) will grow here as their consumers reveal what they need.
//!
//! Reached through the `isomancy` facade as `isomancy::subsys::assets`.
//!
//! ```no_run
//! use isomancy_subsys::assets::Image;
//!
//! let sprite = Image::load("assets/player.png")?;
//! let (width, height) = sprite.dimensions();
//! // hand `sprite.pixels()` to the renderer for a `wgpu` texture upload.
//! # let _ = (width, height);
//! # Ok::<(), isomancy_subsys::assets::AssetError>(())
//! ```

mod image;

pub use image::{AssetError, Image};
