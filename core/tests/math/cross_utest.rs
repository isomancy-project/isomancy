//! `Vector::cross` in orthonormal and hex space.

use isomancy_core::math::{
    consts::{FRAC_1_SQRT_3, FRAC_2_SQRT_3, SQRT_3},
    ConstZero,
};

use crate::common::{assert_close, H3, O3};

const X: O3 = O3::new(1.0, 0.0, 0.0);
const Y: O3 = O3::new(0.0, 1.0, 0.0);
const Z: O3 = O3::new(0.0, 0.0, 1.0);

const E_Q: H3 = H3::new(1.0, 0.0, 0.0);
const E_R: H3 = H3::new(0.0, 1.0, 0.0);
const E_H: H3 = H3::new(0.0, 0.0, 1.0);

#[test]
fn orthonormal_basis_is_right_handed() {
    assert_eq!(Z, X.cross(&Y));
    assert_eq!(X, Y.cross(&Z));
    assert_eq!(Y, Z.cross(&X));
    assert_eq!(-Y, X.cross(&Z));
}

#[test]
fn orthonormal_cross() {
    let u = O3::new(1.0, 2.0, 3.0);
    let v = O3::new(4.0, 5.0, 6.0);

    assert_eq!(O3::new(-3.0, 6.0, -3.0), u.cross(&v));
    assert_eq!(-u.cross(&v), v.cross(&u));
}

#[test]
fn cross_of_parallel_vectors_is_zero() {
    let u = O3::new(1.0, 2.0, 3.0);
    assert_eq!(O3::ZERO, u.cross(&u));
    assert_eq!(O3::ZERO, u.cross(&(-2.0 * u)));
    assert_close(E_Q.cross(&(3.0 * E_Q)), [0.0; 3]);
}

#[test]
fn hex_ground_axes_cross_to_up() {
    // q × r points along +h with the area of the unit cell, √3/2.
    assert_close(E_Q.cross(&E_R), [0.0, 0.0, SQRT_3 / 2.0]);
    assert_close(E_R.cross(&E_Q), [0.0, 0.0, -SQRT_3 / 2.0]);
}

#[test]
fn hex_cross_with_height_stays_on_the_ground() {
    // In reference coordinates q × h = -y, which is -(q/√3 + 2r/√3).
    assert_close(E_Q.cross(&E_H), [-FRAC_1_SQRT_3, -FRAC_2_SQRT_3, 0.0]);
    assert_close(E_H.cross(&E_Q), [FRAC_1_SQRT_3, FRAC_2_SQRT_3, 0.0]);
}

#[test]
fn hex_cross() {
    let u = H3::new(1.0, 2.0, 3.0);
    let v = H3::new(3.0, 2.0, 1.0);

    assert_close(u.cross(&v), [0.0, 4.0 * SQRT_3, -2.0 * SQRT_3]);
    assert_close(v.cross(&u), -u.cross(&v));
}
