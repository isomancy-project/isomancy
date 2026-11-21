//! `consts` and `const_sqrt`.

use isomancy_core::math::{
    const_sqrt,
    consts::{
        FRAC_1_SQRT_2PI, FRAC_1_SQRT_3, FRAC_1_SQRT_5, FRAC_1_SQRT_PI, FRAC_2_SQRT_3,
        FRAC_2_SQRT_5, PI, SQRT_2, SQRT_3, SQRT_5, SQRT_FRAC_2_3, SQRT_FRAC_2_5, SQRT_FRAC_3_5,
        TAU,
    },
};

use crate::common::approx;

#[test]
fn const_sqrt_matches_sqrt() {
    for x in [0.0, 1e-6, 0.25, 1.0, 2.0, 3.0, 10.0, 12_345.678, 1e10] {
        let expected = f32::sqrt(x);
        let relative = (const_sqrt(x) - expected).abs() / expected.max(1.0);
        assert!(relative <= f32::EPSILON, "const_sqrt({x})");
    }
}

#[test]
fn const_sqrt_runs_at_compile_time() {
    const ROOT_2: f32 = const_sqrt(2.0);
    assert_eq!(SQRT_2, ROOT_2);
}

#[test]
#[should_panic(expected = "negative")]
fn const_sqrt_of_negative_panics() {
    let _ = const_sqrt(std::hint::black_box(-1.0));
}

#[test]
fn roots_match_their_definition() {
    assert!(approx(SQRT_3, 3.0_f32.sqrt()));
    assert!(approx(SQRT_5, 5.0_f32.sqrt()));
    assert!(approx(FRAC_1_SQRT_3, 1.0 / SQRT_3));
    assert!(approx(FRAC_2_SQRT_3, 2.0 / SQRT_3));
    assert!(approx(SQRT_FRAC_2_3, (2.0_f32 / 3.0).sqrt()));
    assert!(approx(FRAC_1_SQRT_5, 1.0 / SQRT_5));
    assert!(approx(FRAC_2_SQRT_5, 2.0 / SQRT_5));
    assert!(approx(SQRT_FRAC_2_5, (2.0_f32 / 5.0).sqrt()));
    assert!(approx(SQRT_FRAC_3_5, (3.0_f32 / 5.0).sqrt()));
    assert!(approx(FRAC_1_SQRT_PI, 1.0 / PI.sqrt()));
    assert!(approx(FRAC_1_SQRT_2PI, 1.0 / TAU.sqrt()));
}

#[test]
fn isometric_tilt_is_a_unit_rotation() {
    // sin² + cos² of the 35.264° tilt.
    assert!(approx(
        1.0,
        FRAC_1_SQRT_3 * FRAC_1_SQRT_3 + SQRT_FRAC_2_3 * SQRT_FRAC_2_3
    ));
}
