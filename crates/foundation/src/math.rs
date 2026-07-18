//! 2D and hex-grid math for the engine core.
//!
//! Two coordinate worlds meet here:
//!
//! - **Screen space** — [`Vec2`] / [`Vec3`] (re-exported from [`glam`]), the
//!   Cartesian points the renderer draws.
//! - **Hex grid** — [`HexVec`], an axial `(q, r)` coordinate with the two axes
//!   at **120°**, plus a vertical `h` (height) axis for stacking / 2.5D. Two
//!   concrete flavours: [`IHex`] (`i32`, tiles and logic) and [`FHex`] (`f32`,
//!   continuous positions), converted with [`FHex::to_ihex`] / [`IHex::to_fhex`].
//!
//! [`HexVec::to_vec2`] / [`HexVec::to_vec3`] and [`FHex::from_vec2`] bridge the
//! two. They project the **lattice only** — hex origin to the Cartesian origin,
//! with no rotation or panning. Placing the grid on screen (where `(0, 0)`
//! lands, the isometric tilt, zoom) is the camera's job in `renderer`; core math
//! stays free of view state. See [`HexVec::to_vec2`].

use std::ops::{Add, Mul, Sub};
pub use glam::{Vec2, Vec3};
use num_traits::AsPrimitive;

const SQRT_3: f32 = 1.732050807568877293527446341505872367_f32;
const FRAC_1_SQRT_3: f32 = 0.57735025882720947265625_f32;
const FRAC_2_SQRT_3: f32 = 1.1547005176544189453125_f32;

/// The six unit steps to a hex's neighbors, in counter-clockwise order
/// starting from "east" (`+q`).
///
/// For the 120° axial basis these are `±(1, 0)`, `(0, ±1)` and `±(1, 1)` — the
/// six coordinates exactly one lattice step away. Indexed by [`IHex::neighbor`];
/// the order is fixed so callers can rely on it (e.g. for rotation).
const DIRECTIONS: [IHex; 6] = [
    IHex {q:  1, r:  0, h: 0},
    IHex {q:  1, r:  1, h: 0},
    IHex {q:  0, r:  1, h: 0},
    IHex {q: -1, r:  0, h: 0},
    IHex {q: -1, r: -1, h: 0},
    IHex {q:  0, r: -1, h: 0},
];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct HexVec<T> {
    q: T,
    r: T,
    h: T,
}
pub type IHex = HexVec<i32>;
pub type FHex = HexVec<f32>;

impl<T> HexVec<T> {
    /// Creates a hex coordinate: axial `q` / `r` (120° apart) plus height `h`.
    pub const fn new(q: T, r: T, h: T) -> Self {
        Self {q, r, h}
    }
}

impl<T: Copy + Sub<Output = T> + AsPrimitive<f32>> HexVec<T> {
    /// Euclidean distance to `other` in the skewed 120° axial metric
    /// (`√(dq² + dr² − dq·dr)`), as a continuous `f32` — **not** the integer
    /// hex-step count. Ignores the height axis `h`.
    pub fn distance(self, other: HexVec<T>) -> f32 {
        let d = self - other;
        let q: f32 = d.q.as_();
        let r: f32 = d.r.as_();
        let h2: f32 = q * q;
        let k2: f32 = r * r;
        let hk: f32 = q * r;

        (h2 + k2 - hk).sqrt()
    }
    /// Projects this hex to a Cartesian point in **grid space** (hex origin at
    /// the Cartesian origin), scaled per-axis by `scale` (the tile size).
    ///
    /// Pure lattice projection: no rotation, no translation. Compose a camera
    /// transform (e.g. a `glam` affine) on top in `renderer` to pan (choose
    /// where `(0, 0)` lands), rotate for the isometric tilt, or zoom — keeping
    /// that out of here leaves core math free of view state.
    pub fn to_vec2(self, scale: Vec2) -> Vec2 {
        let q: f32 = self.q.as_();
        let r: f32 = self.r.as_();
        Vec2::new(
            scale.x * (q - 0.5 * r),
            scale.y * SQRT_3 * 0.5 * r,
        )
    }
    /// Like [`HexVec::to_vec2`], with the height axis `h` mapped to `z`.
    pub fn to_vec3(self, scale: Vec3) -> Vec3 {
        let q: f32 = self.q.as_();
        let r: f32 = self.r.as_();
        let h: f32 = self.h.as_();
        Vec3::new(
            scale.x * (q - 0.5 * r),
            scale.y * SQRT_3 * 0.5 * r,
            scale.z * h,
        )
    }
}

