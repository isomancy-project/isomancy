//! `Inv`: element-wise reciprocal for vectors, the inverse for matrices.

use isomancy_core::math::{Inv, Matrix};

use crate::common::{assert_close, O2, O3};

#[test]
fn vector_inv_is_element_wise() {
    assert_eq!(O3::new(0.5, -4.0, 1.0), O3::new(2.0, -0.25, 1.0).inv());

    let v = O2::new(4.0, 0.0).inv();
    assert_eq!(0.25, v.x());
    assert_eq!(f32::INFINITY, v.y());
}

#[test]
fn matrix_inv_matches_inverse() {
    let m = Matrix::new([[4.0, 7.0], [2.0, 6.0]]);
    let Some(inv) = m.inv() else {
        panic!("{m:?} is invertible");
    };

    assert_close(inv, Matrix::new([[0.6, -0.7], [-0.2, 0.4]]));
    assert_eq!(m.inverse(), Some(inv));
}

#[test]
fn singular_matrix_has_no_inv() {
    assert_eq!(None, Matrix::new([[1.0, 2.0], [2.0, 4.0]]).inv());
}
