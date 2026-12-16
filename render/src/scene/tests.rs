//! Tests for gathering the drawables, which run anywhere, and for drawing them.
//! The drawing tests render offscreen through the real pipelines, because the
//! lighting and the ghosts only exist on the GPU.
//!
//! The drawing tests need a GPU adapter (a software one will do), so they are
//! ignored by default: `cargo test -p isomancy-renderer -- --ignored`.
//!
//! Positions, lengths and angles are given in reference coordinates, so the
//! tests describe the same scene for every basis.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6};
use std::sync::LazyLock;

use isomancy_core::ecs::Entity;
use isomancy_math::consts::FRAC_2_SQRT_3;
use isomancy_math::{OrthSpace, Transform, Vector};
use isomancy_subsys::mesh::{fill_loop, from_reference, shapes, BuildError, Mesh, MeshId, Meshes};

use super::*;
use crate::camera::{Camera, CameraGpu};
use crate::renderer::create_depth_view;

type Gpu = (wgpu::Device, wgpu::Queue);
type Image = Vec<[u8; 4]>;
type Reference = Vector<OrthSpace<3>, 3>;

/// The image's width and height. Its rows need no padding in the readback
/// buffer, because `4 · SIZE` is a multiple of 256 bytes.
const SIZE: u32 = 256;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const EPS: f32 = 1e-5;

fn to_reference(v: &WorldVector) -> Reference {
    Transform::<WorldSpace, OrthSpace<3>, 3, 3>::new(Matrix::IDENTITY).dot(v)
}

#[track_caller]
fn assert_close(expected: Reference, actual: Reference) {
    let distance = (actual - expected).length();
    assert!(
        distance < EPS,
        "expected {expected:?}, got {actual:?}, {distance} apart"
    );
}

// The meshes. A game builds its own with the engine's tools, so the tests do
// the same.

/// The radius of [`Model::Sphere`].
const SPHERE_RADIUS: f32 = 0.5;

/// The meshes the tests draw. Each rests on the ground at its origin.
#[derive(Clone, Copy, Debug)]
enum Model {
    /// The actor body: an upright hexagonal prism 0.35 across and 0.8 tall.
    Actor,
    /// A hexagonal ground tile, `height` tall. Tiles 1 apart share a side.
    Slab(f32),
    /// A hexagonal body under a roof that overhangs it, so that it can hide
    /// parts of itself.
    House,
    Cylinder,
    Sphere,
    /// A flat arrow toward `+x`, so that a [`Facing`] aims it.
    Marker,
}

impl Model {
    fn mesh(self) -> Mesh {
        let mesh = match self {
            Model::Actor => shapes::prism(&hexagon(0.175), 0.8, 0.0),
            Model::Slab(height) => shapes::prism(&hexagon(0.5), height, 0.0),
            Model::House => house(),
            Model::Cylinder => shapes::cylinder(0.4, 1.0, 24),
            Model::Sphere => shapes::sphere(SPHERE_RADIUS, 3),
            Model::Marker => marker(),
        };
        mesh.expect("the test meshes are valid")
    }
}

/// A filled hexagon with the `inradius`, whose sides face `±x`, so that
/// hexagons 1 apart along `x` share a side.
fn hexagon(inradius: f32) -> Mesh {
    shapes::regular_polygon(6, inradius * FRAC_2_SQRT_3, FRAC_PI_6)
        .expect("a hexagon is a valid polygon")
}

/// A body 0.8 across and 1 tall, under a roof 1 across whose top is at 1.15.
fn house() -> Result<Mesh, BuildError> {
    let mut house = shapes::prism(&hexagon(0.4), 1.0, 0.0)?;
    let eave_radius = 0.5 * FRAC_2_SQRT_3;
    let eaves: Vec<WorldPoint> = (0..6)
        .map(|i| {
            let angle = FRAC_PI_6 + i as f32 * FRAC_PI_3;
            from_reference(eave_radius * angle.cos(), eave_radius * angle.sin(), 1.0)
        })
        .collect();
    let (points, mut underside) = fill_loop(&eaves, from_reference(0.0, 0.0, 1.0));
    underside.iter_mut().for_each(|t| t.reverse());
    let (roof_points, roof) = fill_loop(&eaves, from_reference(0.0, 0.0, 1.15));
    house.extend(&[
        Mesh::from_triangles(&underside, &points, 0.0)?,
        Mesh::from_triangles(&roof, &roof_points, 0.0)?,
    ])?;
    Ok(house)
}