fn from_vec2(vec: Vec2, scale: Vec2) -> (f32, f32) {
    let u = vec.x / scale.x;
    let v = vec.y / scale.y;
    let q = u + FRAC_1_SQRT_3 * v;
    let r = FRAC_2_SQRT_3 * v;
    (q, r)
}

impl HexVec<i32> {
    pub fn from_vec2(vec: Vec2, scale: Vec2) -> HexVec<i32> {
        let (q, r) = from_vec2(vec, scale);
        round(q, r, 0.0)
    }
}

impl HexVec<f32> {
    pub fn from_vec2(vec: Vec2, scale: Vec2) -> HexVec<f32> {
        let (q, r) = from_vec2(vec, scale);
        HexVec::new(q, r, 0.0)
    }
}

impl<T: Copy + Add<Output = T>> Add for HexVec<T> {
    type Output = HexVec<T>;
    fn add(self, rhs: HexVec<T>) -> HexVec<T> {
        HexVec::new(self.q + rhs.q, self.r + rhs.r, self.h + rhs.h)
    }
}

impl<T: Copy + Sub<Output = T>> Sub for HexVec<T> {
    type Output = HexVec<T>;
    fn sub(self, rhs: HexVec<T>) -> HexVec<T> {
        HexVec::new(self.q - rhs.q, self.r - rhs.r, self.h - rhs.h)
    }
}

impl<T: Copy + Mul<Output = T>> Mul<T> for HexVec<T> {
    type Output = HexVec<T>;
    fn mul(self, k: T) -> HexVec<T> {
        HexVec::new(self.q * k, self.r * k, self.h * k)
    }
}

impl IHex {
    /// The adjacent hex in direction `dir` (taken modulo 6, so any index is
    /// valid). Directions run counter-clockwise; see `DIRECTIONS`.
    pub fn neighbor(self, dir: usize) -> Self {
        self + DIRECTIONS[dir % 6]
    }

    /// All six adjacent hexes, in direction order.
    pub fn neighbors(self) -> [IHex; 6] {
        DIRECTIONS.map(|d| self + d)
    }

    pub fn to_fhex(self) -> FHex {
        FHex::new(self.q as f32, self.r as f32, self.h as f32)
    }
}

impl FHex {
    pub fn to_ihex(self) -> IHex {
        round(self.q, self.r, self.h)
    }
}

fn round(q: f32, r: f32, h: f32) -> IHex {
    let s = -q - r;
    let mut rq = q.round();
    let mut rr = r.round();
    let rs = s.round();

    let dq = (rq - q).abs();
    let dr = (rr - r).abs();
    let ds = (rs - s).abs();

    // Re-derive whichever axis absorbed the largest rounding error, keeping
    // the sum at zero.
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }

    IHex::new(rq as i32, rr as i32, h.round() as i32)
}

/// Projects a hex to a screen-space point — thin wrapper over [`HexVec::to_vec2`].
///
/// `size` is the per-axis tile size. Like `to_vec2` this is the bare lattice
/// projection; apply camera rotation / panning / zoom on top in `renderer`.
/// Pair with [`screen_to_hex`].
pub fn hex_to_screen(hex: FHex, size: Vec2) -> Vec2 {
    hex.to_vec2(size)
}

/// Maps a screen-space point back to a fractional hex — wrapper over
/// [`FHex::from_vec2`].
///
/// `size` must match the one passed to [`hex_to_screen`]. Snap the result to a
/// tile with [`FHex::to_ihex`]. Assumes an un-rotated, un-panned point: undo any
/// camera transform before calling.
pub fn screen_to_hex(screen: Vec2, size: Vec2) -> FHex {
    FHex::from_vec2(screen, size)
}
