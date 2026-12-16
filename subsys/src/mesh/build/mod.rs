//! The tools that build meshes from triangles and combine them: smooth
//! normals, joining, and extrusion along the boundary loops.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    fmt::{Display, Formatter},
    iter::zip,
};

use isomancy_core::{WorldPoint, WorldVector};
use isomancy_math::{consts::PI, Dot};

use crate::mesh::Vertex;

use super::{Mesh, MAX_MESH_INDICES, MAX_MESH_VERTICES};

/// Why a mesh could not be built or changed.
///
/// Its [`Display`] says how to fix the input. A tool that fails leaves its
/// mesh unchanged.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum BuildError {
    /// A triangle refers to a point or vertex that does not exist.
    IndexOutOfRange {
        /// The position of the triangle in the list, counting from 0.
        triangle: usize,
        /// The index that refers to nothing.
        index: u32,
    },
    /// The number of indices is not a multiple of 3.
    IncompleteTriangle,
    /// The mesh would exceed `MAX_MESH_VERTICES` or `MAX_MESH_INDICES`.
    TooLarge,
    /// The boundary edges at `at` do not form loops: the triangles there wind
    /// in opposite directions, or an edge belongs to more than two triangles.
    Boundary {
        /// The point where the boundary breaks.
        at: WorldPoint,
    },
    /// The extrusion direction is zero, or points away from a triangle's face.
    Direction,
    /// A shape's parameter is out of range, such as fewer than 3 corners.
    Parameter {
        /// The parameter's name, as in the shape's signature.
        name: &'static str,
    },
}

fn boundary_message(f: &mut Formatter, at: &WorldPoint) -> std::fmt::Result {
    write!(
        f,
        "the boundary edges at ({}, {}, {}) do not form loops: make the triangles \
         there wind in the same direction, and let each edge belong to at most two \
         triangles",
        at.x(),
        at.y(),
        at.z()
    )
}
fn direction_message(f: &mut Formatter) -> std::fmt::Result {
    write!(
        f,
        "the extrusion direction is zero or points away from a triangle's face: \
         extrude toward the side that every triangle faces"
    )
}
fn parameter_message(f: &mut Formatter, name: &'static str) -> std::fmt::Result {
    write!(f, "the {name} is out of range; see the shape's docs")
}
fn too_large_message(f: &mut Formatter) -> std::fmt::Result {
    write!(
        f,
        "the mesh would have more than {MAX_MESH_VERTICES} vertices or \
         {MAX_MESH_INDICES} indices, which do not fit in one GPU buffer: split it \
         into several meshes, or use fewer subdivisions or segments"
    )
}
fn incomplete_triangle_message(f: &mut Formatter) -> std::fmt::Result {
    write!(
        f,
        "the indices do not form whole triangles: give three indices for each \
         triangle"
    )
}
fn idx_message(f: &mut Formatter, triangle: usize, index: u32) -> std::fmt::Result {
    write!(
        f,
        "triangle {triangle} refers to index {index}, which does not exist: every \
         index must be less than the number of points or vertices"
    )
}

impl std::error::Error for BuildError {}
impl Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::Boundary { at } => boundary_message(f, at),
            BuildError::Direction => direction_message(f),
            BuildError::IndexOutOfRange { triangle, index } => idx_message(f, *triangle, *index),
            BuildError::Parameter { name } => parameter_message(f, name),
            BuildError::IncompleteTriangle => incomplete_triangle_message(f),
            BuildError::TooLarge => too_large_message(f),
        }
    }
}

/// Three indices into a list of points, counter-clockwise seen from the
/// front.
pub type Triangle = [u32; 3];

/// Fills the loop `corners` with a fan of triangles around `center`.
///
/// Returns the points, which are `corners` followed by `center`, and the
/// triangles for [`Mesh::from_triangles`]. The triangles wind in the
/// direction of the loop, so a counter-clockwise loop faces the viewer. The
/// fan only covers the loop if `center` sees every corner, as in a convex
/// loop.
pub fn fill_loop(corners: &[WorldPoint], center: WorldPoint) -> (Vec<WorldPoint>, Vec<Triangle>) {
    let mut corners = Vec::from(corners);
    let cap = corners.len() as u32;
    let triangles = (0..cap).map(|i| [cap, i, (i + 1) % cap]).collect();
    corners.push(center);
    (corners, triangles)
}

