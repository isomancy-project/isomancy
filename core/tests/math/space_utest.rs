//! `Space`: bases and the Gram matrices derived from them.

use isomancy_core::math::{
    consts::{FRAC_1_SQRT_2, SQRT_3},
    HexSpace2D, HexSpace3D, HexSpaceFull, Matrix, OrthSpace, Space, Vector,
};

use crate::common::assert_close;

/// A custom, non-orthonormal space: a basis stretched along x.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretched;
impl Space<2> for Stretched {
    const BASIS: Matrix<2, 2> = Matrix::new([[2.0, 0.0], [0.0, 1.0]]);
}

/// Rotated by exactly 90°: orthonormal, and `BᵀB` is exactly the identity.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rotated90;
impl Space<2> for Rotated90 {
    const BASIS: Matrix<2, 2> = Matrix::new([[0.0, -1.0], [1.0, 0.0]]);
}

/// Rotated by 45°: orthonormal, but `BᵀB` is only the identity up to rounding
/// (`0.99999994` on the diagonal).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rotated45;
impl Space<2> for Rotated45 {
    const BASIS: Matrix<2, 2> = Matrix::new([
        [FRAC_1_SQRT_2, -FRAC_1_SQRT_2],
        [FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    ]);
}

/// Orthogonal but not normalized: every axis is 1000 units long.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scaled;
impl Space<2> for Scaled {
    const BASIS: Matrix<2, 2> = Matrix::new([[1000.0, 0.0], [0.0, 1000.0]]);
}

#[test]
fn orthonormal_space_has_identity_basis_and_metric() {
    const { assert!(<OrthSpace<3> as Space<3>>::IS_ORTHONORMAL) };
    assert_eq!(Matrix::IDENTITY, <OrthSpace<3> as Space<3>>::BASIS);
    assert_eq!(Matrix::IDENTITY, <OrthSpace<3> as Space<3>>::GRAM_MATRIX);
}

#[test]
fn hex_basis_columns_are_the_axes() {
    // q along x, r at 120°: each column of BASIS is one axis.
    let [q, r] = HexSpace2D::BASIS.to_vectors::<OrthSpace<2>>();
    assert_close(q, [1.0, 0.0]);
    assert_close(r, [-0.5, SQRT_3 / 2.0]);
}

#[test]
fn hex_spaces_are_not_orthonormal() {
    const { assert!(!HexSpace2D::IS_ORTHONORMAL) };
    const { assert!(!HexSpace3D::IS_ORTHONORMAL) };
    const { assert!(!HexSpaceFull::IS_ORTHONORMAL) };
}

#[test]
fn hex_metric_encodes_the_120_degree_basis() {
    // |q| = |r| = 1, q·r = cos 120° = -1/2, height orthogonal and unit.
    assert_close(
        HexSpace2D::GRAM_MATRIX,
        Matrix::new([[1.0, -0.5], [-0.5, 1.0]]),
    );
    assert_close(
        HexSpace3D::GRAM_MATRIX,
        Matrix::new([[1.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 1.0]]),
    );
    assert_close(
        HexSpaceFull::GRAM_MATRIX,
        Matrix::new([
            [1.0, -0.5, 0.0, 0.0],
            [-0.5, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]),
    );
}

#[test]
fn hex_unit_cell_has_area_root_3_over_2() {
    // det G is the squared area of the cell the basis spans.
    assert!((0.75 - HexSpace2D::GRAM_MATRIX.det()).abs() < 1e-6);
    assert!((0.75 - HexSpace3D::GRAM_MATRIX.det()).abs() < 1e-6);
}

#[test]
fn custom_space_derives_its_metric() {
    const { assert!(!Stretched::IS_ORTHONORMAL) };
    assert_eq!(
        Matrix::new([[4.0, 0.0], [0.0, 1.0]]),
        Stretched::GRAM_MATRIX
    );
}

#[test]
fn orthonormality_is_detected_from_the_basis() {
    const { assert!(Rotated90::IS_ORTHONORMAL) };
    const { assert!(Rotated45::IS_ORTHONORMAL) };
    const { assert!(!Scaled::IS_ORTHONORMAL) };
}

#[test]
fn scaled_basis_still_measures_true_lengths() {
    // Not orthonormal, so the metric is used: one unit along an axis is 1000.
    let v = Vector::<Scaled, 2>::new(1.0, 0.0);
    assert!((1000.0 - v.length()).abs() < 1e-3);
}
