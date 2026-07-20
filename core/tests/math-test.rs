//! Integration tests for `isomancy_core::math` (R16: each engine crate carries its own).

use isomancy_core::math::{hex_to_screen, screen_to_hex, Cross, Dot, FHex, GramMatrix, IHex, Vec2};

#[test]
fn eq_and_new() {
    assert_eq!(IHex::new(1, 2, 0), IHex::new(1, 2, 0));
    assert_ne!(IHex::new(1, 2, 0), IHex::new(1, 2, 1));
}

#[test]
fn arithmetic_ops() {
    let a = IHex::new(1, 2, 3);
    let b = IHex::new(3, -5, 1);
    assert_eq!(a + b, IHex::new(4, -3, 4));
    assert_eq!(a - b, IHex::new(-2, 7, 2));
    assert_eq!(a * 2, IHex::new(2, 4, 6));
    assert_eq!(a - a, IHex::new(0, 0, 0));
}

#[test]
fn distance_is_symmetric_and_zero_on_self() {
    let a = FHex::new(1.0, -3.0, 0.0);
    let b = FHex::new(-2.0, 4.0, 0.0);
    assert_eq!(a.distance(a), 0.0);
    assert_eq!(a.distance(b), b.distance(a));
}

#[test]
fn distance_along_q_axis_counts_steps() {
    let o = FHex::new(0.0, 0.0, 0.0);
    assert_eq!(o.distance(FHex::new(1.0, 0.0, 0.0)), 1.0);
    assert_eq!(o.distance(FHex::new(3.0, 0.0, 0.0)), 3.0);
}

#[test]
fn neighbors_match_indexed_directions() {
    let h = IHex::new(2, -1, 0);
    let ns = h.neighbors();
    assert_eq!(ns.len(), 6);
    for (i, n) in ns.iter().enumerate() {
        assert_eq!(
            h.neighbor(i),
            *n,
            "neighbor({i}) must match neighbors()[{i}]"
        );
        assert_ne!(*n, h, "a neighbor is never the hex itself");
    }
    // All six are distinct.
    for i in 0..6 {
        for j in (i + 1)..6 {
            assert_ne!(ns[i], ns[j]);
        }
    }
}

#[test]
fn all_neighbors_are_one_unit_away() {
    // With DIRECTIONS matching the 120° basis, every neighbor is distance 1.
    let o = IHex::new(0, 0, 0);
    for i in 0..6 {
        let d = o.neighbor(i).distance(o);
        assert!(
            (d - 1.0).abs() < 1e-5,
            "neighbor {i} is {d} away, expected 1"
        );
    }
}

#[test]
fn ihex_has_distance_and_projection() {
    // i32 hexes now measure and project directly — no `.to_fhex()` needed.
    assert_eq!(IHex::new(0, 0, 0).distance(IHex::new(3, 0, 0)), 3.0);
    let size = Vec2::splat(12.0);
    let h = IHex::new(2, -1, 0);
    assert_eq!(h.to_vec2(size), h.to_fhex().to_vec2(size));
}

#[test]
fn neighbor_index_wraps() {
    let h = IHex::new(0, 0, 0);
    assert_eq!(h.neighbor(6), h.neighbor(0));
    assert_eq!(h.neighbor(13), h.neighbor(1));
}

#[test]
fn to_ihex_snaps_to_nearest_tile() {
    assert_eq!(FHex::new(1.1, -0.9, 0.2).to_ihex(), IHex::new(1, -1, 0));
    // Exact integers survive the f32 round-trip.
    let h = IHex::new(-4, 7, 2);
    assert_eq!(h.to_fhex().to_ihex(), h);
}

#[test]
fn q_axis_maps_to_x_only() {
    // q must move only along screen-x; r carries the vertical component.
    let size = Vec2::splat(10.0);
    let along_q = hex_to_screen(FHex::new(1.0, 0.0, 0.0), size);
    assert_eq!(along_q.y, 0.0, "moving along q must not change screen-y");
    assert!(along_q.x > 0.0);
}

#[test]
fn hex_screen_round_trips() {
    let size = Vec2::splat(24.0);
    for q in -8..=8 {
        for r in -8..=8 {
            let h = IHex::new(q, r, 0);
            let screen = hex_to_screen(h.to_fhex(), size);
            assert_eq!(
                screen_to_hex(screen, size).to_ihex(),
                h,
                "round-trip failed for {h:?}"
            );
        }
    }
}

#[test]
fn screen_to_hex_snaps_near_center() {
    let size = Vec2::splat(24.0);
    let center = hex_to_screen(IHex::new(2, -1, 0).to_fhex(), size);
    // A small nudge off-center still lands on the same hex.
    let nudged = center + Vec2::new(2.0, -1.0);
    assert_eq!(screen_to_hex(nudged, size).to_ihex(), IHex::new(2, -1, 0));
}

#[test]
fn vec2_reexport_is_usable() {
    let v = Vec2::new(3.0, 4.0);
    assert_eq!(v.length(), 5.0);
}

