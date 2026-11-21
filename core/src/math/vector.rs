//! [`Vector`]: an `L`-component column vector tagged with its [`Space`].

use bytemuck::{Pod, Zeroable};
use delegate::delegate;
use std::{
    hash::Hash,
    iter::{zip, Sum},
    marker::PhantomData,
    ops::{Index, IndexMut},
    slice,
};

use super::{op, ConstOne, ConstZero, Dot, Homogeneous, Matrix, One, Space, Zero};

/// An `L`-component column vector of `f32`, tagged with the [`Space`] `S` its
/// components are expressed in.
///
/// The space tag is zero-sized: a `Vector<S, L>` has the same layout as
/// `[f32; L]`. Arithmetic operators act element-wise and only combine vectors
/// of the same space; see the [module docs](super) for the full picture.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(transparent)]
pub struct Vector<S, const L: usize>
where
    S: Space<L>,
{
    cells: [f32; L],
    _space: PhantomData<S>,
}

// Implementations

impl<S: Space<L>, const L: usize> Vector<S, L> {
    /// The squared length, measured with the metric of `S`; cheaper than
    /// [`length`](Vector::length) when only comparing lengths.
    #[inline]
    #[must_use]
    pub fn length_squared(&self) -> f32 {
        self.dot(self)
    }

    /// The length (Euclidean norm) of the vector, measured with the metric of
    /// `S`.
    ///
    /// In a skewed space such as [`HexSpace2D`](super::HexSpace2D) this is the
    /// true geometric length, not the root of the summed squared components:
    /// the hex vector `(1, 1)` has length 1.
    #[inline]
    #[must_use]
    pub fn length(&self) -> f32 {
        self.length_squared().sqrt()
    }

    /// The unit vector pointing the same way, i.e. `self / self.length()`.
    ///
    /// A zero vector has no direction; normalizing it yields `NaN` components.
    #[inline]
    #[must_use]
    pub fn normalize(&self) -> Self {
        *self / self.length()
    }

    /// The components as an array reference, usable in `const` contexts
    /// (where [`AsRef`] is not available).
    #[inline]
    #[must_use]
    pub const fn const_ref(&self) -> &[f32; L] {
        &self.cells
    }

    /// The components as a mutable array reference, usable in `const`
    /// contexts.
    #[inline]
    #[must_use]
    pub const fn const_ref_mut(&mut self) -> &mut [f32; L] {
        &mut self.cells
    }

    /// The vector as an `L × 1` column [`Matrix`], dropping the space tag.
    #[inline]
    #[must_use]
    pub const fn to_matrix(&self) -> Matrix<L, 1> {
        Matrix::new([self.cells; 1])
    }

    delegate! {
        to self.cells {
            /// An iterator over the components, in order.
            pub fn iter(&self) -> slice::Iter<'_, f32>;
        }
    }
}

impl<S: Space<2>> Vector<S, 2> {
    /// The unit vector along the x axis.
    pub const X: Self = Self::new(1.0, 0.0);

    /// The unit vector along the y axis.
    pub const Y: Self = Self::new(0.0, 1.0);

    /// The unit vector along the negative x axis.
    pub const NEG_X: Self = Self::new(-1.0, 0.0);

    /// The unit vector along the negative y axis.
    pub const NEG_Y: Self = Self::new(0.0, -1.0);

    /// A 2D vector with components `(x, y)`.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self {
            cells: [x, y],
            _space: PhantomData,
        }
    }

    /// The direction of the vector as a counter-clockwise angle in radians,
    /// in `[-π, π]`, from the reference x axis.
    ///
    /// The angle is measured in the orthonormal reference frame, so it is a
    /// true angle even in a skewed space: in [`HexSpace2D`](super::HexSpace2D)
    /// the `r` axis `(0, 1)` lies at `2π/3`, not `π/2`. This makes it the
    /// inverse of [`Rotation2D`](super::Rotation2D): turning a vector along
    /// the reference x axis by `v.to_angle()` points it along `v`. The length
    /// of `v` does not matter; the zero vector yields `0.0`.
    #[must_use]
    pub fn to_angle(&self) -> f32 {
        let [x, y] = S::BASIS.dot(&self.to_matrix())[0];
        y.atan2(x)
    }

    /// The first component.
    #[inline]
    #[must_use]
    pub const fn x(&self) -> f32 {
        self.cells[0]
    }

    /// The second component.
    #[inline]
    #[must_use]
    pub const fn y(&self) -> f32 {
        self.cells[1]
    }
}

