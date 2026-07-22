//! `input` — the engine's layer-1 input subsystem, a module of
//! `isomancy-subsys`: turning `winit` keyboard and mouse events into queryable
//! state.
//!
//! This module owns the boundary between `winit`'s event model and the rest of
//! the engine. For the keyboard it answers two questions each frame — *is this
//! key held?* and *was this key just pressed?* — over a small, engine-owned
//! [`Key`] vocabulary, so game and renderer code never has to name `winit`'s
//! large `KeyCode` enum. For the mouse it records the last cursor position (in
//! physical pixels) and a per-frame scroll accumulator. The `winit`→state
//! boundary is the same for both: the sample forwards `KeyboardInput`,
//! `CursorMoved`, and `MouseWheel` events into this state.
//!
//! It is deliberately **pure state**: no `glam`, no axes, no "camera moves left
//! on `Left`" mapping, no reduction of `winit`'s `MouseScrollDelta` variants.
//! Turning keys, cursor, and scroll into motion is game *meaning* and lives in
//! the `sample` crate — mirroring how `assets` stays free of `wgpu`. This module
//! only records which of *our* keys are down, where the cursor last was, and how
//! far it has scrolled this frame.
//!
//! ## Why the logic is split
//!
//! `winit`'s [`KeyEvent`](winit::event::KeyEvent) is `#[non_exhaustive]` and
//! cannot be constructed in a test, so the `winit`-facing adapter is kept as
//! thin as possible. The real logic lives in two pure, unit-testable pieces:
//! [`map_keycode`] (a `KeyCode` → [`Key`] lookup) and [`InputState::apply`] (the
//! state transition). [`InputState::process_key`] just glues those to a real
//! event.
//!
//! Reached through the `isomancy` facade as `isomancy::subsys::input`.
//!
//! ```
//! use isomancy_subsys::input::{InputState, Key};
//!
//! let mut input = InputState::new();
//! input.apply(Key::W, true);
//! assert!(input.is_held(Key::W));
//! assert!(input.just_pressed(Key::W));
//!
//! input.end_frame();
//! assert!(input.is_held(Key::W)); // still down…
//! assert!(!input.just_pressed(Key::W)); // …but no longer *newly* pressed.
//! ```

use std::collections::HashSet;

use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

/// A key in the engine's own, deliberately small keyboard vocabulary.
///
/// This exists so game and renderer code can match on the handful of keys the
/// engine actually cares about instead of `winit`'s large
/// [`KeyCode`](winit::keyboard::KeyCode). Grow it as consumers need more keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// The `W` letter key.
    W,
    /// The `A` letter key.
    A,
    /// The `S` letter key.
    S,
    /// The `D` letter key.
    D,
    /// A "zoom in" key: the main `=`/`+` key or numpad `+`.
    Plus,
    /// A "zoom out" key: the main `-` key or numpad `-`.
    Minus,
}

/// Maps a `winit` physical [`KeyCode`] to our engine [`Key`], or `None` for keys
/// the engine does not care about.
///
/// Pure and total over its input, so it is directly unit-testable (`KeyCode`
/// variants are constructible in tests, unlike a whole
/// [`KeyEvent`](winit::event::KeyEvent)). Both the arrow cluster and `WASD` are
/// recognised, and the `=`/numpad-`+` keys fold to [`Key::Plus`] while `-`/
/// numpad-`-` fold to [`Key::Minus`], mirroring the sample's zoom controls.
pub fn map_keycode(code: KeyCode) -> Option<Key> {
    match code {
        KeyCode::ArrowUp => Some(Key::Up),
        KeyCode::ArrowDown => Some(Key::Down),
        KeyCode::ArrowLeft => Some(Key::Left),
        KeyCode::ArrowRight => Some(Key::Right),
        KeyCode::KeyW => Some(Key::W),
        KeyCode::KeyA => Some(Key::A),
        KeyCode::KeyS => Some(Key::S),
        KeyCode::KeyD => Some(Key::D),
        KeyCode::Equal | KeyCode::NumpadAdd => Some(Key::Plus),
        KeyCode::Minus | KeyCode::NumpadSubtract => Some(Key::Minus),
        _ => None,
    }
}

