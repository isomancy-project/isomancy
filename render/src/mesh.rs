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

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

/// `1/√3` — the hex slab's circumradius: adjacent slabs a hex step (1 grid unit)
/// apart share a flat side, so they tessellate.
const HEX_SLAB_RADIUS: f32 = 0.577_350_26;

/// A single mesh vertex: a position and a normal, both in the mesh's own
/// **model space** (base at `z = 0`, extending up).
///
/// Plain-old-data so it can be cast straight to bytes for a vertex buffer. Flat
/// shapes duplicate corners so each carries its face normal; round shapes share
/// a smooth (normalized) normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    /// Model-space position.
    pub position: [f32; 3],
    /// Model-space normal (unit length).
    pub normal: [f32; 3],
}

impl Vertex {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

    /// The vertex buffer layout: per-vertex `position` (loc 0) + `normal` (loc 1).
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &Self::ATTRS,
    };
}

/// A vertex at `position` with `normal` (both model space).
fn vert(position: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        position: position.to_array(),
        normal: normal.to_array(),
    }
}

/// The hexagonal footprint of radius `radius` (pointy-top), corners counter-
/// clockwise from `30°` — matching `core`'s hex→screen basis, so a horizontal
/// neighbour sits across the vertical right edge.
fn hex_corners(radius: f32) -> [Vec2; 6] {
    let mut corners = [Vec2::ZERO; 6];
    for (i, corner) in corners.iter_mut().enumerate() {
        let angle = std::f32::consts::FRAC_PI_6 + i as f32 * std::f32::consts::FRAC_PI_3;
        *corner = Vec2::new(radius * angle.cos(), radius * angle.sin());
    }
    corners
}

/// Append a triangle `a, b, c` with a single face `normal`.
fn push_tri(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, a: Vec3, b: Vec3, c: Vec3, normal: Vec3) {
    let base = v.len() as u16;
    v.push(vert(a, normal));
    v.push(vert(b, normal));
    v.push(vert(c, normal));
    idx.extend_from_slice(&[base, base + 1, base + 2]);
}

