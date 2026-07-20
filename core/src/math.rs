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

use core::panic;
pub use glam::{Vec2, Vec3};
use num_traits::{AsPrimitive, Float};
use std::ops::{Add, AddAssign, Mul, MulAssign, Sub};

const SQRT_3: f32 = 1.732_050_8_f32;
const FRAC_1_SQRT_3: f32 = 0.577_350_26_f32;
const FRAC_2_SQRT_3: f32 = 1.154_700_5_f32;

/// The six unit steps to a hex's neighbors, in counter-clockwise order
/// starting from "east" (`+q`).
///
/// For the 120° axial basis these are `±(1, 0)`, `(0, ±1)` and `±(1, 1)` — the
/// six coordinates exactly one lattice step away. Indexed by [`IHex::neighbor`];
/// the order is fixed so callers can rely on it (e.g. for rotation).
const DIRECTIONS: [IHex; 6] = [
    IHex::new(1, 0, 0),
    IHex::new(1, 1, 0),
    IHex::new(0, 1, 0),
    IHex::new(-1, 0, 0),
    IHex::new(-1, -1, 0),
    IHex::new(0, -1, 0),
];

pub trait Dot<Rhs = Self> {
    type Output;
    fn dot(self, rhs: Rhs) -> Self::Output;
}

pub trait Cross<Rhs = Self> {
    type Output;
    fn cross(self, rhs: Rhs) -> Self::Output;
}

fn dot_product<T, Out>(a: [T; 3], b: [T; 3], g: [[f32; 3]; 3]) -> Out
where
    Out: Float,
    Out: 'static,
    Out: AddAssign<Out>,
    T: Copy,
    T: Mul<f32, Output = Out>,
    T: Mul<Out, Output = Out>,
    f32: Into<Out>,
{
    let mut gb = [Out::zero(); 3];

    for i in 0..3 {
        let mut sum = Out::zero();
        for j in 0..3 {
            sum += b[j] * g[i][j];
        }
        gb[i] = sum;
    }

    let mut result = Out::zero();
    for i in 0..3 {
        result += a[i] * gb[i];
    }

    result
}

const fn get_matrix_minor(m: [[f32; 3]; 3], skip: (usize, usize)) -> [[f32; 2]; 2] {
    let mut minor = [[0.0; 2]; 2];
    let mut i: usize = 0; // destination row
    let mut r: usize = 0; // source row
    while r < 3 {
        if r == skip.0 {
            r += 1;
            continue;
        }
        let mut j: usize = 0; // destination column
        let mut c: usize = 0; // source column
        while c < 3 {
            if c == skip.1 {
                c += 1;
                continue;
            }
            minor[i][j] = m[r][c];
            j += 1;
            c += 1;
        }
        i += 1;
        r += 1;
    }
    minor
}

/// Compile-time square root via Newton–Raphson — `f32::sqrt` is not `const`.
///
/// Non-negative input only; a negative argument is a compile error (a Gram
/// matrix has a positive determinant, so this never trips for a real metric).
const fn const_sqrt(x: f32) -> f32 {
    assert!(x >= 0.0, "const_sqrt of a negative value");
    if x == 0.0 {
        return 0.0;
    }
    // Quadratic convergence reaches full f32 precision in a handful of steps;
    // the iteration cap only guards against a last-ULP two-cycle.
    let mut guess = x;
    let mut i = 0;
    while i < 64 {
        let next = 0.5 * (guess + x / guess);
        if next == guess {
            break;
        }
        guess = next;
        i += 1;
    }
    guess
}

const fn calc_determinant(m: [[f32; 2]; 2]) -> f32 {
    m[0][0] * m[1][1] - m[0][1] * m[1][0]
}

const fn get_determinant(m: [[f32; 3]; 3]) -> f32 {
    let mut determinant = 0.0;
    let mut c: usize = 0;
    while c < 3 {
        let minor = get_matrix_minor(m, (0, c));
        let sign = if c.is_multiple_of(2) { 1.0 } else { -1.0 };
        determinant += sign * m[0][c] * calc_determinant(minor);
        c += 1;
    }
    determinant
}

