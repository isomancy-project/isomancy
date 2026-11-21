//! Integration tests: properties that hold across vectors, matrices, spaces
//! and transforms working together.

use isomancy_core::math::{
    consts::SQRT_3, ConstZero, Dot, HexSpace2D, HexSpace3D, HexSpaceFull, Matrix, OrthSpace,
    Transform, Vector,
};

use crate::common::{approx, assert_close, rows, H2, H3, O2, P3};

type HexToOrth3 = Transform<HexSpace3D, OrthSpace<3>, 3, 3>;
type OrthToHex3 = Transform<OrthSpace<3>, HexSpace3D, 3, 3>;

const SAMPLES: [[f32; 3]; 5] = [
    [1.0, 2.0, 3.0],
    [3.0, 2.0, 1.0],
    [-2.0, 0.5, 4.0],
    [0.0, -1.5, -1.0],
    [2.5, 2.5, 0.0],
];

fn to_orth() -> HexToOrth3 {
    HexToOrth3::new(Matrix::IDENTITY)
}

fn pairs() -> impl Iterator<Item = (H3, H3)> {
    SAMPLES
        .into_iter()
        .flat_map(|a| SAMPLES.map(|b| (H3::from(a), H3::from(b))))
}

#[test]
fn change_of_basis_round_trips() {
    let to_hex = OrthToHex3::new(Matrix::IDENTITY);
    let round_trip = to_hex.dot(&to_orth());

    assert_close(Matrix::from(round_trip), Matrix::<3, 3>::IDENTITY);
    for sample in SAMPLES {
        let v = H3::from(sample);
        assert_close(to_hex.dot(&to_orth().dot(&v)), v);
    }
}

#[test]
fn hex_dot_matches_the_orthonormal_dot() {
    for (u, v) in pairs() {
        let orth = to_orth().dot(&u).dot(&to_orth().dot(&v));
        assert!(approx(orth, u.dot(&v)), "{u:?} · {v:?}");
    }
}

#[test]
fn hex_length_is_preserved_by_change_of_basis() {
    for sample in SAMPLES {
        let v = H3::from(sample);
        assert!(approx(v.length(), to_orth().dot(&v).length()), "{v:?}");
    }
}

#[test]
fn hex_cross_matches_the_orthonormal_cross() {
    for (u, v) in pairs() {
        let orth = to_orth().dot(&u).cross(&to_orth().dot(&v));
        assert_close(to_orth().dot(&u.cross(&v)), orth);
    }
}

#[test]
fn hex_cross_is_perpendicular_to_both_inputs() {
    for (u, v) in pairs() {
        let w = u.cross(&v);
        assert!(approx(0.0, w.dot(&u)), "{u:?} × {v:?} ⟂ u");
        assert!(approx(0.0, w.dot(&v)), "{u:?} × {v:?} ⟂ v");
    }
}

#[test]
fn hex_cross_obeys_lagrange_identity() {
    // |u × v|² = |u|²·|v|² - (u·v)²
    for (u, v) in pairs() {
        let w = u.cross(&v);
        let expected = u.dot(&u) * v.dot(&v) - u.dot(&v) * u.dot(&v);
        let relative = (w.dot(&w) - expected).abs() / expected.max(1.0);
        assert!(relative < 1e-5, "{u:?} × {v:?}");
    }
}

#[test]
fn space_gram_matrix_is_the_basis_dot_products() {
    let basis = Matrix::<2, 2>::IDENTITY.to_vectors::<HexSpace2D>();
    for (i, a) in basis.iter().enumerate() {
        for (j, b) in basis.iter().enumerate() {
            let gram = <HexSpace2D as isomancy_core::math::Space<2>>::GRAM_MATRIX;
            assert!(approx(gram.const_ref()[i][j], a.dot(b)));
        }
    }
}

#[test]
fn matrix_times_inverse_is_identity() {
    let m = Matrix::new([
        [1.0, 2.0, 3.0, 4.0],
        [3.0, 1.0, -1.0, -3.0],
        [5.0, 3.0, 3.0, 5.0],
        [-7.0, 2.0, 0.0, -5.0],
    ]);
    let Some(inv) = m.inverse() else {
        panic!("{m:?} is invertible");
    };

    assert_close(m.dot(&inv), Matrix::<4, 4>::IDENTITY);
    assert_close(inv.dot(&m), Matrix::<4, 4>::IDENTITY);
    assert!(approx(1.0, m.det() * inv.det()));
}