// --- Metric-tensor dot & cross ---------------------------------------------
//
// `dot`/`cross` are `HexVec` methods (via the `Dot`/`Cross` traits) using the
// 120° hex metric. `dot` returns `f32`; `cross` returns an `FHex` (a hex
// vector). `GramMatrix::METRIC_TENSOR` exposes the metric for the sanity check.

const EPS: f32 = 1e-5;
const HALF_SQRT_3: f32 = 0.866_025_4; // √3 / 2 — the 120° hex unit-cell area.

const E_Q: FHex = FHex::new(1.0, 0.0, 0.0);
const E_R: FHex = FHex::new(0.0, 1.0, 0.0);
const E_H: FHex = FHex::new(0.0, 0.0, 1.0);

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

fn approx_hex(a: FHex, b: FHex) -> bool {
    approx(a.q(), b.q()) && approx(a.r(), b.r()) && approx(a.h(), b.h())
}

#[test]
fn metric_tensor_encodes_the_120_degree_basis() {
    // |e_q| = |e_r| = |e_h| = 1, e_q·e_r = cos120° = -1/2, h orthogonal.
    assert_eq!(
        <FHex as GramMatrix>::METRIC_TENSOR,
        [[1.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 1.0]]
    );
}

#[test]
fn dot_of_basis_vectors_follows_the_metric() {
    assert!(approx(E_Q.dot(E_Q), 1.0));
    assert!(approx(E_R.dot(E_R), 1.0));
    assert!(approx(E_H.dot(E_H), 1.0));
    assert!(
        approx(E_Q.dot(E_R), -0.5),
        "120° axes: e_q·e_r = cos120° = -1/2"
    );
    assert!(
        approx(E_Q.dot(E_H), 0.0),
        "height is orthogonal to the ground plane"
    );
    assert!(approx(E_R.dot(E_H), 0.0));
}

#[test]
fn dot_is_symmetric() {
    let a = FHex::new(2.0, -1.0, 3.0);
    let b = FHex::new(-4.0, 5.0, 1.0);
    assert!(approx(a.dot(b), b.dot(a)));
}

#[test]
fn dot_with_self_matches_squared_distance() {
    // Independent cross-check: v·v (metric) must equal distance(v, 0)².
    let v = FHex::new(2.0, -1.0, 1.0);
    let squared_norm = v.dot(v); // 4+1+1-(-2) = 8
    let d = v.distance(FHex::new(0.0, 0.0, 0.0));
    assert!(approx(squared_norm, 8.0));
    assert!(approx(squared_norm, d * d));
}

#[test]
fn cross_of_basis_is_right_handed() {
    // e_q × e_r points along +h (up), with magnitude = unit-cell area √3/2.
    assert!(approx_hex(E_Q.cross(E_R), FHex::new(0.0, 0.0, HALF_SQRT_3)));
}

#[test]
fn cross_of_ground_vectors_is_vertical() {
    // Two vectors in the h = 0 plane cross to a purely vertical (h) vector.
    let u = FHex::new(3.0, 1.0, 0.0);
    let v = FHex::new(-2.0, 4.0, 0.0);
    let c = u.cross(v);
    assert!(
        approx(c.q(), 0.0),
        "q component should vanish, got {}",
        c.q()
    );
    assert!(
        approx(c.r(), 0.0),
        "r component should vanish, got {}",
        c.r()
    );
    assert!(!approx(c.h(), 0.0), "h component should be non-zero");
}

#[test]
fn cross_is_metric_orthogonal_to_its_inputs() {
    // The defining property of a cross product, checked in the hex metric.
    let u = FHex::new(2.0, -1.0, 1.0);
    let v = FHex::new(0.0, 3.0, 2.0);
    let c = u.cross(v);
    assert!(approx(c.dot(u), 0.0), "u·(u×v) = {}", c.dot(u));
    assert!(approx(c.dot(v), 0.0), "v·(u×v) = {}", c.dot(v));
}

#[test]
fn cross_magnitude_satisfies_lagrange_identity() {
    // |u×v|² = |u|²|v|² − (u·v)², all norms taken in the metric. The magnitudes
    // here are ~88, so compare with a *relative* tolerance — an absolute 1e-5 is
    // below f32's resolution at this scale (and const_sqrt is ~1 ULP off
    // f32::sqrt, which the cross magnitude then squares).
    let u = FHex::new(2.0, -1.0, 1.0);
    let v = FHex::new(0.0, 3.0, 2.0);
    let c = u.cross(v);
    let lhs = c.dot(c);
    let rhs = u.dot(u) * v.dot(v) - u.dot(v).powi(2);
    assert!(
        (lhs - rhs).abs() <= 1e-4 * rhs.abs(),
        "|u×v|² = {lhs}, RHS = {rhs}"
    );
}

#[test]
fn cross_is_anti_commutative() {
    let u = FHex::new(2.0, -1.0, 1.0);
    let v = FHex::new(0.0, 3.0, 2.0);
    assert!(approx_hex(u.cross(v), v.cross(u) * -1.0));
}

#[test]
fn cross_of_parallel_vectors_is_zero() {
    let u = FHex::new(2.0, -1.0, 1.0);
    assert!(approx_hex(u.cross(u * 2.0), FHex::new(0.0, 0.0, 0.0)));
}
