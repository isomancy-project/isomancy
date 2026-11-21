//! `*` and `*=` on vectors and matrices: element-wise, not the matrix product.

use isomancy_core::math::{ConstOne, Matrix};

use crate::common::{assert_close, O3};

#[test]
fn vector_mul() {
    let mut v1 = O3::new(1.0, 2.0, 3.0);
    let mut v2 = O3::new(-3.0, -2.0, -1.0);

    assert_eq!(v1 * v2, O3::new(-3.0, -4.0, -3.0));
    assert_eq!(-0.5 * v2, O3::new(1.5, 1.0, 0.5));
    assert_eq!(v2 * -0.5, O3::new(1.5, 1.0, 0.5));

    v1 *= v2;
    v2 *= -0.5;
    assert_eq!(v1, O3::new(-3.0, -4.0, -3.0));
    assert_eq!(v2, O3::new(1.5, 1.0, 0.5));
}

#[test]
fn matrix_mul() {
    let mut m1 = Matrix::<2, 3>::new([[1.0, 0.0], [2.0, 1.1], [3.0, 2.2]]);
    let mut m2 = Matrix::<2, 3>::new([[-3.0, 2.2], [-2.0, 1.1], [-1.0, 2.2]]);
    let product = Matrix::<2, 3>::new([[-3.0, 0.0], [-4.0, 1.21], [-3.0, 4.84]]);
    let scaled = Matrix::<2, 3>::new([[1.5, -1.1], [1.0, -0.55], [0.5, -1.1]]);

    assert_close(m1 * m2, product);
    assert_close(-0.5 * m2, scaled);
    assert_close(m2 * -0.5, scaled);

    m1 *= m2;
    m2 *= -0.5;
    assert_close(m1, product);
    assert_close(m2, scaled);
}

#[test]
fn matrix_mul_is_not_the_matrix_product() {
    let a = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    let identity = Matrix::<2, 2>::IDENTITY;

    assert_eq!(Matrix::new([[1.0, 0.0], [0.0, 4.0]]), a * identity);
    assert_eq!(a, a * Matrix::ONE);
}
