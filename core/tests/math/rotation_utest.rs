//! `Rotation2D` and `Rotation3D`: building rotations and turning them into
//! transforms, in orthonormal and hex space.

use isomancy_core::math::{
    consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, PI, TAU},
    Dot, HexSpace2D, HexSpace3D, Matrix, OrthSpace, Rotation2D, Rotation3D,
};

use crate::common::{approx, assert_close, hash_of, H2, H3, O2, O3};

type Rot2 = Rotation2D<OrthSpace<2>>;
type Rot3 = Rotation3D<OrthSpace<3>>;
type HexRot2 = Rotation2D<HexSpace2D>;
type HexRot3 = Rotation3D<HexSpace3D>;

const X: O3 = O3::new(1.0, 0.0, 0.0);
const Y: O3 = O3::new(0.0, 1.0, 0.0);
const Z: O3 = O3::new(0.0, 0.0, 1.0);

fn stored<const N: usize>(t: impl Into<Matrix<N, N>>) -> Matrix<N, N> {
    t.into()
}

// 2D

#[test]
fn planar_quarter_turn_is_counter_clockwise() {
    let quarter = Rot2::from_radians(FRAC_PI_2).to_transform();

    assert_close(quarter.dot(&O2::new(1.0, 0.0)), O2::new(0.0, 1.0));
    assert_close(quarter.dot(&O2::new(0.0, 1.0)), O2::new(-1.0, 0.0));
}

#[test]
fn planar_zero_and_full_turn_are_the_identity() {
    assert_close(
        stored(Rot2::from_radians(0.0).to_transform()),
        Matrix::<2, 2>::IDENTITY,
    );
    assert_close(
        stored(Rot2::from_radians(TAU).to_transform()),
        Matrix::<2, 2>::IDENTITY,
    );
}

#[test]
fn planar_rotation_keeps_its_angle() {
    assert_eq!(1.25, Rot2::from_radians(1.25).radians());
    assert_eq!(-TAU, Rot2::from_radians(-TAU).radians());
}

#[test]
fn planar_rotations_add_their_angles() {
    let a = Rot2::from_radians(FRAC_PI_6).to_transform();
    let b = Rot2::from_radians(FRAC_PI_3).to_transform();
    let sum = Rot2::from_radians(FRAC_PI_2).to_transform();

    assert_close(stored(a.dot(&b)), stored(sum));
}

#[test]
fn planar_rotation_keeps_lengths() {
    let v = O2::new(3.0, -4.0);
    let turned = Rot2::from_radians(1.234).to_transform().dot(&v);

    assert!(approx(5.0, turned.length()));
}

#[test]
fn planar_hex_rotation_steps_between_hex_axes() {
    let sixth = HexRot2::from_radians(FRAC_PI_3).to_transform();
    let third = HexRot2::from_radians(2.0 * FRAC_PI_3).to_transform();
    let q = H2::new(1.0, 0.0);

    // 60° takes q to the third hex direction q + r, 120° to r.
    assert_close(sixth.dot(&q), H2::new(1.0, 1.0));
    assert_close(third.dot(&q), H2::new(0.0, 1.0));
}

#[test]
fn planar_hex_rotation_keeps_true_lengths() {
    let v = H2::new(2.0, 1.0);
    let turned = HexRot2::from_radians(0.7).to_transform().dot(&v);

    assert!(approx(v.length(), turned.length()));
}

#[test]
fn planar_equality_compares_the_stored_angle() {
    assert_eq!(Rot2::from_radians(0.0), Rot2::from_radians(-0.0));
    assert_eq!(
        hash_of(&Rot2::from_radians(0.0)),
        hash_of(&Rot2::from_radians(-0.0))
    );
    // Not wrapped: a full turn acts like none, but is a different value.
    assert_ne!(Rot2::from_radians(0.0), Rot2::from_radians(TAU));
}

// 3D

#[test]
fn quarter_turns_follow_the_right_hand_rule() {
    let about_z = Rot3::from_radians(Z, FRAC_PI_2).to_transform();
    let about_x = Rot3::from_radians(X, FRAC_PI_2).to_transform();
    let about_y = Rot3::from_radians(Y, FRAC_PI_2).to_transform();

    assert_close(about_z.dot(&X), Y);
    assert_close(about_x.dot(&Y), Z);
    assert_close(about_y.dot(&Z), X);
}