const fn scaled_inverse(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let det = get_determinant(m);
    if det.abs() < 1e-9 {
        panic!("Singular Matrix.");
    }

    let frac_1_sqrt_det = 1.0 / const_sqrt(det);
    let mut inverse = [[0.0; 3]; 3];

    let mut r: usize = 0;
    while r < 3 {
        let mut c: usize = 0;
        while c < 3 {
            let minor = get_matrix_minor(m, (r, c));
            let sign = if (r + c).is_multiple_of(2) { 1.0 } else { -1.0 };
            let cofactor = sign * calc_determinant(minor);

            inverse[r][c] = frac_1_sqrt_det * cofactor;
            c += 1;
        }
        r += 1;
    }
    inverse
}

fn orthogonal_base_cross_multiply<T, Out>(a: [T; 3], b: [T; 3]) -> [Out; 3]
where
    T: Copy,
    T: Mul<T, Output = Out>,
    Out: Float,
    Out: Sub<Output = Out>,
{
    let mut result = [Out::zero(); 3];
    for (i, res) in result.iter_mut().enumerate() {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        *res = a[j] * b[k] - a[k] * b[j];
    }
    result
}

fn cross_product<T, Out>(a: [T; 3], b: [T; 3], m: [[f32; 3]; 3]) -> [Out; 3]
where
    T: Copy,
    T: Mul<T, Output = Out>,
    Out: Float,
    Out: Sub<Output = Out>,
    Out: AddAssign<f32>,
    Out: AddAssign<Out>,
    Out: MulAssign<f32>,
    Out: Mul<f32, Output = Out>,
    f32: Mul<Out, Output = Out>,
{
    let mut result = [Out::zero(); 3];
    let product = orthogonal_base_cross_multiply::<T, Out>(a, b);
    for (i, res) in result.iter_mut().enumerate() {
        for j in 0..3 {
            *res += product[j] * m[i][j];
        }
    }
    result
}

pub trait GramMatrix {
    const METRIC_TENSOR: [[f32; 3]; 3];
    const CROSS_TRANSFORM: [[f32; 3]; 3] = scaled_inverse(Self::METRIC_TENSOR);

    type DotOutput;
    fn dot_prod<T>(a: [T; 3], b: [T; 3]) -> Self::DotOutput
    where
        T: Copy,
        T: Mul<f32, Output = Self::DotOutput>,
        T: Mul<Self::DotOutput, Output = Self::DotOutput>,
        Self::DotOutput: Float,
        Self::DotOutput: 'static,
        Self::DotOutput: AddAssign<Self::DotOutput>,
        f32: Into<Self::DotOutput>,
    {
        dot_product::<T, Self::DotOutput>(a, b, Self::METRIC_TENSOR)
    }

