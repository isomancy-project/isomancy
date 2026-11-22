//! Procedural meshes for the 3D scene, plus the shared [`Vertex`] format.
//!
//! Everything the renderer draws is an instanced mesh: a small CPU-built
//! vertex/index pair, uploaded once and reused for every instance of a
//! [`ShapeKind`](crate::scene::ShapeKind). Vertices carry a normal for shading;
//! flat-faced shapes duplicate corners per face for **face normals** (so faces
//! shade distinctly), while the round shapes use **smooth normals** (radial /
//! normalized position) shared across faces.
//!
//! All shapes sit on the ground: their base is at `z = 0` and they extend up, so
//! an instance's translation drops the base onto its tile. Sizes are in grid
//! units, chosen to sit sensibly on a 1-unit hex step.
//!
//! Positions and normals are stored in hex [`WorldSpace`] coordinates. Shapes
//! described in Cartesian coordinates must be converted with
//! [`from_reference`], or they come out skewed.

use std::collections::{BTreeMap, HashMap};

use bytemuck::{Pod, Zeroable};
use isomancy_core::math::{
    consts::{FRAC_2_SQRT_3, FRAC_PI_3, FRAC_PI_6, GOLDEN_RATIO, TAU},
    ConstZero, Dot, Matrix, OrthSpace, Rotation3D, Transform, Vector,
};

use super::{WorldPoint, WorldSpace, WorldVector};

/// The hex slab's inradius, half a hex step: adjacent slabs (1 grid unit apart)
/// share a flat side, so they tessellate.
const HEX_SLAB_RADIUS: f32 = 0.5;

/// A single mesh vertex: a position and a normal, both in the mesh's own
/// **model space** (base at `z = 0`, extending up).
///
/// Plain-old-data so it can be cast straight to bytes for a vertex buffer. Flat
/// shapes duplicate corners so each carries its face normal; round shapes share
/// a smooth (normalized) normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct Vertex {
    /// Model-space position.
    pub position: WorldPoint,
    /// Model-space normal. The shader normalizes it again after transforming it.
    pub direction: WorldVector,
}

impl Vertex {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

    /// The vertex buffer layout: per-vertex `position` (loc 0) + `direction`
    /// (loc 1).
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &Self::ATTRS,
    };
}

/// Three indices into a list of points, counter-clockwise seen from outside.
type Triangle = [u16; 3];

/// A vertex at `position` with the normal `direction` (both model space).
fn vert(position: impl Into<WorldPoint>, direction: impl Into<WorldVector>) -> Vertex {
    Vertex {
        position: position.into(),
        direction: direction.into(),
    }
}

/// The world-space (hex) vector at the orthonormal reference coordinates
/// `(x, y, z)`. Use it for shapes described in Cartesian coordinates.
fn from_reference(x: f32, y: f32, z: f32) -> WorldVector {
    const { Transform::<OrthSpace<3>, WorldSpace, 3, 3>::new(Matrix::IDENTITY) }.dot(&Vector::<
        OrthSpace<3>,
        3,
    >::new(
        x, y, z
    ))
}

/// The hexagonal footprint with **inradius** `radius` (center to side) in grid
/// units. Corners are counter-clockwise from 30° in 60° steps.
/// Matching [core](isomancy_core::math)'s hex basis, so a horizontal neighbour sits
/// across the vertical right edge.
fn hex_corners(radius: f32) -> [WorldPoint; 6] {
    let mut corners = [WorldPoint::ZERO; 6];
    let u = Vector::<WorldSpace, 3>::new(radius * FRAC_2_SQRT_3, 0.0, 0.0);
    for (i, corner) in corners.iter_mut().enumerate() {
        let angle = FRAC_PI_6 + i as f32 * FRAC_PI_3;
        let rot = Rotation3D::<WorldSpace>::from_radians([0.0, 0.0, 1.0], angle);
        *corner = rot.to_transform().dot(&u);
    }
    corners
}

/// Build a surface from `triangles`, which index into `pts`.
///
/// The normal of a triangle `a, b, c` is `ab × ac`. Triangles that meet at a
/// point share a vertex there if the angle between the vertex's normal so far
/// and the triangle's normal is ***less than*** `phi` (in radians); their
/// normals are summed, so larger triangles weigh more. Otherwise the triangle
/// gets its own copy of the point, so `phi == 0` gives flat shading.
/// Degenerate triangles are skipped.
///
/// The new vertices are in a different order than `pts`: do not use indices
/// into `pts` to look them up. `pts` must hold unique points.
fn create_mesh<const NORMALIZE: bool>(
    triangles: &[Triangle],
    pts: &[WorldPoint],
    phi: f32,
) -> (Vec<Vertex>, Vec<u16>) {
    let cos_phi = phi.cos();
    let mut mesh: Vec<Vertex> = Vec::new();
    let mut new_idx: Vec<u16> = Vec::new();
    let mut idx_lut: HashMap<WorldPoint, Vec<u16>> = HashMap::new();
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| pts[i as usize]);
        let direction = (b - a).cross(&(c - a));
        if direction.length_squared() == 0.0 {
            continue;
        }
        for position in [a, b, c] {
            merge_or_create_vertex(
                &mut idx_lut,
                &mut mesh,
                &mut new_idx,
                position,
                direction,
                cos_phi,
            );
        }
    }

    if NORMALIZE {
        for vertex in &mut mesh {
            vertex.direction = vertex.direction.normalize();
        }
    }

    (mesh, new_idx)
}

