//! `app` - the engine's layer-3 crate: the window, the event loop and the frame
//! loop, so a game only has to implement [`Game`].
//!
//! It owns everything that touches `winit` and the renderer: it opens the
//! window, starts the renderer, passes keyboard, cursor and scroll events to
//! [`Context::input`], passes size changes to the renderer and the camera, and
//! measures the time between frames. Games therefore need neither `winit` nor
//! `wgpu`, and can be tested by calling [`Game::new`] and [`Game::update`] on a
//! [`Context`] directly, without a window or GPU.
//!
//! Each frame runs in this order: measure the time, [`Game::update`], draw the
//! [`World`], then end the frame on the [`InputState`]. A game has no drawing
//! function, because the renderer draws the world. Input events arrive between
//! frames, so `update` sees everything that happened since the previous frame.
//!
//! Reached through the `isomancy` facade as `isomancy::app`.
//!
//! ```no_run
//! use isomancy_app::{run, AppError, Context, Game};
//! use isomancy_subsys::input::Key;
//!
//! struct Demo {
//!     seconds_with_w_held: f32,
//! }
//!
//! impl Game for Demo {
//!     fn new(context: &mut Context) -> Self {
//!         context.world.spawn();
//!         Self { seconds_with_w_held: 0.0 }
//!     }
//!
//!     fn update(&mut self, context: &mut Context, dt: f32) {
//!         if context.input.is_held(Key::W) {
//!             self.seconds_with_w_held += dt;
//!         }
//!     }
//! }
//!
//! fn main() -> Result<(), AppError> {
//!     run::<Demo>("Demo")
//! }
//! ```

#![warn(missing_docs)]

mod runner;

use isomancy_core::ecs::World;
use isomancy_renderer::{Camera, RendererError};
use isomancy_subsys::input::InputState;

use runner::Runner;
use winit::event_loop::{ControlFlow, EventLoop};

/// The engine state a game can read and change.
pub struct Context {
    /// The entities and components. The renderer draws this each frame.
    pub world: World,
    /// The view of the world. It follows the window size; the game moves it.
    pub camera: Camera,
    /// The held keys, new key presses, cursor position and scrolling. The app
    /// updates it from window events, and clears the new presses and scrolling
    /// after each frame.
    pub input: InputState,
}

impl Context {
    /// Create a new Context instance.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Default for Context {
    fn default() -> Self {
        Self {
            world: World::new(),
            camera: Camera::new(),
            input: InputState::new(),
        }
    }
}

/// A game that [`run`] can drive.
///
/// The app creates the game once, before the window exists, and then calls
/// [`update`](Self::update) once per frame.
pub trait Game: Sized {
    /// Create the game and its first entities.
    fn new(context: &mut Context) -> Self;

    /// Advance the game by `dt` seconds.
    fn update(&mut self, context: &mut Context, dt: f32);
}

/// Application specific errors.
#[derive(Debug)]
pub enum AppError {
    /// Event loop error.
    EventLoop(Box<dyn std::error::Error>),
    /// Window error.
    Window(Box<dyn std::error::Error>),
    /// Renderer error.
    Renderer(RendererError),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Renderer(_) => f.write_str("the renderer failed"),
            AppError::EventLoop(_) => f.write_str("the event loop failed"),
            AppError::Window(_) => f.write_str("failed to open the window"),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AppError::Renderer(source) => Some(source),
            AppError::EventLoop(source) => Some(source.as_ref()),
            AppError::Window(source) => Some(source.as_ref()),
        }
    }
}

/// Open a window and run the game `G` until the window is closed.
///
/// `title` is the window title. The game is created with [`Game::new`] before
/// the event loop starts, so it exists even if the window can't be opened. This
/// call blocks until the event loop ends.
///
/// # Errors
///
/// Returns [`AppError::EventLoop`] if the event loop can't be created or fails,
/// [`AppError::Window`] if the window can't be opened, and
/// [`AppError::Renderer`] if the renderer can't start or a frame can't be drawn.
/// The first error stops the loop and is the one returned.
pub fn run<G: Game>(title: &str) -> Result<(), AppError> {
    let mut runner: Runner<G> = Runner::new(title.to_string());
    let event_loop = EventLoop::new().map_err(|err| AppError::EventLoop(Box::new(err)))?;

    event_loop.set_control_flow(ControlFlow::Poll);

    let result = event_loop.run_app(&mut runner);
    if let Some(err) = runner.error {
        return Err(err);
    }
    result.map_err(|err| AppError::EventLoop(Box::new(err)))
}

#[cfg(test)]
mod tests;
