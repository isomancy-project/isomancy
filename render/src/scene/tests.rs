//! Renders offscreen through the real pipelines, because the lighting and the
//! ghosts only exist on the GPU.
//!
//! These tests need a GPU adapter (a software one will do), so they are ignored
//! by default: `cargo test -p isomancy-renderer -- --ignored`.

use std::sync::LazyLock;

use isomancy_math::{OrthSpace, Transform, Vector};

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

fn to_reference(v: &WorldVector) -> Reference {
    Transform::<WorldSpace, OrthSpace<3>, 3, 3>::new(Matrix::IDENTITY).dot(v)
}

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
///
/// Sets `camera` to the image size first, as the renderer does for the window.
fn render(world: &World, camera: &mut Camera) -> Image {
    let (device, queue) = &*GPU;
    camera.update_window_size((SIZE, SIZE));
    let camera_gpu = CameraGpu::new(device);
    let mut scene = ScenePipeline::new(device, &surface_config(), camera_gpu.bind_layout());
    camera_gpu.upload(queue, camera);
    scene.set_instances(device, queue, world);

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
    const RADIUS: f32 = 0.5;
    let (point, ray) = camera.pixel_to_world(px);
    let (offset, ray) = (to_reference(&(point - *center)), to_reference(&ray));
    let along = offset.dot(&ray);
    let distance_squared = offset.length_squared() - along * along;
    if distance_squared > (0.95 * RADIUS).powi(2) {
        return None;
    }
    let toward_viewer = (RADIUS * RADIUS - distance_squared).sqrt() - along;
    Some((offset + toward_viewer * ray) / RADIUS)
}

#[test]
#[ignore = "needs a GPU adapter"]
fn sphere_is_lit_by_its_true_normals_at_any_yaw() {
    let center = WorldPoint::new(0.0, 0.0, surface_height(0.0) + 0.5);
    for yaw in [0.0, 1.0, 2.5] {
        let mut world = World::new();
        let sphere = world.spawn();
        world.insert(sphere, WorldPoint::new(0.0, 0.0, 0.0));
        world.insert(sphere, Shape::new(ShapeKind::Sphere, [1.0; 4]));
        world.insert(sphere, Facing(yaw));
        let mut camera = Camera::new();
        camera.look_at(center);
        camera.zoom_by(0.1);

        let pixels = render(&world, &mut camera);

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

// Visibility. A scene of ordinary objects in the open is the reference: there,
// the plain depth test decides which actor is in front. `Always` actors must
// look the same where they are visible, and be dimmed to `GHOST` behind the
// (black) walls.

/// A shape with its position and yaw in reference coordinates, and its color.
#[derive(Clone, Copy)]
struct Prop {
    kind: ShapeKind,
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

const PLAYER: Prop = prop(ShapeKind::Prism, [0.0, 0.0, 0.0], RED);

/// Lies under the player and points at the camera.
const ARROW: Prop = Prop {
    yaw: -std::f32::consts::FRAC_PI_2,
    ..prop(ShapeKind::Marker, [0.0, 0.0, 0.0], BLUE)
};

/// Stand close enough to the player to overlap it on screen.
const NPC_IN_FRONT: Prop = prop(ShapeKind::Prism, [0.1, -0.5, 0.0], GREEN);
const NPC_BEHIND: Prop = prop(ShapeKind::Prism, [0.1, 0.5, 0.0], GREEN);

const fn prop(kind: ShapeKind, position: [f32; 3], color: [f32; 4]) -> Prop {
    Prop {
        kind,
        position,
        yaw: 0.0,
        color,
    }
}

/// A tall column in front of the actors, `x` to the right of the player.
fn wall(x: f32) -> Prop {
    prop(ShapeKind::HexSlab, [x, -2.0, 6.0], BLACK)
}

/// Render `actors` with `visibility`, plus ordinary `walls`.
fn snapshot(actors: &[Prop], visibility: Visibility, walls: &[Prop]) -> Image {
    let to_world = Transform::<OrthSpace<3>, WorldSpace, 3, 3>::new(Matrix::IDENTITY);
    let mut world = World::new();
    let actors = actors.iter().map(|prop| (prop, visibility));
    let walls = walls.iter().map(|prop| (prop, Visibility::Occludable));
    for (prop, visibility) in actors.chain(walls) {
        let entity = world.spawn();
        world.insert(entity, to_world.dot(&Reference::from(prop.position)));
        world.insert(entity, Shape::new(prop.kind, prop.color));
        world.insert(entity, Facing(prop.yaw));
        world.insert(entity, visibility);
    }
    let mut camera = Camera::new();
    camera.look_at(WorldPoint::new(0.0, 0.0, 0.5));
    camera.zoom_by(0.2);
    render(&world, &mut camera)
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
    for kind in [ShapeKind::Prism, ShapeKind::House, ShapeKind::Sphere] {
        let actor = Prop {
            yaw: 0.4,
            ..prop(kind, [0.0; 3], WHITE)
        };
        assert_matches_reference(&format!("{kind:?}"), &[actor], &[]);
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
    let front = prop(ShapeKind::HexSlab, [0.0, -1.2, 1.6], RED);
    let wall = prop(ShapeKind::HexSlab, [0.0, 0.0, 4.0], BLACK);
    let back = prop(ShapeKind::Cylinder, [0.0, 1.2, 0.0], GREEN);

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
    let actor = prop(ShapeKind::Prism, [0.0; 3], [1.0, 1.0, 1.0, 0.5]);
    assert_matches_reference("translucent", &[actor], &[]);
}
