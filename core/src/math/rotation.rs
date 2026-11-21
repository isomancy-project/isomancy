//! [`Rotation2D`] and [`Rotation3D`]: turns about the origin of a [`Space`],
//! convertible to a [`Transform`] that maps the space onto itself.
//!
//! A rotation is defined geometrically, in the orthonormal reference frame,
//! so it turns vectors by the true angle and keeps their true lengths even in
//! a skewed space such as [`HexSpace2D`](super::HexSpace2D): a 60° turn takes
//! the hex axis `q` to `q + r`.
//!
//! The two dimensions get their own types because they need different data:
//! a planar rotation is one angle, a spatial one an axis plus an angle.

use std::{hash::Hash, marker::PhantomData};

use bytemuck::{Pod, Zeroable};

use super::{op, Dot, Matrix, OrthSpace, Space, Transform, Vector};

/// A counter-clockwise rotation about the origin of the 2D space `S`.
///
/// Apply it through [`to_transform`](Rotation2D::to_transform).
///
/// ```
/// use isomancy_core::math::{consts::FRAC_PI_3, Dot, HexSpace2D, Rotation2D, Vector};
///
/// let sixth = Rotation2D::<HexSpace2D>::from_radians(FRAC_PI_3).to_transform();
/// let q = Vector::<HexSpace2D, 2>::new(1.0, 0.0);
/// let turned = sixth.dot(&q);
/// assert!((turned.x() - 1.0).abs() < 1e-6 && (turned.y() - 1.0).abs() < 1e-6);
/// ```
#[repr(transparent)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Rotation2D<S>
where
    S: Space<2>,
{
    radians: f32,
    _space: PhantomData<S>,
}

impl<S: Space<2>> Rotation2D<S> {
    /// A counter-clockwise rotation by `theta` radians.
    ///
    /// The angle is kept as given, not wrapped: turns by `θ` and `θ + 2π`
    /// act the same but do not compare equal.
    #[must_use]
    pub const fn from_radians(theta: f32) -> Self {
        Self {
            radians: theta,
            _space: PhantomData,
        }
    }

    /// The angle in radians, counter-clockwise.
    #[must_use]
    pub const fn radians(&self) -> f32 {
        self.radians
    }

    /// The transform that applies this rotation to vectors of `S`.
    #[must_use]
    pub fn to_transform(&self) -> Transform<S, S, 2, 2> {
        let (sin, cos) = self.radians.sin_cos();
        let rot = Matrix::<2, 2>::new([[cos, sin], [-sin, cos]]);
        Transform::new(rot)
    }
}

impl<S: Space<2>> Hash for Rotation2D<S> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        op::normalize_f32(self.radians).hash(state);
    }
}

impl<S: Space<2>> PartialEq for Rotation2D<S> {
    fn eq(&self, other: &Self) -> bool {
        op::normalize_f32(self.radians) == op::normalize_f32(other.radians)
    }
}

impl<S: Space<2>> Eq for Rotation2D<S> {}

/// A rotation about an axis through the origin of the 3D space `S`, stored
/// as a Rodrigues vector: its direction is the axis, its length the angle in
/// radians.
///
/// Positive angles follow the right-hand rule about the axis. Build one with
/// [`from_radians`](Rotation3D::from_radians) or directly from a Rodrigues
/// vector via [`From`]; apply it through
/// [`to_transform`](Rotation3D::to_transform).
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable, Hash)]
pub struct Rotation3D<S>(Vector<S, 3>)
where
    S: Space<3>;

impl<S: Space<3>> Rotation3D<S> {
    /// A rotation by `theta` radians about `axis`, following the right-hand
    /// rule.
    ///
    /// Only the direction of `axis` matters, not its length.
    ///
    /// # Panics
    ///
    /// Panics if `axis` has zero length, since it then has no direction.
    #[must_use]
    pub fn from_radians(axis: impl Into<Vector<S, 3>>, theta: f32) -> Self {
        let v = axis.into();
        assert!(v.length() > 0.0, "rotation axis has zero length");
        Self(theta / v.length() * v)
    }

    /// The transform that applies this rotation to vectors of `S`.
    ///
    /// Built with Rodrigues' formula `R = I + sin(θ)·K + (1 - cos(θ))·K²`, where
    /// `K` is the cross-product matrix of the unit axis in reference
    /// coordinates. A rotation by (nearly) zero radians is the identity.
    #[must_use]
    pub fn to_transform(&self) -> Transform<S, S, 3, 3> {
        // The metric length of `self.0` is its true length, i.e. the angle.
        let theta = self.0.length();
        if theta <= f32::EPSILON {
            return Transform::from(Matrix::IDENTITY);
        }

        let axis = S::BASIS
            .dot(&self.0.to_matrix())
            .to_vectors::<OrthSpace<3>>()[0];
        let u = axis / theta;
        let k = Matrix::<3, 3>::new([
            [0.0, u.z(), -u.y()],
            [-u.z(), 0.0, u.x()],
            [u.y(), -u.x(), 0.0],
        ]);
        let rot = Matrix::IDENTITY + theta.sin() * k + (1.0 - theta.cos()) * k.dot(&k);
        Transform::new(rot)
    }

    /// The angle of the rotation in radians: the true length of the
    /// Rodrigues vector, so never negative. A negative angle passed to
    /// [`from_radians`](Rotation3D::from_radians) shows up here as a positive
    /// one about the flipped axis.
    #[must_use]
    pub fn radians(&self) -> f32 {
        self.0.length()
    }

    /// The axis of the rotation, as a vector of true unit length in `S`.
    ///
    /// A rotation by zero radians has no axis; it yields `NaN` components.
    #[must_use]
    pub fn axis(&self) -> Vector<S, 3> {
        self.0 / self.radians()
    }
}

/// Reads `v` as a Rodrigues vector: its direction is the rotation axis, its
/// length the angle in radians.
impl<S: Space<3>> From<Vector<S, 3>> for Rotation3D<S> {
    fn from(v: Vector<S, 3>) -> Self {
        Self(v)
    }
}

/// Reads `v` as the components of a Rodrigues vector in `S`; see the
/// [`From<Vector>`] impl.
impl<S: Space<3>> From<[f32; 3]> for Rotation3D<S> {
    fn from(v: [f32; 3]) -> Self {
        Self(Vector::from(v))
    }
}
