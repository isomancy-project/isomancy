//! The view transform - pan/zoom plus a **true isometric** tilt over the world.
//!
//! [`Camera`] decides which world point is at the center of the window (pan),
//! how much of the world is visible (zoom), and from which angle it is seen. The
//! angle is fixed: the true-isometric camera elevation of `arctan(1/√2) ≈
//! 35.264°`. Depth along the ground is foreshortened to `sin(θ) = 1/√3` of its
//! length, and height to `cos(θ) = √(2/3)`. Free rotation is still deferred
//! (RN1).
//!
//! The projection also outputs a real **clip.z**, so a depth buffer can resolve
//! occlusion: points that are farther back or lower get a larger depth.
//! [`Camera::pixel_to_world`] goes the other way, from a pixel to the world.

use super::{PixelPoint, PixelSpace, WorldPoint, WorldSpace, WorldVector};
use bytemuck::{Pod, Zeroable};
use isomancy_core::math::{
    consts::{FRAC_1_SQRT_3, FRAC_2_SQRT_3, SQRT_FRAC_2_3},
    ConstZero, Dot, Matrix, Space, Transform,
};

/// The camera's view axes: x points right, y up the screen and z into it.
///
/// Like `wgpu`'s clip space it is left-handed, but it has no pan or zoom.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Pod, Zeroable)]
pub struct CameraSpace;
impl Space<3> for CameraSpace {
    const BASIS: Matrix<3, 3> = Matrix::new([
        [1.0, 0.0, 0.0],
        [0.0, ISO_GROUND, ISO_HEIGHT],
        [0.0, ISO_HEIGHT, -ISO_GROUND],
    ]);
}

type PixelToWorld = Transform<PixelSpace, WorldSpace, 3, 3>;
type WorldToCamera = Transform<WorldSpace, CameraSpace, 3, 3>;

/// Grid units spanned by the viewport's height at `zoom == 1.0`. Larger shows
/// more of the map; zoom scales it.
const BASE_VIEW_HEIGHT: f32 = 16.0;

/// Extra depth, in grid units, on both sides of the `look_at` point. It does not
/// shrink with the zoom, so tall geometry is not clipped when zoomed in. Anything
/// on screen up to `DEPTH_MARGIN / √3` (about 9 units) above the `look_at` point
/// fits.
const DEPTH_MARGIN: f32 = 16.0;

/// Ground-plane foreshortening - `sin(35.264°) = 1/√3`. The grid's depth axis
/// (Y) is scaled by this relative to the lateral axis (X), tilting the ground
/// into a true isometric view.
const ISO_GROUND: f32 = FRAC_1_SQRT_3;

/// On-screen rise per unit of hex height - `cos(35.264°) = √(2/3)`, the
/// isometric complement of [`ISO_GROUND`] so height reads as true "up".
const ISO_HEIGHT: f32 = SQRT_FRAC_2_3;

/// The unit vector from the scene toward the viewer, `(0, -ISO_HEIGHT,
/// ISO_GROUND)` in reference coordinates, converted to hex coordinates.
const TOWARD_VIEWER: WorldVector = WorldVector::new(
    -ISO_HEIGHT * FRAC_1_SQRT_3,
    -ISO_HEIGHT * FRAC_2_SQRT_3,
    ISO_GROUND,
);

/// A pan/zoom orthographic camera over grid space.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// Window size in pixels.
    wsize: (f32, f32),
    /// 3D point that the camera focuses, the actual center.
    look_at: WorldPoint,
    /// Zoom factor; `< 1.0` magnifies. Kept positive by [`Camera::zoom_by`].
    zoom: f32,
    /// Set when any of the above values changed since the last
    /// [`upload`](Camera::upload).
    dirty: bool,

    gpu: Option<CameraGpu>,
}

#[derive(Debug, Clone, PartialEq)]
struct CameraGpu {
    queue: wgpu::Queue,
    buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub bind_layout: wgpu::BindGroupLayout,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    /// World (hex) coordinates to clip space.
    view_proj: Matrix<4, 4>,
    /// World (hex) coordinates to the orthonormal reference frame, where the
    /// shader can measure angles for the lighting.
    world_to_reference: Matrix<4, 4>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            wsize: (1.0, 1.0),
            look_at: WorldPoint::ZERO,
            zoom: 1.0,
            dirty: false,
            gpu: None,
        }
    }
}

impl Camera {
    /// A camera centered on the grid origin at unit zoom.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the gpu queue and buffer for the camera.
    ///
    /// This function must be called before any objects can be displayed via a
    /// camera instance.
    pub fn init(&mut self, device: &wgpu::Device, queue: wgpu::Queue, size: (u32, u32)) {
        self.update_window_size(size);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Camera Uniform Buffer"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (bind_layout, bind_group) = camera_binding(device, &buffer);
        self.gpu = Some(CameraGpu {
            queue,
            buffer,
            bind_group,
            bind_layout,
        })
    }

    #[inline]
    #[must_use]
    pub(crate) fn get_bind_group(&self) -> &wgpu::BindGroup {
        let Some(gpu) = &self.gpu else {
            panic!("Camera is not initialized.");
        };
        &gpu.bind_group
    }

    #[inline]
    #[must_use]
    pub(crate) fn get_bind_layout(&self) -> &wgpu::BindGroupLayout {
        let Some(gpu) = &self.gpu else {
            panic!("Camera is not initialized.");
        };
        &gpu.bind_layout
    }

    /// Update the window size.
    ///
    /// `size` is in pixel.
    pub fn update_window_size(&mut self, size: (u32, u32)) {
        self.wsize = (size.0.max(1) as f32, size.1.max(1) as f32);
        self.dirty = true;
    }

