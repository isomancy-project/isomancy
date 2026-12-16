//! Basic shapes, for props and for tests.
//!
//! Every shape rests on the ground: its lowest point is at `z = 0`, and it is
//! centered on the `z` axis. Angles and lengths are in orthonormal reference
//! coordinates, which the shapes convert with
//! [`from_reference`].
//!
//! Invalid parameters give [`BuildError::Parameter`] with the parameter's
//! name.

use std::collections::HashMap;

use isomancy_core::WorldPoint;
use isomancy_math::{
    consts::{GOLDEN_RATIO, PI, TAU},
    ConstZero,
};

use super::{build::fill_loop, from_reference, BuildError, Mesh, Triangle, Vertex};

/// A filled **regular polygon** in the plane `z = 0`, facing `+z`.
///
/// Its `corners` lie on a circle of `circumradius` around the origin. The
/// first is at the angle `first_corner`, in radians counter-clockwise from
/// `+x`, and the others follow counter-clockwise. It is a fan of triangles
/// around the center, shaded flat. Use it as the footprint of a [`prism`].
///
/// # Errors
///
/// [`BuildError::Parameter`] if there are fewer than 3 corners, the
/// circumradius is not finite and greater than 0, or `first_corner` is not
/// finite.
pub fn regular_polygon(
    corners: u32,
    circumradius: f32,
    first_corner: f32,
) -> Result<Mesh, BuildError> {
    if corners < 3 {
        return Err(BuildError::Parameter { name: "corners" });
    }
    if circumradius <= 0.0 || !circumradius.is_finite() {
        return Err(BuildError::Parameter {
            name: "circumradius",
        });
    }
    if !first_corner.is_finite() {
        return Err(BuildError::Parameter {
            name: "first_corner",
        });
    }
    let angle = TAU / corners as f32;
    let corners: Vec<_> = (0..corners)
        .map(|c| {
            let a = first_corner + c as f32 * angle;
            from_reference(circumradius * a.cos(), circumradius * a.sin(), 0.0)
        })
        .collect();
    let (vertices, indices) = fill_loop(&corners, WorldPoint::ZERO);
    Mesh::from_triangles(&indices, &vertices, 0.0)
}

/// A **prism**: `footprint` extruded by `height` along `+z`.
///
/// The footprint is a surface in the plane `z = 0` that faces `+z`, and it
/// may have holes. It becomes the top, a reversed copy the bottom, and a wall
/// rises along each of its boundary loops. Where wall faces meet at less than
/// `smooth_angle` (in radians), they share a smooth normal: 0 gives sharp
/// edges, [`PI`] a round wall.
///
/// # Errors
///
/// - [`BuildError::Parameter`] if `height` is not finite and greater than 0,
///   or `smooth_angle` is not finite.
/// - [`BuildError::Direction`] if a triangle of the footprint does not face
///   `+z`.
/// - [`BuildError::Boundary`] if the footprint's triangles wind in opposite
///   directions, or an edge belongs to more than two triangles.
/// - [`BuildError::TooLarge`] if the prism would exceed the mesh limits.
pub fn prism(footprint: &Mesh, height: f32, smooth_angle: f32) -> Result<Mesh, BuildError> {
    if height <= 0.0 || !height.is_finite() {
        return Err(BuildError::Parameter { name: "height" });
    }
    if !smooth_angle.is_finite() {
        return Err(BuildError::Parameter {
            name: "smooth_angle",
        });
    }
    footprint.extruded(from_reference(0.0, 0.0, height), smooth_angle)
}

/// A **cylinder** of `radius` and `height`, standing on the ground.
///
/// Its round side is a prism over a regular polygon of `segments` corners at
/// `radius`, shaded smooth; its top and bottom are flat.
///
/// # Errors
///
/// - [`BuildError::Parameter`] if `radius` or `height` is not finite and
///   greater than 0, or there are fewer than 3 segments.
/// - [`BuildError::TooLarge`] if the cylinder would exceed the mesh limits.
pub fn cylinder(radius: f32, height: f32, segments: u32) -> Result<Mesh, BuildError> {
    if radius <= 0.0 || !radius.is_finite() {
        return Err(BuildError::Parameter { name: "radius" });
    }
    if height <= 0.0 || !height.is_finite() {
        return Err(BuildError::Parameter { name: "height" });
    }
    if segments < 3 {
        return Err(BuildError::Parameter { name: "segments" });
    }
    let disc = regular_polygon(segments, radius, 0.0)?;
    let smooth_angle = PI; // Guarantees smoothing
    prism(&disc, height, smooth_angle)
}