#[test]
fn product_rules() {
    let a = Matrix::new([[1.0, 2.0, 0.5], [0.0, -1.0, 3.0], [2.0, 1.0, 1.0]]);
    let b = Matrix::new([[2.0, 0.0, 1.0], [1.0, 1.0, 0.0], [-1.0, 2.0, 3.0]]);

    assert_close(a.dot(&b).transpose(), b.transpose().dot(&a.transpose()));
    let det_product = a.dot(&b).det();
    assert!((det_product - a.det() * b.det()).abs() < 1e-4);
}

#[test]
fn transform_composition_matches_sequential_application() {
    let rotate =
        Transform::<OrthSpace<2>, OrthSpace<2>, 2, 2>::new(rows([[0.0, -1.0], [1.0, 0.0]]));
    let to_hex = Transform::<OrthSpace<2>, HexSpace2D, 2, 2>::new(Matrix::IDENTITY);
    let hex_to_orth = Transform::<HexSpace2D, OrthSpace<2>, 2, 2>::new(Matrix::IDENTITY);
    // Rotate a hex vector by 90° in the reference frame, staying in hex space.
    let rotate_hex = to_hex.dot(&rotate).dot(&hex_to_orth);

    for (q, r) in [(1.0, 0.0), (0.0, 1.0), (2.0, -1.0)] {
        let v = H2::new(q, r);
        let sequential = to_hex.dot(&rotate.dot(&hex_to_orth.dot(&v)));
        assert_close(rotate_hex.dot(&v), sequential);
        assert!(
            approx(v.length(), rotate_hex.dot(&v).length()),
            "rotation keeps length"
        );
        assert!(approx(0.0, v.dot(&rotate_hex.dot(&v))), "rotated by 90°");
    }
}

#[test]
fn translation_moves_points_but_not_directions() {
    type Move = Transform<crate::common::Plane, crate::common::Plane, 3, 3>;
    // Scale by 2, then shift by (10, 20).
    let scale = Matrix::<2, 2>::IDENTITY * 2.0;
    let m = Move::from(Matrix::homogeneous(&scale, &O2::new(10.0, 20.0)));

    assert_eq!(P3::point([12.0, 22.0]), m.dot(&P3::point([1.0, 1.0])));
    assert_eq!(P3::direction([2.0, 2.0]), m.dot(&P3::direction([1.0, 1.0])));
}

#[test]
fn homogeneous_map_preserves_point_differences() {
    type Move = Transform<crate::common::Plane, crate::common::Plane, 3, 3>;
    let a = rows([[0.0, -1.0], [1.0, 0.0]]);
    let m = Move::from(Matrix::homogeneous(&a, &O2::new(3.0, -4.0)));
    let (p, q) = (P3::point([1.0, 2.0]), P3::point([-3.0, 5.0]));

    // T(p) - T(q) = T(p - q): the translation cancels.
    assert_close(m.dot(&p) - m.dot(&q), m.dot(&(p - q)));
}

#[test]
fn homogeneous_change_of_basis_translates_in_the_reference_frame() {
    type H4 = Vector<HexSpaceFull, 4>;
    type HexToWorld = Transform<HexSpaceFull, OrthSpace<4>, 4, 4>;
    // The map is given in reference coordinates: identity plus a shift.
    let shift = Vector::<OrthSpace<3>, 3>::new(10.0, 20.0, 30.0);
    let to_world = HexToWorld::new(Matrix::homogeneous(&Matrix::<3, 3>::IDENTITY, &shift));

    // The r axis lands at 120° from x, shifted; as a direction it is not.
    let r = [0.0, 1.0, 0.0];
    assert_close(
        to_world.dot(&H4::point(r)),
        [9.5, 20.0 + SQRT_3 / 2.0, 30.0, 1.0],
    );
    assert_close(
        to_world.dot(&H4::direction(r)),
        [-0.5, SQRT_3 / 2.0, 0.0, 0.0],
    );
    assert_close(to_world.dot(&H4::ZERO), [0.0; 4]);
}
