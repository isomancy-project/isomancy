//! Tests for the parts of the runner that need no window, GPU or event loop.

use winit::dpi::PhysicalPosition;

use super::*;

/// A game that leaves a mark in the context it is created with.
struct Marker {
    spawned: isomancy_core::ecs::Entity,
}

impl Game for Marker {
    fn new(context: &mut Context) -> Self {
        context.input.add_scroll(3.0);
        Self {
            spawned: context.world.spawn(),
        }
    }

    fn update(&mut self, _context: &mut Context, _dt: f32) {}
}

fn runner() -> Runner<Marker> {
    Runner::new("Test".to_string())
}

fn lines(y: f32) -> MouseScrollDelta {
    MouseScrollDelta::LineDelta(0.0, y)
}

fn pixels(y: f64) -> MouseScrollDelta {
    MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y))
}

#[test]
fn wheels_and_touchpads_scroll_in_the_same_unit() {
    assert_eq!(2.0, scroll_notches(lines(2.0)));
    assert_eq!(2.0, scroll_notches(pixels(120.0)));
}

#[test]
fn scrolling_down_is_negative() {
    assert_eq!(-1.0, scroll_notches(lines(-1.0)));
    assert_eq!(-2.0, scroll_notches(pixels(-120.0)));
}

#[test]
fn small_touchpad_scrolls_are_fractions_of_a_notch() {
    assert_eq!(0.5, scroll_notches(pixels(30.0)));
}

#[test]
fn only_the_vertical_scroll_counts() {
    assert_eq!(1.0, scroll_notches(MouseScrollDelta::LineDelta(5.0, 1.0)));
    let sideways = MouseScrollDelta::PixelDelta(PhysicalPosition::new(600.0, 60.0));
    assert_eq!(1.0, scroll_notches(sideways));
}

#[test]
fn new_creates_the_game_with_the_context_it_keeps() {
    let runner = runner();
    assert!(runner.context.world.is_alive(runner.game.spawned));
    assert_eq!(1, runner.context.world.len());
    assert_eq!(3.0, runner.context.input.scroll());
}

#[test]
fn new_starts_without_a_window_renderer_or_error() {
    let runner = runner();
    assert!(runner.window.is_none());
    assert!(runner.renderer.is_none());
    assert!(runner.error.is_none());
}

#[test]
fn cursor_events_reach_the_input() {
    let mut runner = runner();
    assert_eq!(None, runner.context.input.cursor());
    runner.cursor(PhysicalPosition::new(12.5, 40.0));
    assert_eq!(Some((12.5, 40.0)), runner.context.input.cursor());
    runner.cursor(PhysicalPosition::new(1.0, 2.0));
    assert_eq!(Some((1.0, 2.0)), runner.context.input.cursor());
}

#[test]
fn scroll_events_add_up_in_the_input() {
    let mut runner = runner();
    runner.context.input.end_frame();
    runner.scroll(lines(2.0));
    runner.scroll(pixels(-30.0));
    runner.scroll(lines(0.25));
    assert_eq!(1.75, runner.context.input.scroll());
}
