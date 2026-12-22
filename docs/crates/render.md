# Charter - `isomancy-renderer` (the layer-2 *renderer*)

**Status:** Draft · **Date:** 2026-07-22 · Part of
[architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Crate layout.** `isomancy-renderer` (dir `render/`), **layer 2**, re-exported
by the facade as `isomancy::render`. As a layer-2 crate it may depend on `core`
and the layer-1 subsystems (`subsys`) - and on `wgpu`/`winit` - but nothing
depends on it except the facade and `app`. Layout and dependency direction:
[architecture.md](../architecture.md#the-workspace).

## Responsibility (the one job)

`render` turns **engine state into pixels on the screen** using `wgpu`. It owns
every GPU concept in the project - the surface, device, queue, pipelines,
shaders, the depth buffer, textures, samplers, bind groups, and the per-frame
render pass - and nothing else touches them. Given a window (from `app`), it
configures a swapchain and a depth buffer and draws the `World`'s entities as
flat-shaded **3D meshes**.

Its scope grows with the milestones:

- **M1 - window + init:** create a `wgpu` surface for the game window,
  pick an adapter, open a device/queue, configure the swapchain, and clear the
  frame to a color each present. Proves the GPU stack is alive.
- **M2 - first sprite:** upload one `assets::Image` into a `wgpu::Texture`, bind
  it with a sampler, and draw a textured quad through a small WGSL pipeline with
  alpha blending. *(Subsumed by the tilemap draw path in M3, and its texture
  upload retired entirely with the 3D-mesh step below.)*
- **M3 - hex tilemap:** read the ECS `World`, project each tile through the math
  library, and draw the tiles **instanced** - painter's-sorted on the CPU
  (back-to-front, by grid Y then height `h`) so nearer/higher tiles overdraw
  farther ones. Viewed through a pan/zoom [`Camera`]. Height `h` gives the 2.5D
  lift. *(The flat-quad tilemap and its CPU painter's sort were replaced by the
  3D-mesh step below; the depth buffer now resolves occlusion.)*
- **M4 - input-driven movement:** draw moving **actors** on top of the tilemap.
  Actors and tiles are both positioned by a `WorldPoint` - one draw path.
  [`Camera::look_at`] makes the view follow an actor. A per-actor [`Visibility`]
  policy keeps an `Always` actor readable behind terrain (originally a CPU X-ray
  cutout, now the **ghosts** described below).
- **3D meshes + depth buffer (pre-physics):** retire the flat-quad tilemap and
  the shared tile texture; draw every entity as a flat-shaded **3D mesh** with a
  real **depth buffer** (compare `Less`). Tiles become hex slabs (height from
  the position's `z`), objects/actors become procedural primitives, one fixed
  directional light shades them. `Camera` gains a real `clip.z` plus a
  `pixel_to_world` cursor un-project; the `Always` visibility policy becomes a
  translucent ghost. This sits after M3/M4 and before **physics** (see the
  [milestones](../PRD.md#10-milestones)). See *Public API surface* and RN2
  below.
- **Later:** a texture atlas / real art for textured billboard actors, richer
  scenes - see *Out of scope* below.

The load-bearing design line, mirroring `assets`: **only `render` speaks
`wgpu`.** `core` gives it ECS types and `isomancy-math` gives it math types; the
renderer is the single place textures, pipelines, and the depth buffer exist.
This keeps `render → core` acyclic and keeps GPU types out of the lower layers.
The current 3D meshes are untextured, so `render` does not depend on `subsys`
today. It will again when textured sprites (R1) need `assets::Image`.

## Who owns the window (resolves architecture A2)

**`app` owns the `winit` event loop and the `Window`; `render` owns the
surface** built from it (architecture rule 5). `Renderer::new` takes an
`Arc<Window>` and calls `wgpu::Instance::create_surface` on it, yielding a
`Surface<'static>` (the `Arc` keeps the window alive for the surface's life).
`app` pumps events, calls `resize` on `Resized`, and `render` on
`RedrawRequested`. The renderer never runs a loop or reads input - that stays in
`app`/`input`.

## Public API surface (sketch - will evolve)

**`Renderer`** (implemented through the 3D-mesh step)

- `Renderer::new(window: Arc<Window>, camera: &mut Camera) -> Result<Renderer,
  RendererError>`
  - synchronous (blocks on the async `wgpu` init via `pollster` internally, so
    `app` needs no async runtime). Creates the instance/surface/adapter/device,
    configures the swapchain, allocates the depth buffer, and builds the scene
    pipelines. **No texture parameter** - the flat-shaded meshes are untextured,
    so the old `tile_texture: &Image` argument is gone.
- `resize(&mut self, camera: &mut Camera, width: u32, height: u32)` -
  reconfigure the surface, recreate the depth buffer and set `camera` to the new
  size (ignores a zero dimension, i.e. a minimized window). `new` sets the
  camera to the window's first size the same way.
- `render(&mut self, world: &World, camera: &Camera) -> Result<(),
  RendererError>`
  - upload `camera`'s projection, project `world`'s drawables through it,
    clear color and depth, draw the depth-tested meshes (solid pass, then the
    ghost pass), present.
    **Transient** surface errors are absorbed here (`Lost`/`Outdated`
    reconfigure and skip the frame) so `app` never has to name a `wgpu` type;
    only an unrecoverable error surfaces.

**`Camera`** - a pan/zoom orthographic view over the hex world with a **true
isometric** tilt baked in. The tilt is the `arctan(√2/2) ≈ 35.264°` camera
elevation: depth along the ground foreshortens by `sin θ = 1/√3`, height by `cos
θ = √(2/3)`. `Renderer::render` uploads the projection, which includes a real
`clip.z` so the depth buffer can resolve occlusion. The depth range is centered
on the `look_at` point and grows with the visible area, plus a fixed margin so
tall geometry is not clipped when zoomed in. `pixel_to_world(px)` un-projects a
cursor position (physical pixels, top-left origin) to the point on the
horizontal plane through the `look_at` point, plus the view ray toward the
viewer. The sample game uses it for mouse aiming. `look_at(center)` (M4)
re-centres the view so the camera can follow an actor, and `pan` shifts it.
`zoom_by(factor)` magnifies for factors below 1. The `Renderer` keeps the
camera's window size current (see `resize`). The camera is plain data, owned by
the game's `Context` and testable without a GPU. The uniform buffer and bind
group belong to the `Renderer`, which writes the projection on every `render`
call: the write is tiny, and a camera that follows an actor changes every frame
anyway. Free rotation is still deferred (see
RN1).

**`Shape`** - the appearance **component** a game attaches to entities (the
replacement for the old `Sprite`). `Shape { kind: ShapeKind, color: [f32; 4] }`:
a mesh choice plus a flat linear-RGBA color, lit by the scene's one directional
light. Its position is the entity's `WorldPoint` component.

**Spaces** - `WorldSpace` comes from `isomancy-setup`, so a game can change it
(see [architecture.md](../architecture.md#the-setup-crate)). `WorldPoint`
and the other world-space aliases come from
[`core`](core.md#public-api-surface-sketch---will-evolve). `render` defines its
own spaces, such as `PixelSpace`, using `isomancy-math`. Space types used in
GPU data must also be `Pod` and `Zeroable`. See
[lib.rs](../../render/src/lib.rs).

**`ShapeKind`** - which procedural mesh a drawable is: `HexSlab` (the
ground/terrain tile, its column height from the position's `z`), `House`,
`Cylinder`, `Sphere` (scene objects), `Prism` (an actor), and `Marker` (a facing
gizmo). Non-`HexSlab` shapes rest on the terrain surface (the slab top).

**`Facing`** - an optional `Facing(f32)` yaw (radians about the vertical axis)
applied to a drawable's mesh; absent means yaw `0.0`. Tiles leave it off;
oriented shapes (a house, a mouse-aimed actor/marker) set it.

**`Visibility`** - a per-**actor** occlusion policy component, retained across
the 3D step. `Always` keeps the actor readable through the world: where
something covers it, it shows as a translucent ghost. `Always` actors still hide
**each other**, and only the nearest one is drawn at each pixel, so a nearer NPC
hides part of the player and the player hides the marker at its feet. The
`scene` module docs explain how the depth and stencil buffers do this.
`Occludable` (the default when the component is absent) just lets the depth
buffer hide it, and counts as part of the world: an `Always` actor behind it
shows through as a ghost. `Hidden` skips the entity. Game rules such as line of
sight belong in the game, which sets this component: `Always` for an actor the
player can see, `Hidden` for one it can't.

**`RendererError`** - one variant per fallible `wgpu` step: init
(`CreateSurface`, `RequestAdapter`, `RequestDevice`, `NoSurfaceConfig`) plus
`Surface` for an unrecoverable per-frame error. Keeping `wgpu` out of the public
error is deliberate - it preserves "only `render` speaks `wgpu`," so a game
handles a plain `RendererError`. Implements `std::error::Error`;
`#[non_exhaustive]`.

**Internal draw paths.** Each draw path is its own module owning its GPU
resources by value: `scene` (the `ScenePipeline` - its render passes, one
pipeline per drawing stage, and the per-`ShapeKind` mesh/instance buffers)
reading `mesh` (procedural primitives) and `scene.wgsl` (flat directional
shading). `Renderer` owns the shared GPU core (surface/device/queue/config +
depth buffer) and composes them. The retired `tilemap`/`tilemap.wgsl` quad path
is gone.

## Dependencies

- **Internal:** `isomancy-core` (ECS vocabulary - reads `World` for positions
  and `Shape`s). `isomancy-subsys` returns with textured sprites (R1). Never
  `app`, a game or the facade.
- **External (v1):** `wgpu` (GPU), `winit` (the `Window` type it builds a
  surface from), `pollster` (block on `wgpu`'s async init so the public API is
  sync), `bytemuck` (cast POD vertex/instance/uniform structs to bytes),
  `isomancy-math` (vectors, matrices, transforms and rotations),
  `isomancy-setup` (`WorldSpace` and the view settings).
  All pinned in `[workspace.dependencies]`.

## In scope (v1, as milestones demand)

- Surface/device setup and a per-frame clear (M1).
- A pan/zoom `Camera` and the iso hex terrain read from the `World`, drawn
  instanced (M3, PRD R2/R20). ✅
- Moving **actors** (drawables that change position) drawn over the terrain, a
  follow `Camera::look_at`, and mouse aiming via `pixel_to_world`
  (M4, PRD R10/R21). ✅
- **3D meshes + depth buffer**: flat-shaded procedural primitives, one
  directional light, a depth buffer resolving occlusion, and the `Always` ghosts
  (pre-physics). ✅
- Planned: project meshes, then sprites and text. See the
  [milestones](../PRD.md#10-milestones).

## Out of scope (v1)

- **No windowing or event loop, no input.** `render` receives a `Window` and
  draws; `app` owns the loop and feeds `input` (architecture rule 5).
- **No asset decoding or file IO** - when textured art returns it will consume
  an already-decoded `Image`; loading/atlases live in `assets`.
- **No game rules or ECS mutation** - it *reads* the `World` to draw; it never
  applies game logic (that is the game) or physics.
- **Fixed isometric only.** The meshes are 3D and depth-tested, but the camera
  is a fixed true-isometric ortho view - no free rotation (RN1), no perspective,
  no general 3D scene graph.
- Post-processing, shadows, multi-pass effects - not for the v1 demo.

## Open questions (`render`-specific)

- **RN1 - Camera type: here or in `core`? - RESOLVED (M3): here, in `render`.**
  The pan/zoom `Camera` (with the fixed **true isometric** tilt described under
  *Public API surface* above) is view state, so per rule 1 it lives in `render`:
  only `render` consumes it today. **Free rotation is deferred.** Screen→world
  is now partly answered - `Camera::pixel_to_world` un-projects the cursor to
  the plane through the `look_at` point, staying in `render` for the
  mouse-aiming need; if `physics` or a general `input` picker later needs it, a
  minimal transform may move to `core`.
- **RN2 - Draw path & depth. - RESOLVED: a real depth buffer.** The initial M3
  path was one instanced flat-quad draw, CPU painter's-sorted back-to-front by
  grid Y then height `h`, with no depth buffer. The 3D-mesh step replaced that
  with a depth buffer (`compare: Less`, depth-writing) so the GPU resolves
  occlusion and instances upload in any order. The `Visibility::Always` ghosts
  depend on it, and on the stencil buffer that shares its texture.
  Alpha-blended silhouette edges are limited to that translucent ghost, so
  dropping the painter's sort costs no correctness. Revisit batching/atlas when
  tile count or distinct art grows (R3).
- **RN3 - Surface format & color space.** The renderer takes the surface's
  default (sRGB) format so alpha blending (the ghost pass) is gamma-correct.
  When textured art returns it will upload as `Rgba8UnormSrgb` to match. Revisit
  if an HDR or non-sRGB target is ever needed.
- **RN4 - Sync vs. async init.** `new` blocks via `pollster` to keep `app`
  free of an async runtime. If loading ever goes async (streaming assets),
  reconsider - but not for the v1 demo.