/// An arrow 0.75 long and only 0.01 thick. An actor standing on it is then
/// nearer to the camera wherever the two overlap, apart from a sliver at its
/// feet.
fn marker() -> Result<Mesh, BuildError> {
    let arrow = [
        from_reference(0.5, 0.0, 0.0),
        from_reference(-0.25, 0.28, 0.0),
        from_reference(-0.25, -0.28, 0.0),
    ];
    let footprint = Mesh::from_triangles(&[[0, 1, 2]], &arrow, 0.0)?;
    shapes::prism(&footprint, 0.01, 0.0)
}

// Gathering the drawables. These tests need no GPU.

/// The point `(0, 0, 0)`.
fn origin() -> WorldPoint {
    from_reference(0.0, 0.0, 0.0)
}

/// A store with one mesh, and its id.
fn one_mesh() -> (Meshes, MeshId) {
    let mut meshes = Meshes::new();
    let id = meshes.add(Model::Actor.mesh());
    (meshes, id)
}

/// Spawn an entity at `position` that draws `mesh`.
fn spawn(world: &mut World, position: WorldPoint, mesh: MeshId) -> Entity {
    let entity = world.spawn();
    world.insert(entity, position);
    world.insert(entity, Shape::new(mesh, [1.0; 4]));
    entity
}

/// Scales by `x`, `y` and `z` along the reference axes.
fn scale(x: f32, y: f32, z: f32) -> WorldToWorld {
    WorldToWorld::new(Matrix::new([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]]))
}

/// Where the model matrix `model` puts the mesh point `p`.
fn apply(model: &Matrix<4, 4>, p: &WorldPoint) -> WorldPoint {
    let moved = model.dot(&Matrix::new([[p.x(), p.y(), p.z(), 1.0]]));
    WorldPoint::new(moved[0][0], moved[0][1], moved[0][2])
}

/// The model matrix of the only drawable in `world`.
#[track_caller]
fn only_model(world: &World, meshes: &Meshes) -> Matrix<4, 4> {
    let drawables = gather_drawables(world, meshes);
    assert_eq!(1, drawables.len(), "expected one drawable");
    drawables[0].instance.model
}

#[test]
fn unknown_meshes_are_skipped() {
    let (meshes, known) = one_mesh();
    let mut larger = Meshes::new();
    larger.add(Model::Actor.mesh());
    let unknown = larger.add(Model::Actor.mesh());
    let mut world = World::new();
    spawn(&mut world, origin(), unknown);
    spawn(&mut world, origin(), known);

    let drawables = gather_drawables(&world, &meshes);

    let ids: Vec<MeshId> = drawables.iter().map(|d| d.mesh).collect();
    assert_eq!(vec![known], ids);
}

/// R27: the entity's `z` is where the mesh's origin is drawn, with no offset.
#[test]
fn the_origin_is_drawn_at_the_position() {
    let (meshes, id) = one_mesh();
    let position = WorldPoint::new(1.0, 2.0, 3.0);
    let mut world = World::new();
    let entity = spawn(&mut world, position, id);
    world.insert(entity, Facing(0.7));

    let model = only_model(&world, &meshes);

    assert_eq!(position, apply(&model, &origin()));
}

#[test]
fn the_transform_comes_before_facing() {
    let (meshes, id) = one_mesh();
    let mut world = World::new();
    let entity = spawn(&mut world, origin(), id);
    world.insert(entity, MeshTransform(scale(2.0, 1.0, 1.0)));
    world.insert(entity, Facing(FRAC_PI_2));

    let model = only_model(&world, &meshes);

    // Facing first would turn the point onto `y` and leave it 1 long.
    let reached = apply(&model, &from_reference(1.0, 0.0, 0.0));
    assert_close(Reference::new(0.0, 2.0, 0.0), to_reference(&reached));
}

#[test]
fn a_singular_transform_is_skipped() {
    let (meshes, id) = one_mesh();
    let mut world = World::new();
    let entity = spawn(&mut world, origin(), id);
    world.insert(entity, MeshTransform(scale(0.0, 1.0, 1.0)));

    assert!(gather_drawables(&world, &meshes).is_empty());
}