/// A **sphere** of `radius` that rests on the ground, with smooth normals.
///
/// Its center is at `(0, 0, radius)`. It is an icosahedron whose faces are
/// split `subdivisions` times, with every vertex pushed out to the sphere.
/// Each subdivision splits every face into four, so `n` of them give
/// `10·4ⁿ + 2` vertices: 12, 42, 162, 642.
///
/// # Errors
///
/// - [`BuildError::Parameter`] if `radius` is not finite and greater than 0.
/// - [`BuildError::TooLarge`] if the sphere would have more than
///   [`MAX_MESH_VERTICES`](`super::MAX_MESH_VERTICES`) vertices. This is
///   checked before anything is built.
pub fn sphere(radius: f32, subdivisions: u32) -> Result<Mesh, BuildError> {
    if radius <= 0.0 || !radius.is_finite() {
        return Err(BuildError::Parameter { name: "radius" });
    }

    let Some(num_vertices) = 4_usize
        .checked_pow(subdivisions)
        .and_then(|p| p.checked_mul(10))
        .and_then(|v| v.checked_add(2))
    else {
        return Err(BuildError::TooLarge);
    };
    Mesh::check_vertices_length(num_vertices)?;

    let mut vertices: Vec<WorldPoint> = vec![
        from_reference(-1.0, GOLDEN_RATIO, 0.0),
        from_reference(1.0, GOLDEN_RATIO, 0.0),
        from_reference(-1.0, -GOLDEN_RATIO, 0.0),
        from_reference(1.0, -GOLDEN_RATIO, 0.0),
        from_reference(0.0, -1.0, GOLDEN_RATIO),
        from_reference(0.0, 1.0, GOLDEN_RATIO),
        from_reference(0.0, -1.0, -GOLDEN_RATIO),
        from_reference(0.0, 1.0, -GOLDEN_RATIO),
        from_reference(GOLDEN_RATIO, 0.0, -1.0),
        from_reference(GOLDEN_RATIO, 0.0, 1.0),
        from_reference(-GOLDEN_RATIO, 0.0, -1.0),
        from_reference(-GOLDEN_RATIO, 0.0, 1.0),
    ];
    vertices.reserve_exact(num_vertices - vertices.len());

    let mut indices = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];

    let mut midpoint_cache: HashMap<(u32, u32), u32> = HashMap::new();
    if subdivisions > 0 {
        midpoint_cache.reserve(30 * 4_usize.pow(subdivisions - 1));
    }

    /// The index of the midpoint between the vertices `i1` and `i2`. It is
    /// added on first use, so the faces on both sides of an edge share it.
    fn get_midpoint(
        i1: u32,
        i2: u32,
        cache: &mut HashMap<(u32, u32), u32>,
        vertices: &mut Vec<WorldPoint>,
    ) -> u32 {
        let key = if i1 > i2 { (i2, i1) } else { (i1, i2) };
        if let Some(&v) = cache.get(&key) {
            return v;
        }
        let mid = 0.5 * (vertices[i1 as usize] + vertices[i2 as usize]);
        let idx = vertices.len() as u32;
        vertices.push(mid);
        cache.insert(key, idx);
        idx
    }

    for _ in 0..subdivisions {
        let mut new_indices = Vec::<Triangle>::new();
        midpoint_cache.clear();
        for face in indices {
            let (v1, v2, v3) = (face[0], face[1], face[2]);
            let a = get_midpoint(v1, v2, &mut midpoint_cache, &mut vertices);
            let b = get_midpoint(v2, v3, &mut midpoint_cache, &mut vertices);
            let c = get_midpoint(v1, v3, &mut midpoint_cache, &mut vertices);
            new_indices.extend_from_slice(&[[v1, a, c], [v2, b, a], [v3, c, b], [a, b, c]]);
        }
        indices = new_indices;
    }

    let vertices = vertices
        .iter()
        .map(|&v| {
            let direction = v.normalize();
            let position = radius * (direction + from_reference(0.0, 0.0, 1.0));
            Vertex {
                position,
                direction,
            }
        })
        .collect();

    let indices = indices.as_flattened().to_vec();
    Mesh::new(vertices, indices)
}

#[cfg(test)]
mod tests;
