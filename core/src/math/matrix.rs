//! [`Matrix`]: a plain `M × N` matrix of `f32`, stored column-major.

use core::slice;
use std::{
    array,
    hash::Hash,
    iter::{self, zip},
    ops::{Index, IndexMut},
};

use bytemuck::{Pod, Zeroable};
use delegate::delegate;
use num_traits::{ConstOne, ConstZero, One, Zero};

use crate::math::{Space, Vector};

use super::op;

/// An `M × N` matrix of `f32` (`M` rows, `N` columns), stored column-major:
/// an array of `N` columns of `M` entries each, so `m[c][r]` is the entry in
/// row `r` of column `c`. This is the layout `wgpu`/WGSL expect, and it lets
/// a column be read straight out as a [`Vector`].
///
/// Array literals are therefore read **column by column**:
/// `Matrix::new([[1.0, 2.0], [3.0, 4.0]])` has the first row `(1, 3)`.
///
/// Unlike [`Vector`], a matrix carries no [`Space`]; wrap it in a
/// [`Transform`](super::Transform) to map vectors between spaces. The
/// arithmetic operators act element-wise; the matrix product is
/// [`Dot::dot`](super::Dot::dot).
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(transparent)]
pub struct Matrix<const M: usize, const N: usize>([[f32; M]; N]);

// Implementation

impl<const M: usize> Matrix<M, M> {
    /// The determinant, by Gaussian elimination with partial pivoting.
    ///
    /// Only defined for square matrices.
    #[must_use]
    pub const fn det(&self) -> f32 {
        let mut lhs = self.0;
        op::gauss::<M, 0, false>(&mut lhs, &mut [[0.0; M]; 0], 0.0)
    }

    /// The inverse, by Gauss–Jordan elimination with partial pivoting; `None`
    /// if the matrix is singular.
    ///
    /// A matrix counts as singular when a pivot falls within a few `f32`
    /// rounding steps of zero, relative to the largest entry. The cutoff scales
    /// with the matrix, so a uniformly tiny or huge but well-conditioned matrix
    /// is still invertible, while one that is singular apart from rounding
    /// noise (e.g. `[[0.1, 0.2], [0.3, 0.6]]`) yields `None`.
    ///
    /// Only defined for square matrices.
    #[must_use]
    pub const fn inverse(&self) -> Option<Self> {
        let mut lhs = self.0;
        let mut rhs = op::identity::<M, M>();
        let scale = 4.0 * f32::EPSILON;
        let max = op::const_abs_max(&lhs);
        let tol = scale * max;
        if op::gauss::<M, M, true>(&mut lhs, &mut rhs, tol) == 0.0 {
            None
        } else {
            Some(Self(rhs))
        }
    }
}

impl<const M: usize, const N: usize> Matrix<M, N> {
    /// The identity: `1.0` on the main diagonal, `0.0` elsewhere. For a
    /// non-square matrix the diagonal stops at the shorter side.
    pub const IDENTITY: Self = Self(op::identity());

    /// A matrix from its columns: `arr[c]` is column `c`.
    #[must_use]
    pub const fn new(arr: [[f32; M]; N]) -> Self {
        Self(arr)
    }

    /// The transpose: rows become columns.
    #[must_use]
    pub const fn transpose(&self) -> Matrix<N, M> {
        Matrix::<N, M>(op::transpose(&self.0))
    }

    /// The Gram matrix `Aᵀ·A`: entry `(i, j)` is the dot product of columns
    /// `i` and `j`.
    #[must_use]
    pub const fn gram(&self) -> Matrix<N, N> {
        Matrix(op::gram(&self.0))
    }

    /// The columns as vectors of space `S`.
    #[must_use]
    pub const fn to_vectors<S: Space<M>>(&self) -> [Vector<S, M>; N] {
        let mut vecs = [Vector::ZERO; N];
        let mut i = 0;
        while i < N {
            *vecs[i].const_ref_mut() = self.0[i];
            i += 1;
        }
        vecs
    }

    /// A matrix whose columns are `vecs`, dropping their space tag.
    #[must_use]
    pub const fn from_vectors<S: Space<M>>(vecs: [Vector<S, M>; N]) -> Self {
        let mut mat = [[0.0; M]; N];
        let mut i = 0;
        while i < N {
            mat[i] = *vecs[i].const_ref();
            i += 1;
        }
        Self(mat)
    }

    /// The homogeneous matrix of the affine map `x ↦ a·x + t`: `a` in the
    /// top-left `P × Q` block, `t` as the last column, and `(0, …, 0, 1)` as
    /// the bottom row.
    ///
    /// Applied to a homogeneous point (`w = 1`) it transforms and translates;
    /// a direction (`w = 0`) only gets `a`. See [`Homogeneous`](super::Homogeneous).
    ///
    /// # Panics
    ///
    /// Fails to compile unless the result is one larger than `a` in both
    /// dimensions (`M = P + 1`, `N = Q + 1`).
    #[must_use]
    pub const fn homogeneous<S: Space<P>, const P: usize, const Q: usize>(
        a: &Matrix<P, Q>,
        t: &Vector<S, P>,
    ) -> Self {
        const {
            assert!(P + 1 == M);
            assert!(Q + 1 == N);
        };
        let v = t.const_ref();
        let mut mat = Self::ZERO;
        mat.0[Q][P] = 1.0;
        let mut j = 0;
        while j < P {
            let mut i = 0;
            while i < Q {
                mat.0[i][j] = a.0[i][j];
                i += 1;
            }
            mat.0[i][j] = v[j];
            j += 1;
        }
        mat
    }