#[test]
fn stretched_normals_stay_perpendicular() {
    let stretch = scale(2.0, 1.0, 1.0);
    let normals = normal_matrix(&stretch).expect("a stretch can be inverted");
    // A face tilted by 45°, spanned by two edges. Stretching the normal like
    // the face would give (2, 0, 1), which is not perpendicular to (2, 0, -1).
    let normal = from_reference(1.0, 0.0, 1.0);
    let edges = [
        from_reference(0.0, 1.0, 0.0),
        from_reference(1.0, 0.0, -1.0),
    ];

    let stretched_normal = normals.dot(&normal);

    assert!(stretched_normal.length() > 0.1, "the normal vanished");
    for edge in edges {
        let stretched_edge = to_reference(&stretch.dot(&edge));
        let cosine = stretched_normal
            .normalize()
            .dot(&stretched_edge.normalize());
        assert!(
            cosine.abs() < EPS,
            "the normal is not perpendicular to {stretched_edge:?}: cos = {cosine}"
        );
    }
}

#[test]
fn a_mirrored_normal_still_points_outward() {
    let mirror = scale(-1.0, 1.0, 1.0);
    let normals = normal_matrix(&mirror).expect("a mirror can be inverted");
    // On a sphere around the origin, a point's outward normal points along it.
    let point = from_reference(1.0, 1.0, 0.0);

    let mirrored_point = to_reference(&mirror.dot(&point));
    let mirrored_normal = normals.dot(&point);

    assert_close(mirrored_point.normalize(), mirrored_normal.normalize());
}

// Drawing. These tests need a GPU.

/// The device all tests share. Tests run in parallel, and opening several devices
/// at once can crash the Vulkan loader.
static GPU: LazyLock<Gpu> = LazyLock::new(|| pollster::block_on(open_device()));

/// Open a device without a window.
async fn open_device() -> Gpu {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
        .expect("these tests need a GPU adapter");
    println!("adapter: {:?}", adapter.get_info().name);
    adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
        .expect("the adapter provides a device")
}

fn surface_config() -> wgpu::SurfaceConfiguration {
    wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: COLOR_FORMAT,
        color_space: wgpu::SurfaceColorSpace::default(),
        width: SIZE,
        height: SIZE,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: Vec::new(),
    }
}

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: SIZE,
        height: SIZE,
        depth_or_array_layers: 1,
    }
}

/// Draw `world` on black and return the RGBA pixels, row by row from the top.
fn render(world: &World, meshes: &Meshes, camera: &mut Camera) -> Image {
    let mut scene = new_scene(camera);
    draw_frame(&mut scene, world, meshes, camera)
}

/// A scene that can draw several frames, so that it keeps its uploaded meshes.
fn new_scene(camera: &mut Camera) -> ScenePipeline {
    let (device, queue) = &*GPU;
    camera.init(device, queue.clone(), (SIZE, SIZE));
    ScenePipeline::new(device, &surface_config(), camera)
}

