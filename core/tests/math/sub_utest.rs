//! `-` and `-=` on vectors and matrices.

use isomancy_core::math::Matrix;

use crate::common::O3;

#[test]
fn vector_sub() {
    let v1 = O3::new(10.0, 5.0, 7.0);
    let v2 = O3::new(0.75, 0.5, 0.25);

    assert_eq!(O3::new(9.25, 4.5, 6.75), v1 - v2);
    assert_eq!(O3::new(5.0, 0.0, 2.0), v1 - 5.0);

    let mut v3 = v1;
    v3 -= v2;
    assert_eq!(O3::new(9.25, 4.5, 6.75), v3);
    v3 -= 0.25;
    assert_eq!(O3::new(9.0, 4.25, 6.5), v3);
}

#[test]
fn scalar_minus_vector_is_not_commutative() {
    let v = O3::new(1.0, 2.0, 3.0);

    assert_eq!(O3::new(9.0, 8.0, 7.0), 10.0 - v);
    assert_eq!(O3::new(-9.0, -8.0, -7.0), v - 10.0);
}

#[test]
fn matrix_sub() {
    let m1 = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    let m2 = Matrix::new([[0.5, 0.0], [0.0, 1.0]]);

    assert_eq!(Matrix::new([[0.5, 2.0], [3.0, 3.0]]), m1 - m2);
    assert_eq!(Matrix::new([[-1.0, 0.0], [1.0, 2.0]]), m1 - 2.0);
    assert_eq!(Matrix::new([[9.0, 8.0], [7.0, 6.0]]), 10.0 - m1);

    let mut m3 = m1;
    m3 -= m2;
    assert_eq!(Matrix::new([[0.5, 2.0], [3.0, 3.0]]), m3);
    m3 -= 0.5;
    assert_eq!(Matrix::new([[0.0, 1.5], [2.5, 2.5]]), m3);
}
