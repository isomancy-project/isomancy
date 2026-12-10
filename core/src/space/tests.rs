//! Tests for the world-space aliases.

use isomancy_math::{Dot, Matrix};

use super::{WorldPoint, WorldToWorld, WorldVector};

#[test]
fn world_points_use_the_world_space() {
    let point = WorldPoint::new(1.0, 2.0, 3.0);
    assert_eq!((1.0, 2.0, 3.0), (point.x(), point.y(), point.z()));

    // The world basis is not orthonormal, so the identity map rounds.
    let identity = WorldToWorld::new(Matrix::IDENTITY);
    assert!((identity.dot(&point) - point).length() < 1e-5);
}

#[test]
fn world_points_and_vectors_are_one_type() {
    // A point plus a vector stays in the world space without a conversion.
    let moved: WorldPoint = WorldPoint::new(1.0, 2.0, 3.0) + WorldVector::Z;
    assert_eq!(WorldPoint::new(1.0, 2.0, 4.0), moved);
}