/// Append a quad `a, b, c, d` (two triangles) with a single face `normal`.
fn push_quad(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, quad: [Vec3; 4], normal: Vec3) {
    let base = v.len() as u16;
    for &p in &quad {
        v.push(vert(p, normal));
    }
    idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Append an axis-aligned box spanning `min..max`, one face normal per side.
fn push_box(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, min: Vec3, max: Vec3) {
    let (a, b) = (min, max);
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let bottom = [
        p(a.x, a.y, a.z),
        p(b.x, a.y, a.z),
        p(b.x, b.y, a.z),
        p(a.x, b.y, a.z),
    ];
    let top = [
        p(a.x, a.y, b.z),
        p(a.x, b.y, b.z),
        p(b.x, b.y, b.z),
        p(b.x, a.y, b.z),
    ];
    let neg_x = [
        p(a.x, a.y, a.z),
        p(a.x, b.y, a.z),
        p(a.x, b.y, b.z),
        p(a.x, a.y, b.z),
    ];
    let pos_x = [
        p(b.x, a.y, a.z),
        p(b.x, a.y, b.z),
        p(b.x, b.y, b.z),
        p(b.x, b.y, a.z),
    ];
    let neg_y = [
        p(a.x, a.y, a.z),
        p(a.x, a.y, b.z),
        p(b.x, a.y, b.z),
        p(b.x, a.y, a.z),
    ];
    let pos_y = [
        p(a.x, b.y, a.z),
        p(b.x, b.y, a.z),
        p(b.x, b.y, b.z),
        p(a.x, b.y, b.z),
    ];
    push_quad(v, idx, bottom, Vec3::NEG_Z);
    push_quad(v, idx, top, Vec3::Z);
    push_quad(v, idx, neg_x, Vec3::NEG_X);
    push_quad(v, idx, pos_x, Vec3::X);
    push_quad(v, idx, neg_y, Vec3::NEG_Y);
    push_quad(v, idx, pos_y, Vec3::Y);
}

/// Extrude a convex, counter-clockwise `footprint` from `z0` up to `z1`: a flat
/// top cap (`+z`), a flat bottom cap (`−z`), and one side quad per edge with its
/// own outward face normal. Corners are duplicated per face for flat shading.
fn push_extrusion(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, footprint: &[Vec2], z0: f32, z1: f32) {
    push_cap(v, idx, footprint, z1, true);
    push_cap(v, idx, footprint, z0, false);
    let n = footprint.len();
    for i in 0..n {
        let (a, b) = (footprint[i], footprint[(i + 1) % n]);
        let edge = b - a;
        let normal = Vec3::new(edge.y, -edge.x, 0.0).normalize();
        let quad = [a.extend(z0), b.extend(z0), b.extend(z1), a.extend(z1)];
        push_quad(v, idx, quad, normal);
    }
}

/// Append a flat cap of `footprint` at height `z`, as a triangle fan. `up`
/// selects the `+z` (top) or `−z` (bottom) normal and winds the fan to match.
fn push_cap(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, footprint: &[Vec2], z: f32, up: bool) {
    let normal = if up { Vec3::Z } else { Vec3::NEG_Z };
    let base = v.len() as u16;
    for &p in footprint {
        v.push(vert(p.extend(z), normal));
    }
    for k in 1..footprint.len() as u16 - 1 {
        if up {
            idx.extend_from_slice(&[base, base + k, base + k + 1]);
        } else {
            idx.extend_from_slice(&[base, base + k + 1, base + k]);
        }
    }
}

/// A **unit-height hexagonal prism** spanning `z ∈ [0, 1]` — the ground/terrain
/// tile. Circumradius [`HEX_SLAB_RADIUS`] so tiles tessellate; the instance
/// scales `z` to encode height, so the mesh is always one unit tall.
#[must_use]
pub fn hex_slab() -> (Vec<Vertex>, Vec<u16>) {
    let corners = hex_corners(HEX_SLAB_RADIUS);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    push_extrusion(&mut v, &mut idx, &corners, 0.0, 1.0);
    (v, idx)
}

/// A little **house**: a box body (~0.8 wide) with a triangular-prism gable roof
/// ridged along `x`, ~1.15 tall. All face normals.
#[must_use]
pub fn house() -> (Vec<Vertex>, Vec<u16>) {
    let (hx, hy, eave, apex) = (0.4, 0.4, 0.7, 1.15);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    push_box(
        &mut v,
        &mut idx,
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(hx, hy, eave),
    );
    let dz = apex - eave;
    let slope_lo = Vec3::new(0.0, -dz, hy).normalize();
    let slope_hi = Vec3::new(0.0, dz, hy).normalize();
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let roof_lo = [
        p(-hx, -hy, eave),
        p(hx, -hy, eave),
        p(hx, 0.0, apex),
        p(-hx, 0.0, apex),
    ];
    let roof_hi = [
        p(-hx, 0.0, apex),
        p(hx, 0.0, apex),
        p(hx, hy, eave),
        p(-hx, hy, eave),
    ];
    push_quad(&mut v, &mut idx, roof_lo, slope_lo);
    push_quad(&mut v, &mut idx, roof_hi, slope_hi);
    push_tri(
        &mut v,
        &mut idx,
        p(-hx, -hy, eave),
        p(-hx, 0.0, apex),
        p(-hx, hy, eave),
        Vec3::NEG_X,
    );
    push_tri(
        &mut v,
        &mut idx,
        p(hx, -hy, eave),
        p(hx, hy, eave),
        p(hx, 0.0, apex),
        Vec3::X,
    );
    (v, idx)
}

/// A capped **cylinder**: radius ~0.4, height 1, 24 radial segments. Smooth
/// (radial) side normals; flat cap normals.
#[must_use]
pub fn cylinder() -> (Vec<Vertex>, Vec<u16>) {
    const SEGMENTS: u16 = 24;
    let (r, h) = (0.4, 1.0);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let base = v.len() as u16;
    for i in 0..=SEGMENTS {
        let angle = f32::from(i) / f32::from(SEGMENTS) * std::f32::consts::TAU;
        let (c, s) = (angle.cos(), angle.sin());
        let normal = Vec3::new(c, s, 0.0);
        v.push(vert(Vec3::new(r * c, r * s, 0.0), normal));
        v.push(vert(Vec3::new(r * c, r * s, h), normal));
    }
    for i in 0..SEGMENTS {
        let b = base + i * 2;
        idx.extend_from_slice(&[b, b + 2, b + 3, b, b + 3, b + 1]);
    }
    push_disc(&mut v, &mut idx, r, h, SEGMENTS, true);
    push_disc(&mut v, &mut idx, r, 0.0, SEGMENTS, false);
    (v, idx)
}

/// Append a flat disc of radius `r` at height `z`, `segments` around, as a fan.
/// `up` picks the `+z`/`−z` normal and winds accordingly (the cylinder caps).
fn push_disc(v: &mut Vec<Vertex>, idx: &mut Vec<u16>, r: f32, z: f32, segments: u16, up: bool) {
    let normal = if up { Vec3::Z } else { Vec3::NEG_Z };
    let center = v.len() as u16;
    v.push(vert(Vec3::new(0.0, 0.0, z), normal));
    for i in 0..=segments {
        let angle = f32::from(i) / f32::from(segments) * std::f32::consts::TAU;
        v.push(vert(Vec3::new(r * angle.cos(), r * angle.sin(), z), normal));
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

/// A **UV sphere**: radius ~0.5, 16 latitude × 24 longitude, resting on the
/// ground (center at `z = 0.5`). Smooth normals (`normal = normalized position`).
#[must_use]
pub fn sphere() -> (Vec<Vertex>, Vec<u16>) {
    const LAT: u16 = 16;
    const LONG: u16 = 24;
    let r = 0.5;
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for i in 0..=LAT {
        let phi = f32::from(i) / f32::from(LAT) * std::f32::consts::PI;
        let (sp, cp) = (phi.sin(), phi.cos());
        for j in 0..=LONG {
            let theta = f32::from(j) / f32::from(LONG) * std::f32::consts::TAU;
            let dir = Vec3::new(sp * theta.cos(), sp * theta.sin(), cp);
            v.push(vert(Vec3::new(r * dir.x, r * dir.y, r + r * dir.z), dir));
        }
    }
    let stride = LONG + 1;
    for i in 0..LAT {
        for j in 0..LONG {
            let a = i * stride + j;
            let b = a + stride;
            idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (v, idx)
}

/// The **actor**: an upright hexagonal prism, ~0.35 across and ~0.8 tall, face
/// normals. A `Facing` yaw turns it in place.
#[must_use]
pub fn prism() -> (Vec<Vertex>, Vec<u16>) {
    let corners = hex_corners(0.175);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    push_extrusion(&mut v, &mut idx, &corners, 0.0, 0.8);
    (v, idx)
}

/// A flat **marker**: a thin arrow/triangle pointing toward `+x`, lying just
/// above the ground so a `Facing` yaw aims it at a target. Face normals.
#[must_use]
pub fn marker() -> (Vec<Vertex>, Vec<u16>) {
    let arrow = [
        Vec2::new(0.5, 0.0),
        Vec2::new(-0.25, 0.28),
        Vec2::new(-0.25, -0.28),
    ];
    let mut v = Vec::new();
    let mut idx = Vec::new();
    push_extrusion(&mut v, &mut idx, &arrow, 0.02, 0.06);
    (v, idx)
}
