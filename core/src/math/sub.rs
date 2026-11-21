//! Subtraction: `-` and `-=`, element-wise, with a vector, a matrix or a
//! scalar on either side. `s - v` subtracts every component from `s`.

use std::{
    iter::zip,
    ops::{Sub, SubAssign},
};

use super::{Matrix, Space, Vector};

// Vector

impl<S: Space<L>, const L: usize> Sub for Vector<S, L> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(l, r)| l - r))
    }
}

impl<S: Space<L>, const L: usize> Sub<f32> for Vector<S, L> {
    type Output = Self;
    fn sub(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.iter().map(|&v| v - rhs))
    }
}

impl<S: Space<L>, const L: usize> Sub<Vector<S, L>> for f32 {
    type Output = Vector<S, L>;
    fn sub(self, rhs: Vector<S, L>) -> Self::Output {
        Vector::from_iter(rhs.iter().map(|&v| self - v))
    }
}

impl<S: Space<L>, const L: usize> SubAssign for Vector<S, L> {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl<S: Space<L>, const L: usize> SubAssign<f32> for Vector<S, L> {
    fn sub_assign(&mut self, rhs: f32) {
        *self = *self - rhs;
    }
}

// Matrix

impl<const M: usize, const N: usize> Sub for Matrix<M, N> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(l, r)| l - r))
    }
}

impl<const M: usize, const N: usize> Sub<f32> for Matrix<M, N> {
    type Output = Self;
    fn sub(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.iter().map(|&v| v - rhs))
    }
}

impl<const M: usize, const N: usize> Sub<Matrix<M, N>> for f32 {
    type Output = Matrix<M, N>;
    fn sub(self, rhs: Matrix<M, N>) -> Self::Output {
        Matrix::from_iter(rhs.iter().map(|&r| self - r))
    }
}

impl<const M: usize, const N: usize> SubAssign for Matrix<M, N> {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl<const M: usize, const N: usize> SubAssign<f32> for Matrix<M, N> {
    fn sub_assign(&mut self, rhs: f32) {
        *self = *self - rhs;
    }
}
