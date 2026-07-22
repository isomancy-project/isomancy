# AGENTS.md — guide for coding agents (and humans)

Single source of truth for anyone — human or AI coding agent — working in this
repo: what it is, its current state, how to build and test, the architecture
rules, and the coding conventions. Tool-agnostic on purpose; Claude Code loads
it through an `@AGENTS.md` import in `CLAUDE.md`. Keep shared guidance here;
put only tool-specific notes in that tool's own file.

## What this is

A 2D isometric game engine written in Rust, built directly on `wgpu` (GPU) and
`winit` (windowing), plus a first `game` that runs on it (a simple isometric,
hex-grid scene). Dual purpose: **learn** engine internals by building each
subsystem by hand, and end up with a **reusable** small engine — deliberately
*not* all-powerful; make a simple isometric game work first. The full statement
(motivation, in/out scope, foundational-deps policy, requirements) lives once in
[PRD.md](PRD.md) §1–§5.

## Current state (read before assuming anything works)

The project is at the **early scaffolding** stage. Most of the engine does not
exist yet:

- The whole engine lives under an umbrella facade crate, **`isomancy`**, which
  re-exports each layer so consumers write `isomancy::core::…`; engine crates
  depend on one another *directly*, never through the facade. Workspace layout
  and the facade mechanics are in
  [architecture.md](docs/architecture.md#the-workspace).
- `core::math` is **implemented and green**: `glam` `Vec2`/`Vec3`, a `HexVec<T>`
  axial hex coordinate (`IHex`/`FHex`) with distance/neighbours, lattice-only
  hex↔screen projection, and a metric-tensor `dot`/`cross` for the 120° basis.
  API and math rationale: [core.md](docs/crates/core.md); tests in
  `core/tests/math-test.rs`.
- `core::time` is **implemented and green**: `Clock` (variable delta),
  `FixedTimestep` (fixed-step accumulator with `alpha()` interpolation), and a
  poll-based `Timer`/`TimerMode` — callback-free by design so the loop stays
  deterministic. API in [core.md](docs/crates/core.md); tests in
  `core/tests/time-test.rs`.
- `core::ecs` is **implemented and green**: a minimal generational-id ECS
  (`World` with `spawn`/`despawn` and single-component `query`/`query_mut`; one
  `Vec<Option<T>>` per type behind a type-erased map; systems as plain
  functions). No archetypes/scheduler/tuple-queries yet (deferred until a
  consumer needs them — C2). API + rationale: [core.md](docs/crates/core.md);
  tests in `core/tests/ecs-test.rs`.
- `isomancy-subsys` (at `subsys/`, layer 1, facade `isomancy::subsys`) is
  **started** — two modules so far, both **green**:
  - `assets` was built to unblock the renderer. One job: `Image`, a decoded
    CPU-side RGBA8 image (`load` PNG from disk, `from_rgba8`, accessors) plus
    `AssetError`. Deliberately **no `wgpu`** — it hands the renderer plain pixels
    to upload. Atlases (R3) and level loading (R13) come later. Charter:
    [assets.md](docs/crates/assets.md); tests in `subsys/tests/image-test.rs`.
  - `input` (M4) turns `winit` keyboard events into queryable state: a small
    engine-owned `Key` vocabulary, `map_keycode` (pure `KeyCode` → `Key`), and an
    `InputState` with a testable `apply` core, a thin `process_key` `winit`
    adapter, and `is_held`/`just_pressed`/`end_frame`. Deliberately **pure state
    — no `glam`, no key→motion mapping** (that stays in `sample`, mirroring how
    `assets` stays free of `wgpu`). Charter: [input.md](docs/crates/input.md);
    tests in `subsys/tests/input-test.rs`.
- `isomancy-renderer` (at `render/`, layer 2, facade `isomancy::render`) is
  **through M4 and green** — the `wgpu` renderer, the only crate that speaks GPU.
  **M1** builds the `wgpu` stack and clears the frame; **M3** reads the ECS
  `World` and draws its tiles (entities with a `Sprite` + `IHex`) as one
  **instanced**, **painter's-sorted** (back-to-front, by grid Y then height `h`)
  hex tilemap, viewed through a pan/zoom `Camera` with a fixed **true isometric**
  tilt (`≈ 35.264°`; ground foreshortened, height risen separately). M2's
  single-sprite path was subsumed by the tilemap. **M4** adds moving actors:
  a `Sprite` entity is positioned by its `FHex` if it has one (an actor),
  else its `IHex` (a fixed tile) — one draw path. `Camera::look_at` lets the
  view follow an actor, and a per-actor `Visibility` policy
  (`Always`/`Occludable`/`Hidden`, default `Occludable`) drives an **X-ray
  cutout**: raised tiles (`h > 0`) drawn in front of an `Always` actor and
  overlapping it on screen fade their tint alpha to `OCCLUSION_ALPHA` (all
  CPU-side instance assembly — no pipeline/shader change). Modules: `renderer`
  (GPU core and frame loop), `camera`, and `tilemap` (owns the pipeline). API:
  `Renderer::new(window, tile_texture)`, `resize`, `render(&World, &Camera)`;
  exports `Renderer`, `Camera`, `Sprite`, `Visibility`, `RendererError`. Depends
  on `core`, `subsys`, `wgpu`/`winit`, and `glam`. Charter + milestone map:
  [render.md](docs/crates/render.md).
- `sample` (at `sample/`, layer 3, the demo binary) is **through M4 and green** —
  the composition root. It owns the `winit` event loop and window, builds the
  scene as `World` entities (a hexagonal patch of tiles: each with an `IHex`
  position and a `Sprite` tint, plus a raised central cluster), and generates the
  hex tile texture via `assets::Image`. **M4** adds a movable `Player` (a marker
  plus a continuous grid-space `Vec2`), drawn as a raised `Sprite` + `FHex` with
  `Visibility::Always`, and a stationary `Occludable` NPC behind the cluster as a
  contrast (it hides while the player X-rays through). The loop now runs on
  `ControlFlow::Poll` (continuous redraw via `about_to_wait`); each frame it
  ticks the `Clock`, builds a normalized grid-space direction from held W/A/S/D +
  arrows, integrates `player_pos += dir * SPEED * dt`, rewrites the player's
  `FHex`, calls `Camera::look_at(player_pos)`, renders, then `InputState::
  end_frame()`. `+`/`-` still zoom. The frame flow is now
  `input → game-rules(move) → render`. Reaches the engine only through the
  `isomancy` facade; never names `wgpu`. Run with `cargo run -p sample`.
- The root `Cargo.toml` lists `members = ["core", "subsys", "render", "sample"]`
  (more added just-in-time) and pins shared deps (`glam`, `num-traits`, `image`,
  `wgpu`, `winit`, `pollster`, `bytemuck`) in `[workspace.dependencies]`; crates
  opt in with `glam.workspace = true`.

Treat the design docs as the source of truth for *intent*, and the source tree
as a partial, in-flight realization of it.

## Build & test

Standard Cargo workspace (single `cargo build` is a hard requirement — R15):

```bash
cargo build                    # build the whole workspace
cargo test                     # run all tests across the workspace
cargo test -p isomancy-core    # test a single crate (use that crate's package name)
cargo test -p isomancy-core -- q_axis    # run tests whose name matches a filter
cargo run -p sample            # run the demo game binary (once the sample crate exists)
cargo clippy --all-targets     # lint
cargo fmt                      # format
```

There are also `.vscode/tasks.json` tasks (workspace + "current crate" / "current
test-file" variants of build/clippy/test) that scope cargo via the open file's
directory.

Per-crate tests live in that crate's `tests/` directory as integration tests
(e.g. `core/tests/math-test.rs`) — each engine crate must compile and pass its
own tests independently of `sample` (R16).

## Coding standards

Full rules — naming, Rust idioms, doc comments, commits, Markdown — live once in
[CONVENTIONS.md](CONVENTIONS.md); **follow them for all code and docs.** The four
numeric limits worth keeping in reach while editing (extract or split rather
than exceed):

- **≤ 100 chars per line** (rustfmt `max_width` + `.editorconfig`).
- **≤ 3 levels of nesting** in a function.
- **≤ ~100 lines** per function/method, **≤ ~1000 lines** per file (soft).

Everything else — intention-revealing names, `Option`/`Result` over panics, doc
comments on public items, zero warnings, ~80-col prose, `.gitlint` commits — is
in CONVENTIONS.md.

## Architecture — the one thing that matters

The whole project rests on a **strict acyclic dependency direction** between
crates (`core` → subsystems → `render` → `sample`, nothing depends on `sample`).
The four layers, the dependency DAG, and the six golden rules that enforce it
are defined **once** in
[docs/architecture.md](docs/architecture.md#the-golden-rules-this-is-the-whole-point)
— read them there before touching any crate boundary. The one-line version: **if
a type is used by 2+ crates it belongs in `core`; no cycles; no sideways deps;
`sample` owns the loop; engine crates never import the facade.**

**Frame flow (v1):** input → physics → game-rules → render, all reading and
writing the `core` `World`; subsystems never talk to each other directly. The
diagram is in [docs/architecture.md](docs/architecture.md#how-a-frame-flows-v1).

## Working conventions specific to this project

- **Build crates just-in-time, in dependency order** — do not scaffold all
  crates up front, so each charter is written with real knowledge from the layer
  below. The order and its rationale live in
  [architecture.md · Build order](docs/architecture.md#build-order); the
  milestones that pace it are [PRD §10](PRD.md#10-milestones-suggested-phasing).
- **Keep the ECS minimal** — generational ids, one storage per component type,
  systems as functions; defer archetypes/scheduling/parallelism until something
  demands them (build a game, not an ECS framework). The resolved decision is
  [PRD Q1](PRD.md#9-open-questions); the crate-level detail is in
  [core.md](docs/crates/core.md).
- **No game-specific types in engine crates.** `core` defines the *machinery*
  for components, never a game's actual components (tiles, health, items) —
  those live in `sample`.
- **Let `sample` drive the engine API.** Resist premature abstraction for
  "reusability"; refine crate APIs after the demo works. (Whether to extract a
  reusable `app`/`runtime` crate is deliberately deferred — see architecture A1.)
- **Per-crate design notes** live in [docs/crates/](docs/crates/) (a "charter" is
  a half-page design note, not a PRD). Update a crate's charter as its consumers
  reveal what they actually need. Charters exist for `core`, `assets`, `input`,
  and `render`; add one per crate as it is built.

## Open decisions not yet made (don't silently pick one)

Live status only — the full text of each decision lives once in
[PRD §9](PRD.md#9-open-questions) (with crate-scoped `C#/AS#/A#/RN#` angles in the
charters). Resolve deliberately; never pick one by accident of implementation:

- **Q1** ECS vs. simpler entity model — **resolved:** minimal ECS.
- **Q2** level **and** save-state data format (RON/JSON/TOML/custom) — **open.**
- **Q3** fixed vs. variable timestep — **resolved:** both ("fix your timestep").
- **Q4** crate list / naming — **resolved:** Isomancy facade + layered crates.
- **A3** where `persistence` lives (own crate vs. module) — **open.**