/// Draw one frame of `world` with `scene`, as [`render`] does.
fn draw_frame(
    scene: &mut ScenePipeline,
    world: &World,
    meshes: &Meshes,
    camera: &mut Camera,
) -> Image {
    let (device, queue) = &*GPU;
    camera.update_window_size((SIZE, SIZE));
    let camera_gpu = CameraGpu::new(device);
    let mut scene = ScenePipeline::new(device, &surface_config(), camera_gpu.bind_layout());
    camera_gpu.upload(queue, camera);
    scene.set_instances(device, queue, world, meshes);

    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: extent(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let target = FrameTarget {
        color: &color.create_view(&wgpu::TextureViewDescriptor::default()),
        depth: &create_depth_view(device, &surface_config()),
        background: wgpu::Color::BLACK,
    };
    scene.draw(&mut encoder, &target, camera_gpu.bind_group());
    read_pixels(device, queue, encoder, &color)
}

/// Submit `encoder`, then copy `texture` back from the GPU.
fn read_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> Image {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test readback"),
        size: u64::from(4 * SIZE * SIZE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * SIZE),
                rows_per_image: None,
            },
        },
        extent(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |result| {
        result.expect("the readback buffer can be mapped");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the GPU finishes its work");
    let bytes = buffer
        .get_mapped_range(..)
        .expect("the readback buffer is mapped");
    bytemuck::cast_slice(&bytes).to_vec()
}

/// The brightness of a white surface with the reference-frame normal `n`.
fn expected_shade(n: &Reference) -> f32 {
    let light = Reference::new(0.4, 0.7, 0.6).normalize();
    0.35 + 0.65 * n.dot(&light).max(0.0)
}

/// The outward normal where the line of sight through `px` first meets the
/// sphere around `center`, unless it misses or only grazes the edge.
fn sphere_normal(camera: &Camera, center: &WorldPoint, px: (f32, f32)) -> Option<Reference> {
    let (point, ray) = camera.pixel_to_world(px);
    let (offset, ray) = (to_reference(&(point - *center)), to_reference(&ray));
    let along = offset.dot(&ray);
    let distance_squared = offset.length_squared() - along * along;
    if distance_squared > (0.95 * SPHERE_RADIUS).powi(2) {
        return None;
    }
    let toward_viewer = (SPHERE_RADIUS * SPHERE_RADIUS - distance_squared).sqrt() - along;
    Some((offset + toward_viewer * ray) / SPHERE_RADIUS)
}

#[test]
#[ignore = "needs a GPU adapter"]
fn sphere_is_lit_by_its_true_normals_at_any_yaw() {
    let center = from_reference(0.0, 0.0, SPHERE_RADIUS);
    for yaw in [0.0, 1.0, 2.5] {
        let mut world = World::new();
        let mut meshes = Meshes::new();
        let sphere = spawn(&mut world, origin(), meshes.add(Model::Sphere.mesh()));
        world.insert(sphere, Facing(yaw));
        let mut camera = Camera::new();
        camera.look_at(center);
        camera.zoom_by(0.1);

        let pixels = render(&world, &meshes, &mut camera);

        let (mut checked, mut worst) = (0, 0.0_f32);
        for (i, pixel) in (0..SIZE * SIZE).zip(&pixels) {
            let px = ((i % SIZE) as f32 + 0.5, (i / SIZE) as f32 + 0.5);
            if let Some(normal) = sphere_normal(&camera, &center, px) {
                let shade = f32::from(pixel[0]) / 255.0;
                worst = worst.max((shade - expected_shade(&normal)).abs());
                checked += 1;
            }
        }
        println!("yaw {yaw}: {checked} pixels, largest error {worst}");
        assert!(checked > 10_000, "only {checked} pixels show the sphere");
        assert!(worst < 0.03, "yaw {yaw}: brightness is off by {worst}");
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_changed_mesh_is_drawn_again() {
    let mut world = World::new();
    let mut meshes = Meshes::new();
    let actor = meshes.add(Model::Actor.mesh());
    spawn(&mut world, origin(), actor);
    let mut camera = Camera::new();
    camera.look_at(from_reference(0.0, 0.0, 0.4));
    camera.zoom_by(0.2);
    let mut scene = new_scene(&mut camera);
    let center = (SIZE / 2 * SIZE + SIZE / 2) as usize;

    let before = draw_frame(&mut scene, &world, &meshes, &mut camera);
    assert!(is_drawn(&before[center]), "the mesh is not at the center");

    let step = from_reference(1.0, 0.0, 0.0);
    let mesh = meshes.get_mut(actor).expect("the mesh was added");
    mesh.vertices_mut()
        .iter_mut()
        .for_each(|vertex| vertex.position += step);
    let after = draw_frame(&mut scene, &world, &meshes, &mut camera);

    assert!(!is_drawn(&after[center]), "the old mesh is still drawn");
    assert!(count_drawn(&after) > 500, "the moved mesh is not drawn");
}

// Visibility. A scene of ordinary objects in the open is the reference: there,
// the plain depth test decides which actor is in front. `Always` actors must
// look the same where they are visible, and be dimmed to `GHOST` behind the
// (black) walls.

/// A model with its position and yaw in reference coordinates, and its color.
#[derive(Clone, Copy)]
struct Prop {
    model: Model,
    position: [f32; 3],
    yaw: f32,
    color: [f32; 4],
}

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0; 4];

/// The ghost opacity, as in `scene.wgsl`.
const GHOST: f32 = 0.3;

/// The height of the ground the actors stand on: the top of a flat tile.
const GROUND: f32 = 0.25;

const PLAYER: Prop = prop(Model::Actor, [0.0, 0.0, GROUND], RED);

/// Lies under the player and points at the camera.
const ARROW: Prop = Prop {
    yaw: -FRAC_PI_2,
    ..prop(Model::Marker, [0.0, 0.0, GROUND], BLUE)
};

/// Stand close enough to the player to overlap it on screen.
const NPC_IN_FRONT: Prop = prop(Model::Actor, [0.1, -0.5, GROUND], GREEN);
const NPC_BEHIND: Prop = prop(Model::Actor, [0.1, 0.5, GROUND], GREEN);

const fn prop(model: Model, position: [f32; 3], color: [f32; 4]) -> Prop {
    Prop {
        model,
        position,
        yaw: 0.0,
        color,
    }
}

/// A tall column in front of the actors, `x` to the right of the player.
fn wall(x: f32) -> Prop {
    prop(Model::Slab(6.25), [x, -2.0, 0.0], BLACK)
}

/// Render `actors` with `visibility`, plus ordinary `walls`. Each prop gets
/// its own mesh.
fn snapshot(actors: &[Prop], visibility: Visibility, walls: &[Prop]) -> Image {
    let mut world = World::new();
    let mut meshes = Meshes::new();
    let actors = actors.iter().map(|prop| (prop, visibility));
    let walls = walls.iter().map(|prop| (prop, Visibility::Occludable));
    for (prop, visibility) in actors.chain(walls) {
        let [x, y, z] = prop.position;
        let entity = world.spawn();
        world.insert(entity, from_reference(x, y, z));
        world.insert(
            entity,
            Shape::new(meshes.add(prop.model.mesh()), prop.color),
        );
        world.insert(entity, Facing(prop.yaw));
        world.insert(entity, visibility);
    }
    let mut camera = Camera::new();
    camera.look_at(WorldPoint::new(0.0, 0.0, 0.5));
    camera.zoom_by(0.2);
    render(&world, &meshes, &mut camera)
}

fn is_drawn(pixel: &[u8; 4]) -> bool {
    pixel[..3] != [0; 3]
}

fn count_drawn(image: &Image) -> usize {
    image.iter().filter(|pixel| is_drawn(pixel)).count()
}

/// Compare the color channels, allowing for 8-bit rounding.
#[track_caller]
fn assert_same_image(what: &str, expected: &Image, actual: &Image) {
    let is_different =
        |(e, a): &(&[u8; 4], &[u8; 4])| e.iter().zip(*a).take(3).any(|(e, a)| e.abs_diff(*a) > 2);
    let mut differences = expected.iter().zip(actual).filter(is_different);
    if let Some((expected, actual)) = differences.next() {
        let count = 1 + differences.count();
        panic!("{what}: {count} pixels differ, e.g. {actual:?} instead of {expected:?}");
    }
}

fn dim(pixel: &[u8; 4]) -> [u8; 4] {
    pixel.map(|c| (f32::from(c) * GHOST).round() as u8)
}

/// Render `actors` as `Always` behind `walls`, in both spawn orders, and compare
/// with the reference. All walls must be in front of all actors.
#[track_caller]
fn assert_matches_reference(what: &str, actors: &[Prop], walls: &[Prop]) {
    let solid = snapshot(actors, Visibility::Occludable, &[]);
    let white_walls: Vec<Prop> = walls
        .iter()
        .map(|wall| Prop {
            color: WHITE,
            ..*wall
        })
        .collect();
    let mask = snapshot(&[], Visibility::Occludable, &white_walls);
    let expected: Image = solid
        .iter()
        .zip(&mask)
        .map(|(pixel, wall)| if is_drawn(wall) { dim(pixel) } else { *pixel })
        .collect();
    assert!(
        count_drawn(&expected) > 500,
        "{what}: the actors are too small"
    );

    let reversed: Vec<Prop> = actors.iter().rev().copied().collect();
    for (order, actors) in [("in order", actors), ("reversed", &reversed)] {
        let actual = snapshot(actors, Visibility::Always, walls);
        assert_same_image(&format!("{what}, {order}"), &expected, &actual);
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn always_visible_actor_does_not_show_through_itself() {
    for model in [Model::Actor, Model::House, Model::Sphere] {
        let actor = Prop {
            yaw: 0.4,
            ..prop(model, [0.0, 0.0, GROUND], WHITE)
        };
        assert_matches_reference(&format!("{model:?}"), &[actor], &[]);
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn nearer_always_visible_actor_hides_the_one_behind_it() {
    let walls: [(&str, Vec<Prop>); 3] = [
        ("in the open", vec![]),
        ("behind walls", (-3..=3).map(|x| wall(x as f32)).collect()),
        ("partly behind a wall", vec![wall(-0.5)]),
    ];
    for (place, walls) in &walls {
        for (name, npc) in [("npc in front", NPC_IN_FRONT), ("npc behind", NPC_BEHIND)] {
            let what = format!("{name}, {place}");
            assert_matches_reference(&what, &[PLAYER, ARROW, npc], walls);
        }
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn npc_hides_the_player_only_from_in_front() {
    let always = |actors: &[Prop]| snapshot(actors, Visibility::Always, &[]);
    for (front, back) in [(NPC_IN_FRONT, PLAYER), (PLAYER, NPC_BEHIND)] {
        let (front_only, back_only) = (always(&[front]), always(&[back]));
        let both = always(&[back, front]);
        let overlap =
            (0..both.len()).filter(|&i| is_drawn(&front_only[i]) && is_drawn(&back_only[i]));
        let mut count = 0;
        for i in overlap {
            assert_eq!(front_only[i], both[i], "the actor behind shows through");
            count += 1;
        }
        assert!(count > 100, "only {count} pixels overlap");
        // The actors are equally tall, so the one behind is never fully hidden.
        assert!(count < count_drawn(&back_only));
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn arrow_stays_below_the_player_when_it_points_at_the_camera() {
    let all_walls: Vec<Prop> = (-3..=3).map(|x| wall(x as f32)).collect();
    for walls in [&[][..], &all_walls] {
        let player = snapshot(&[PLAYER], Visibility::Always, walls);
        let both = snapshot(&[PLAYER, ARROW], Visibility::Always, walls);
        let body = || player.iter().zip(&both).filter(|(p, _)| is_drawn(p));
        let covered = body().filter(|(player, both)| player != both).count();

        // The arrow's 0.01 thickness may cover one row of pixels at the feet.
        let total = body().count();
        assert!(
            covered * 50 <= total,
            "{covered} of {total} pixels are covered"
        );
        assert!(count_drawn(&both) > total + 100, "the arrow is not visible");
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn ghost_does_not_show_through_a_visible_actor_in_front_of_the_wall() {
    let front = prop(Model::Slab(1.85), [0.0, -1.2, 0.0], RED);
    let wall = prop(Model::Slab(4.25), [0.0, 0.0, 0.0], BLACK);
    let back = prop(Model::Cylinder, [0.0, 1.2, GROUND], GREEN);

    let front_only = snapshot(&[front], Visibility::Occludable, &[]);
    let back_only = snapshot(&[back], Visibility::Occludable, &[]);
    let hidden = snapshot(&[back], Visibility::Occludable, &[wall]);
    assert_eq!(0, count_drawn(&hidden), "the wall must hide the cylinder");
    let pairs = || front_only.iter().zip(&back_only);
    let overlap = pairs().filter(|(f, b)| is_drawn(f) && is_drawn(b)).count();
    assert!(overlap > 100, "only {overlap} pixels overlap");

    let expected: Image = pairs()
        .map(|(front, back)| if is_drawn(front) { *front } else { dim(back) })
        .collect();
    for actors in [[front, back], [back, front]] {
        let actual = snapshot(&actors, Visibility::Always, &[wall]);
        assert_same_image("wall between the actors", &expected, &actual);
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn ghosts_at_the_same_depth_are_blended_once() {
    let walls: Vec<Prop> = (-3..=3).map(|x| wall(x as f32)).collect();
    assert_matches_reference("two in one place", &[PLAYER, PLAYER], &walls);
}

/// An opaque actor can't show this, because blending a color over itself does not
/// change it.
#[test]
#[ignore = "needs a GPU adapter"]
fn visible_translucent_actor_gets_no_ghost() {
    let actor = prop(Model::Actor, [0.0, 0.0, GROUND], [1.0, 1.0, 1.0, 0.5]);
    assert_matches_reference("translucent", &[actor], &[]);
}
