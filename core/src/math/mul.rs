//! Multiplication: `*` and `*=`, **element-wise** (the Hadamard product),
//! with a vector, a matrix or a scalar on either side. For the matrix product
//! or the inner product, use [`Dot`](super::Dot).

use std::{
    iter::zip,
    ops::{Mul, MulAssign},
};

use super::{Matrix, Space, Vector};

// Vector

impl<S: Space<L>, const L: usize> Mul for Vector<S, L> {
    type Output = Self;
    /// Element-wise multiplication
    fn mul(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(r, l)| r * l))
    }
}

impl<S: Space<L>, const L: usize> Mul<f32> for Vector<S, L> {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.iter().map(|&lhs| lhs * rhs))
    }
}

impl<S: Space<L>, const L: usize> Mul<Vector<S, L>> for f32 {
    type Output = Vector<S, L>;
    fn mul(self, rhs: Vector<S, L>) -> Self::Output {
        rhs * self
    }
}

impl<S: Space<L>, const L: usize> MulAssign for Vector<S, L> {
    fn mul_assign(&mut self, rhs: Self) {
        *self = *self * rhs;
    }
}

impl<S: Space<L>, const L: usize> MulAssign<f32> for Vector<S, L> {
    fn mul_assign(&mut self, rhs: f32) {
        *self = *self * rhs;
    }
}

// Matrix

impl<const M: usize, const N: usize> Mul for Matrix<M, N> {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(l, r)| l * r))
    }
}

impl<const M: usize, const N: usize> Mul<f32> for Matrix<M, N> {
    type Output = Matrix<M, N>;
    fn mul(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.iter().map(|&lhs| lhs * rhs))
    }
}

impl<const M: usize, const N: usize> Mul<Matrix<M, N>> for f32 {
    type Output = Matrix<M, N>;
    fn mul(self, rhs: Matrix<M, N>) -> Self::Output {
        rhs * self
    }
}

impl<const M: usize, const N: usize> MulAssign for Matrix<M, N> {
    fn mul_assign(&mut self, rhs: Self) {
        *self = *self * rhs;
    }
}

impl<const M: usize, const N: usize> MulAssign<f32> for Matrix<M, N> {
    fn mul_assign(&mut self, rhs: f32) {
        *self = *self * rhs;
    }
}
