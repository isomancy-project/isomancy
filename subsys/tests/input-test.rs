//! Integration tests for the `input` subsystem.
//!
//! These exercise the two pure pieces of the module - [`map_keycode`] and
//! [`InputState::apply`] - which is the whole point of splitting the logic that
//! way: `winit`'s `KeyEvent` is `#[non_exhaustive]` and can't be constructed
//! here, but `KeyCode` variants can, and `apply` needs no `winit` at all.

use isomancy_subsys::input::{map_keycode, InputState, Key};
use winit::keyboard::KeyCode;

#[test]
fn map_keycode_maps_known_keys() {
    assert_eq!(map_keycode(KeyCode::KeyW), Some(Key::W));
    assert_eq!(map_keycode(KeyCode::KeyA), Some(Key::A));
    assert_eq!(map_keycode(KeyCode::KeyS), Some(Key::S));
    assert_eq!(map_keycode(KeyCode::KeyD), Some(Key::D));
    assert_eq!(map_keycode(KeyCode::ArrowUp), Some(Key::Up));
    assert_eq!(map_keycode(KeyCode::ArrowDown), Some(Key::Down));
    assert_eq!(map_keycode(KeyCode::ArrowLeft), Some(Key::Left));
    assert_eq!(map_keycode(KeyCode::ArrowRight), Some(Key::Right));
}

#[test]
fn map_keycode_folds_zoom_aliases() {
    assert_eq!(map_keycode(KeyCode::Equal), Some(Key::Plus));
    assert_eq!(map_keycode(KeyCode::NumpadAdd), Some(Key::Plus));
    assert_eq!(map_keycode(KeyCode::Minus), Some(Key::Minus));
    assert_eq!(map_keycode(KeyCode::NumpadSubtract), Some(Key::Minus));
}

#[test]
fn map_keycode_ignores_unmapped_keys() {
    assert_eq!(map_keycode(KeyCode::Tab), None);
    assert_eq!(map_keycode(KeyCode::Escape), None);
}

#[test]
fn press_sets_held_and_just_pressed() {
    let mut input = InputState::new();
    assert!(!input.is_held(Key::W));
    assert!(!input.just_pressed(Key::W));

    input.apply(Key::W, true);
    assert!(input.is_held(Key::W));
    assert!(input.just_pressed(Key::W));
}

#[test]
fn end_frame_clears_just_pressed_but_keeps_held() {
    let mut input = InputState::new();
    input.apply(Key::W, true);

    input.end_frame();
    assert!(input.is_held(Key::W), "still held after the frame boundary");
    assert!(
        !input.just_pressed(Key::W),
        "no longer *newly* pressed after end_frame"
    );
}

#[test]
fn held_key_is_not_re_flagged_as_just_pressed() {
    let mut input = InputState::new();
    input.apply(Key::W, true);
    input.end_frame();

    // A repeat "pressed" while already held (e.g. an OS key-repeat) must not
    // count as a fresh press.
    input.apply(Key::W, true);
    assert!(input.is_held(Key::W));
    assert!(!input.just_pressed(Key::W));
}

#[test]
fn release_clears_held() {
    let mut input = InputState::new();
    input.apply(Key::W, true);
    assert!(input.is_held(Key::W));

    input.apply(Key::W, false);
    assert!(!input.is_held(Key::W));
}

#[test]
fn cursor_starts_none_and_records_last_position() {
    let mut input = InputState::new();
    assert_eq!(input.cursor(), None, "no position until the mouse moves");

    input.set_cursor(12.5, 34.0);
    assert_eq!(input.cursor(), Some((12.5, 34.0)));

    input.set_cursor(100.0, 200.0);
    assert_eq!(input.cursor(), Some((100.0, 200.0)), "keeps the latest");
}

#[test]
fn scroll_accumulates_and_end_frame_resets_it() {
    let mut input = InputState::new();
    assert_eq!(input.scroll(), 0.0, "no scroll on a fresh state");

    input.add_scroll(1.5);
    input.add_scroll(-0.5);
    assert_eq!(input.scroll(), 1.0, "deltas sum within a frame");

    input.set_cursor(7.0, 8.0);
    input.end_frame();
    assert_eq!(input.scroll(), 0.0, "end_frame zeroes the accumulator");
    assert_eq!(
        input.cursor(),
        Some((7.0, 8.0)),
        "cursor persists across the frame boundary"
    );
}

#[test]
fn keys_are_tracked_independently() {
    let mut input = InputState::new();
    input.apply(Key::Left, true);
    input.apply(Key::Right, true);

    assert!(input.is_held(Key::Left));
    assert!(input.is_held(Key::Right));
    assert!(!input.is_held(Key::Up));

    input.apply(Key::Left, false);
    assert!(!input.is_held(Key::Left));
    assert!(input.is_held(Key::Right));
}