impl<S: Space<3>> Vector<S, 3> {
    /// The unit vector along the x axis.
    pub const X: Self = Self::new(1.0, 0.0, 0.0);

    /// The unit vector along the y axis.
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);

    /// The unit vector along the z axis.
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    /// The unit vector along the negative x axis.
    pub const NEG_X: Self = Self::new(-1.0, 0.0, 0.0);

    /// The unit vector along the negative y axis.
    pub const NEG_Y: Self = Self::new(0.0, -1.0, 0.0);

    /// The unit vector along the negative z axis.
    pub const NEG_Z: Self = Self::new(0.0, 0.0, -1.0);

    /// A 3D vector with components `(x, y, z)`.
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self {
            cells: [x, y, z],
            _space: PhantomData,
        }
    }

    /// The first component.
    #[inline]
    #[must_use]
    pub const fn x(&self) -> f32 {
        self.cells[0]
    }

    /// The second component.
    #[inline]
    #[must_use]
    pub const fn y(&self) -> f32 {
        self.cells[1]
    }

    /// The third component.
    #[inline]
    #[must_use]
    pub const fn z(&self) -> f32 {
        self.cells[2]
    }

    /// The unsigned angle between `self` and `other` in radians, in `[0, π]`,
    /// measured with the metric of `S`.
    ///
    /// The lengths do not matter, but a zero vector has no direction and yields
    /// `NaN`. For the direction from one point to another on a plane, use the 2D
    /// [`to_angle`](Vector::to_angle) of their difference instead.
    #[must_use]
    pub fn angle_between(&self, other: &Self) -> f32 {
        (self.dot(other) / (self.length() * other.length()))
            .clamp(-1.0, 1.0)
            .acos()
    }
}

impl<S: Homogeneous<L>, const L: usize> Vector<S, L> {
    /// A position: the `L - 1` components of `v`, then `w = 1`, so
    /// translations move it.
    ///
    /// # Panics
    ///
    /// Fails to compile unless `v` has exactly `L - 1` components.
    #[must_use]
    pub const fn point<const W: usize>(v: [f32; W]) -> Self {
        const {
            assert!(W + 1 == L);
        };
        let mut vec = Self::ONE;
        let mut i = 0;
        while i < W {
            vec.cells[i] = v[i];
            i += 1;
        }
        vec
    }

    /// An offset or direction: the `L - 1` components of `v`, then `w = 0`,
    /// so translations leave it alone.
    ///
    /// # Panics
    ///
    /// Fails to compile unless `v` has exactly `L - 1` components.
    #[must_use]
    pub const fn direction<const W: usize>(v: [f32; W]) -> Self {
        const {
            assert!(W + 1 == L);
        };
        let mut vec = Self::ZERO;
        let mut i = 0;
        while i < W {
            vec.cells[i] = v[i];
            i += 1;
        }
        vec
    }
}

// Default, One and Zero

/// The zero vector.
impl<S: Space<L>, const L: usize> Default for Vector<S, L> {
    fn default() -> Self {
        Self::ZERO
    }
}

/// All components `1.0`: the identity of element-wise multiplication.
impl<S: Space<L>, const L: usize> ConstOne for Vector<S, L> {
    const ONE: Self = Self {
        cells: [1.0; L],
        _space: PhantomData,
    };
}

impl<S: Space<L>, const L: usize> One for Vector<S, L> {
    fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    fn one() -> Self {
        Self::ONE
    }
}

/// All components `0.0`.
impl<S: Space<L>, const L: usize> ConstZero for Vector<S, L> {
    const ZERO: Self = Self {
        cells: [0.0; L],
        _space: PhantomData,
    };
}

impl<S: Space<L>, const L: usize> Zero for Vector<S, L> {
    fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }

    fn zero() -> Self {
        Self::ZERO
    }
}

