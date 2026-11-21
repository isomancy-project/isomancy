//! Division: `/` and `/=`, element-wise, with a vector, a matrix or a
//! scalar on either side. `s / v` divides `s` by every component. Division by
//! zero follows IEEE 754 (`±inf` or `NaN`), as for `f32`.

use std::{
    iter::zip,
    ops::{Div, DivAssign},
};

use super::{Matrix, Space, Vector};

// Vector

impl<S: Space<L>, const L: usize> Div for Vector<S, L> {
    type Output = Self;

    /// Element-wise division
    fn div(self, rhs: Self) -> Self::Output {
        Vector::<S, L>::from_iter(zip(self, rhs).map(|(l, r)| l / r))
    }
}

impl<S: Space<L>, const L: usize> Div<f32> for Vector<S, L> {
    type Output = Self;

    fn div(self, rhs: f32) -> Self::Output {
        Vector::from_iter(self.iter().map(|lhs| lhs / rhs))
    }
}

impl<S: Space<L>, const L: usize> Div<Vector<S, L>> for f32 {
    type Output = Vector<S, L>;

    fn div(self, rhs: Vector<S, L>) -> Self::Output {
        Vector::from_iter(rhs.iter().map(|&r| self / r))
    }
}

impl<S: Space<L>, const L: usize> DivAssign for Vector<S, L> {
    /// Element-wise division
    fn div_assign(&mut self, rhs: Self) {
        *self = *self / rhs;
    }
}

impl<S: Space<L>, const L: usize> DivAssign<f32> for Vector<S, L> {
    fn div_assign(&mut self, rhs: f32) {
        *self = *self / rhs;
    }
}

// Matrix

impl<const M: usize, const N: usize> Div for Matrix<M, N> {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        Matrix::from_iter(zip(self, rhs).map(|(l, r)| l / r))
    }
}

impl<const M: usize, const N: usize> Div<f32> for Matrix<M, N> {
    type Output = Self;

    fn div(self, rhs: f32) -> Self::Output {
        Matrix::from_iter(self.iter().map(|&lhs| lhs / rhs))
    }
}

impl<const M: usize, const N: usize> Div<Matrix<M, N>> for f32 {
    type Output = Matrix<M, N>;

    /// Element-wise division
    fn div(self, rhs: Matrix<M, N>) -> Self::Output {
        Matrix::from_iter(rhs.iter().map(|&r| self / r))
    }
}

impl<const M: usize, const N: usize> DivAssign for Matrix<M, N> {
    /// Element-wise division
    fn div_assign(&mut self, rhs: Self) {
        *self = *self / rhs;
    }
}

impl<const M: usize, const N: usize> DivAssign<f32> for Matrix<M, N> {
    fn div_assign(&mut self, rhs: f32) {
        *self = *self / rhs;
    }
}
