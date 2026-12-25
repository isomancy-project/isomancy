# Engine architecture - crate layout and dependency map

**Status:** Draft · **Date:** 2026-07-18 · Companion to [PRD.md](PRD.md)

This document defines how the engine is split into crates and - most
importantly - **who is allowed to depend on whom.** It exists to answer the
founding question of the project: *"will splitting into subprojects become
dependency hell?"* The answer is no, **as long as the dependency direction below
is enforced.** Dependency hell comes from cycles and separately-versioned
packages; a single workspace with a strict acyclic dependency graph avoids both.

## The workspace

The engine crates share one Cargo workspace and a single `cargo build`. Math is
a [separate project](#math-is-a-separate-project). Engine crates are libraries;
the game is the binary that wires them together (the "composition root").

The engine is named **Isomancy**. A single umbrella facade crate, `isomancy`
(the workspace root itself), re-exports each layer so consumers write
`isomancy::core::…`. Engine crates live one dir per layer at the repo root and
are added **just-in-time**. The import path
deliberately **mirrors the source tree**: `isomancy::subsys::assets` is the
module at `subsys/src/assets/`, so a symbol's namespace tells you where its file
lives (and vice versa).

```txt
isomancy/                    (Cargo workspace root = the `isomancy` facade crate)
├─ Cargo.toml                [workspace] + [package] isomancy
├─ src/lib.rs                facade: re-exports the engine crates and isomancy-math
├─ core/                     layer 0 - isomancy-core: ECS, world space, time
│  └─ derive/                isomancy-core-derive: `#[derive(Component)]`, re-exported by core
├─ subsys/                   layer 1 - isomancy-subsys: one module per subsystem  [J-I-T]
│  └─ src/
│     ├─ assets/               asset + level-data loading   (isomancy::subsys::assets)
│     ├─ input/                winit events → input state   (…::subsys::input)
│     ├─ mesh/                 CPU meshes, tools, shapes    (…::subsys::mesh)
│     ├─ physics/              dynamics + collision         (…::subsys::physics)
│     └─ persistence/          save/load (serialize world)  (…::subsys::persistence)
├─ render/                   layer 2 - isomancy-renderer: wgpu; 3D meshes + camera
├─ app/                      layer 3 - isomancy-app: window, loop, frame order
└─ cli/                      isomancy-cli - the `isomancy` command line tool
```

### The command line tool

`cli/` builds the `isomancy` command, which creates new projects. It is a tool,
not a layer: it depends on no engine crate, and no crate depends on it. See its
[charter](crates/cli.md).

### Math is a separate project

[`isomancy-math`](https://github.com/isomancy-project/math) sits below layer 0
and depends on no engine crate. Its
[PRD](https://github.com/isomancy-project/math/blob/master/docs/PRD.md#2-problem-statement)
explains why it is separate.

- Its Git URL and tag are set once, in `[workspace.dependencies]` in the root
  [Cargo.toml](../Cargo.toml). Crates use `isomancy-math.workspace = true`.
  Cargo treats a different URL (even with `www.` added) or tag as a different
  crate, whose types are incompatible.
- Any engine crate that needs math depends on it directly.
- Games use it through the facade, as `isomancy::math`.

### The setup crate

[`isomancy-setup`](https://github.com/isomancy-project/setup) defines the world
space and the view settings. It is a separate project, so each game can change
them: the game has its own copy, which replaces the default through Cargo's
`[patch]`. `render` and the facade depend on it, and games use it as
`isomancy::setup`. Its rules are in the [setup
design](superpowers/specs/2026-12-01-setup-design.md#the-default-setup-crate).

## Dependency map

Arrows mean **"depends on"**. The graph is a DAG - it must never contain a
cycle. Read top-to-bottom: lower layers know nothing about higher ones.

Games are separate projects, such as the
[sample game](https://github.com/isomancy-project/sample). A game reaches the
engine through the `isomancy` facade; the engine crates depend on one another
**directly** (never through the facade - that would cycle).

```mermaid
graph TD
    game[game #40;separate project#41;]
    isomancy[isomancy #40;facade#41;]
    app[app]
    renderer[render]
    subsys[subsys #40;assets, input, mesh, physics, persistence#41;]
    core[core]
    derive[core/derive #40;proc macro#41;]
    math[isomancy-math #40;separate project#41;]
    setup[isomancy-setup #40;separate project#41;]

    game --> isomancy
    isomancy --> app
    isomancy --> renderer
    isomancy --> subsys
    isomancy --> core
    isomancy --> math
    isomancy --> setup

    core --> derive
    core --> math
    core --> setup
    renderer --> core
    renderer --> math
    renderer --> setup
    app --> renderer
    app --> subsys
    app --> core
    subsys --> core
    subsys --> math
    subsys --> setup
```

The subsystems (`assets`, `input`, `mesh`, `physics`, `persistence`) are **modules of
the single `isomancy-subsys` crate**, so at the crate-dependency level they are
one node. Within it they still must not depend sideways on one another (rule 4
below) - but since they now share a crate, the compiler no longer enforces that;
it is a review-time rule.

### Layered view

Package names carry the `isomancy-` prefix; the facade re-exports each under a
short path (`isomancy::core`, `isomancy::render`, …). The dir is the layer name.

| Layer | Dir | Crate | May depend on (internal) | Key external deps |
| ----- | --- | ----- | ------------------------ | ----------------- |
| 0 - Foundation | `core/` | `isomancy-core` | `core/derive` only | `isomancy-math`, `isomancy-setup` (`serde` for component derives later) |
| 0 - Foundation | `core/derive/` | `isomancy-core-derive` | *(nothing internal)* | `syn`, `quote`, `proc-macro2` |
| 1 - Subsystems | `subsys/` | `isomancy-subsys` | `core` | `image` (assets), `winit` (input), `isomancy-math`, `isomancy-setup`, `bytemuck` (mesh), `serde` + a format crate (persistence) |
| 2 - Rendering | `render/` | `isomancy-renderer` | `core` | `isomancy-math`, `isomancy-setup`, `wgpu`, `winit`, `pollster`, `bytemuck` |
| - Facade | `./` (root) | `isomancy` | *all engine crates* | `isomancy-math`, `isomancy-setup` |
| 3 - App runner | `app/` | `isomancy-app` | `core`, `subsys`, `render` | `winit` (owns the event loop and window) |
| 4 - Composition root | separate project | the game | `isomancy` (facade) | - |

## The golden rules (this is the whole point)

1. **`core` depends on no internal crate**, except its own derive macros in
   `core/derive`. Rust requires those to have a separate crate, which itself
   depends on no engine crate. `core` is the shared vocabulary (entities,
   components, world space, time). Everything points *toward* it.
   Math types come from [`isomancy-math`](#math-is-a-separate-project).
2. **Nothing depends on a game.** Games are leaves. If an engine crate ever
   needs something from a game, that thing belongs in an engine crate instead.
   Likewise, no engine crate depends on `app`, except the facade.
3. **No cycles, ever.** If crate A needs B and B needs A, the shared piece
   belongs in a lower crate (usually `core`). Rust will refuse to compile a
   cycle - treat that error as a design signal, not an obstacle to work around.
4. **Avoid sideways dependencies within a layer.** `physics` should not depend
   on `render`, `input` should not depend on `physics`, etc. Subsystems
   communicate through shared `core` types and are composed by games. Note
   the layer-1 subsystems are **modules of one crate (`isomancy-subsys`)**, so
   the compiler no longer refuses a sideways `use`; keep the modules from
   reaching into each other by review, not by `cargo`.
5. **`app` owns the loop.** The `app` crate owns the `winit` event loop,
   creates the window, feeds raw events to `input`, hands the window to
   `render` for surface creation, and each frame calls the game's `update`,
   then has `render` draw the world. The game does not run a loop or draw; it
   implements `Game`.
   `core` provides *timing helpers* (a clock / fixed-timestep accumulator), not
   the loop itself. See [A1](#open-questions-architecture-level).
6. **Engine crates never depend on the `isomancy` facade.** The facade
   re-exports them for games and external consumers; an engine crate reaching
   *up* into it would form a cycle. Engine crates use each other by package name
   directly.

## How a frame flows (v1)

```txt
frame loop (in `app`, driven by winit):
  ├─ input:    translate this frame's winit events → InputState         (input → core)
  ├─ physics:  integrate dynamics, resolve collisions on the World      (physics → core)
  ├─ game:     `Game::update` applies game rules to the World           (game → core)
  ├─ render:   read World (WorldPoint, Shape) → draw 3D meshes           (render → core)
  └─ input:    `end_frame` clears this frame's presses and scroll
```

`physics` does not exist yet, so `app` does not call it. For what is built so
far, see the [`app` charter](crates/app.md#status).

Everything reads and writes the ECS `World` defined in `core`; the subsystems
never talk to each other directly.

## Build order

Crates are chartered and built **just-in-time, in dependency order** - not all
at once. Spec and build a crate only when you reach it, so each charter is
written with real knowledge from the crate below it. The
[milestones](PRD.md#10-milestones) set the order of the work.

The `isomancy` facade is trivial (a few `pub use`s) and grows a re-export line
per engine crate as each is built.

## Open questions (architecture-level)

- **A1 - Reusable runner/app crate?** **Resolved:** yes, a small `app` crate.
  See the [setup
  design](superpowers/specs/2026-12-01-setup-design.md#the-app-crate) and its
  [charter](crates/app.md).
- **A2 - Does `render` own the window/surface, or does the game?** **Resolved -
  `app` owns the `winit` event loop and `Window`; `render` owns the surface
  built from it.** The details (the `Arc<Window>` signature, the
  `Surface<'static>` lifetime) live once in the render charter:
  [crates/render.md](crates/render.md#who-owns-the-window-resolves-architecture-a2).
- **A3 - Where does `persistence` live?** **Open.** It could be a
  module of `isomancy-subsys`, as shown in the layout above, or its own crate.
  Decide when it is built.
