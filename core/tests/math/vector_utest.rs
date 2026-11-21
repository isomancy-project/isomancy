//! `Vector`: construction, accessors, length, angle, conversions, equality.

use isomancy_core::math::{
    consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, PI, SQRT_2, SQRT_3, TAU},
    ConstOne, ConstZero, Dot, HexSpace2D, HexSpaceFull, Matrix, One, OrthSpace, Rotation2D, Zero,
};

use crate::common::{approx, assert_close, hash_of, EPS, H2, H3, O2, O3, P3};

/// Homogeneous hex vector `(q, r, h, w)`.
type H4 = isomancy_core::math::Vector<HexSpaceFull, 4>;

#[test]
fn constructors_and_accessors() {
    let v = O2::new(1.0, 2.0);
    assert_eq!((1.0, 2.0), (v.x(), v.y()));

    let w = H3::new(1.0, 2.0, 3.0);
    assert_eq!((1.0, 2.0, 3.0), (w.x(), w.y(), w.z()));
    assert_eq!(&[1.0, 2.0, 3.0], w.const_ref());
}

#[test]
fn usable_in_const_contexts() {
    const V: H3 = H3::new(1.0, 2.0, 3.0);
    const Z: f32 = V.z();
    const M: Matrix<3, 1> = V.to_matrix();

    assert_eq!(3.0, Z);
    assert_eq!(Matrix::new([[1.0, 2.0, 3.0]]), M);
}

#[test]
fn const_ref_mut_writes_through() {
    let mut v = O3::ZERO;
    v.const_ref_mut()[1] = 5.0;
    assert_eq!(O3::new(0.0, 5.0, 0.0), v);
}

#[test]
fn zero_one_and_default() {
    assert_eq!(O3::new(0.0, 0.0, 0.0), O3::ZERO);
    assert_eq!(O3::new(1.0, 1.0, 1.0), O3::ONE);
    assert_eq!(O3::ZERO, O3::default());
    assert_eq!(O3::ZERO, O3::zero());
    assert_eq!(O3::ONE, O3::one());
    assert!(O3::ZERO.is_zero());
    assert!(!O3::ONE.is_zero());
    assert!(O3::ONE.is_one());

    let v = O3::new(2.0, -3.0, 4.0);
    assert_eq!(v, v * O3::ONE, "ONE is the identity of element-wise *");
    assert_eq!(v, v + O3::ZERO);
}

#[test]
fn orthonormal_length() {
    assert!((SQRT_3 - O3::ONE.length()).abs() < 1e-6);
    assert_eq!(5.0, O2::new(3.0, 4.0).length());
    assert_eq!(0.0, O2::ZERO.length());
}

#[test]
fn hex_length_uses_the_metric() {
    // Each of the six hex directions is one unit long.
    for (q, r) in [
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
        (-1.0, 0.0),
        (0.0, -1.0),
        (-1.0, -1.0),
    ] {
        assert!(approx(1.0, H2::new(q, r).length()), "({q}, {r})");
    }
    // 2q + r: 4 + 1 - 2 = 3. And q - r: 1 + 1 + 1 = 3.
    assert!(approx(SQRT_3, H2::new(2.0, 1.0).length()));
    assert!(approx(SQRT_3, H2::new(1.0, -1.0).length()));
    assert!(approx(SQRT_2, H3::new(1.0, 0.0, 1.0).length()));
}

#[test]
fn norm_has_unit_length_and_same_direction() {
    let v = O2::new(3.0, 4.0);
    assert_close(v.normalize(), [0.6, 0.8]);

    let h = H3::new(2.0, -1.0, 3.0);
    assert!(approx(1.0, h.normalize().length()));
    assert_close(h.normalize() * h.length(), h);
}

#[test]
fn norm_of_zero_is_nan() {
    assert!(O3::ZERO.normalize().iter().all(|c| c.is_nan()));
}

#[test]
fn array_conversions() {
    let v = H3::from([1.0, 2.0, 3.0]);
    assert_eq!(H3::new(1.0, 2.0, 3.0), v);
    assert_eq!(v, H3::from(&[1.0, 2.0, 3.0]));
    assert_eq!(v, H3::from([[1.0, 2.0, 3.0]]));

    let arr: [f32; 3] = v.into();
    assert_eq!([1.0, 2.0, 3.0], arr);
    let arr: [f32; 3] = (&v).into();
    assert_eq!([1.0, 2.0, 3.0], arr);
    let column: [[f32; 3]; 1] = (&v).into();
    assert_eq!([[1.0, 2.0, 3.0]], column);
    assert_eq!(&[1.0, 2.0, 3.0], v.as_ref());
}

