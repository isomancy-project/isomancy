//! The view transform — pan/zoom plus a **true isometric** tilt over the grid.
//!
//! `core::math` projects a hex to **grid space** (hex origin at the origin, no
//! view state — that is deliberately the renderer's job). [`Camera`] supplies
//! the missing half: where the grid origin lands on screen (pan), how far in it
//! is (zoom), and the isometric foreshortening. The tilt is the true-isometric
//! camera elevation of `arctan(1/√2) ≈ 35.264°`: a ground point at depth (grid
//! Y) drops to `sin(θ) = 1/√3` of its lateral scale, and a unit of height rises
//! by `cos(θ) = √(2/3)`. That coupling — ground squashed, height *not* — is why
//! [`Camera::view_proj`] takes a 3D `(x, y, h)` point. Free rotation is still
//! deferred (RN1); only the fixed iso tilt is baked in.
//!
//! [`Camera::view_proj`] also feeds a real **clip.z** (view-depth) so a depth
//! buffer resolves occlusion: farther-back / lower points map to a larger depth.

use glam::{Mat4, Vec2, Vec4};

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

/// Near/far view-depth bounds the depth test maps onto clip `z ∈ [0, 1]`. Fixed
/// and generous so the whole scene falls inside; view-depth (`ISO_HEIGHT·y −
/// ISO_GROUND·h`) never leaves `[NEAR, FAR]` for any reasonable map.
const NEAR: f32 = -100.0;

/// The far bound of the depth range (see [`NEAR`]).
const FAR: f32 = 100.0;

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

    /// Unproject a window pixel `px` onto the **ground plane** (`h == 0`),
    /// yielding the grid-space point under the cursor — the inverse of
    /// [`Camera::view_proj`] at zero height.
    ///
    /// `px` is in physical pixels with the origin at the top-left (winit's cursor
    /// convention); `size` is the surface size. Closed-form: undo the viewport
    /// scale on each axis, then undo the [`ISO_GROUND`] foreshorten on Y (valid
    /// only because `h == 0`). Feed the result to `core`'s `screen_to_hex`, or use
    /// it directly to aim — e.g. `(screen_to_ground(cursor) − actor_pos)`'s angle
    /// is the yaw toward the cursor.
    #[must_use]
    pub fn screen_to_ground(&self, px: Vec2, size: (u32, u32)) -> Vec2 {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let ndc = Vec2::new(2.0 * px.x / w - 1.0, 1.0 - 2.0 * px.y / h);
        let half_h = 0.5 * BASE_VIEW_HEIGHT / self.zoom;
        let half_w = half_h * (w / h);
        let x = ndc.x * half_w + self.center.x;
        let y = self.center.y + ndc.y * half_h / ISO_GROUND;
        Vec2::new(x, y)
    }

    /// The `(x, y, h)` grid point → clip-space view-projection for a `size`-pixel
    /// surface, with a real depth (`clip.z`) for the depth test.
    ///
    /// Orthographic in scale (the viewport is `BASE_VIEW_HEIGHT / zoom` grid
    /// units tall, width scaled by the surface aspect so tiles never stretch),
    /// with the isometric tilt baked in: the depth axis (grid Y) is foreshortened
    /// by [`ISO_GROUND`] while height `h` rises by [`ISO_HEIGHT`]. The matrix maps
    /// a homogeneous `(x, y, h, 1)`, so callers pass height as the **z** slot,
    /// not folded into Y.
    ///
    /// The `clip.x` / `clip.y` rows are unchanged from the flat M3 camera, so the
    /// framing is byte-identical. `clip.z` is the **view-depth** `d = ISO_HEIGHT·y
    /// − ISO_GROUND·h` (larger = farther back / lower), mapped orthographically
    /// onto `[0, 1]` over the fixed `[NEAR, FAR]` range. It is independent of pan
    /// and zoom, so scrolling never reorders depth.
    ///
    /// ```txt
    /// clip.x = (x - center.x) / half_w
    /// clip.y = ((y - center.y) · ISO_GROUND + h · ISO_HEIGHT) / half_h
    /// clip.z = (ISO_HEIGHT · y - ISO_GROUND · h - NEAR) / (FAR - NEAR)
    /// ```
    #[must_use]
    pub fn view_proj(&self, size: (u32, u32)) -> Mat4 {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let half_h = 0.5 * BASE_VIEW_HEIGHT / self.zoom;
        let half_w = half_h * (w / h);
        let (sx, sy, sh) = (1.0 / half_w, ISO_GROUND / half_h, ISO_HEIGHT / half_h);
        let range = FAR - NEAR;
        let (dy, dh, dc) = (ISO_HEIGHT / range, -ISO_GROUND / range, -NEAR / range);
        // Column-major: each column is an input axis's contribution to
        // (clip.x, clip.y, clip.z, clip.w). The x/y rows match the M3 camera; the
        // clip.z row adds view-depth, which does not depend on pan or zoom.
        Mat4::from_cols(
            Vec4::new(sx, 0.0, 0.0, 0.0),
            Vec4::new(0.0, sy, dy, 0.0),
            Vec4::new(0.0, sh, dh, 0.0),
            Vec4::new(-sx * self.center.x, -sy * self.center.y, dc, 1.0),
        )
    }
}
