//! Tests for running a [`Game`] on a [`Context`] without a window or GPU.

use isomancy_subsys::input::Key;

use super::*;

struct Counter {
    updates: u32,
    time: f32,
}

impl Game for Counter {
    fn new(context: &mut Context) -> Self {
        context.world.spawn();
        Self {
            updates: 0,
            time: 0.0,
        }
    }

    fn update(&mut self, _context: &mut Context, dt: f32) {
        self.updates += 1;
        self.time += dt;
    }
}

/// Reads the input and spawns an entity for each frame it is told to.
struct Reader {
    scroll_seen: f32,
}

impl Game for Reader {
    fn new(_context: &mut Context) -> Self {
        Self { scroll_seen: 0.0 }
    }

    fn update(&mut self, context: &mut Context, _dt: f32) {
        self.scroll_seen += context.input.scroll();
        if context.input.just_pressed(Key::W) {
            context.world.spawn();
        }
    }
}

#[test]
fn games_run_without_a_window() {
    let mut context = Context::new();
    let mut game = Counter::new(&mut context);
    game.update(&mut context, 0.25);
    game.update(&mut context, 0.5);
    assert_eq!((2, 0.75), (game.updates, game.time));
}

#[test]
fn a_new_context_has_no_meshes() {
    assert_eq!(0, Context::new().meshes.iter().count());
}

#[test]
fn new_can_change_the_world() {
    let mut context = Context::new();
    Counter::new(&mut context);
    assert_eq!(1, context.world.len());
}

#[test]
fn update_sees_the_input_and_can_change_the_world() {
    let mut context = Context::new();
    let mut game = Reader::new(&mut context);
    context.input.add_scroll(1.5);
    context.input.apply(Key::W, true);
    game.update(&mut context, 0.1);
    assert_eq!(1.5, game.scroll_seen);
    assert_eq!(1, context.world.len());

    context.input.end_frame();
    game.update(&mut context, 0.1);
    assert_eq!(1.5, game.scroll_seen);
    assert_eq!(1, context.world.len());
}