fn merge_or_create_vertex(
    idx_lut: &mut HashMap<WorldPoint, Vec<u16>>,
    v: &mut Vec<Vertex>,
    idx: &mut Vec<u16>,
    position: WorldPoint,
    direction: WorldVector,
    cos_phi: f32,
) {
    let mut i = v.len() as u16;
    let candidates = idx_lut.entry(position).or_default();
    let dir_length = direction.length();
    for &point in candidates.iter() {
        let vertex = &mut v[point as usize];
        let cos_angle = vertex.direction.dot(&direction) / (vertex.direction.length() * dir_length);
        // Rounding can push the cosine past 1, which would merge faces even at
        // `phi == 0`.
        if cos_angle.min(1.0) > cos_phi {
            i = point;
            vertex.direction += direction;
            break;
        }
    }
    if i == v.len() as u16 {
        candidates.push(i);
        v.push(vert(position, direction));
    }
    idx.push(i);
}

fn join_meshes(meshes: &[(Vec<Vertex>, Vec<u16>)]) -> (Vec<Vertex>, Vec<u16>) {
    let mut mesh = Vec::new();
    let mut idx = Vec::new();
    for (vertice, i) in meshes.iter() {
        let base = mesh.len() as u16;
        mesh.extend(vertice);
        idx.extend(i.iter().map(|v| v + base));
    }
    (mesh, idx)
}

/// Extrude a `footprint` along `w` into a closed solid with a bottom, a top and
/// a wall along every boundary loop, so the footprint may have holes.
///
/// The `triangles` index into `footprint` and must wind counter-clockwise seen
/// from the side `w` points to. `phi` is used as in [`create_mesh`].
///
/// # Panics
///
/// If [`boundary_loops`] rejects the footprint's boundary.
fn extrusion_from_footprint(
    triangles: &[Triangle],
    footprint: &[WorldPoint],
    w: WorldVector,
    phi: f32,
) -> (Vec<Vertex>, Vec<u16>) {
    let mut loops: Vec<WorldPoint> = Vec::new();
    let mut walls: Vec<Triangle> = Vec::new();
    let (mesh, mesh_idx) = create_mesh::<true>(triangles, footprint, phi);

    for l in boundary_loops(&detect_boundary_edges(triangles)) {
        let base = loops.len() as u16;
        let cap = 2 * l.len() as u16;
        for (i, &p) in l.iter().enumerate() {
            let bottom = base + 2 * i as u16;
            let next_bottom = base + (2 * i as u16 + 2) % cap;
            let (top, next_top) = (bottom + 1, next_bottom + 1);
            walls.push([bottom, next_bottom, next_top]);
            walls.push([bottom, next_top, top]);
            let corner = footprint[p as usize];
            loops.extend([corner, corner + w]);
        }
    }

    let top_mesh: (Vec<Vertex>, Vec<u16>) = (
        mesh.iter()
            .map(|vertex| vert(vertex.position + w, vertex.direction))
            .collect(),
        mesh_idx.clone(),
    );
    let bot_mesh: (Vec<Vertex>, Vec<u16>) = (
        mesh.iter()
            .map(|vertex| vert(vertex.position, -vertex.direction))
            .collect(),
        mesh_idx.iter().rev().copied().collect(),
    );

    join_meshes(&[bot_mesh, top_mesh, create_mesh::<true>(&walls, &loops, phi)])
}

/// The edges that belong to only one triangle, in that triangle's winding
/// direction and in no particular order.
fn detect_boundary_edges(triangles: &[Triangle]) -> Vec<(u16, u16)> {
    struct Edge {
        original: (u16, u16),
        sorted: (u16, u16),
    }
    let edge_between = |x: u16, y: u16| -> Edge {
        Edge {
            original: (x, y),
            sorted: (x.min(y), x.max(y)),
        }
    };
    let mut edges: HashMap<(u16, u16), Vec<(u16, u16)>> =
        HashMap::with_capacity(3 * triangles.len());
    for &[a, b, c] in triangles {
        let pairs = [edge_between(a, b), edge_between(b, c), edge_between(c, a)];
        pairs.iter().for_each(|pair| {
            edges.entry(pair.sorted).or_default().push(pair.original);
        });
    }
    edges
        .values()
        .filter_map(|edge| {
            if edge.len() > 1 {
                None
            } else {
                Some(edge.clone())
            }
        })
        .flatten()
        .collect()
}

