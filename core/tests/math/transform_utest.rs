//! `Transform`: construction, conversion and composition.

use isomancy_core::math::{consts::SQRT_3, Dot, HexSpace2D, Matrix, OrthSpace, Transform};

use crate::common::{assert_close, rows, H2, O2, P3};

type Orth2 = OrthSpace<2>;
type HexToOrth = Transform<HexSpace2D, Orth2, 2, 2>;
type OrthToHex = Transform<Orth2, HexSpace2D, 2, 2>;
type OrthToOrth = Transform<Orth2, Orth2, 2, 2>;

/// The hex basis vectors as columns, in reference coordinates.
const HEX_BASIS: [[f32; 2]; 2] = [[1.0, 0.0], [-0.5, SQRT_3 / 2.0]];

fn stored(t: impl Into<Matrix<2, 2>>) -> Matrix<2, 2> {
    t.into()
}

#[test]
fn new_between_orthonormal_spaces_keeps_the_matrix() {
    let m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    assert_eq!(m, stored(OrthToOrth::new(m)));
}

#[test]
fn new_with_identity_is_the_change_of_basis() {
    assert_close(
        stored(HexToOrth::new(Matrix::IDENTITY)),
        Matrix::new(HEX_BASIS),
    );

    let Some(basis_inverse) = Matrix::new(HEX_BASIS).inverse() else {
        panic!("the hex basis is invertible");
    };
    assert_close(stored(OrthToHex::new(Matrix::IDENTITY)), basis_inverse);
}

#[test]
fn from_matrix_wraps_it_unchanged() {
    let m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);

    assert_eq!(m, stored(HexToOrth::from(m)));
    assert_eq!(m, stored(HexToOrth::from(&m)));
    assert_eq!(&m, AsRef::<Matrix<2, 2>>::as_ref(&HexToOrth::from(m)));
    assert_eq!(m, Matrix::from(&HexToOrth::from(m)));
}

#[test]
fn composition_applies_the_right_hand_side_first() {
    let shift = OrthToOrth::from(rows([[1.0, 1.0], [0.0, 1.0]]));
    let scale = OrthToOrth::from(Matrix::new([[2.0, 0.0], [0.0, 3.0]]));
    let v = O2::new(1.0, 1.0);

    assert_eq!(O2::new(4.0, 3.0), scale.dot(&shift).dot(&v));
    assert_eq!(O2::new(5.0, 3.0), shift.dot(&scale).dot(&v));
}

#[test]
fn composition_across_spaces_does_not_reapply_bases() {
    let to_orth = HexToOrth::new(Matrix::IDENTITY);
    let scale = OrthToOrth::from(Matrix::new([[2.0, 0.0], [0.0, 3.0]]));
    let composed: HexToOrth = scale.dot(&to_orth);

    let expected = rows([[2.0, -1.0], [0.0, 1.5 * SQRT_3]]);
    assert_close(stored(composed), expected);

    let v = H2::new(1.0, 1.0);
    assert_close(composed.dot(&v), scale.dot(&to_orth.dot(&v)));
}

#[test]
fn from_columns_reads_reference_coordinates() {
    let columns = [[1.0, 2.0], [3.0, 4.0]];
    let expected = stored(HexToOrth::new(Matrix::new(columns)));

    assert_eq!(expected, stored(HexToOrth::from(columns)));
    assert_eq!(expected, stored(HexToOrth::from(&columns)));
}

#[test]
fn array_conversions() {
    let m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    let t = HexToOrth::from(m);

    assert_eq!(m.const_ref(), AsRef::<[[f32; 2]; 2]>::as_ref(&t));
    assert_eq!(*m.const_ref(), <[[f32; 2]; 2]>::from(t));
    assert_eq!(*m.const_ref(), <[[f32; 2]; 2]>::from(&t));
}

#[test]
fn to_affine_maps_then_translates() {
    let scale = OrthToOrth::from(Matrix::new([[2.0, 0.0], [0.0, 3.0]]));
    let affine: Matrix<3, 3> = scale.to_affine(&O2::new(1.0, -1.0));

    // M·(1, 1) + t = (2, 3) + (1, -1); a direction only gets M.
    let point = affine.dot(&P3::point([1.0, 1.0]).to_matrix());
    let direction = affine.dot(&P3::direction([1.0, 1.0]).to_matrix());
    assert_eq!(Matrix::new([[3.0, 2.0, 1.0]]), point);
    assert_eq!(Matrix::new([[2.0, 3.0, 0.0]]), direction);
}

#[test]
fn to_affine_translate_first_translates_then_maps() {
    let scale = OrthToOrth::from(Matrix::new([[2.0, 0.0], [0.0, 3.0]]));
    let affine: Matrix<3, 3> = scale.to_affine_translate_first(&O2::new(1.0, -1.0));

    // M·((1, 1) + (1, -1)) = M·(2, 0); a direction only gets M.
    let point = affine.dot(&P3::point([1.0, 1.0]).to_matrix());
    let direction = affine.dot(&P3::direction([1.0, 1.0]).to_matrix());
    assert_eq!(Matrix::new([[4.0, 0.0, 1.0]]), point);
    assert_eq!(Matrix::new([[2.0, 3.0, 0.0]]), direction);
}

#[test]
fn to_affine_translate_first_takes_the_translation_in_the_input_space() {
    let to_orth = HexToOrth::new(Matrix::IDENTITY);
    let affine: Matrix<3, 3> = to_orth.to_affine_translate_first(&H2::new(1.0, 1.0));

    // The hex offset q + r lands at its reference position (1/2, √3/2).
    let origin = affine.dot(&P3::point([0.0, 0.0]).to_matrix());
    assert_close(origin, [0.5, SQRT_3 / 2.0, 1.0]);
}