// Iterators

impl<S: Space<L>, const L: usize> IntoIterator for Vector<S, L> {
    type Item = f32;
    type IntoIter = std::array::IntoIter<f32, L>;
    fn into_iter(self) -> Self::IntoIter {
        self.cells.into_iter()
    }
}

impl<S: Space<L>, const L: usize> IntoIterator for &Vector<S, L> {
    type Item = f32;
    type IntoIter = std::array::IntoIter<f32, L>;
    fn into_iter(self) -> Self::IntoIter {
        self.cells.into_iter()
    }
}

// From

/// Fills the components in order. A short iterator leaves the remaining
/// components at `0.0`; extra items are ignored.
impl<S: Space<L>, const L: usize> FromIterator<f32> for Vector<S, L> {
    fn from_iter<T: IntoIterator<Item = f32>>(iter: T) -> Self {
        let mut vec = [0.0; L];

        for (i, v) in zip(iter, &mut vec) {
            *v = i;
        }
        Self {
            cells: vec,
            _space: PhantomData,
        }
    }
}

impl<S: Space<L>, const L: usize> From<[f32; L]> for Vector<S, L> {
    fn from(value: [f32; L]) -> Self {
        Self {
            cells: value,
            _space: PhantomData,
        }
    }
}

impl<S: Space<L>, const L: usize> From<&[f32; L]> for Vector<S, L> {
    fn from(value: &[f32; L]) -> Self {
        Self::from(*value)
    }
}

/// From an `L × 1` column matrix (its single column).
impl<S: Space<L>, const L: usize> From<[[f32; L]; 1]> for Vector<S, L> {
    fn from(value: [[f32; L]; 1]) -> Self {
        Self::from(value[0])
    }
}

impl<S: Space<L>, const L: usize> From<Vector<S, L>> for [f32; L] {
    fn from(value: Vector<S, L>) -> Self {
        value.cells
    }
}

impl<S: Space<L>, const L: usize> From<&Vector<S, L>> for [f32; L] {
    fn from(value: &Vector<S, L>) -> Self {
        value.cells
    }
}

/// To an `L × 1` column matrix (a single column).
impl<S: Space<L>, const L: usize> From<&Vector<S, L>> for [[f32; L]; 1] {
    fn from(value: &Vector<S, L>) -> Self {
        [value.cells; 1]
    }
}

// AsRef

impl<S: Space<L>, const L: usize> AsRef<[f32; L]> for Vector<S, L> {
    fn as_ref(&self) -> &[f32; L] {
        self.const_ref()
    }
}

// Index

/// Component `index`.
///
/// # Panics
///
/// Panics if `index >= L`.
impl<S: Space<L>, const L: usize> Index<usize> for Vector<S, L> {
    type Output = f32;
    fn index(&self, index: usize) -> &Self::Output {
        &self.cells[index]
    }
}

/// Component `index`, mutably.
///
/// # Panics
///
/// Panics if `index >= L`.
impl<S: Space<L>, const L: usize> IndexMut<usize> for Vector<S, L> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.cells[index]
    }
}

// Hash

/// Consistent with [`PartialEq`]: equal vectors hash equally.
impl<S: Space<L>, const L: usize> Hash for Vector<S, L> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for &val in self.iter() {
            op::normalize_f32(val).hash(state);
        }
    }
}

// Eq + PartialEq

/// Exact component-wise equality, with two exceptions that make it a true
/// equivalence (and so [`Eq`]): `0.0 == -0.0`, and `NaN` equals `NaN`.
impl<S: Space<L>, const L: usize> PartialEq for Vector<S, L> {
    fn eq(&self, other: &Self) -> bool {
        self.iter()
            .zip(other.iter())
            .all(|(&a, &b)| op::normalize_f32(a) == op::normalize_f32(b))
    }
}

impl<S: Space<L>, const L: usize> Eq for Vector<S, L> {}

// Sum

impl<S: Space<L>, const L: usize> Sum for Vector<S, L> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, item| acc + item)
    }
}

impl<'a, S: Space<L>, const L: usize> Sum<&'a Self> for Vector<S, L> {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, item| acc + *item)
    }
}