impl Mesh {
    /// Builds a surface from `triangles`, which index into `points`, and
    /// computes its normals.
    ///
    /// The face of a triangle `a, b, c` points along `ab × ac`.
    ///
    /// `smooth_angle` (in radians) decides which edges look round and which
    /// look sharp. Where triangles meet at a point, a triangle shares the
    /// vertex there if its face differs from the vertex's direction so far by
    /// **less than** `smooth_angle`. The shared vertex blends their faces, so
    /// the edge between them is shaded smooth. Otherwise the triangle gets its
    /// own copy of the point with its own face, and the edge stays sharp.
    ///
    /// - 0 shades every triangle flat, for hard-edged shapes.
    /// - [`PI`] shades everything smooth except opposite faces.
    /// - In between, choose an angle above the angles you want rounded and
    ///   below the ones you want sharp. For a closed cylinder of 24 segments
    ///   built in one call, the walls meet at 15° and the caps at 90°, so 45°
    ///   rounds the wall and keeps the rims sharp.
    ///
    /// Values outside `[0, π]` are clamped to it.
    ///
    /// A shared vertex's direction is the sum of its faces, each weighted by
    /// the triangle's angle at that corner. Weighting by area instead would
    /// tilt the normals of smooth walls, whose quads are split into two
    /// triangles at one corner and one at the other. The directions are not
    /// normalized; the shader does that. Degenerate triangles are skipped.
    ///
    /// Points are matched by position, so equal points act as one. The
    /// vertices are in a different order than `points`: do not use indices
    /// into `points` to look them up.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if there are more than [`MAX_MESH_VERTICES`]
    /// points or [`MAX_MESH_INDICES`] indices, and
    /// [`BuildError::IndexOutOfRange`] if a triangle refers to a point that
    /// does not exist.
    pub fn from_triangles(
        triangles: &[Triangle],
        points: &[WorldPoint],
        smooth_angle: f32,
    ) -> Result<Self, BuildError> {
        Self::check_vertices_length(points.len())?;
        Self::check_indices_length(triangles.as_flattened().len())?;
        Self::check_boundaries(points, triangles.as_flattened())?;
        let cos_phi = smooth_angle.clamp(0.0, PI).cos();
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut idx_lut: HashMap<WorldPoint, Vec<u32>> = HashMap::new();
        for triangle in triangles {
            let faces = triangle_to_faces(triangle, points);
            triangle_to_vertices(
                &mut idx_lut,
                &mut vertices,
                &mut indices,
                triangle,
                points,
                faces,
                cos_phi,
            );
        }

        // Check indices and vertices again, so no resulting mesh is too big.
        Self::check_indices_length(indices.len())?;
        Self::check_vertices_length(vertices.len())?;

        Ok(Self { vertices, indices })
    }

    /// This mesh with `mesh` added to it, as one mesh. The two share no
    /// vertices.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if the result would exceed the mesh limits.
    pub fn join(&self, mesh: &Self) -> Result<Self, BuildError> {
        let mut new = self.clone();
        new.append(mesh)?;
        Ok(new)
    }

    /// Adds `mesh` to this mesh. The two share no vertices.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if the result would exceed the mesh limits;
    /// the mesh is then unchanged.
    pub fn append(&mut self, mesh: &Self) -> Result<(), BuildError> {
        let num_indices = self.indices.len() + mesh.indices.len();
        let num_vertices = self.vertices.len() + mesh.vertices.len();
        Self::check_indices_length(num_indices)?;
        Self::check_vertices_length(num_vertices)?;
        self.inplace_join_helper(mesh);
        Ok(())
    }

    /// Adds all `meshes` to this mesh, in order, as [`append`](Mesh::append)
    /// would one by one. The limits are checked once, before anything is
    /// added.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if the result would exceed the mesh limits;
    /// the mesh is then unchanged.
    pub fn extend(&mut self, meshes: &[Self]) -> Result<(), BuildError> {
        let num_vertices =
            self.vertices.len() + meshes.iter().map(|mesh| mesh.vertices.len()).sum::<usize>();
        let num_indices =
            self.indices.len() + meshes.iter().map(|mesh| mesh.indices.len()).sum::<usize>();
        Self::check_vertices_length(num_vertices)?;
        Self::check_indices_length(num_indices)?;
        for mesh in meshes {
            self.inplace_join_helper(mesh);
        }
        Ok(())
    }

