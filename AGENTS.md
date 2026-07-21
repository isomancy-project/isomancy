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

- The whole engine lives under an umbrella facade crate, **`isomancy`** (the
  workspace root: root `Cargo.toml` is both `[workspace]` and `[package]`, with
  `src/lib.rs` re-exporting each layer). Consumers write `isomancy::core::…`;
  engine crates depend on one another *directly* (never through the facade).
- The layer-0 "core" is the crate **`isomancy-core`** (at `core/`), re-exported
  by the facade as **`isomancy::core`**, with one module per concern:
  `core::math`, `core::ecs`, `core::time`. (Re-exporting as a path segment is
  what lets the layer be called `core` — a top-level crate literally named
  `core` would clash with the standard library. Inside the crate's own tests it
  is referred to by its crate name, `isomancy_core`.)
- `core::math` is **implemented and green** (`cargo test` passes): `glam`
  `Vec2`/`Vec3` re-exported; a `HexVec<T>` coordinate — axial `q`, `r` (the two
  axes **120°** apart) plus a height `h` — in two flavours, `IHex` (`i32`, tiles)
  and `FHex` (`f32`, continuous); `distance`, `neighbor`s, and hex↔screen
  projection (`to_vec2`/`to_vec3`, `hex_to_screen`/`screen_to_hex`, all
  lattice-only — rotation/pan/zoom belong to the renderer's camera). Plus
  **metric-tensor `dot`/`cross`** (`Dot`/`Cross` traits on `HexVec`) that respect
  the non-orthonormal 120° basis: `dot → f32` (uᵀ·G·v), `cross → FHex`
  (right-handed), with the √det(G)·G⁻¹ transform const-folded at compile time via
  the `GramMatrix` trait. Tests live in `core/tests/math-test.rs`.
- `core::time` is **implemented and green**: `Clock` (wall-clock
  variable delta + total elapsed; `advance` for deterministic stepping) and
  `FixedTimestep` (fixed-step accumulator — `from_hz`/`accumulate`/`step`/`alpha`,
  with a `max_accumulated` clamp against the spiral of death), plus `Timer` /
  `TimerMode` — a poll-based `once`/`repeating` countdown (`tick`/`just_finished`/
  `finished`/`fraction`/`reset`), callback-free by design (no interrupts → stays
  deterministic). Tests in `core/tests/time-test.rs`.
- `core::ecs` is **implemented and green**: a minimal ECS — `Entity` (index +
  generation, so a recycled index never aliases a stale handle), `World`
  (`spawn`/`despawn`/`is_alive`/`len`, `insert`/`remove`/`get`/`get_mut`/
  `contains`, and single-component `query`/`query_mut`), a blanket `Component`
  impl for any `'static` type, and `type System = fn(&mut World)`. Storage is one
  `Vec<Option<T>>` per type behind a type-erased map (C2). No archetypes/
  scheduler/tuple-queries yet (deferred until a consumer needs them). Tests in
  `core/tests/ecs-test.rs`.
- `isomancy-subsys` (at `subsys/`, layer 1, facade `isomancy::subsys`) is
  **started** — the crate that holds each subsystem as a module; its first
  module, `assets` (`isomancy::subsys::assets`), was built to unblock the
  renderer. So far one job: `Image` — a decoded CPU-side RGBA8 image (`load`
  from disk via the `image` crate, PNG-only; `from_rgba8`;
  `dimensions`/`pixels`/`bytes_per_row`) plus an `AssetError`. Deliberately
  **no `wgpu`**: it hands the renderer plain pixels to upload. No internal deps
  yet (adds `core` when level/entity data lands). Atlases (R3) and level loading
  (R13) come later. Tests in `subsys/tests/image-test.rs`; charter in
  [docs/crates/assets.md](docs/crates/assets.md).
- The root `Cargo.toml` lists `members = ["core", "subsys"]` (more added
  just-in-time) and pins shared deps (`glam`, `num-traits`, `image`) in
  `[workspace.dependencies]`; crates opt in with `glam.workspace = true`. Engine
  crates sit one dir per layer at the repo root: `core/`, then `subsys/`,
  `render/`, `sample/` as they are built.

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

Full rules in [CONVENTIONS.md](CONVENTIONS.md) — **follow them for all code and
docs in this repo.** The hard limits (extract or split rather than exceed):

- **≤ 100 chars per line** (rustfmt `max_width` + `.editorconfig`); run
  `cargo fmt` before committing.
- **≤ 3 levels of nesting** in a function — flatten with early returns, `?`,
  guard clauses, iterator chains, or an extracted private helper.
- **≤ ~100 lines per function/method**, **≤ ~1000 lines per file** — split into
  focused helpers/modules (soft limits, use judgement).
- **Descriptive, intention-revealing names**; standard Rust casing; booleans as
  predicates (`is_`/`has_`/`should_`).
- Public items carry doc comments; library code prefers `Option`/`Result` over
  panics (document any panic under `# Panics`).
- **Zero warnings**: `cargo clippy --all-targets` and `cargo build` clean before
  a commit. Prose wraps at ~80 cols; commits follow `.gitlint`.

## Architecture — the one thing that matters

The whole project rests on a **strict acyclic dependency direction** between
crates. This is non-negotiable and is the answer to "will splitting into
subprojects become dependency hell?" — no, *as long as the direction below
holds*. Full detail in [docs/architecture.md](docs/architecture.md).

Layers (lower layers know nothing about higher ones):

- **Layer 0 — `core`** (crate `isomancy-core`, facade `isomancy::core`): ECS
  (`World`, `Entity` with generation, components, systems-as-functions), 2D/hex
  math, and timing helpers. Depends on **no** internal crate. Shared vocabulary
  everything else points toward.
- **Layer 1 — subsystems** (`subsys/*`): `assets` (asset + level loading),
  `input` (winit events → input state), `physics` (dynamics + collision),
  `persistence` (save/load via serde). Each depends only on `core`.
- **Layer 2 — `render`** (`isomancy-renderer`): `wgpu`/`winit` drawing, sprites,
  hex tilemap. Depends on `core` and `assets`.
- **Layer 3 — `sample`**: the demo game — binary / composition root. Depends on
  everything above (via the `isomancy` facade); **nothing depends on `sample`.**

The golden rules to enforce when touching crate boundaries:

1. `core` depends on no internal crate — if a type is used by 2+ crates, it
   belongs in `core`.
2. Nothing depends on `sample` (it is a leaf).
3. No cycles ever — a Rust cycle-compile error is a design signal; move the
   shared piece down a layer, don't work around it.
4. No sideways deps within a layer — subsystems (`physics`, `input`, …) never
   depend on each other; they communicate through shared `core` types and are
   composed by `sample`.
5. **`sample` owns the loop.** The `sample` binary (the game) drives the `winit`
   event loop, owns the window, feeds raw events to `input`, hands the window
   handle to `render` for surface creation, steps `physics`, and calls `render`.
   `core` provides timing *helpers* (clock, fixed-timestep accumulator), not the
   loop itself.
6. **Engine crates never depend on the `isomancy` facade.** They depend on one
   another directly (e.g. `render` → `isomancy-core`); the facade is for
   `sample` / external consumers and would otherwise form a cycle.

### Frame flow (v1)

Everything reads/writes the ECS `World` in `core`; subsystems never talk to each
other directly:

```txt
game loop (in `sample`, driven by winit):
  ├─ input:    winit events → InputState        (input → core)
  ├─ physics:  integrate dynamics, resolve collisions on World  (physics → core)
  ├─ sample:   apply game rules / interactions to World         (sample → core)
  └─ render:   read World (Position, Sprite, tilemap) → draw    (render → core, assets)
```

## Working conventions specific to this project

- **Build crates just-in-time, in dependency order** — do not scaffold all
  crates up front. Spec and build a crate only when you reach its milestone, so
  each crate's charter is written with real knowledge from the layer below.
  Order: `core` → `render` (+ minimal `assets`) → `input` → `physics` →
  `persistence`, with `sample` growing alongside. See the milestones in
  [PRD.md](PRD.md) §10.
- **Keep the ECS minimal** (resolved decision, PRD Q1): generational entity ids,
  one storage per component type (start `Vec<Option<T>>`, swappable for a sparse
  set behind the same API), systems as plain functions. Defer
  archetypes/scheduling/parallelism until something concrete demands them —
  build a game, not an ECS framework.
- **No game-specific types in engine crates.** `core` defines the *machinery*
  for components, never a game's actual components (tiles, health, items) —
  those live in `sample`.
- **Let `sample` drive the engine API.** Resist premature abstraction for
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
  ("fix your timestep")**. `core::time` provides a variable `Clock` and a
  `FixedTimestep` accumulator (fixed physics/logic steps + `alpha()` render
  interpolation); `sample` combines them in its loop. (PRD Q3 / core C4)
- ~~`glam` vs. hand-rolled math~~ — **resolved: `glam`** (used for `Vec2`/`Vec3`;
  the hex layer is hand-rolled on top). Hex coords are **axial `(q, r)` + height
  `h`** with the `q`/`r` axes at **120°** (pointy-top). (core C1 / R6)
- Where `persistence` lives — own crate vs. module in `core`/`assets`. (PRD Q4 /
  architecture A3)
