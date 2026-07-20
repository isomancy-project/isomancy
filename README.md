# Isomancy — a 2D Isometric Game Engine in Rust

**Isomancy** is a small 2D isometric game engine written in Rust on top of
[`wgpu`](https://github.com/gfx-rs/wgpu) (GPU) and
[`winit`](https://github.com/rust-windowing/winit) (windowing), together with a
first game built on it: a simple, walkable hex-grid isometric scene.

The project has two goals at once:

- **Learn** how a game engine works by building each subsystem — rendering, ECS,
  physics, input, assets, persistence — by hand rather than consuming an
  off-the-shelf engine.
- End up with a **reusable** engine capable of powering more simple 2D isometric
  games later.

It is intentionally *not* meant to be all-powerful — the priority is making one
simple isometric game work well first.

> **Status: early scaffolding.** The design is documented; the code is just
> beginning. The layer-0 `isomancy-core` crate is compiling and green — its
> `math` (hex/2D) and `time` (clock, fixed timestep, timers) modules are
> implemented; `ecs` is next. See [PRD.md](PRD.md) for the full plan and
> [docs/architecture.md](docs/architecture.md) for the crate layout.

## Layout

Single Cargo workspace (monorepo). Engine subsystems are internal library
crates, one dir per layer at the repo root (`core/`, `subsys/*`, `render/`);
`sample/` is the binary that wires them together. An umbrella facade crate,
`isomancy` (the workspace root itself), re-exports each layer so consumers write
`isomancy::core::…`.

Crates depend on each other in a strict acyclic direction — `core` at the
bottom, `sample` at the top, nothing depending on `sample`. This dependency
direction is the central design decision of the project; it is documented and
enforced in [docs/architecture.md](docs/architecture.md).

## Building

Requires a Rust toolchain (`cargo`, `rustc`).

```bash
cargo build            # build the whole workspace
cargo test             # run all tests
cargo run -p sample    # run the demo game (once the sample crate exists)
```

## Documentation

- [PRD.md](PRD.md) — product requirements, scope, and milestones.
- [docs/architecture.md](docs/architecture.md) — crate layout, dependency rules,
  and frame flow.
- [docs/crates/](docs/crates/) — per-crate design charters.
- [AGENTS.md](AGENTS.md) — guide for contributors and coding agents (state,
  build/test, architecture, conventions); imported by `CLAUDE.md` for Claude Code.
- [CONVENTIONS.md](CONVENTIONS.md) — coding & documentation conventions.

## Scope (v1)

**In:** sprite + hex-tilemap rendering with correct iso depth sorting, a minimal
ECS, a timed game loop, basic physics (dynamics + wall collision), keyboard/mouse
input, one interactable object, asset + hand-authored level loading, and
save/load persistence.

**Out (for now):** networking/multiplayer, a visual level editor, audio, a
scripting layer, 3D, and any from-scratch rewrite of the layers below `wgpu`/
`winit`.

## License

Not yet specified.