    /// This mesh extruded by `direction` into a solid.
    ///
    /// The mesh is an open surface, such as a filled footprint. Its triangles
    /// become the top, moved by `direction`, and a reversed copy stays in
    /// place as the bottom. A wall is built along every boundary loop, each
    /// as its own mesh, so the walls of two loops never share a vertex. Where
    /// wall faces meet at less than `smooth_angle` (in radians), they are
    /// shaded smooth.
    ///
    /// Every triangle must face the side that `direction` points to. So a
    /// surface that curves back, such as more than half a sphere, cannot be
    /// extruded.
    ///
    /// # Errors
    ///
    /// - [`BuildError::Direction`] if `direction` is zero, or a triangle
    ///   faces away from it or lies parallel to it.
    /// - [`BuildError::Boundary`] if the triangles wind in opposite
    ///   directions, or an edge belongs to more than two triangles.
    /// - [`BuildError::TooLarge`] if the solid would exceed the mesh limits.
    pub fn extruded(&self, direction: WorldVector, smooth_angle: f32) -> Result<Self, BuildError> {
        if direction.length_squared() == 0.0 {
            return Err(BuildError::Direction);
        }
        for t in self.triangles() {
            let [a, b, c] = t.map(|i| self.vertices[i as usize].position);
            let n = (b - a).cross(&(c - a));
            if n.dot(&direction) <= 0.0 {
                return Err(BuildError::Direction);
            }
        }
        let mut extrusion = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        for l in self.boundary_loops()? {
            extrusion.append(&extrude_boundary(&l, direction, smooth_angle)?)?;
        }

        self.flip().join(&extrusion)?.join(&self.push(direction))
    }

    /// Extrudes this mesh by `direction` into a solid, as
    /// [`extruded`](Mesh::extruded) describes.
    ///
    /// # Errors
    ///
    /// The errors of [`extruded`](Mesh::extruded); the mesh is then
    /// unchanged.
    pub fn extrude(&mut self, direction: WorldVector, smooth_angle: f32) -> Result<(), BuildError> {
        *self = self.extruded(direction, smooth_angle)?;
        Ok(())
    }

    /// Adds `mesh` without checking the limits, shifting its indices past
    /// this mesh's vertices.
    fn inplace_join_helper(&mut self, mesh: &Self) {
        let base = self.vertices.len() as u32;
        self.vertices.extend(mesh.vertices());
        self.indices.extend(mesh.indices().iter().map(|i| i + base));
    }

    /// This mesh facing the other way: reversed winding and directions.
    fn flip(&self) -> Self {
        let vertices = self
            .vertices
            .iter()
            .map(|vertex| Vertex::new(vertex.position, -vertex.direction))
            .collect();
        let indices = self.indices.iter().rev().copied().collect();
        Self { vertices, indices }
    }

    /// This mesh moved by `direction`.
    fn push(&self, direction: WorldVector) -> Self {
        let vertices = self
            .vertices
            .iter()
            .map(|vertex| Vertex::new(vertex.position + direction, vertex.direction))
            .collect();
        Self {
            vertices,
            ..self.clone()
        }
    }

    /// The mesh's boundary loops, in canonical order.
    ///
    /// A boundary edge is a directed edge whose reverse belongs to no
    /// triangle. Each loop keeps the direction of its edges and starts at its
    /// smallest point, and the loops are sorted by their first point (see
    /// [`cmp_points`]). Positions are compared, not indices, because
    /// [`Mesh::from_triangles`] splits points into several vertices.
    ///
    /// # Errors
    ///
    /// [`BuildError::Boundary`] if the boundary edges do not form loops.
    fn boundary_loops(&self) -> Result<Vec<Vec<WorldPoint>>, BuildError> {
        let boundary = Boundary::new(self)?;
        let mut loops = Vec::new();
        for result in boundary.iter() {
            let (nl, edge) = result?;
            let l = if nl {
                loops.push_mut(Vec::new())
            } else {
                loops
                    .last_mut()
                    .expect("first element is always a new loop")
            };
            l.push(edge.0);
        }
        sort_loops(&mut loops);
        Ok(loops)
    }

    /// The indices, grouped by triangle.
    fn triangles(&self) -> &[Triangle] {
        let (triangles, _) = self.indices.as_chunks();
        triangles
    }
}

