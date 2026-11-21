//! Shared helpers for the math tests: short vector aliases and approximate
//! comparisons for `f32` results.

use std::hash::{DefaultHasher, Hash, Hasher};

use isomancy_core::math::{HexSpace2D, HexSpace3D, Homogeneous, Matrix, OrthSpace, Space, Vector};

/// Orthonormal 2D vector.
pub type O2 = Vector<OrthSpace<2>, 2>;
/// Orthonormal 3D vector.
pub type O3 = Vector<OrthSpace<3>, 3>;
/// Axial hex vector `(q, r)`.
pub type H2 = Vector<HexSpace2D, 2>;
/// Axial hex vector with height `(q, r, h)`.
pub type H3 = Vector<HexSpace3D, 3>;

/// 2D geometry in homogeneous coordinates `(x, y, w)`, orthonormal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane;
impl Space<3> for Plane {}
impl Homogeneous<3> for Plane {}

/// Homogeneous 2D vector `(x, y, w)`.
pub type P3 = Vector<Plane, 3>;

/// A matrix written **row by row**, as in a textbook.
///
/// [`Matrix::new`] takes columns (the storage is column-major); this helper
/// keeps the math tests readable. `rows([[1, 2], [3, 4]])` has the first row
/// `(1, 2)`.
pub const fn rows<const M: usize, const N: usize>(rows: [[f32; N]; M]) -> Matrix<M, N> {
    Matrix::new(rows).transpose()
}

/// Absolute tolerance for `f32` comparisons, a few ULP at magnitude ~10.
pub const EPS: f32 = 1e-5;

/// Whether `a` and `b` agree within [`EPS`].
pub fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

/// Assert two equally long sequences of `f32` (vectors, matrices) agree
/// entry by entry within [`EPS`].
#[track_caller]
pub fn assert_close<A, B>(actual: A, expected: B)
where
    A: IntoIterator<Item = f32>,
    B: IntoIterator<Item = f32>,
{
    let actual: Vec<f32> = actual.into_iter().collect();
    let expected: Vec<f32> = expected.into_iter().collect();
    assert_eq!(actual.len(), expected.len(), "length mismatch");
    let close = actual.iter().zip(&expected).all(|(&a, &e)| approx(a, e));
    assert!(close, "\n  actual: {actual:?}\nexpected: {expected:?}");
}

/// The hash of `value` under the (deterministic) default hasher.
pub fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}