    type CrossOutput;
    fn cross_prod<T>(a: [T; 3], b: [T; 3]) -> [Self::CrossOutput; 3]
    where
        T: Copy,
        T: Mul<T, Output = Self::CrossOutput>,
        Self::CrossOutput: Float,
        Self::CrossOutput: Sub<Output = Self::CrossOutput>,
        Self::CrossOutput: AddAssign<f32>,
        Self::CrossOutput: AddAssign<Self::CrossOutput>,
        Self::CrossOutput: MulAssign<f32>,
        Self::CrossOutput: Mul<f32, Output = Self::CrossOutput>,
        f32: Mul<Self::CrossOutput, Output = Self::CrossOutput>,
    {
        cross_product(a, b, Self::CROSS_TRANSFORM)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HexVec<T>([T; 3]);
pub type IHex = HexVec<i32>;
pub type FHex = HexVec<f32>;

impl<T> HexVec<T> {
    /// Creates a hex coordinate: axial `q` / `r` (120° apart) plus height `h`.
    pub const fn new(q: T, r: T, h: T) -> Self {
        Self([q, r, h])
    }
}

impl<T> GramMatrix for HexVec<T> {
    const METRIC_TENSOR: [[f32; 3]; 3] = [[1.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 1.0]];
    type DotOutput = f32;
    type CrossOutput = f32;
}

impl<T: Copy> HexVec<T> {
    pub fn q(self) -> T {
        self.0[0]
    }

    pub fn r(self) -> T {
        self.0[1]
    }

    pub fn h(self) -> T {
        self.0[2]
    }
}

impl<T> HexVec<T>
where
    T: Copy,
    T: Sub<Output = T>,
    T: AsPrimitive<f32>,
{
    /// Euclidean distance to `other` in the skewed 120° axial metric
    /// (`√(dq² + dr² + dh² − dq·dr)`), as a continuous `f32` — **not** the integer
    /// hex-step count.
    pub fn distance(self, other: HexVec<T>) -> f32 {
        let d = self - other;
        let a: f32 = d.q().as_();
        let b: f32 = d.r().as_();
        let c: f32 = d.h().as_();
        let a2: f32 = a * a;
        let b2: f32 = b * b;
        let c2: f32 = c * c;
        let ab: f32 = a * b;

        (a2 + b2 + c2 - ab).sqrt()
    }
    /// Projects this hex to a Cartesian point in **grid space** (hex origin at
    /// the Cartesian origin), scaled per-axis by `scale` (the tile size).
    ///
    /// Pure lattice projection: no rotation, no translation. Compose a camera
    /// transform (e.g. a `glam` affine) on top in `renderer` to pan (choose
    /// where `(0, 0)` lands), rotate for the isometric tilt, or zoom — keeping
    /// that out of here leaves core math free of view state.
    pub fn to_vec2(self, scale: Vec2) -> Vec2 {
        let q: f32 = self.q().as_();
        let r: f32 = self.r().as_();
        Vec2::new(scale.x * (q - 0.5 * r), scale.y * SQRT_3 * 0.5 * r)
    }
    /// Like [`HexVec::to_vec2`], with the height axis `h` mapped to `z`.
    pub fn to_vec3(self, scale: Vec3) -> Vec3 {
        let q: f32 = self.q().as_();
        let r: f32 = self.r().as_();
        let h: f32 = self.h().as_();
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
        HexVec::new(self.q() + rhs.q(), self.r() + rhs.r(), self.h() + rhs.h())
    }
}

impl<T: Copy + Sub<Output = T>> Sub for HexVec<T> {
    type Output = HexVec<T>;
    fn sub(self, rhs: HexVec<T>) -> HexVec<T> {
        HexVec::new(self.q() - rhs.q(), self.r() - rhs.r(), self.h() - rhs.h())
    }
}

impl<T: Copy + Mul<Output = T>> Mul<T> for HexVec<T> {
    type Output = HexVec<T>;
    /// Multiplication by a scalar.
    fn mul(self, k: T) -> HexVec<T> {
        HexVec::new(self.q() * k, self.r() * k, self.h() * k)
    }
}

impl<T: Copy + Mul<Output = T>> Mul<HexVec<T>> for HexVec<T> {
    type Output = HexVec<T>;
    /// Raw elementwise multiplication.
    fn mul(self, rhs: HexVec<T>) -> HexVec<T> {
        HexVec::new(self.q() * rhs.q(), self.r() * rhs.r(), self.h() * rhs.h())
    }
}

impl<T> Dot<HexVec<T>> for HexVec<T>
where
    T: Copy,
    T: Mul<f32, Output = f32>,
{
    type Output = f32;
    fn dot(self, rhs: HexVec<T>) -> f32 {
        HexVec::<T>::dot_prod(self.0, rhs.0)
    }
}

impl<T> Cross<HexVec<T>> for HexVec<T>
where
    T: Copy,
    T: Mul<T, Output = f32>,
    T: Mul<f32, Output = f32>,
{
    type Output = HexVec<f32>;
    fn cross(self, rhs: HexVec<T>) -> HexVec<f32> {
        HexVec(HexVec::<T>::cross_prod(self.0, rhs.0))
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
        FHex::new(self.q() as f32, self.r() as f32, self.h() as f32)
    }
}

impl FHex {
    pub fn to_ihex(self) -> IHex {
        round(self.q(), self.r(), self.h())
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
