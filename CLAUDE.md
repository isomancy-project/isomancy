# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A 2D isometric game engine written in Rust, built directly on `wgpu` (GPU) and
`winit` (windowing), plus a first `game` that runs on it (a simple isometric,
hex-grid scene). Dual purpose: **learn** engine internals by building each
subsystem by hand, and end up with a **reusable** small engine. It is
deliberately *not* meant to be all-powerful — make a simple isometric game work
first. See [PRD.md](PRD.md) for full requirements and milestones.

Core subsystems (rendering logic, ECS, physics, interaction) are implemented by
hand rather than pulled from an off-the-shelf engine/ECS/physics crate — that is
the point of the project. Only foundational deps (`wgpu`, `winit`, and small
utilities like a serialization stack for level/save data) are taken as given.

## Current state (read before assuming anything works)

The project is at the **early scaffolding** stage. Most of the engine does not
exist yet:

- The layer-0 "core" is realized as a single crate, **`foundation`** (at
  `crates/foundation/`), with one module per concern: `foundation::math`,
  `foundation::ecs`, `foundation::time`. (A crate literally named `core` would
  clash with the standard library; "core" throughout these docs is the *layer*.)
- `foundation::math` is **implemented and green** (`cargo test` passes): `glam`
  `Vec2`/`Vec3` re-exported; a `HexVec<T>` coordinate — axial `q`, `r` (the two
  axes **120°** apart) plus a height `h` — in two flavours, `IHex` (`i32`, tiles)
  and `FHex` (`f32`, continuous); `distance`, `neighbor`s, and hex↔screen
  projection (`to_vec2`/`to_vec3`, `hex_to_screen`/`screen_to_hex`, all
  lattice-only — rotation/pan/zoom belong to the renderer's camera). Tests live
  in `crates/foundation/tests/math-test.rs`.
- `foundation::time` is **implemented and green**: `Clock` (wall-clock
  variable delta + total elapsed; `advance` for deterministic stepping) and
  `FixedTimestep` (fixed-step accumulator — `from_hz`/`accumulate`/`step`/`alpha`,
  with a `max_accumulated` clamp against the spiral of death), plus `Timer` /
  `TimerMode` — a poll-based `once`/`repeating` countdown (`tick`/`just_finished`/
  `finished`/`fraction`/`reset`), callback-free by design (no interrupts → stays
  deterministic). Tests in `crates/foundation/tests/time-test.rs`.
  `foundation::ecs` is still an empty stub.
- The root `Cargo.toml` globs `members = ["crates/*"]` and pins shared deps
  (`glam`, `num-traits`) in `[workspace.dependencies]`; crates opt in with
  `glam.workspace = true`.

Treat the design docs as the source of truth for *intent*, and the source tree
as a partial, in-flight realization of it.

## Build & test

Standard Cargo workspace (single `cargo build` is a hard requirement — R15):

```bash
cargo build                 # build the whole workspace
cargo test                  # run all tests across the workspace
cargo test -p foundation    # test a single crate (use that crate's package name)
cargo test -p foundation -- q_axis       # run tests whose name matches a filter
cargo run -p game           # run the game binary (once the game crate exists)
cargo clippy --all-targets  # lint
cargo fmt                   # format
```

Per-crate tests live in that crate's `tests/` directory as integration tests
(e.g. `crates/foundation/tests/math-test.rs`) — each engine crate must compile
and pass its own tests independently of `game` (R16).

## Architecture — the one thing that matters

The whole project rests on a **strict acyclic dependency direction** between
crates. This is non-negotiable and is the answer to "will splitting into
subprojects become dependency hell?" — no, *as long as the direction below
holds*. Full detail in [docs/architecture.md](docs/architecture.md).

Layers (lower layers know nothing about higher ones):

- **Layer 0 — `core`** (the `foundation` crate): ECS (`World`, `Entity` with
  generation, components, systems-as-functions), 2D/hex math, and timing helpers.
  Depends on **no** internal crate. Shared vocabulary everything else points
  toward.
- **Layer 1 — subsystems**: `assets` (asset + level loading), `input`
  (winit events → input state), `physics` (dynamics + collision),
  `persistence` (save/load via serde). Each depends only on `core`.
- **Layer 2 — `renderer`**: `wgpu`/`winit` drawing, sprites, hex tilemap.
  Depends on `core` and `assets`.
- **Layer 3 — `game`**: the binary / composition root. Depends on everything
  above; **nothing depends on `game`.**

The golden rules to enforce when touching crate boundaries:

1. `core` depends on no internal crate — if a type is used by 2+ crates, it
   belongs in `core`.
2. Nothing depends on `game` (it is a leaf).
3. No cycles ever — a Rust cycle-compile error is a design signal; move the
   shared piece down a layer, don't work around it.
4. No sideways deps within a layer — subsystems (`physics`, `input`, …) never
   depend on each other; they communicate through shared `core` types and are
   composed by `game`.
5. **`game` owns the loop.** `game` drives the `winit` event loop, owns the
   window, feeds raw events to `input`, hands the window handle to `renderer`
   for surface creation, steps `physics`, and calls `renderer`. `core` provides
   timing *helpers* (clock, fixed-timestep accumulator), not the loop itself.

### Frame flow (v1)

Everything reads/writes the ECS `World` in `core`; subsystems never talk to each
other directly:

```
game loop (in `game`, driven by winit):
  ├─ input:    winit events → InputState        (input → core)
  ├─ physics:  integrate dynamics, resolve collisions on World  (physics → core)
  ├─ game:     apply game rules / interactions to World         (game → core)
  └─ renderer: read World (Position, Sprite, tilemap) → draw    (renderer → core, assets)
```

## Working conventions specific to this project

- **Build crates just-in-time, in dependency order** — do not scaffold all
  crates up front. Spec and build a crate only when you reach its milestone, so
  each crate's charter is written with real knowledge from the layer below.
  Order: `core` → `renderer` (+ minimal `assets`) → `input` → `physics` →
  `persistence`, with `game` growing alongside. See the milestones in
  [PRD.md](PRD.md) §10.
- **Keep the ECS minimal** (resolved decision, PRD Q1): generational entity ids,
  one storage per component type (start `Vec<Option<T>>`, swappable for a sparse
  set behind the same API), systems as plain functions. Defer
  archetypes/scheduling/parallelism until something concrete demands them —
  build a game, not an ECS framework.
- **No game-specific types in engine crates.** `core` defines the *machinery*
  for components, never a game's actual components (tiles, health, items) —
  those live in `game`.
- **Let `game` drive the engine API.** Resist premature abstraction for
  "reusability"; refine crate APIs after the demo works. (Whether to extract a
  reusable `app`/`runtime` crate is deliberately deferred — see architecture A1.)
- **Per-crate design notes** live in [docs/crates/](docs/crates/) (a "charter" is
  a half-page design note, not a PRD). Update a crate's charter as its consumers
  reveal what they actually need. [docs/crates/core.md](docs/crates/core.md)
  exists; add one per crate as it is built.

## Open decisions not yet made (don't silently pick one)

These are flagged in the PRD/architecture and should be resolved deliberately,
not by accident of implementation:

- Data format for levels **and** save state (RON/JSON/TOML/custom) — ideally one
  serde-based stack serves both. (PRD Q2)
- ~~Fixed vs. variable timestep for the update loop~~ — **resolved: both
  ("fix your timestep")**. `foundation::time` provides a variable `Clock` and a
  `FixedTimestep` accumulator (fixed physics/logic steps + `alpha()` render
  interpolation); `game` combines them in its loop. (PRD Q3 / core C4)
- ~~`glam` vs. hand-rolled math~~ — **resolved: `glam`** (used for `Vec2`/`Vec3`;
  the hex layer is hand-rolled on top). Hex coords are **axial `(q, r)` + height
  `h`** with the `q`/`r` axes at **120°** (pointy-top). (core C1 / R6)
- Where `persistence` lives — own crate vs. module in `core`/`assets`. (PRD Q4 /
  architecture A3)
