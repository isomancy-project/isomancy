# Engine Architecture — Crate Layout & Dependency Map

**Status:** Draft · **Date:** 2026-07-18 · Companion to [PRD.md](../PRD.md)

This document defines how the engine is split into crates and — most importantly
— **who is allowed to depend on whom.** It exists to answer the founding
question of the project: *"will splitting into subprojects become dependency
hell?"* The answer is no, **as long as the dependency direction below is
enforced.** Dependency hell comes from cycles and separately-versioned packages;
a single workspace with a strict acyclic dependency graph avoids both.

## The workspace

One Cargo workspace (monorepo). Every crate is versioned together and built with
a single `cargo build`. Engine crates are libraries; the game is the binary that
wires them together (the "composition root").

The engine is named **Isomancy**. A single umbrella facade crate, `isomancy`
(the workspace root itself), re-exports each layer so consumers write
`isomancy::core::…`. Engine crates live one dir per layer at the repo root and
are added **just-in-time** — `core/` and `subsys/` exist today. The import path
deliberately **mirrors the source tree**: `isomancy::subsys::assets` is the
module at `subsys/src/assets/`, so a symbol's namespace tells you where its file
lives (and vice versa).

```txt
isomancy/                    (Cargo workspace root = the `isomancy` facade crate)
├─ Cargo.toml                [workspace] + [package] isomancy
├─ src/lib.rs                facade: `pub use isomancy_core as core;` (+ render/subsys as built)
├─ core/                     layer 0 — isomancy-core: ECS, math, time
├─ subsys/                   layer 1 — isomancy-subsys: one module per subsystem  [J-I-T]
│  └─ src/
│     ├─ assets/               asset + level-data loading   (isomancy::subsys::assets)
│     ├─ input/                winit events → input state   (…::subsys::input)
│     ├─ physics/              dynamics + collision         (…::subsys::physics)
│     └─ persistence/          save/load (serialize world)  (…::subsys::persistence)
├─ render/                   layer 2 — isomancy-renderer: wgpu; hex tilemap + camera (M3)
└─ sample/                   layer 3 — the demo game (binary, composition root)
```

## Dependency map

Arrows mean **"depends on"**. The graph is a DAG — it must never contain a
cycle. Read top-to-bottom: lower layers know nothing about higher ones.

`sample` reaches the engine through the `isomancy` facade; the engine crates
depend on one another **directly** (never through the facade — that would cycle).

```mermaid
graph TD
    sample[sample #40;binary#41;]
    isomancy[isomancy #40;facade#41;]
    renderer[render]
    subsys[subsys #40;assets, input, physics, persistence#41;]
    core[core]

    sample --> isomancy
    isomancy --> renderer
    isomancy --> subsys
    isomancy --> core

    renderer --> core
    renderer --> subsys
    subsys --> core
```

The subsystems (`assets`, `input`, `physics`, `persistence`) are **modules of
the single `isomancy-subsys` crate**, so at the crate-dependency level they are
one node. Within it they still must not depend sideways on one another (rule 4
below) — but since they now share a crate, the compiler no longer enforces that;
it is a review-time rule.

### Layered view

Package names carry the `isomancy-` prefix; the facade re-exports each under a
short path (`isomancy::core`, `isomancy::render`, …). The dir is the layer name.

| Layer | Dir | Crate | May depend on (internal) | Key external deps |
| ----- | --- | ----- | ------------------------ | ----------------- |
| 0 — Foundation | `core/` | `isomancy-core` | *(nothing internal)* | `glam`, `num-traits` (`serde` for component derives later) |
| 1 — Subsystems | `subsys/` | `isomancy-subsys` | `core` | `image` (assets), `winit` (input), `serde` + a format crate (persistence) |
| 2 — Rendering | `render/` | `isomancy-renderer` | `core`, `subsys` | `wgpu`, `winit`, `glam` |
| — Facade | `./` (root) | `isomancy` | *all engine crates* | none |
| 3 — Composition root | `sample/` | `sample` | `isomancy` (facade) | `winit` (owns the event loop) |

## The golden rules (this is the whole point)

1. **`core` depends on no internal crate.** It is the shared vocabulary
   (entities, components, math, time). Everything points *toward* it.
2. **Nothing depends on `sample`.** The game is a leaf. If an engine crate ever
   needs something from `sample`, that thing belongs in an engine crate instead.
3. **No cycles, ever.** If crate A needs B and B needs A, the shared piece
   belongs in a lower crate (usually `core`). Rust will refuse to compile a
   cycle — treat that error as a design signal, not an obstacle to work around.
4. **Avoid sideways dependencies within a layer.** `physics` should not depend
   on `render`, `input` should not depend on `physics`, etc. Subsystems
   communicate through shared `core` types and are composed by `sample`. Note
   the layer-1 subsystems are **modules of one crate (`isomancy-subsys`)**, so
   the compiler no longer refuses a sideways `use`; keep the modules from
   reaching into each other by review, not by `cargo`.
5. **The game owns the loop.** For v1 the `sample` binary owns the `winit` event
   loop, creates the window, feeds raw events to `input`, hands the window to
   `render` for surface creation, steps `physics`, and calls `render`.
   `core` provides *timing helpers* (a clock / fixed-timestep accumulator), not
   the loop itself. (See open question below about extracting a reusable runner.)
6. **Engine crates never depend on the `isomancy` facade.** The facade re-exports
   them for `sample`/external consumers; an engine crate reaching *up* into it
   would form a cycle. Engine crates use each other by package name directly.

## How a frame flows (v1)

```txt
game loop (in `sample`, driven by winit):
  ├─ input:    translate this frame's winit events → InputState         (input → core)
  ├─ physics:  integrate dynamics, resolve collisions on the World      (physics → core)
  ├─ sample:   apply game rules / interactions to the World             (sample → core)
  └─ render:   read World (Position, Sprite, tilemap) → draw            (render → core, assets)
```

Everything reads and writes the ECS `World` defined in `core`; the subsystems
never talk to each other directly.

## Build order

Crates are chartered and built **just-in-time, in dependency order** — not all
at once. Spec and build a crate only when you reach it, so each charter is
written with real knowledge from the crate below it:

1. `core` — first; everything depends on it. (See [crates/core.md](crates/core.md).)
2. `render` (+ minimal `assets`) — to satisfy "first sprite on screen".
3. `input`
4. `physics`
5. `persistence`
6. `sample` grows alongside all of the above as the thing that consumes them.

The `isomancy` facade is trivial (a few `pub use`s) and grows a re-export line
per engine crate as each is built.

## Open questions (architecture-level)

- **A1 — Reusable runner/app crate?** For v1 the `sample` binary owns the event
  loop. A second game would then re-implement it. Decide later whether to
  extract an `app`/`runtime` crate (window + loop + wiring) so games only supply
  systems. Deferred to avoid premature abstraction.
- **A2 — Does `render` own the window/surface, or does `sample`?** **Resolved —
  `sample` owns the `winit` event loop and `Window`; `render` owns the surface
  built from it.** The details (the `Arc<Window>` signature, the
  `Surface<'static>` lifetime) live once in the render charter:
  [crates/render.md](crates/render.md#who-owns-the-window-resolves-architecture-a2).
- **A3 — Where does `persistence` live?** PRD Q4 resolved it to its own
  `subsys/persistence` crate; the remaining sub-question — a module of
  `isomancy-subsys` vs. a standalone crate — is confirmed when it is built. See
  [PRD §9](../PRD.md#9-open-questions).
