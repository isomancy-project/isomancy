//! The `winit` side of the app: a private [`Runner`] that turns window events
//! into [`Context`] changes and frames.
//!
//! The window and renderer can only be created once the event loop is running,
//! in [`resumed`](ApplicationHandler::resumed). Until then the runner has no
//! window and ignores redraw requests. `winit` callbacks cannot return errors,
//! so the first one is stored in [`Runner::error`] and stops the event loop.
//! `run` returns it afterwards.

use std::sync::Arc;

use isomancy_core::time::Clock;
use isomancy_renderer::Renderer;
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{MouseScrollDelta, WindowEvent},
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

use super::{AppError, Context, Game};

/// Pixels of high-resolution (`PixelDelta`) scroll treated as one wheel notch,
/// so trackpads and classic wheels feel roughly alike.
const PIXELS_PER_LINE: f32 = 60.0;

/// Owns the game and everything needed to run it in a window.
pub struct Runner<G: Game> {
    /// The window title.
    title: String,
    /// The state shared with the game; window events write into its input.
    context: Context,
    /// The game data, it must implement the [`Game`] trait.
    game: G,
    /// Measures the time between frames.
    clock: Clock,
    /// `None` until the first [`resumed`](ApplicationHandler::resumed).
    window: Option<Arc<Window>>,
    /// `None` until the window exists and the renderer has started.
    renderer: Option<Renderer>,
    /// The first error, which stopped the loop, for `run` to return.
    pub(crate) error: Option<AppError>,
}

impl<G: Game> Runner<G> {
    /// Create the runner and the game, without a window or event loop.
    ///
    /// The game is created with the same [`Context`] the runner keeps.
    pub fn new(title: String) -> Self {
        let mut context = Context::new();
        let game = G::new(&mut context);
        Self {
            title,
            context,
            game,
            clock: Clock::new(),
            window: None,
            renderer: None,
            error: None,
        }
    }

    /// Pass a new window size to the camera and the renderer.
    ///
    /// Ignored before the renderer exists. The camera gets at least one pixel
    /// in each direction, so a minimized window cannot give it a zero size.
    fn resize(&mut self, size: PhysicalSize<u32>) {
        let (w, h) = (size.width, size.height);
        if let Some(renderer) = self.renderer.as_mut() {
            self.context.camera.update_window_size((w.max(1), h.max(1)));
            renderer.resize(w, h);
        }
    }

    /// Run one frame: tick the clock, update the game, draw, then end the
    /// frame on the input. Does nothing before the renderer exists.
    ///
    /// The input is ended after drawing, so one frame's input is still intact
    /// while the game reads it. A drawing error is stored and stops the loop.
    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let dt = self.clock.tick().as_secs_f32();
        self.game.update(&mut self.context, dt);
        let res = renderer.render(&self.context.world, &mut self.context.camera);
        self.context.input.end_frame();
        if let Err(err) = res {
            self.fail(event_loop, AppError::Renderer(err));
        }
    }

    /// Record the cursor position, in physical pixels.
    fn cursor(&mut self, pos: PhysicalPosition<f64>) {
        self.context.input.set_cursor(pos.x as f32, pos.y as f32);
    }

    /// Add a scroll event to the scroll collected for this frame.
    fn scroll(&mut self, delta: MouseScrollDelta) {
        self.context.input.add_scroll(scroll_notches(delta));
    }

    /// Store `err` unless an earlier error is already stored, and stop the loop.
    fn fail(&mut self, event_loop: &ActiveEventLoop, err: AppError) {
        self.error.get_or_insert(err);
        event_loop.exit();
    }
}

impl<G: Game> ApplicationHandler for Runner<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title(&self.title);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                self.fail(event_loop, AppError::Window(Box::new(err)));
                return;
            }
        };

        match Renderer::new(window.clone(), &mut self.context.camera) {
            Ok(renderer) => {
                self.renderer = Some(renderer);
                self.window = Some(window);
                // Restart the clock: the runner was created before the window
                // and renderer, so the first frame would otherwise get a `dt`
                // that includes their start-up time.
                self.clock = Clock::new();
            }
            Err(err) => self.fail(event_loop, AppError::Renderer(err)),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::KeyboardInput { event, .. } => self.context.input.process_key(&event),
            WindowEvent::CursorMoved { position, .. } => self.cursor(position),
            WindowEvent::MouseWheel { delta, .. } => self.scroll(delta),
            WindowEvent::RedrawRequested => self.frame(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

/// Reduce a `winit` scroll delta to one signed scalar in wheel-notch units.
fn scroll_notches(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(p) => p.y as f32 / PIXELS_PER_LINE,
    }
}

#[cfg(test)]
mod tests;
