//! Coordinate spaces: the type-level tags that keep vectors from different
//! coordinate systems apart.

use super::{consts::SQRT_3, op, Matrix};

/// An `M`-dimensional coordinate system, described by its basis.
///
/// A space is a zero-sized marker type; it only exists at the type level, so
/// tagging a [`Vector`](super::Vector) with it costs nothing at runtime.
///
/// Implementors override only [`BASIS`](Space::BASIS); the metric and
/// whether the basis is orthonormal follow from it.
pub trait Space<const M: usize>: Copy + PartialEq {
    /// Whether [`BASIS`](Space::BASIS) is orthonormal, i.e. its Gram matrix is
    /// the identity up to `f32` rounding.
    ///
    /// When `true`, dot and cross products skip the metric and use the plain
    /// Euclidean formulas. Derived at compile time from
    /// [`GRAM_MATRIX`](Space::GRAM_MATRIX), so rotated orthonormal bases are
    /// recognized too; do not override.
    const IS_ORTHONORMAL: bool =
        op::const_matrix_eq(Self::GRAM_MATRIX.const_ref(), Self::IDENTITY.const_ref());

    /// The basis vectors, one per **column**, expressed in an orthonormal
    /// reference frame: since [`Matrix`] is column-major, each inner array of
    /// the literal is one basis vector. Defaults to the identity.
    const BASIS: Matrix<M, M> = Matrix::IDENTITY;

    /// The Gram matrix (metric tensor) `Bᵀ·B` of [`BASIS`](Space::BASIS).
    ///
    /// Entry `(i, j)` is the dot product of basis vectors `i` and `j`; it is
    /// what lets the inner product measure true lengths and angles in a skewed
    /// basis. Derived at compile time; do not override.
    const GRAM_MATRIX: Matrix<M, M> = Self::BASIS.gram();

    /// The `M × M` identity matrix, the metric an orthonormal basis has.
    /// Do not override.
    const IDENTITY: Matrix<M, M> = Matrix::<M, M>::IDENTITY;
}

/// A space in homogeneous coordinates: its last axis is `w`, not a direction.
///
/// An `M`-dimensional homogeneous space describes `M - 1`-dimensional
/// geometry. Points carry `w = 1` and directions `w = 0`, so one `M × M`
/// matrix built with [`Matrix::homogeneous`] can both transform and translate:
/// the translation moves points and leaves directions alone. Build such
/// vectors with [`Vector::point`](super::Vector::point) and
/// [`Vector::direction`](super::Vector::direction).
///
/// A plain marker; implement it on a [`Space`] whose last basis vector is the
/// homogeneous axis.
pub trait Homogeneous<const M: usize>: Space<M> {}

/// The 2D axial hex grid: two unit axes `q` and `r`, 120° apart.
///
/// `q` points along the reference x axis, `r` at 120° from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HexSpace2D;
impl Space<2> for HexSpace2D {
    const BASIS: Matrix<2, 2> = Matrix::new([[1.0, 0.0], [-0.5, SQRT_3 / 2.0]]);
}

/// The hex grid plus height: the axes `q` and `r` of [`HexSpace2D`] and a unit
/// height axis `h` orthogonal to both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HexSpace3D;
impl Space<3> for HexSpace3D {
    const BASIS: Matrix<3, 3> =
        Matrix::new([[1.0, 0.0, 0.0], [-0.5, SQRT_3 / 2.0, 0.0], [0.0, 0.0, 1.0]]);
}

/// [`HexSpace3D`] in homogeneous coordinates: `(q, r, h, w)`, where `w` is the
/// homogeneous component that lets a 4 × 4 transform translate (see
/// [`Homogeneous`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HexSpaceFull;
impl Space<4> for HexSpaceFull {
    const BASIS: Matrix<4, 4> = Matrix::new([
        [1.0, 0.0, 0.0, 0.0],
        [-0.5, SQRT_3 / 2.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
}
impl Homogeneous<4> for HexSpaceFull {}

/// The plain `N`-dimensional orthonormal (Cartesian) space; its basis is the
/// identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct OrthSpace<const N: usize>;
impl<const N: usize> Space<N> for OrthSpace<N> {}