    /// The columns as an array reference, usable in `const` contexts (where
    /// [`AsRef`] is not available).
    #[must_use]
    pub const fn const_ref(&self) -> &[[f32; M]; N] {
        &self.0
    }

    /// The columns as a mutable array reference, usable in `const` contexts.
    #[must_use]
    pub const fn const_ref_mut(&mut self) -> &mut [[f32; M]; N] {
        &mut self.0
    }

    delegate! {
        to self.0.as_flattened() {
            /// An iterator over all entries, column by column.
            pub fn iter(&self) -> slice::Iter<'_, f32>;
        }
        to self.0.as_flattened_mut() {
            /// A mutable iterator over all entries, column by column.
            pub fn iter_mut(&mut self) -> slice::IterMut<'_, f32>;
        }
    }
}

// AsRef

impl<const M: usize, const N: usize> AsRef<[[f32; M]; N]> for Matrix<M, N> {
    fn as_ref(&self) -> &[[f32; M]; N] {
        self.const_ref()
    }
}

// From

/// Fills the entries column by column. A short iterator leaves the remaining entries
/// at `0.0`; extra items are ignored.
impl<const M: usize, const N: usize> FromIterator<f32> for Matrix<M, N> {
    fn from_iter<T: IntoIterator<Item = f32>>(iter: T) -> Self {
        let mut mat = Self::ZERO;
        for (i, m) in zip(iter, mat.iter_mut()) {
            *m = i;
        }
        mat
    }
}

/// Fills the columns in order. A short iterator leaves the remaining columns
/// at `0.0`; extra columns are ignored.
impl<const M: usize, const N: usize> FromIterator<[f32; M]> for Matrix<M, N> {
    fn from_iter<T: IntoIterator<Item = [f32; M]>>(iter: T) -> Self {
        let mut mat = [[0.0; M]; N];
        for (i, m) in zip(iter, &mut mat) {
            *m = i;
        }
        Self(mat)
    }
}

/// From the columns, like [`Matrix::new`].
impl<const M: usize, const N: usize> From<[[f32; M]; N]> for Matrix<M, N> {
    fn from(value: [[f32; M]; N]) -> Self {
        Matrix(value)
    }
}

impl<const M: usize, const N: usize> From<&[[f32; M]; N]> for Matrix<M, N> {
    fn from(value: &[[f32; M]; N]) -> Self {
        Matrix::from(*value)
    }
}

impl<const M: usize, const N: usize> From<Matrix<M, N>> for [[f32; M]; N] {
    fn from(value: Matrix<M, N>) -> Self {
        value.0
    }
}

impl<const M: usize, const N: usize> From<&Matrix<M, N>> for [[f32; M]; N] {
    fn from(value: &Matrix<M, N>) -> Self {
        value.0
    }
}

// Iterator

/// Yields all entries, column by column.
impl<const M: usize, const N: usize> IntoIterator for &Matrix<M, N> {
    type Item = f32;
    type IntoIter = iter::Flatten<array::IntoIter<[f32; M], N>>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().flatten()
    }
}

/// Yields all entries, column by column.
impl<const M: usize, const N: usize> IntoIterator for Matrix<M, N> {
    type Item = f32;
    type IntoIter = iter::Flatten<array::IntoIter<[f32; M], N>>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().flatten()
    }
}

// Default, Zero and One

/// The zero matrix.
impl<const M: usize, const N: usize> Default for Matrix<M, N> {
    fn default() -> Self {
        Self::ZERO
    }
}

/// All entries `1.0`.
impl<const M: usize, const N: usize> ConstOne for Matrix<M, N> {
    const ONE: Self = Matrix::new([[1.0; M]; N]);
}

impl<const M: usize, const N: usize> One for Matrix<M, N> {
    fn one() -> Self {
        Self::ONE
    }
    fn is_one(&self) -> bool {
        *self == Self::ONE
    }
}

/// All entries `0.0`.
impl<const M: usize, const N: usize> ConstZero for Matrix<M, N> {
    const ZERO: Self = Self::new([[0.0; M]; N]);
}

impl<const M: usize, const N: usize> Zero for Matrix<M, N> {
    fn zero() -> Self {
        Self::ZERO
    }
    fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }
}

// Index

/// Column `index`, as an array of its `M` entries.
///
/// # Panics
///
/// Panics if `index >= N`.
impl<const M: usize, const N: usize> Index<usize> for Matrix<M, N> {
    type Output = [f32; M];
    fn index(&self, index: usize) -> &Self::Output {
        &self.0[index]
    }
}

/// Column `index`, mutably.
///
/// # Panics
///
/// Panics if `index >= N`.
impl<const M: usize, const N: usize> IndexMut<usize> for Matrix<M, N> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.0[index]
    }
}

// Hash

/// Consistent with [`PartialEq`]: equal matrices hash equally.
impl<const M: usize, const N: usize> Hash for Matrix<M, N> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for &val in self.iter() {
            op::normalize_f32(val).hash(state);
        }
    }
}

// Eq + PartialEq

/// Exact entry-wise equality, with two exceptions that make it a true
/// equivalence (and so [`Eq`]): `0.0 == -0.0`, and `NaN` equals `NaN`.
impl<const M: usize, const N: usize> PartialEq for Matrix<M, N> {
    fn eq(&self, other: &Self) -> bool {
        self.iter()
            .zip(other.iter())
            .all(|(&a, &b)| op::normalize_f32(a) == op::normalize_f32(b))
    }
}

impl<const M: usize, const N: usize> Eq for Matrix<M, N> {}
