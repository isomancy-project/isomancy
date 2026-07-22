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
//! reads the drawables (entities with a [`Shape`], positioned by an `IHex` for
//! tiles or an `FHex` for smoothly-moving actors, optionally yawed by a
//! [`Facing`]) and draws each as a flat-shaded 3D mesh. A per-actor
//! [`Visibility`] policy drives the see-through ghost pass; occlusion itself is
//! resolved by a depth buffer.
//!
//! Today this covers **M1** (open a window, initialize `wgpu`, clear the frame)
//! through the **pre-physics 3D-meshes** milestone (flat-shaded 3D primitives —
//! hex-slab ground, house/cylinder/sphere, actor prisms — occluded by a real
//! depth buffer, viewed through a pan/zoom isometric camera) — see
//! `docs/crates/render.md`.

mod camera;
mod mesh;
mod renderer;
mod scene;

pub use camera::Camera;
pub use renderer::{Renderer, RendererError};
pub use scene::{Facing, Shape, ShapeKind, Visibility};
