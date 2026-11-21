//! Negation: unary `-`, element-wise.

use std::ops::Neg;

use super::{Matrix, Space, Vector};

impl<S: Space<M>, const M: usize> Neg for Vector<S, M> {
    type Output = Self;
    fn neg(self) -> Self::Output {
        0.0 - self
    }
}

impl<const M: usize, const N: usize> Neg for Matrix<M, N> {
    type Output = Self;
    fn neg(self) -> Self::Output {
        0.0 - self
    }
}