#[test]
fn rotation_leaves_its_axis_alone() {
    let axis = O3::new(1.0, 2.0, 3.0);
    let rot = Rot3::from_radians(axis, 1.1).to_transform();

    assert_close(rot.dot(&axis), axis);
}

#[test]
fn axis_length_does_not_matter() {
    let unit = Rot3::from_radians(Z, 0.8).to_transform();
    let long = Rot3::from_radians(5.0 * Z, 0.8).to_transform();

    assert_close(stored(unit), stored(long));
}

#[test]
fn half_turn_flips_perpendicular_vectors() {
    let half = Rot3::from_radians(Z, PI).to_transform();

    assert_close(half.dot(&X), -X);
    assert_close(half.dot(&Y), -Y);
}

#[test]
fn zero_angle_is_the_identity() {
    let none = Rot3::from_radians(Z, 0.0).to_transform();

    assert_close(stored(none), Matrix::<3, 3>::IDENTITY);
}

#[test]
fn zero_rodrigues_vector_is_the_identity() {
    let none = Rot3::from([0.0, 0.0, 0.0]).to_transform();

    assert_close(stored(none), Matrix::<3, 3>::IDENTITY);
}

#[test]
fn rodrigues_vector_length_is_the_angle() {
    let expected = stored(Rot3::from_radians(Z, FRAC_PI_2).to_transform());

    assert_close(
        stored(Rot3::from([0.0, 0.0, FRAC_PI_2]).to_transform()),
        expected,
    );
    assert_close(stored(Rot3::from(FRAC_PI_2 * Z).to_transform()), expected);
}

#[test]
fn rotation_keeps_lengths() {
    let v = O3::new(1.0, -2.0, 2.0);
    let turned = Rot3::from_radians(O3::new(1.0, 1.0, 0.0), 0.9)
        .to_transform()
        .dot(&v);

    assert!(approx(3.0, turned.length()));
}

#[test]
fn hex_rotation_about_height_steps_between_hex_axes() {
    let sixth = HexRot3::from_radians(H3::new(0.0, 0.0, 1.0), FRAC_PI_3).to_transform();

    assert_close(sixth.dot(&H3::new(1.0, 0.0, 0.0)), H3::new(1.0, 1.0, 0.0));
    assert_close(sixth.dot(&H3::new(0.0, 0.0, 2.0)), H3::new(0.0, 0.0, 2.0));
}

#[test]
fn hex_rotation_about_a_ground_axis_keeps_true_lengths() {
    let axis = H3::new(1.0, 1.0, 0.0);
    let rot = HexRot3::from_radians(axis, 0.6).to_transform();
    let v = H3::new(2.0, -1.0, 0.5);

    assert_close(rot.dot(&axis), axis);
    assert!(approx(v.length(), rot.dot(&v).length()));
}

#[test]
#[should_panic]
fn zero_axis_panics() {
    let _ = Rot3::from_radians(O3::new(0.0, 0.0, 0.0), 1.0);
}

#[test]
fn angle_and_axis_come_back_out() {
    let rot = Rot3::from_radians(O3::new(0.0, 0.0, 2.0), 0.5);

    assert!(approx(0.5, rot.radians()));
    assert_close(rot.axis(), Z);
}

#[test]
fn negative_angle_flips_the_axis() {
    let rot = Rot3::from_radians(Z, -0.5);

    assert!(approx(0.5, rot.radians()));
    assert_close(rot.axis(), -Z);
}

#[test]
fn hex_axis_has_true_unit_length() {
    let rot = HexRot3::from_radians(H3::new(2.0, 2.0, 0.0), 0.6);

    assert!(approx(0.6, rot.radians()));
    assert!(approx(1.0, rot.axis().length()));
    // q + r is already one unit long.
    assert_close(rot.axis(), H3::new(1.0, 1.0, 0.0));
}

#[test]
fn angle_times_axis_rebuilds_the_rotation() {
    let rot = HexRot3::from_radians(H3::new(1.0, -2.0, 0.5), 1.3);
    let rebuilt = HexRot3::from(rot.radians() * rot.axis());

    assert_close(stored(rebuilt.to_transform()), stored(rot.to_transform()));
}

#[test]
fn zero_rotation_has_no_axis() {
    let none = Rot3::from([0.0, 0.0, 0.0]);

    assert_eq!(0.0, none.radians());
    assert!(none.axis().iter().all(|c| c.is_nan()));
}
