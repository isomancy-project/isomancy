# Charter - `isomancy-app` (the layer-3 *app runner*)

**Status:** Draft · **Date:** 2026-12-01 · Part of
[architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It is expected to
> change as the crate is built and its consumers reveal what they need.

**Layout.** `isomancy-app` (dir `app/`) is **layer 3**, re-exported by the
facade as `isomancy::app`. It may depend on `core`, `subsys`, `render` and
`winit`. No engine crate depends on it except the facade. Games sit above it,
in layer 4. Layout and dependency direction:
[architecture.md](../architecture.md#the-workspace).

## Responsibility (the one job)

`app` runs a game. It creates the window and the renderer, passes input and
size changes on, measures time, and draws each frame. A game implements the
`Game` trait and calls `run`, so it does not write its own `winit` loop. The
interface, frame order and error handling are in the
[setup design](../superpowers/specs/2026-12-01-setup-design.md#the-app-crate).
This charter does not repeat them.

The game receives a `Context` (the `World`, the `Camera` and the `InputState`).
`winit` and `wgpu` types do not appear in the interface.

## Dependencies

- **Internal:** `isomancy-core` (`World`, `Clock`), `isomancy-renderer`
  (`Renderer`, `Camera`) and `isomancy-subsys` (`InputState`).
- **External:** `winit` (the event loop and window).

## Explicitly NOT `app`'s job

- **No game rules or game types.** Components, key bindings and what the wheel
  does belong to the game. `app` only records the input.
- **No drawing code.** `render` draws the `World`; a game has no draw function.
- **No GPU concepts.** Only `render` speaks `wgpu`.
- **No fixed timestep or physics yet.** `update` gets the time since the last
  frame.

## Status

- **Built:** `Game`, `Context`, `run` and `AppError` in
  [app/src/lib.rs](../../app/src/lib.rs), and the private event handler in
  [app/src/runner/mod.rs](../../app/src/runner/mod.rs). The tests cover the
  parts that need no window, GPU or event loop.
- **Used by:** games, such as the
  [sample game](https://github.com/isomancy-project/sample), which implement
  `Game`. They do not need `winit`.
- **Known problem:** a key held while the window loses focus stays held,
  because `winit` sends no release for it.