#[test]
fn from_iter_pads_and_truncates() {
    assert_eq!(O3::new(1.0, 2.0, 0.0), [1.0, 2.0].into_iter().collect());
    assert_eq!(O2::new(1.0, 2.0), [1.0, 2.0, 3.0].into_iter().collect());
}

#[test]
fn iterates_in_order() {
    let v = O3::new(1.0, 2.0, 3.0);
    assert_eq!(vec![1.0, 2.0, 3.0], v.iter().copied().collect::<Vec<_>>());
    assert_eq!(vec![1.0, 2.0, 3.0], (&v).into_iter().collect::<Vec<_>>());
    assert_eq!(vec![1.0, 2.0, 3.0], v.into_iter().collect::<Vec<_>>());
}

#[test]
fn to_matrix_is_a_column() {
    assert_eq!(Matrix::new([[1.0, 2.0]]), O2::new(1.0, 2.0).to_matrix());
}

#[test]
fn point_appends_w_one() {
    assert_eq!(H4::from([1.0, 2.0, 3.0, 1.0]), H4::point([1.0, 2.0, 3.0]));
    assert_eq!(P3::from([1.0, 2.0, 1.0]), P3::point([1.0, 2.0]));
}

#[test]
fn direction_appends_w_zero() {
    assert_eq!(
        H4::from([1.0, 2.0, 3.0, 0.0]),
        H4::direction([1.0, 2.0, 3.0])
    );
    assert_eq!(P3::from([1.0, 2.0, 0.0]), P3::direction([1.0, 2.0]));
}

#[test]
fn point_minus_point_is_a_direction() {
    let offset = H4::point([4.0, 5.0, 6.0]) - H4::point([1.0, 1.0, 1.0]);
    assert_eq!(H4::direction([3.0, 4.0, 5.0]), offset);
}

#[test]
fn points_and_directions_in_const_contexts() {
    const P: P3 = P3::point([1.0, 2.0]);
    const D: P3 = P3::direction([1.0, 2.0]);
    assert_eq!([1.0, 2.0, 1.0], <[f32; 3]>::from(P));
    assert_eq!([1.0, 2.0, 0.0], <[f32; 3]>::from(D));
}

/// Whether `a` and `b` are the same angle up to whole turns.
fn same_angle(a: f32, b: f32) -> bool {
    let diff = (a - b).rem_euclid(TAU);
    diff < EPS || TAU - diff < EPS
}

#[test]
fn unit_axes() {
    assert_eq!(O2::new(1.0, 0.0), O2::X);
    assert_eq!(O2::new(0.0, 1.0), O2::Y);
    assert_eq!(-O2::X, O2::NEG_X);
    assert_eq!(-O2::Y, O2::NEG_Y);

    assert_eq!(O3::new(1.0, 0.0, 0.0), O3::X);
    assert_eq!(O3::new(0.0, 1.0, 0.0), O3::Y);
    assert_eq!(O3::new(0.0, 0.0, 1.0), O3::Z);
    assert_eq!(-O3::X, O3::NEG_X);
    assert_eq!(-O3::Y, O3::NEG_Y);
    assert_eq!(-O3::Z, O3::NEG_Z);
}

#[test]
fn hex_unit_axes_have_unit_length() {
    for v in [H2::X, H2::Y, H2::NEG_X, H2::NEG_Y] {
        assert!(approx(1.0, v.length()), "{v:?}");
    }
    for v in [H3::X, H3::Y, H3::Z, H3::NEG_X, H3::NEG_Y, H3::NEG_Z] {
        assert!(approx(1.0, v.length()), "{v:?}");
    }
}

#[test]
fn length_squared_uses_the_metric() {
    assert_eq!(25.0, O2::new(3.0, 4.0).length_squared());
    // 2q + r: 4 + 1 - 2 = 3, and q + r is a unit hex direction.
    assert!(approx(3.0, H2::new(2.0, 1.0).length_squared()));
    assert!(approx(1.0, H2::new(1.0, 1.0).length_squared()));
}

#[test]
fn orthonormal_angle_is_counter_clockwise_from_x() {
    assert_eq!(0.0, O2::X.to_angle());
    assert!(approx(FRAC_PI_2, O2::Y.to_angle()));
    assert!(approx(PI, O2::NEG_X.to_angle()));
    assert!(approx(-FRAC_PI_2, O2::NEG_Y.to_angle()));
    assert!(approx(FRAC_PI_4, O2::new(1.0, 1.0).to_angle()));
    assert!(approx(-3.0 * FRAC_PI_4, O2::new(-1.0, -1.0).to_angle()));
}