/// Chain directed boundary edges into closed loops, keeping their direction.
///
/// The result does not depend on the order of `boundary_edges`: every loop
/// starts at its lowest index, and the loops are sorted by that index.
///
/// # Panics
///
/// If two loops touch at a vertex, or the edges do not form closed loops (e.g.
/// because neighbouring triangles wind in opposite directions).
fn boundary_loops(boundary_edges: &[(u16, u16)]) -> Vec<Vec<u16>> {
    let mut next: BTreeMap<u16, u16> = BTreeMap::new();
    for &(from, to) in boundary_edges {
        let previous = next.insert(from, to);
        assert!(previous.is_none(), "boundary loops touch at vertex {from}");
    }

    let mut loops = Vec::new();
    while let Some((start, mut curr)) = next.pop_first() {
        let mut vertices = vec![start];
        while curr != start {
            vertices.push(curr);
            curr = next
                .remove(&curr)
                .expect("boundary edges must form closed loops");
        }
        loops.push(vertices);
    }
    loops
}

/// Fill the loop `l` with a fan of triangles around `c`, which is appended to
/// the points. The triangles wind in the direction of the loop.
fn fill_loop(l: &[WorldPoint], c: WorldPoint) -> (Vec<WorldPoint>, Vec<Triangle>) {
    let mut corners = Vec::from(l);
    let cap = corners.len() as u16;
    let triangles = (0..cap).map(|i| [cap, i, (i + 1) % cap]).collect();
    corners.push(c);
    (corners, triangles)
}

fn create_hex_slab(r: f32, h: f32) -> (Vec<Vertex>, Vec<u16>) {
    let (corners, triangles) = fill_loop(&hex_corners(r), WorldPoint::ZERO);
    extrusion_from_footprint(&triangles, &corners, WorldVector::new(0.0, 0.0, h), 0.0)
}

/// A **unit-height hexagonal prism** spanning `z ∈ [0, 1]` - the ground/terrain
/// tile. Inradius [`HEX_SLAB_RADIUS`] so tiles tessellate; the instance
/// scales `z` to encode height, so the mesh is always one unit tall.
#[must_use]
pub fn hex_slab() -> (Vec<Vertex>, Vec<u16>) {
    create_hex_slab(HEX_SLAB_RADIUS, 1.0)
}

/// A little **house**: a hexagonal prism (0.8 wide) under a hexagonal pyramid
/// roof that overhangs it by 0.1 on every side, 1.15 tall in total.
#[must_use]
pub fn house() -> (Vec<Vertex>, Vec<u16>) {
    let (radius, height, eave, apex) = (0.4, 1.0, 0.1, 1.15);
    let house = create_hex_slab(radius, height);
    let roof_c = WorldVector::new(0.0, 0.0, height);
    let roof_h = WorldVector::new(0.0, 0.0, apex - height);

    let roof_r = radius + eave;
    let mut roof_corners = hex_corners(roof_r);
    roof_corners.iter_mut().for_each(|v| *v += roof_c);
    let mut roof_bottom = fill_loop(&roof_corners, roof_c);
    // Flip the winding of every triangle, so the underside faces down.
    roof_bottom.1.iter_mut().for_each(|t| t.reverse());
    let roof_top = fill_loop(&roof_corners, roof_c + roof_h);
    join_meshes(&[
        house,
        create_mesh::<true>(&roof_bottom.1, &roof_bottom.0, 0.0),
        create_mesh::<true>(&roof_top.1, &roof_top.0, 0.0),
    ])
}

/// A capped **cylinder**: radius ~0.4, height 1, 24 radial segments. Smooth
/// (radial) side normals; flat cap normals.
#[must_use]
pub fn cylinder() -> (Vec<Vertex>, Vec<u16>) {
    const SEGMENTS: u16 = 24;
    let (r, h) = (0.4, 1.0);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for i in 0..=SEGMENTS {
        let angle = f32::from(i) / f32::from(SEGMENTS) * TAU;
        let (c, s) = (angle.cos(), angle.sin());
        let normal = from_reference(c, s, 0.0);
        v.push(vert(from_reference(r * c, r * s, 0.0), normal));
        v.push(vert(from_reference(r * c, r * s, h), normal));
    }
    for i in 0..SEGMENTS {
        let b = i * 2;
        idx.extend_from_slice(&[b, b + 2, b + 3, b, b + 3, b + 1]);
    }
    push_disc(&mut v, &mut idx, r, h, SEGMENTS, true);
    push_disc(&mut v, &mut idx, r, 0.0, SEGMENTS, false);
    (v, idx)
}

