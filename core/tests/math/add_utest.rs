//! `+` and `+=` on vectors and matrices.

use isomancy_core::math::Matrix;

use crate::common::H3;

#[test]
fn vector_add() {
    let v1 = H3::new(10.0, 5.0, 7.0);
    let v2 = H3::new(0.75, 0.5, 0.25);

    assert_eq!(H3::new(10.75, 5.5, 7.25), v1 + v2);
    assert_eq!(H3::new(15.0, 10.0, 12.0), v1 + 5.0);
    assert_eq!(H3::new(15.0, 10.0, 12.0), 5.0 + v1);

    let mut v3 = H3::new(10.0, 5.0, 7.0);

    v3 += v2;
    assert_eq!(H3::new(10.75, 5.5, 7.25), v3);

    v3 += 0.25;
    assert_eq!(H3::new(11.0, 5.75, 7.5), v3);
}

#[test]
fn matrix_add() {
    let m1 = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    let m2 = Matrix::new([[-0.5, 0.0], [0.0, 1.0]]);

    assert_eq!(Matrix::new([[0.5, 2.0], [3.0, 5.0]]), m1 + m2);
    assert_eq!(Matrix::new([[-9.0, -8.0], [-7.0, -6.0]]), 10.0 + m1 + -20.0);

    let mut m3 = Matrix::new([[4.0, 2.0], [1.0, -5.0]]);

    m3 += m1;
    assert_eq!(Matrix::new([[5.0, 4.0], [4.0, -1.0]]), m3);

    m3 += -10.0;
    m3 += 9.0;
    assert_eq!(Matrix::new([[4.0, 3.0], [3.0, -2.0]]), m3);
}
