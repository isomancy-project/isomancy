//! Tests for the [`Renderer`] on a real window, so they need a display and a GPU
//! adapter. They are ignored by default: `cargo test -p isomancy-renderer --
//! --ignored`.
//!
//! `winit` allows one event loop per process, so everything that needs the
//! window runs in a single test. Test threads are not the main thread, which
//! only Windows, Linux and the BSDs allow, so the module is built only there.

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

use super::*;

/// The window's first size, in physical pixels.
const FIRST: (u32, u32) = (320, 240);

/// What the renderer did to the camera, and whether it could draw.
#[derive(Debug, Default)]
struct Outcome {
    /// The window's size, as the renderer saw it at creation.
    first: (u32, u32),
    /// The camera after [`Renderer::new`].
    created: Option<Camera>,
    /// The camera after resizing to 300 × 200.
    resized: Option<Camera>,
    /// The camera after a minimized window's zero-size resize.
    minimized: Option<Camera>,
    /// The result of drawing one frame.
    rendered: Option<Result<(), String>>,
}

/// Opens a hidden window, runs the renderer on it once, then exits.
#[derive(Default)]
struct Probe {
    outcome: Outcome,
}

impl ApplicationHandler for Probe {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attributes = Window::default_attributes()
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(FIRST.0, FIRST.1));
        let window = event_loop
            .create_window(attributes)
            .expect("a window opens");
        let window = Arc::new(window);
        let size = window.inner_size();
        self.outcome.first = (size.width, size.height);

        let mut camera = Camera::new();
        let mut renderer = Renderer::new(window, &mut camera).expect("the renderer starts");
        self.outcome.created = Some(camera.clone());

        renderer.resize(&mut camera, 300, 200);
        self.outcome.resized = Some(camera.clone());

        renderer.resize(&mut camera, 0, 200);
        self.outcome.minimized = Some(camera.clone());

        let result = renderer.render(&World::new(), &camera);
        self.outcome.rendered = Some(result.map_err(|err| err.to_string()));
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// A camera sized to `size`, as the renderer should leave it.
fn sized(size: (u32, u32)) -> Camera {
    let mut camera = Camera::new();
    camera.update_window_size(size);
    camera
}

/// Run [`Probe`] on an event loop that may live off the main thread, as test
/// threads do.
fn probe() -> Outcome {
    #[cfg(windows)]
    use winit::platform::windows::EventLoopBuilderExtWindows;
    // Sets the same flag for X11, so it covers both Linux displays.
    #[cfg(not(windows))]
    use winit::platform::wayland::EventLoopBuilderExtWayland;

    let mut builder = EventLoop::builder();
    builder.with_any_thread(true);
    let event_loop = builder.build().expect("an event loop starts");
    let mut probe = Probe::default();
    event_loop.run_app(&mut probe).expect("the event loop runs");
    probe.outcome
}

#[test]
#[ignore = "needs a display and a GPU adapter"]
fn renderer_keeps_the_camera_at_the_window_size_and_draws() {
    let outcome = probe();

    assert_eq!(Some(sized(outcome.first)), outcome.created);
    assert_eq!(Some(sized((300, 200))), outcome.resized);
    assert_eq!(Some(sized((300, 200))), outcome.minimized);
    assert_eq!(Some(Ok(())), outcome.rendered);
}
