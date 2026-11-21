//! [`Transform`]: a matrix that maps vectors from one [`Space`] to another.

use std::marker::PhantomData;

use bytemuck::{Pod, Zeroable};

use crate::math::{Dot, Vector};

use super::{op, Matrix, Space};

/// A linear map from `N`-dimensional space `SFrom` to `M`-dimensional space
/// `STo`, stored as the `M × N` matrix that acts on `SFrom` components.
///
/// Apply it to a vector, or compose two transforms, with
/// [`Dot::dot`](super::Dot::dot). The spaces are checked at compile time:
/// only a `Vector<SFrom, N>` can go in, and composing `a.dot(&b)` requires
/// `b` to end in the space `a` starts from.
///
/// There are two ways to build one, and they read the matrix differently:
///
/// - [`Transform::new`] takes the map in **orthonormal reference
///   coordinates** and converts it to work on the two spaces' components.
/// - [`From<Matrix>`](#impl-From<Matrix<M,+N>>-for-Transform<SFrom,+STo,+M,+N>)
///   takes the matrix **as is**, already acting on `SFrom` components and
///   producing `STo` components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable, Hash)]
#[repr(transparent)]
pub struct Transform<SFrom, STo, const M: usize, const N: usize>
where
    SFrom: Space<N>,
    STo: Space<M>,
{
    m: Matrix<M, N>,
    _spaces: PhantomData<(SFrom, STo)>,
}

// Implementation

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> Transform<SFrom, STo, M, N> {
    /// A transform from `m`, the map expressed in orthonormal reference
    /// coordinates.
    ///
    /// The stored matrix is `STo::BASIS⁻¹ · m · SFrom::BASIS`: convert the
    /// input components to the reference frame, apply `m`, convert the result
    /// to `STo` components. With an identity `m` this is the plain change of
    /// basis from `SFrom` to `STo`.
    ///
    /// # Panics
    ///
    /// Fails to compile if `STo::BASIS` is singular.
    #[must_use]
    pub const fn new(m: Matrix<M, N>) -> Self {
        let transform = op::dot(m.const_ref(), SFrom::BASIS.const_ref());
        let basis_inv = const {
            match STo::BASIS.inverse() {
                Some(v) => v,
                None => panic!("Basis not invertible."),
            }
        };

        Self {
            m: Matrix::new(op::dot(basis_inv.const_ref(), &transform)),
            _spaces: PhantomData,
        }
    }

    /// The homogeneous [`Matrix`] of this map followed by a translation by
    /// `translation`: `v' = M·v + t`.
    ///
    /// See [`Matrix::homogeneous`] for the layout.
    ///
    /// # Panics
    ///
    /// Fails to compile unless the result is one larger than the transform
    /// in both dimensions (`P = M + 1`, `Q = N + 1`).
    #[must_use]
    pub fn to_affine<const P: usize, const Q: usize>(
        &self,
        translation: &Vector<STo, M>,
    ) -> Matrix<P, Q> {
        const {
            assert!(P - 1 == M);
            assert!(Q - 1 == N);
        };
        Matrix::homogeneous(&self.m, translation)
    }

    /// The homogeneous [`Matrix`] of a translation by `translation`, followed
    /// by this map: `v' = M·(v + t)`.
    ///
    /// Unlike [`to_affine`](Transform::to_affine), the translation is given in
    /// the input space `SFrom`.
    ///
    /// # Panics
    ///
    /// Fails to compile unless the result is one larger than the transform
    /// in both dimensions (`P = M + 1`, `Q = N + 1`).
    #[must_use]
    pub fn to_affine_translate_first<const P: usize, const Q: usize>(
        &self,
        translation: &Vector<SFrom, N>,
    ) -> Matrix<P, Q> {
        const {
            assert!(P - 1 == M);
            assert!(Q - 1 == N);
        };
        let t = self.dot(translation);
        Matrix::homogeneous(&self.m, &t)
    }
}

// From

/// Wraps `value` unchanged: it must already map `SFrom` components to `STo`
/// components. Use [`Transform::new`] to convert from reference coordinates.
impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> From<Matrix<M, N>>
    for Transform<SFrom, STo, M, N>
{
    fn from(value: Matrix<M, N>) -> Self {
        Self {
            m: value,
            _spaces: PhantomData,
        }
    }
}

/// Wraps `value` unchanged; see the [`From<Matrix>`] impl.
impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> From<&Matrix<M, N>>
    for Transform<SFrom, STo, M, N>
{
    fn from(value: &Matrix<M, N>) -> Self {
        Self {
            m: *value,
            _spaces: PhantomData,
        }
    }
}

/// From the columns of the map in **reference coordinates**, like
/// [`Transform::new`] - unlike the [`From<Matrix>`] impl, which wraps the
/// matrix as is.
impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> From<[[f32; M]; N]>
    for Transform<SFrom, STo, M, N>
{
    fn from(value: [[f32; M]; N]) -> Self {
        Self::new(Matrix::new(value))
    }
}

/// Like the `From<[[f32; M]; N]>` impl: reference coordinates.
impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> From<&[[f32; M]; N]>
    for Transform<SFrom, STo, M, N>
{
    fn from(value: &[[f32; M]; N]) -> Self {
        Self::from(*value)
    }
}

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize>
    From<Transform<SFrom, STo, M, N>> for Matrix<M, N>
{
    fn from(value: Transform<SFrom, STo, M, N>) -> Self {
        value.m
    }
}

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize>
    From<&Transform<SFrom, STo, M, N>> for Matrix<M, N>
{
    fn from(value: &Transform<SFrom, STo, M, N>) -> Self {
        value.m
    }
}

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize>
    From<Transform<SFrom, STo, M, N>> for [[f32; M]; N]
{
    fn from(value: Transform<SFrom, STo, M, N>) -> Self {
        value.m.into()
    }
}

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize>
    From<&Transform<SFrom, STo, M, N>> for [[f32; M]; N]
{
    fn from(value: &Transform<SFrom, STo, M, N>) -> Self {
        value.m.into()
    }
}

// AsRef

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> AsRef<[[f32; M]; N]>
    for Transform<SFrom, STo, M, N>
{
    fn as_ref(&self) -> &[[f32; M]; N] {
        self.m.as_ref()
    }
}

impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> AsRef<Matrix<M, N>>
    for Transform<SFrom, STo, M, N>
{
    fn as_ref(&self) -> &Matrix<M, N> {
        &self.m
    }
}
