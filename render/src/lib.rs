//! # Isomancy renderer (layer 2)
//!
//! The `wgpu` half of the engine: it turns engine state into pixels. `render`
//! owns **every** GPU concept in the project - the surface, device, queue,
//! pipelines, shaders, textures, samplers, and the per-frame render pass - so no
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
//! through the **pre-physics 3D-meshes** milestone (flat-shaded 3D primitives -
//! hex-slab ground, house/cylinder/sphere, actor prisms - occluded by a real
//! depth buffer, viewed through a pan/zoom isometric camera) - see
//! `docs/crates/render.md`.

#![warn(missing_docs)]

mod camera;
mod mesh;
mod renderer;
mod scene;

use bytemuck::{Pod, Zeroable};
pub use camera::Camera;
use isomancy_core::math::{
    HexSpace2D, HexSpace3D, Homogeneous, Matrix, OrthSpace, Space, Transform, Vector,
};
pub use renderer::{Renderer, RendererError};
pub use scene::{surface_height, Facing, Shape, ShapeKind, Visibility};

/// The world space.
///
/// Has a hexagonal basis and forms the foundation of the world.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Pod, Zeroable)]
pub struct WorldSpace;
impl Space<3> for WorldSpace {
    const BASIS: Matrix<3, 3> = HexSpace3D::BASIS;
}

/// A 2D-Space in projected world coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ScreenSpace;
impl Space<2> for ScreenSpace {
    const BASIS: Matrix<2, 2> = HexSpace2D::BASIS;
}

/// A homogeneous 2D-Space for screen pixels.
///
/// This is useful to convert from display to world coordinates. The pixels are
/// expected to be normalized to the range of [0, 1].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PixelSpace;
impl Space<3> for PixelSpace {
    const BASIS: Matrix<3, 3> = Matrix::homogeneous(
        &Matrix::new([[2.0, 0.0], [0.0, -2.0]]),
        &Vector::<OrthSpace<2>, 2>::new(-1.0, 1.0),
    );
}
impl Homogeneous<3> for PixelSpace {}

/// Homogeneous 2D point on the screen.
pub type PixelPoint = Vector<PixelSpace, 3>;

/// 2D point in the world-projection.
pub type ScreenPoint = Vector<ScreenSpace, 2>;

/// 2D vector in the world projection.
pub type ScreenVector = Vector<ScreenSpace, 2>;

/// 3D point in the world space.
pub type WorldPoint = Vector<WorldSpace, 3>;

/// 3D vector in the world space.
pub type WorldVector = Vector<WorldSpace, 3>;

/// Transformation helper to transform the world space to ground space.
pub type WorldToScreen = Transform<WorldSpace, ScreenSpace, 2, 3>;

/// Transformation helper to transform the world space to world space.
///
/// This is useful to scale, rotate, and / or translate an object.
pub type WorldToWorld = Transform<WorldSpace, WorldSpace, 3, 3>;
