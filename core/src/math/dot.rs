//! [`Dot`]: the products of linear algebra - inner product, matrix product
//! and applying a transform.

use super::{op, Matrix, Space, Transform, Vector};

/// The "dot" product family: whatever multiplying `self` by `rhs` means in
/// linear algebra, as opposed to the element-wise `*` operator.
///
/// | `self`      | `rhs`       | result                          |
/// | ----------- | ----------- | ------------------------------- |
/// | `Vector`    | `Vector`    | inner product (`f32`)           |
/// | `Matrix`    | `Matrix`    | matrix product                  |
/// | `Transform` | `Transform` | composition (`rhs` first)       |
/// | `Transform` | `Vector`    | the vector mapped into `STo`    |
pub trait Dot<Rhs = Self>: Copy {
    /// The type of the product.
    type Output;

    /// The product `self · rhs`.
    #[must_use]
    fn dot(&self, rhs: &Rhs) -> Self::Output;
}

/// The inner product `uᵀ·G·v` with the Gram matrix `G` of `S`, so it gives
/// true lengths and angles in skewed spaces too. In an orthonormal space it is
/// the familiar sum of component products.
impl<S: Space<L>, const L: usize> Dot for Vector<S, L> {
    type Output = f32;
    fn dot(&self, rhs: &Self) -> Self::Output {
        let a: [[f32; 1]; L] = op::transpose::<L, 1>(&self.into());
        let b: [[f32; L]; 1] = if S::IS_ORTHONORMAL {
            rhs.into()
        } else {
            op::dot(S::GRAM_MATRIX.const_ref(), &rhs.into())
        };
        op::dot(&a, &b)[0][0]
    }
}

/// The matrix product of an `M × L` and an `L × N` matrix: an `M × N` matrix.
impl<const L: usize, const M: usize, const N: usize> Dot<Matrix<L, N>> for Matrix<M, L> {
    type Output = Matrix<M, N>;
    fn dot(&self, rhs: &Matrix<L, N>) -> Self::Output {
        Matrix::new(op::dot(self.as_ref(), rhs.as_ref()))
    }
}

/// Composition: `a.dot(&b)` applies `b` first, then `a`.
impl<
        const L: usize,
        const M: usize,
        const N: usize,
        SFrom: Space<N>,
        SMid: Space<L>,
        STo: Space<M>,
    > Dot<Transform<SFrom, SMid, L, N>> for Transform<SMid, STo, M, L>
{
    type Output = Transform<SFrom, STo, M, N>;
    fn dot(&self, rhs: &Transform<SFrom, SMid, L, N>) -> Self::Output {
        let l: &Matrix<M, L> = self.as_ref();
        let r: &Matrix<L, N> = rhs.as_ref();
        // Both matrices already act on space components: wrap the product as
        // is instead of converting it from reference coordinates again.
        Transform::from(l.dot(r))
    }
}

/// Maps a vector from `SFrom` into `STo`.
impl<SFrom: Space<N>, STo: Space<M>, const M: usize, const N: usize> Dot<Vector<SFrom, N>>
    for Transform<SFrom, STo, M, N>
{
    type Output = Vector<STo, M>;
    fn dot(&self, rhs: &Vector<SFrom, N>) -> Self::Output {
        let mat: &Matrix<M, N> = self.as_ref();
        mat.dot(&rhs.to_matrix()).to_vectors::<STo>()[0]
    }
}