    /// Shift the view by `delta` world grid units (e.g. from drag or arrow keys).
    pub fn pan(&mut self, delta: WorldVector) {
        self.look_at += delta;
        self.dirty = true;
    }

    /// Center the view on `center` world grid units - the follow-a-target
    /// primitive.
    ///
    /// Snaps the camera so `center` sits at the middle of the window; drive it
    /// each frame with a moving actor's position (or a smoothed version) to make
    /// the camera track that actor.
    pub fn look_at(&mut self, center: WorldPoint) {
        self.look_at = center;
        self.dirty = true;
    }

    /// Multiply the current zoom, clamped to a sane range so the view can't
    /// invert or run away. A `factor` below 1 magnifies, one above 1 shows more
    /// of the world.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.1, 10.0);
        self.dirty = true;
    }

    /// Unproject the window pixel `px` into the world.
    ///
    /// Returns the point under the pixel on the horizontal plane through the
    /// [`look_at`](Camera::look_at) point, and the unit vector from there
    /// **toward the viewer**. Every point along that line is drawn at `px`, so
    /// follow it to reach other heights.
    ///
    /// `px` is in physical pixels with the origin at the top-left (winit's cursor
    /// convention).
    #[must_use]
    pub fn pixel_to_world(&self, px: (f32, f32)) -> (WorldPoint, WorldVector) {
        let point = self.unprojection().dot(&self.normalize_pixel(px));
        (point, TOWARD_VIEWER)
    }

    /// Write the projection to the GPU if it changed since the last call.
    ///
    /// # Panics
    ///
    /// If [`init`](Camera::init) has not been called.
    pub(crate) fn upload(&mut self) {
        let Some(gpu) = &self.gpu else {
            panic!("Camera is not initialized.");
        };
        if !self.dirty {
            return;
        }
        let uniform = CameraUniform {
            view_proj: self.view_proj(),
            world_to_reference: Matrix::homogeneous(&WorldSpace::BASIS, &WorldVector::ZERO),
        };
        gpu.queue
            .write_buffer(&gpu.buffer, 0, bytemuck::bytes_of(&uniform));
        self.dirty = false;
    }

    /// The matrix from homogeneous world (hex) coordinates to clip space.
    ///
    /// The projection is orthographic: the window is [`range`](Camera::range)
    /// grid units tall, and its width follows from the aspect ratio, so nothing
    /// is stretched. With `(x, y, h)` the offset from the `look_at` point in
    /// reference coordinates:
    ///
    /// ```txt
    /// clip.x = x / (range / 2 · width / height)
    /// clip.y = (y · ISO_GROUND + h · ISO_HEIGHT) / (range / 2)
    /// clip.z = (y · ISO_HEIGHT - h · ISO_GROUND) / (2 · depth_reach) + 0.5
    /// ```
    ///
    /// The depth range covers [`depth_reach`](Camera::depth_reach) grid units in
    /// front of the `look_at` point and the same behind it, along the view
    /// direction. Geometry outside it is clipped.
    fn view_proj(&self) -> Matrix<4, 4> {
        let depth_reach = self.depth_reach();
        let half_height = 0.5 * self.range();
        let half_width = half_height * self.ratio();
        // `from`, not `new`: the scale already acts on camera components.
        let scale = Transform::<CameraSpace, CameraSpace, 3, 3>::from(Matrix::new([
            [1.0 / half_width, 0.0, 0.0],
            [0.0, 1.0 / half_height, 0.0],
            [0.0, 0.0, 0.5 / depth_reach],
        ]));
        let position = self.look_at + depth_reach * TOWARD_VIEWER;
        scale
            .dot(&WorldToCamera::new(Matrix::IDENTITY))
            .to_affine_translate_first(&(-position))
    }

    /// The map from normalized pixels to the horizontal plane through `look_at`.
    ///
    /// Moving up the screen covers more ground than its height suggests, because
    /// the tilt foreshortens the ground by [`ISO_GROUND`].
    fn unprojection(&self) -> PixelToWorld {
        let half_height = 0.5 * self.range();
        let half_width = half_height * self.ratio();
        // `new` expects reference coordinates, but `look_at` is in hex ones.
        let [center] = WorldSpace::BASIS.dot(&self.look_at.to_matrix()).into();
        PixelToWorld::new(Matrix::new([
            [half_width, 0.0, 0.0],
            [0.0, half_height / ISO_GROUND, 0.0],
            center,
        ]))
    }

    /// The height of the view in grid units, measured on screen.
    #[inline]
    fn range(&self) -> f32 {
        BASE_VIEW_HEIGHT * self.zoom
    }

    /// How far the depth range reaches from the `look_at` point, in grid units.
    ///
    /// The visible ground needs `range / √2`; the rest, and [`DEPTH_MARGIN`],
    /// leave room for geometry above and below it.
    #[inline]
    fn depth_reach(&self) -> f32 {
        self.range() + DEPTH_MARGIN
    }

    /// The window's aspect ratio, width over height.
    #[inline]
    fn ratio(&self) -> f32 {
        let (w, h) = self.wsize;
        w / h
    }

    /// The physical pixel `px` as a point in [`PixelSpace`].
    #[inline]
    fn normalize_pixel(&self, px: (f32, f32)) -> PixelPoint {
        let (w, h) = self.wsize;
        let (x, y) = (px.0 / w, px.1 / h);
        PixelPoint::new(x, y, 1.0)
    }
}

/// The camera uniform's bind group (group 0), visible to the vertex stage.
fn camera_binding(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera bind group layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera bind group"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (layout, bind_group)
}

#[cfg(test)]
mod tests;