/// Puts `loops` in canonical order: each starts at its smallest point, and
/// they are sorted by their first point.
fn sort_loops(loops: &mut [Vec<WorldPoint>]) {
    loops.iter_mut().for_each(|l| {
        let mid = l
            .iter()
            .enumerate()
            .min_by(|&(_, p1), &(_, p2)| cmp_points(p1, p2))
            .map(|(i, _)| i)
            .unwrap_or(0);
        l.rotate_left(mid);
    });
    loops.sort_by(|l1, l2| {
        cmp_points(
            l1.first().expect("a loop has at least one point"),
            l2.first().expect("a loop has at least one point"),
        )
    });
}

/// Orders points by `x`, then `y`, then `z`.
fn cmp_points(p1: &WorldPoint, p2: &WorldPoint) -> Ordering {
    p1.x()
        .total_cmp(&p2.x())
        .then(p1.y().total_cmp(&p2.y()))
        .then(p1.z().total_cmp(&p2.z()))
}

/// The boundary edges of a mesh, and how to walk from one to the next.
struct Boundary {
    /// For each directed edge `(u, v)` of a triangle `u, v, w`, the third
    /// point `w`.
    third: HashMap<(WorldPoint, WorldPoint), WorldPoint>,
    /// The boundary edges, in the order of the mesh's triangles, so the loops
    /// are found in the same order on every run.
    order: Vec<(WorldPoint, WorldPoint)>,
}

impl Boundary {
    /// Collects the edges of `mesh`'s triangles.
    ///
    /// # Errors
    ///
    /// [`BuildError::Boundary`] if two triangles share a directed edge.
    pub fn new(mesh: &Mesh) -> Result<Self, BuildError> {
        let mut third = HashMap::new();
        let mut order = Vec::new();
        for &[a, b, c] in mesh.triangles() {
            let a = mesh.vertices[a as usize].position;
            let b = mesh.vertices[b as usize].position;
            let c = mesh.vertices[c as usize].position;
            insert_edge(&mut third, (a, b), c)?;
            insert_edge(&mut third, (b, c), a)?;
            insert_edge(&mut third, (c, a), b)?;
            order.extend([(a, b), (b, c), (c, a)]);
        }
        order.retain(|&(a, b)| !third.contains_key(&(b, a)));
        Ok(Self { third, order })
    }

    /// The boundary edge that follows `edge`, or `None` if there is none.
    ///
    /// For `edge = x → p`, it turns around `p` through the triangles there:
    /// starting with the third point `w` of `x → p`, while a triangle has the
    /// edge `w → p`, its third point becomes `w`. Then `p → w` is the next
    /// edge. The turn never leaves the triangles of one loop, so loops that
    /// touch at a point stay apart.
    pub fn get(&self, edge: &(WorldPoint, WorldPoint)) -> Option<&(WorldPoint, WorldPoint)> {
        let &(_, b) = edge;
        let mut c = *self.third.get(edge)?;
        while let Some(&cn) = self.third.get(&(c, b)) {
            c = cn;
        }
        self.third.get_key_value(&(b, c)).map(|(v, _)| v)
    }

    /// The boundary edges, loop by loop.
    pub fn iter<'a>(&'a self) -> Iter<'a> {
        Iter::new(self)
    }
}

/// Walks the boundary edges loop by loop. Each item is the edge and whether it
/// starts a new loop, or an error where the boundary breaks.
struct Iter<'a> {
    /// The boundary being walked.
    data: &'a Boundary,
    /// The edges not walked yet, for lookups only.
    remaining: HashSet<&'a (WorldPoint, WorldPoint)>,
    /// The first edge of the current loop, or `None` between loops.
    start: Option<&'a (WorldPoint, WorldPoint)>,
    /// The edge to yield next, or `None` when done.
    next: Option<&'a (WorldPoint, WorldPoint)>,
}

impl<'a> Iter<'a> {
    /// Starts at the first boundary edge of `data`.
    pub fn new(data: &'a Boundary) -> Self {
        let remaining = data.order.iter().collect();
        Self {
            start: None,
            remaining,
            data,
            next: data.order.first(),
        }
    }
}

