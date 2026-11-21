//! [`Inv`]: the multiplicative inverse. Element-wise (`1 / v`) for vectors;
//! the matrix inverse, if any, for square matrices.

use num_traits::Inv;

use super::{Matrix, Space, Vector};

impl<S: Space<L>, const L: usize> Inv for Vector<S, L> {
    type Output = Self;
    fn inv(self) -> Self::Output {
        1.0 / self
    }
}

impl<const M: usize> Inv for Matrix<M, M> {
    type Output = Option<Self>;
    fn inv(self) -> Self::Output {
        self.inverse()
    }
}