#[test]
fn hex_angle_is_the_true_angle() {
    // The six hex directions lie 60° apart, counter-clockwise from q.
    let directions = [
        (1.0, 0.0),
        (1.0, 1.0),
        (0.0, 1.0),
        (-1.0, 0.0),
        (-1.0, -1.0),
        (0.0, -1.0),
    ];
    for (i, (q, r)) in directions.into_iter().enumerate() {
        let angle = H2::new(q, r).to_angle();
        let expected = i as f32 * FRAC_PI_3;
        assert!(same_angle(expected, angle), "({q}, {r}): {angle}");
        assert!((-PI..=PI).contains(&angle), "({q}, {r}): {angle}");
    }
}

#[test]
fn angle_ignores_length() {
    let v = O2::new(-2.0, 3.0);
    assert!(approx(v.to_angle(), (4.0 * v).to_angle()));

    let h = H2::new(2.0, 1.0);
    assert!(approx(h.to_angle(), (0.25 * h).to_angle()));
}

#[test]
fn angle_of_zero_is_zero() {
    assert_eq!(0.0, O2::ZERO.to_angle());
    assert_eq!(0.0, H2::ZERO.to_angle());
}

#[test]
fn angle_inverts_rotation() {
    for theta in [-3.0, -1.2, 0.0, 0.4, FRAC_PI_2, 2.5, 3.1] {
        let orth = Rotation2D::<OrthSpace<2>>::from_radians(theta)
            .to_transform()
            .dot(&O2::X);
        let hex = Rotation2D::<HexSpace2D>::from_radians(theta)
            .to_transform()
            .dot(&H2::X);

        assert!(approx(theta, orth.to_angle()), "orthonormal, {theta}");
        assert!(approx(theta, hex.to_angle()), "hex, {theta}");
    }
}

#[test]
fn angle_between_is_unsigned_and_ignores_length() {
    assert!(approx(0.0, O3::X.angle_between(&(3.0 * O3::X))));
    assert!(approx(FRAC_PI_2, O3::X.angle_between(&(2.0 * O3::Y))));
    assert!(approx(FRAC_PI_2, O3::Y.angle_between(&O3::X)));
    assert!(approx(PI, O3::Z.angle_between(&O3::NEG_Z)));
}

#[test]
fn hex_angle_between_is_the_true_angle() {
    assert!(approx(2.0 * FRAC_PI_3, H3::X.angle_between(&H3::Y)));
    assert!(approx(
        FRAC_PI_3,
        H3::X.angle_between(&H3::new(1.0, 1.0, 0.0))
    ));
    assert!(approx(FRAC_PI_2, H3::Y.angle_between(&H3::Z)));
}

#[test]
fn angle_between_is_nan_for_a_zero_vector() {
    assert!(O3::ZERO.angle_between(&O3::X).is_nan());
    assert!(O3::X.angle_between(&O3::ZERO).is_nan());
}

#[test]
fn indexing_reads_and_writes_components() {
    let mut v = O3::new(1.0, 2.0, 3.0);
    assert_eq!(2.0, v[1]);

    v[2] = 5.0;
    assert_eq!(O3::new(1.0, 2.0, 5.0), v);
}

#[test]
#[should_panic]
fn indexing_out_of_bounds_panics() {
    let _ = O3::ZERO[3];
}

#[test]
fn equality_identifies_signed_zeros_and_nans() {
    assert_eq!(O2::new(0.0, 1.0), O2::new(-0.0, 1.0));
    assert_eq!(O2::new(f32::NAN, 1.0), O2::new(-f32::NAN, 1.0));
    assert_ne!(O2::new(1.0, 2.0), O2::new(1.0, 2.000_001));
}

#[test]
fn equal_vectors_hash_equally() {
    let v = O2::new(0.0, f32::NAN);
    let same = O2::new(-0.0, -f32::NAN);

    assert_eq!(v, same);
    assert_eq!(hash_of(&v), hash_of(&same));
    assert_ne!(hash_of(&O2::X), hash_of(&O2::Y));
}

#[test]
fn sums_owned_and_borrowed_vectors() {
    let vs = [H2::new(1.0, 2.0), H2::new(3.0, -1.0), H2::new(0.5, 0.5)];

    assert_eq!(H2::new(4.5, 1.5), vs.iter().sum());
    assert_eq!(H2::new(4.5, 1.5), vs.into_iter().sum());
    assert_eq!(H2::ZERO, std::iter::empty::<H2>().sum());
}