impl<'a> Iterator for Iter<'a> {
    type Item = Result<(bool, &'a (WorldPoint, WorldPoint)), BuildError>;
    fn next(&mut self) -> Option<Self::Item> {
        let curr = self.next.take()?;
        self.remaining.remove(curr);
        let Some(next) = self.data.get(curr) else {
            return Some(Err(BuildError::Boundary { at: curr.1 }));
        };
        let start = *self.start.get_or_insert(curr);
        let new_loop = start == curr;
        self.next = if start == next {
            self.start = None;
            self.data.order.iter().find(|v| self.remaining.contains(v))
        } else {
            Some(next)
        };
        Some(Ok((new_loop, curr)))
    }
}

/// The wall that `direction` sweeps out of the loop `boundary`, facing
/// outward for a loop that winds like the surface it bounds.
///
/// # Errors
///
/// [`BuildError::TooLarge`] if the wall would exceed the mesh limits.
fn extrude_boundary(
    boundary: &[WorldPoint],
    direction: WorldVector,
    smooth_angle: f32,
) -> Result<Mesh, BuildError> {
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    let cap = 2 * boundary.len() as u32;
    for (i, &point) in boundary.iter().enumerate() {
        let bottom = 2 * i as u32;
        let next_bottom = (2 * i as u32 + 2) % cap;
        let (top, next_top) = (bottom + 1, next_bottom + 1);
        triangles.push([bottom, next_bottom, next_top]);
        triangles.push([bottom, next_top, top]);
        points.extend([point, point + direction]);
    }
    Mesh::from_triangles(&triangles, &points, smooth_angle)
}

/// Adds a corner at `position` with the face `direction` to the mesh being
/// built.
///
/// It joins the first vertex at `position` whose direction is less than the
/// smooth angle (given as its cosine `cos_phi`) away, adding `direction` to
/// it. Otherwise it creates a vertex. `idx_lut` lists the vertices at each
/// position.
fn merge_or_create_vertex(
    idx_lut: &mut HashMap<WorldPoint, Vec<u32>>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    position: WorldPoint,
    direction: WorldVector,
    cos_phi: f32,
) {
    let mut i = vertices.len() as u32;
    let candidates = idx_lut.entry(position).or_default();
    let dir_norm = direction.normalize();
    for &point in candidates.iter() {
        let vertex = &mut vertices[point as usize];
        let cos_angle = vertex.direction.normalize().dot(&dir_norm);
        // Rounding can push the cosine past 1, which would merge faces even at
        // `phi == 0`.
        if cos_angle.min(1.0) > cos_phi {
            i = point;
            vertex.direction += direction;
            break;
        }
    }
    if i == vertices.len() as u32 {
        candidates.push(i);
        vertices.push(Vertex::new(position, direction));
    }
    indices.push(i);
}

/// Adds the corners of `triangle` with their `faces`, as
/// [`merge_or_create_vertex`] does. A degenerate triangle, whose `faces` are
/// `None`, is skipped.
fn triangle_to_vertices(
    idx_lut: &mut HashMap<WorldPoint, Vec<u32>>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    triangle: &Triangle,
    points: &[WorldPoint],
    faces: Option<[WorldVector; 3]>,
    cos_phi: f32,
) {
    let Some(faces) = faces else {
        return;
    };

    for (direction, position) in zip(faces, triangle.map(|i| points[i as usize])) {
        merge_or_create_vertex(idx_lut, vertices, indices, position, direction, cos_phi);
    }
}

/// The face direction at each corner of `triangle`: the unit normal, weighted
/// by the triangle's angle at that corner divided by π. `None` if the triangle
/// is degenerate.
fn triangle_to_faces(triangle: &Triangle, points: &[WorldPoint]) -> Option<[WorldVector; 3]> {
    let [a, b, c] = triangle.map(|i| points[i as usize]);
    let direction = (b - a).cross(&(c - a));
    (direction.length_squared() != 0.0).then_some(direction)?;
    let direction = direction.normalize();
    let [a, b, c] = [[b - a, c - a], [a - b, c - b], [a - c, b - c]]
        .map(|[v1, v2]| direction * v1.angle_between(&v2) / PI);
    Some([a, b, c])
}

/// Records `point` as the third point of `edge`.
///
/// # Errors
///
/// [`BuildError::Boundary`] if `edge` already belongs to a triangle.
fn insert_edge(
    third: &mut HashMap<(WorldPoint, WorldPoint), WorldPoint>,
    edge: (WorldPoint, WorldPoint),
    point: WorldPoint,
) -> Result<(), BuildError> {
    third
        .insert(edge, point)
        .is_none()
        .then_some(())
        .ok_or(BuildError::Boundary { at: edge.0 })
}

#[cfg(test)]
mod tests;
