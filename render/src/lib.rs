//! # Isomancy renderer (layer 2)
//!
//! The `wgpu` half of the engine: it turns engine state into pixels. `render`
//! owns **every** GPU concept in the project — the surface, device, queue,
//! pipelines, shaders, textures, samplers, and the per-frame render pass — so no
//! other crate needs to know `wgpu` exists.
//!
//! `sample` (layer 3) owns the `winit` event loop and the window; it hands the
//! window to [`Renderer::new`], then calls [`Renderer::resize`] and
//! [`Renderer::render`] in response to events (architecture rule 5). Each frame
//! it passes the [`isomancy_core::ecs::World`] and a [`Camera`]; the renderer
//! reads the drawables (entities with a [`Sprite`], positioned by an `IHex` for
//! tiles or an `FHex` for smoothly-moving actors) and draws them. A per-actor
//! [`Visibility`] policy controls how actors read against occluders. Tile pixels
//! come in as an [`isomancy_subsys::assets::Image`] — the renderer uploads them
//! to a texture; it never decodes files itself.
//!
//! Today this covers milestones **M1** (open a window, initialize `wgpu`, clear
//! the frame) and **M3** (a hex tilemap in iso/2.5D with painter's depth
//! ordering, viewed through a pan/zoom camera) — see `docs/crates/render.md`.

mod camera;
mod renderer;
mod tilemap;

pub use camera::Camera;
pub use renderer::{Renderer, RendererError};
pub use tilemap::{Sprite, Visibility};
