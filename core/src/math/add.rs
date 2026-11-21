//! Addition: `+` and `+=`, element-wise, with a vector, a matrix or a
//! scalar on either side. A scalar is added to every component.

use std::{
    iter::zip,
    ops::{Add, AddAssign},
};

use super::{Matrix, Space, Vector};

// Vector

impl<S: Space<L>, const L: usize> Add for Vector<S, L> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(l, r)| l + r))
    }
}

impl<S: Space<L>, const L: usize> Add<f32> for Vector<S, L> {
    type Output = Self;
    fn add(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.into_iter().map(|v| v + rhs))
    }
}

impl<S: Space<L>, const L: usize> Add<Vector<S, L>> for f32 {
    type Output = Vector<S, L>;
    fn add(self, rhs: Vector<S, L>) -> Self::Output {
        rhs + self
    }
}

impl<S: Space<L>, const L: usize> AddAssign for Vector<S, L> {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl<S: Space<L>, const L: usize> AddAssign<f32> for Vector<S, L> {
    fn add_assign(&mut self, rhs: f32) {
        *self = *self + rhs;
    }
}

// Matrix

impl<const M: usize, const N: usize> Add for Matrix<M, N> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self::from_iter(zip(self, rhs).map(|(l, r)| l + r))
    }
}

impl<const M: usize, const N: usize> Add<f32> for Matrix<M, N> {
    type Output = Self;
    fn add(self, rhs: f32) -> Self::Output {
        Self::from_iter(self.into_iter().map(|v| v + rhs))
    }
}

impl<const M: usize, const N: usize> Add<Matrix<M, N>> for f32 {
    type Output = Matrix<M, N>;
    fn add(self, rhs: Matrix<M, N>) -> Self::Output {
        rhs + self
    }
}

impl<const M: usize, const N: usize> AddAssign for Matrix<M, N> {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl<const M: usize, const N: usize> AddAssign<f32> for Matrix<M, N> {
    fn add_assign(&mut self, rhs: f32) {
        *self = *self + rhs;
    }
}
