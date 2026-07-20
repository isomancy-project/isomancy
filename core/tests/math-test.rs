//! Integration tests for `isomancy_core::math` (R16: each engine crate carries its own).

use isomancy_core::math::{hex_to_screen, screen_to_hex, FHex, IHex, Vec2};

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
