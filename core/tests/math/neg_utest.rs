//! Unary `-` on vectors and matrices.

use isomancy_core::math::{ConstZero, Matrix};

use crate::common::{H3, O3};

#[test]
fn vector_neg() {
    assert_eq!(O3::new(-1.0, 2.0, -3.0), -O3::new(1.0, -2.0, 3.0));
    assert_eq!(H3::ZERO, -H3::ZERO);

    let v = H3::new(0.5, -4.0, 2.0);
    assert_eq!(v, -(-v));
    assert_eq!(H3::ZERO, v + -v);
}

#[test]
fn matrix_neg() {
    let m = Matrix::new([[1.0, -2.0], [0.0, 4.0]]);

    assert_eq!(Matrix::new([[-1.0, 2.0], [0.0, -4.0]]), -m);
    assert_eq!(m, -(-m));
    assert_eq!(Matrix::ZERO, m + -m);
}
