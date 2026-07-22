//! The view transform — pan/zoom plus a **true isometric** tilt over the grid.
//!
//! `core::math` projects a hex to **grid space** (hex origin at the origin, no
//! view state — that is deliberately the renderer's job). [`Camera`] supplies
//! the missing half: where the grid origin lands on screen (pan), how far in it
//! is (zoom), and the isometric foreshortening. The tilt is the true-isometric
//! camera elevation of `arctan(1/√2) ≈ 35.264°`: a ground point at depth (grid
//! Y) drops to `sin(θ) = 1/√3` of its lateral scale, and a unit of height rises
//! by `cos(θ) = √(2/3)`. That coupling — ground squashed, height *not* — is why
//! [`Camera::grid_to_clip`] takes a 3D `(x, y, h)` point. Free rotation is still
//! deferred (RN1); only the fixed iso tilt is baked in.

use glam::{Mat4, Vec2, Vec3, Vec4};

/// Grid units spanned by the viewport's height at `zoom == 1.0`. Larger shows
/// more of the map; zoom scales it.
const BASE_VIEW_HEIGHT: f32 = 16.0;

/// Ground-plane foreshortening — `sin(35.264°) = 1/√3`. The grid's depth axis
/// (Y) is scaled by this relative to the lateral axis (X), tilting the ground
/// into a true isometric view.
const ISO_GROUND: f32 = 0.577_350_3;

/// On-screen rise per unit of hex height — `cos(35.264°) = √(2/3)`, the
/// isometric complement of [`ISO_GROUND`] so height reads as true "up".
const ISO_HEIGHT: f32 = 0.816_496_6;

/// Project a grid point `(x, y, h)` to its isometric **screen offset**, with no
/// pan or zoom applied.
///
/// The depth axis (grid Y) is foreshortened by [`ISO_GROUND`] and height rises
/// by [`ISO_HEIGHT`], exactly as [`Camera::grid_to_clip`] does — this is the
/// same iso tilt without the view transform, so relative comparisons (e.g. does
/// a tile visually overlap an actor) can be made in screen space without
/// re-deriving the constants elsewhere.
pub(crate) fn iso_screen(grid: Vec3) -> Vec2 {
    Vec2::new(grid.x, grid.y * ISO_GROUND + grid.z * ISO_HEIGHT)
}

/// A pan/zoom orthographic camera over grid space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Grid-space point shown at the center of the window.
    center: Vec2,
    /// Zoom factor; `> 1.0` magnifies. Kept positive by [`Camera::zoom_by`].
    zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// A camera centered on the grid origin at unit zoom.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Shift the view by `delta` grid units (e.g. from drag or arrow keys).
    pub fn pan(&mut self, delta: Vec2) {
        self.center += delta;
    }

    /// Center the view on `center` grid units — the follow-a-target primitive.
    ///
    /// Snaps the camera so `center` sits at the middle of the window; drive it
    /// each frame with a moving actor's position (or a smoothed version) to make
    /// the camera track that actor.
    pub fn look_at(&mut self, center: Vec2) {
        self.center = center;
    }

    /// Multiply the current zoom, clamped to a sane range so the view can't
    /// invert or run away.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.1, 10.0);
    }

    /// The `(x, y, h)` grid point → clip-space transform for a `size`-pixel
    /// surface.
    ///
    /// Orthographic in scale (the viewport is `BASE_VIEW_HEIGHT / zoom` grid
    /// units tall, width scaled by the surface aspect so tiles never stretch),
    /// with the isometric tilt baked in: the depth axis (grid Y) is foreshortened
    /// by [`ISO_GROUND`] while height `h` rises by [`ISO_HEIGHT`]. The matrix maps
    /// a homogeneous `(x, y, h, 1)`, so callers pass height as the **z** slot,
    /// not folded into Y.
    ///
    /// ```txt
    /// clip.x = (x - center.x) / half_w
    /// clip.y = ((y - center.y) · ISO_GROUND + h · ISO_HEIGHT) / half_h
    /// ```
    #[must_use]
    pub fn grid_to_clip(&self, size: (u32, u32)) -> Mat4 {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let half_h = 0.5 * BASE_VIEW_HEIGHT / self.zoom;
        let half_w = half_h * (w / h);
        let (sx, sy, sh) = (1.0 / half_w, ISO_GROUND / half_h, ISO_HEIGHT / half_h);
        // Column-major: each column is an input axis's contribution to
        // (clip.x, clip.y, clip.z, clip.w). The height column feeds clip.y only.
        Mat4::from_cols(
            Vec4::new(sx, 0.0, 0.0, 0.0),
            Vec4::new(0.0, sy, 0.0, 0.0),
            Vec4::new(0.0, sh, 0.0, 0.0),
            Vec4::new(-sx * self.center.x, -sy * self.center.y, 0.0, 1.0),
        )
    }
}