/// Append a flat disc of radius `r` at height `z`, `segments` around, as a fan.
/// `up` picks the `+z`/`-z` normal and winds accordingly (the cylinder caps).
fn push_disc(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, r: f32, z: f32, segments: u16, up: bool) {
    let normal = if up {
        WorldVector::Z
    } else {
        WorldVector::NEG_Z
    };
    let center = v.len() as u16;
    v.push(vert(WorldPoint::new(0.0, 0.0, z), normal));
    for i in 0..=segments {
        let angle = f32::from(i) / f32::from(segments) * TAU;
        v.push(vert(
            from_reference(r * angle.cos(), r * angle.sin(), z),
            normal,
        ));
    }
    for i in 0..segments {
        let ring = center + 1 + i;
        if up {
            idx.extend_from_slice(&[center, ring, ring + 1]);
        } else {
            idx.extend_from_slice(&[center, ring + 1, ring]);
        }
    }
}

/// A **sphere** of radius 0.5 that rests on the ground, with smooth normals.
///
/// Built by subdividing an icosahedron three times and pushing the vertices out
/// to the sphere. Each subdivision splits every face into four, so `n` of them
/// give `10·4ⁿ + 2` vertices: 12, 42, 162, 642.
#[must_use]
pub fn sphere() -> (Vec<Vertex>, Vec<u16>) {
    const SPHERE_RADIUS: f32 = 0.5;
    const SPHERE_SUBDIVISIONS: usize = 3;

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

    let mut indices: Vec<u16> = vec![
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7,
        1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9,
        8, 1,
    ];

    let mut midpoint_cache: HashMap<(u16, u16), u16> = HashMap::new();

    fn get_midpoint(
        i1: u16,
        i2: u16,
        cache: &mut HashMap<(u16, u16), u16>,
        vertices: &mut Vec<WorldPoint>,
    ) -> u16 {
        let key = if i1 > i2 { (i2, i1) } else { (i1, i2) };
        if let Some(&v) = cache.get(&key) {
            return v;
        }
        let mid = 0.5 * (vertices[i1 as usize] + vertices[i2 as usize]);
        let idx = vertices.len() as u16;
        vertices.push(mid);
        cache.insert(key, idx);
        idx
    }

    for _ in 0..SPHERE_SUBDIVISIONS {
        let mut new_indices = Vec::<u16>::new();
        midpoint_cache.clear();
        for face in indices.chunks(3) {
            let (v1, v2, v3) = (face[0], face[1], face[2]);
            let a = get_midpoint(v1, v2, &mut midpoint_cache, &mut vertices);
            let b = get_midpoint(v2, v3, &mut midpoint_cache, &mut vertices);
            let c = get_midpoint(v1, v3, &mut midpoint_cache, &mut vertices);
            new_indices.extend_from_slice(&[v1, a, c, v2, b, a, v3, c, b, a, b, c]);
        }
        indices = new_indices;
    }

    let v = vertices
        .iter()
        .map(|&v| {
            let normal = v.normalize();
            let position = SPHERE_RADIUS * (normal + WorldVector::Z);
            vert(position, normal)
        })
        .collect();

    (v, indices)
}

/// The **actor**: an upright hexagonal prism, ~0.35 across and ~0.8 tall, face
/// normals. A `Facing` yaw turns it in place.
#[must_use]
pub fn prism() -> (Vec<Vertex>, Vec<u16>) {
    let (corners, triangles) = fill_loop(&hex_corners(0.175), WorldPoint::ZERO);
    extrusion_from_footprint(&triangles, &corners, WorldVector::new(0.0, 0.0, 0.8), 0.0)
}

/// A **marker**: a triangular arrow pointing toward `+x`, so a `Facing` yaw aims
/// it at a target. Face normals.
///
/// It lies flat on the ground, only 0.01 thick. An actor standing on it is then
/// nearer to the camera wherever the two overlap, apart from a sliver at its
/// feet. The depth test draws the marker below the actor, whichever way it points.
#[must_use]
pub fn marker() -> (Vec<Vertex>, Vec<u16>) {
    let arrow = [
        from_reference(0.5, 0.0, 0.0),
        from_reference(-0.25, 0.28, 0.0),
        from_reference(-0.25, -0.28, 0.0),
    ];
    extrusion_from_footprint(&[[0, 1, 2]], &arrow, WorldVector::new(0.0, 0.0, 0.01), 0.0)
}

#[cfg(test)]
mod tests;
