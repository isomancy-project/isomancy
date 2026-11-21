//! `/` and `/=` on vectors and matrices.

use isomancy_core::math::Matrix;

use crate::common::O3;

#[test]
fn vector_div() {
    let v1 = O3::new(8.0, 6.0, -4.0);
    let v2 = O3::new(2.0, -3.0, 8.0);

    assert_eq!(O3::new(4.0, -2.0, -0.5), v1 / v2);
    assert_eq!(O3::new(4.0, 3.0, -2.0), v1 / 2.0);
    assert_eq!(O3::new(3.0, 4.0, -6.0), 24.0 / v1);

    let mut v3 = v1;
    v3 /= v2;
    assert_eq!(O3::new(4.0, -2.0, -0.5), v3);
    v3 /= 2.0;
    assert_eq!(O3::new(2.0, -1.0, -0.25), v3);
}

#[test]
fn vector_div_by_zero_follows_ieee() {
    let v = O3::new(1.0, -1.0, 0.0) / 0.0;

    assert_eq!(f32::INFINITY, v.x());
    assert_eq!(f32::NEG_INFINITY, v.y());
    assert!(v.z().is_nan());
}

#[test]
fn matrix_div() {
    let m1 = Matrix::new([[8.0, 6.0], [-4.0, 1.0]]);
    let m2 = Matrix::new([[2.0, -3.0], [8.0, 4.0]]);

    assert_eq!(Matrix::new([[4.0, -2.0], [-0.5, 0.25]]), m1 / m2);
    assert_eq!(Matrix::new([[4.0, 3.0], [-2.0, 0.5]]), m1 / 2.0);
    assert_eq!(Matrix::new([[3.0, 4.0], [-6.0, 24.0]]), 24.0 / m1);

    let mut m3 = m1;
    m3 /= m2;
    assert_eq!(Matrix::new([[4.0, -2.0], [-0.5, 0.25]]), m3);
    m3 /= 0.5;
    assert_eq!(Matrix::new([[8.0, -4.0], [-1.0, 0.5]]), m3);
}
