//! `Dot`: inner product, matrix product and applying a transform.

use isomancy_core::math::{consts::SQRT_3, Dot, Matrix, OrthSpace, Transform};

use crate::common::{approx, assert_close, rows, H2, H3, O2, O3};

const E_Q: H3 = H3::new(1.0, 0.0, 0.0);
const E_R: H3 = H3::new(0.0, 1.0, 0.0);
const E_H: H3 = H3::new(0.0, 0.0, 1.0);

#[test]
fn orthonormal_dot_is_the_sum_of_products() {
    assert_eq!(32.0, O3::new(1.0, 2.0, 3.0).dot(&O3::new(4.0, 5.0, 6.0)));
    assert_eq!(0.0, O2::new(1.0, 0.0).dot(&O2::new(0.0, 1.0)));
}

#[test]
fn hex_basis_follows_the_120_degree_metric() {
    assert!(approx(1.0, E_Q.dot(&E_Q)));
    assert!(approx(1.0, E_R.dot(&E_R)));
    assert!(approx(1.0, E_H.dot(&E_H)));
    assert!(approx(-0.5, E_Q.dot(&E_R)), "cos 120° = -1/2");
    assert!(
        approx(0.0, E_Q.dot(&E_H)),
        "height is orthogonal to the ground"
    );
    assert!(approx(0.0, E_R.dot(&E_H)));
}

#[test]
fn hex_dot_uses_the_metric() {
    // q² + r² - q·r + h² = 4 + 1 + 2 + 1
    let v = H3::new(2.0, -1.0, 1.0);
    assert!(approx(8.0, v.dot(&v)));

    // The third hex direction, q + r, is 60° from q.
    let q = H2::new(1.0, 0.0);
    assert!(approx(0.5, q.dot(&H2::new(1.0, 1.0))));
}

#[test]
fn hex_dot_is_symmetric() {
    let a = H3::new(2.0, -1.0, 3.0);
    let b = H3::new(-4.0, 5.0, 1.0);
    assert!(approx(a.dot(&b), b.dot(&a)));
}

#[test]
fn square_matrix_product() {
    let a = rows([[1.0, 2.0], [3.0, 4.0]]);
    let b = rows([[5.0, 6.0], [7.0, 8.0]]);

    assert_eq!(rows([[19.0, 22.0], [43.0, 50.0]]), a.dot(&b));
    assert_eq!(rows([[23.0, 34.0], [31.0, 46.0]]), b.dot(&a));
    assert_eq!(a, a.dot(&Matrix::IDENTITY));
    assert_eq!(a, Matrix::IDENTITY.dot(&a));
}

#[test]
fn non_square_matrix_product() {
    let a = rows([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    let b = rows([[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]]);
    let column = Matrix::new([[1.0, 1.0, 1.0]]);

    assert_eq!(rows([[58.0, 64.0], [139.0, 154.0]]), a.dot(&b));
    assert_eq!(Matrix::new([[6.0, 15.0]]), a.dot(&column));
    assert_eq!(rows([[27.0, 30.0]]), rows([[1.0, 1.0, 1.0]]).dot(&b));
}

#[test]
fn transform_maps_a_vector() {
    let scale =
        Transform::<OrthSpace<2>, OrthSpace<2>, 2, 2>::new(Matrix::new([[2.0, 0.0], [0.0, 3.0]]));
    assert_eq!(O2::new(2.0, 3.0), scale.dot(&O2::new(1.0, 1.0)));

    // A non-square transform: drop the height of a 3D vector.
    let project = Transform::<OrthSpace<3>, OrthSpace<2>, 2, 3>::new(Matrix::IDENTITY);
    assert_eq!(O2::new(1.0, 2.0), project.dot(&O3::new(1.0, 2.0, 3.0)));
}

#[test]
fn transform_maps_hex_into_orthonormal() {
    let to_orth = Transform::<_, OrthSpace<2>, 2, 2>::new(Matrix::IDENTITY);

    assert_close(to_orth.dot(&H2::new(1.0, 0.0)), [1.0, 0.0]);
    assert_close(to_orth.dot(&H2::new(0.0, 1.0)), [-0.5, SQRT_3 / 2.0]);
    assert_close(to_orth.dot(&H2::new(1.0, 1.0)), [0.5, SQRT_3 / 2.0]);
}
