//! The world-space aliases: points, vectors and transforms in [`WorldSpace`].

use isomancy_math::{Transform, Vector};
use isomancy_setup::WorldSpace;

/// 3D point in the world space.
pub type WorldPoint = Vector<WorldSpace, 3>;

/// 3D vector in the world space.
pub type WorldVector = Vector<WorldSpace, 3>;

/// A linear map within the world space, to scale, rotate or shear an object.
///
/// It cannot translate; add a [`WorldVector`] to move a point.
pub type WorldToWorld = Transform<WorldSpace, WorldSpace, 3, 3>;

#[cfg(test)]
mod tests;
