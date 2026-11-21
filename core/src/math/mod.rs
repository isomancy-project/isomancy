//! Math - space-tagged vectors, matrices and transforms for a hex-grid world.
//!
//! The engine works in more than one coordinate system: the 120° axial hex
//! grid, a plain orthonormal world, the screen and the GPU clip space. Mixing
//! them up is the classic source of "the sprite is in the wrong place" bugs, so
//! every [`Vector`] carries its [`Space`] in its type. Adding a hex vector to a
//! screen vector does not compile; moving between spaces needs an explicit
//! [`Transform`].
//!
//! - [`Space`] describes a coordinate system by its basis. Its Gram matrix (the
//!   metric) is derived at compile time, so [`Dot`], [`Vector::length`] and
//!   [`Vector::cross`] measure true lengths and angles even on the skewed hex
//!   basis.
//! - [`Vector`] is a column vector of `f32` in one space.
//! - [`Matrix`] is a plain, untagged `M × N` matrix of `f32`.
//! - [`Transform`] is a matrix that maps vectors from one space to another.
//! - [`Rotation2D`] and [`Rotation3D`] turn vectors about the origin by a true
//!   angle, also in skewed spaces, and convert to a [`Transform`].
//! - [`Homogeneous`] marks a space whose last axis is `w`, so points
//!   ([`Vector::point`]) and directions ([`Vector::direction`]) can be told
//!   apart and [`Matrix::homogeneous`] can translate.
//!
//! The arithmetic operators (`+ - * /`, with a scalar on either side) act
//! **element-wise** on both vectors and matrices. The linear-algebra products
//! (matrix product, inner product) are spelled [`Dot::dot`]; the cross product
//! is [`Vector::cross`].
//!
//! ```
//! use isomancy_core::math::{Dot, HexSpace2D, Vector};
//!
//! // The two hex axes are unit length and 120° apart.
//! let q = Vector::<HexSpace2D, 2>::new(1.0, 0.0);
//! let r = Vector::<HexSpace2D, 2>::new(0.0, 1.0);
//! assert!((q.dot(&r) - (-0.5)).abs() < 1e-6);
//! // q + r is the third hex direction, also one unit long.
//! assert!(((q + r).length() - 1.0).abs() < 1e-6);
//! ```

mod cross;
mod dot;
mod matrix;
mod operations;
mod rotation;
mod space;
mod transform;
mod vector;

mod add;
mod div;
mod inv;
mod mul;
mod neg;
mod sub;

use operations as op;

pub use dot::Dot;
pub use matrix::Matrix;
pub use op::const_sqrt;
pub use rotation::{Rotation2D, Rotation3D};
pub use space::{HexSpace2D, HexSpace3D, HexSpaceFull, Homogeneous, OrthSpace, Space};
pub use transform::Transform;
pub use vector::Vector;

pub use num_traits::{ConstOne, ConstZero, Inv, One, Zero};

/// Mathematical constants as `f32`.
///
/// Re-exports everything `core::f32::consts` already offers on stable Rust,
/// and adds the roots the hex and isometric math needs (`√3`, `√(2/3)`, ...)
/// plus a few that `std` only provides behind unstable features.
pub mod consts {
    pub use core::f32::consts::{
        E, EULER_GAMMA, FRAC_1_PI, FRAC_1_SQRT_2, FRAC_2_PI, FRAC_2_SQRT_PI, FRAC_PI_2, FRAC_PI_3,
        FRAC_PI_4, FRAC_PI_6, FRAC_PI_8, GOLDEN_RATIO, LN_10, LN_2, LOG10_2, LOG10_E, LOG2_10,
        LOG2_E, PI, SQRT_2, TAU,
    };

    /// 1/√π
    pub const FRAC_1_SQRT_PI: f32 = 0.564189583547756286948079451560772586_f32;
    /// 1/√(2π)
    #[doc(alias = "FRAC_1_SQRT_TAU")]
    pub const FRAC_1_SQRT_2PI: f32 = 0.398942280401432677939946059934381868_f32;

    /// √3 - twice the height of a unit hex triangle.
    pub const SQRT_3: f32 = 1.732050807568877293527446341505872367_f32;
    /// √(2/3) = cos(35.264°) - the on-screen rise per unit height in a true
    /// isometric view.
    pub const SQRT_FRAC_2_3: f32 = 0.8164965809277260327324280249019638_f32;
    /// 1/√3 = sin(35.264°) - the ground foreshortening of a true isometric
    /// view.
    pub const FRAC_1_SQRT_3: f32 = 0.577350269189625764509148780501957456_f32;
    /// 2/√3
    pub const FRAC_2_SQRT_3: f32 = 1.154700538379251529018297561003915_f32;

    /// √5
    pub const SQRT_5: f32 = 2.23606797749978969640917366873127623_f32;
    /// √(2/5)
    pub const SQRT_FRAC_2_5: f32 = 0.632455532033675866399778708886543707_f32;
    /// √(3/5)
    pub const SQRT_FRAC_3_5: f32 = 0.7745966692414833770358530799564799_f32;
    /// 1/√5
    pub const FRAC_1_SQRT_5: f32 = 0.44721359549995793928183473374625524_f32;
    /// 2/√5
    pub const FRAC_2_SQRT_5: f32 = 0.894427190999915878563669467492510431_f32;
}
