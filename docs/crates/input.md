# Charter - the `input` subsystem (`isomancy::subsys::input`)

**Status:** Draft · **Date:** 2026-07-22 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Layout.** `input` is a module of the layer-1 crate `isomancy-subsys` (at
`subsys/`, module `subsys/src/input/`), re-exported by the facade as
`isomancy::subsys::input`; its integration tests name the crate `isomancy_subsys`.
As a layer-1 subsystem it may depend on `core` and nothing else internal, and
nothing sideways (layout and rules:
[architecture.md](../architecture.md#the-workspace)).

## Responsibility (the one job)

`input` turns **`winit` keyboard and mouse events into queryable state** - the
boundary between `winit`'s event stream and the rest of the engine. It is built
just-in-time: the first consumer is milestone 4 ("input + movement"), which needs
to know, each frame, *which keys are held* (to move a character), *which were
just pressed* (edge actions), *where the cursor is* (to aim), and *how far the
wheel scrolled this frame* (to zoom). So today the module answers exactly those
questions and no more.

The load-bearing design line, mirroring `assets`: **`input` is pure state - it
never uses math types and never maps a key, cursor, or scroll to a motion.** It
records which of the engine's own [`Key`]s are down, where the cursor last was
(physical pixels), and how far the wheel has scrolled since the last frame;
deciding that `W` means "north-west", that the cursor position aims an actor, or
that the wheel zooms is game *meaning*, and that lives in the game. This keeps the
`game → input → core` direction acyclic and leaves the game free to rebind
inputs to actions without the subsystem having an opinion.

## The `Key` boundary (and why)

`winit`'s `KeyCode` enum is large and `winit`-specific. `input` re-expresses only
the handful of keys the engine cares about as a small engine-owned enum, `Key`
(`Up`/`Down`/`Left`/`Right`, `W`/`A`/`S`/`D`, `Plus`/`Minus`). Game and renderer
code match on `Key`, never on `KeyCode`, so `winit`'s vocabulary stops at this
module - the same containment `assets` gives `wgpu`. Grow `Key` as consumers ask
for more keys.

## Why the logic is split (testability)

`winit`'s `KeyEvent` is `#[non_exhaustive]` and cannot be constructed in a test,
so the `winit`-facing surface is kept as thin as possible and the real logic is
factored into two pure, unit-testable pieces:

- `map_keycode(KeyCode) -> Option<Key>` - a pure lookup (`KeyCode` variants *are*
  constructible in tests), returning `None` for keys the engine ignores.
- `InputState::apply(key, pressed)` - the pure state transition: a press marks
  the key held and, if newly down, records it in the "just pressed" edge set; a
  release clears it.
- `InputState::process_key(&KeyEvent)` - the only `winit`-shaped method: it
  unwraps the physical key, runs it through `map_keycode`, and forwards to
  `apply`. It carries no logic worth testing, which is the point - everything
  testable sits below it.

`is_held` / `just_pressed` read the state; `end_frame` (called once per frame,
after reading) ages out the "just pressed" set so it means *newly pressed this
frame*, and resets the scroll accumulator so `scroll` means *scrolled this
frame*.

The mouse rides the same `winit`→state boundary and stays just as thin: `app`
forwards `winit`'s `CursorMoved` to `set_cursor(x, y)` and `MouseWheel` to
`add_scroll(delta)`. `cursor` reads back the last position (or `None` until the
mouse has moved) and `scroll` the per-frame total - both plain state, no math
types.

## Explicitly NOT `input`'s job

- **No motion / no math types** - it does not turn keys, the cursor, or scroll
  into vectors, camera moves, or actions. Input→meaning mapping lives in
  the game (the sample game un-projects the cursor through the `Camera` and
  scales scroll into zoom).
- **No windowing or event loop** - it consumes `winit` *events* handed to it;
  `app` owns the loop and the `Window` (architecture rule 5).
- **No game rules** - it reports device state, not what the game does with it.

## Public API surface (sketch - will evolve)

- `Key` - the engine's small keyboard vocabulary (see above).
- `map_keycode(code) -> Option<Key>` - pure `KeyCode` → `Key` lookup.
- `InputState` - `new()`; `apply(key, pressed)` (testable core);
  `process_key(&KeyEvent)` (thin `winit` adapter); `is_held(key)`;
  `just_pressed(key)`; mouse state `set_cursor(x, y)` / `cursor() -> Option<(f32,
  f32)>` and `add_scroll(delta)` / `scroll() -> f32`; `end_frame()` (ages out
  `just_pressed` **and** the scroll accumulator; leaves held keys and the cursor).

## Dependencies

- **Internal:** *none yet.* Pure keyboard state needs nothing from `core`. Add
  `isomancy-core` the moment a real consumer appears (e.g. mapping input onto
  `core` component types), not before.
- **External (v1):** `winit`, pinned in `[workspace.dependencies]` - the module
  names `winit`'s `KeyCode`/`KeyEvent`/`ElementState` types only, and never opens
  a window. (The architecture table sanctions `winit` as `input`'s external dep.)

## Out of scope (v1)

- **Mouse buttons & tile picking** - cursor position and per-frame scroll are now
  recorded (above), but button state and screen↔world *tile picking* are still
  out; picking may pull a minimal transform into `core` (see render RN1, and the
  `Camera::pixel_to_world` un-project the sample game uses today for aiming).
- **Gamepad / other devices**, and **text / IME input**.
- **Rebindable bindings / action maps** - `Key`→action is the game's concern for
  now; a reusable binding layer waits for a real reuse story.
- **`just_pressed` release edges** (a `just_released`) and repeat handling - add
  when a consumer needs them.

## Open questions (`input`-specific)

- **IN1 - Where does key→action mapping live?** Today in the sample game,
  inline. If a second consumer or a config-driven rebinding need appears, a
  small action-map layer could live here (still without math types) or in the
  game; decide when the need is real, per "let the consumer drive the API."
- **IN2 - Mouse & tile picking.** Cursor position and scroll now live here; what
  remains open is *tile picking* proper (screen→world onto a hex tile). It needs a
  transform the `Camera` owns in `render` (`pixel_to_world` today); coordinate
  with render RN1 on whether a minimal transform moves down to `core` when a
  second consumer appears.