/// Queryable input state: which engine [`Key`]s are currently held, which became
/// held this frame, where the mouse cursor last was, and how far it has scrolled
/// this frame.
///
/// Feed it `winit` events via [`process_key`](Self::process_key),
/// [`set_cursor`](Self::set_cursor), and [`add_scroll`](Self::add_scroll) (or
/// drive the keyboard core directly with [`apply`](Self::apply)), read it with
/// [`is_held`](Self::is_held) / [`just_pressed`](Self::just_pressed) /
/// [`cursor`](Self::cursor) / [`scroll`](Self::scroll), then call
/// [`end_frame`](Self::end_frame) once per frame to age out the per-frame edges
/// (the "just pressed" set and the scroll accumulator).
#[derive(Debug, Default)]
pub struct InputState {
    /// Keys currently down.
    held: HashSet<Key>,
    /// Keys that transitioned from up to down since the last
    /// [`end_frame`](Self::end_frame).
    just_pressed: HashSet<Key>,
    /// Last known cursor position in physical pixels, or `None` until the mouse
    /// has moved over the window at least once.
    cursor: Option<(f32, f32)>,
    /// Scroll accumulated since the last [`end_frame`](Self::end_frame).
    scroll: f32,
}

impl InputState {
    /// Creates an empty input state with no keys held.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies a key press (`pressed == true`) or release (`pressed == false`).
    ///
    /// A press marks the key held and, if it was not already held, records it as
    /// newly pressed this frame. A release simply clears the held state. This is
    /// the pure core of the module, split out from `winit` so it can be tested
    /// without constructing a [`KeyEvent`](winit::event::KeyEvent).
    pub fn apply(&mut self, key: Key, pressed: bool) {
        if pressed {
            if self.held.insert(key) {
                self.just_pressed.insert(key);
            }
        } else {
            self.held.remove(&key);
        }
    }

    /// Folds a `winit` [`KeyEvent`] into the state.
    ///
    /// A thin adapter: it ignores events whose physical key is not a
    /// [`PhysicalKey::Code`] or whose keycode is not in our [`Key`] vocabulary,
    /// then forwards the rest to [`apply`](Self::apply). All the testable logic
    /// lives in [`map_keycode`] and [`apply`](Self::apply).
    pub fn process_key(&mut self, event: &KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        let Some(key) = map_keycode(code) else {
            return;
        };
        self.apply(key, event.state == ElementState::Pressed);
    }

    /// Returns `true` while `key` is held down.
    pub fn is_held(&self, key: Key) -> bool {
        self.held.contains(&key)
    }

    /// Returns `true` if `key` became held since the last
    /// [`end_frame`](Self::end_frame) — an edge, not a level.
    pub fn just_pressed(&self, key: Key) -> bool {
        self.just_pressed.contains(&key)
    }

    /// Records the last known cursor position, in physical pixels.
    ///
    /// Fed from `winit`'s `CursorMoved` event (the sample passes
    /// `position.x as f32, position.y as f32`). Purely stored — this module
    /// attaches no meaning to the coordinates.
    pub fn set_cursor(&mut self, x: f32, y: f32) {
        self.cursor = Some((x, y));
    }

    /// Returns the last known cursor position in physical pixels, or `None` if
    /// the mouse has not yet moved over the window.
    pub fn cursor(&self) -> Option<(f32, f32)> {
        self.cursor
    }

    /// Accumulates scroll `delta` into the running per-frame total.
    ///
    /// The sample reduces `winit`'s `MouseScrollDelta` (either `LineDelta(_, y)`
    /// or `PixelDelta(p)`) to a single scalar before calling this, so multiple
    /// wheel events within a frame sum together.
    pub fn add_scroll(&mut self, delta: f32) {
        self.scroll += delta;
    }

    /// Returns the scroll accumulated since the last
    /// [`end_frame`](Self::end_frame) — a per-frame edge, not a running level.
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Clears the per-frame edges: the "just pressed" set and the scroll
    /// accumulator. Held keys and the cursor position are left untouched.
    ///
    /// Call once per frame, after the frame has finished reading input, so the
    /// next frame's [`just_pressed`](Self::just_pressed) reflects only new
    /// presses and [`scroll`](Self::scroll) only new scrolling.
    pub fn end_frame(&mut self) {
        self.just_pressed.clear();
        self.scroll = 0.0;
    }
}
