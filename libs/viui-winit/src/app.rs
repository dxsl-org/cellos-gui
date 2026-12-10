// SPDX-License-Identifier: MIT
//! The winit `ApplicationHandler` that drives one `ViApp` in one window.
//!
//! Frame contract:
//! - input is buffered as viUI events and `about_to_wait` asks for a redraw;
//! - `RedrawRequested` ticks the app and presents what it damaged; a redraw we
//!   did not ask for (the window system lost the contents) presents the whole
//!   frame;
//! - while the app has timers (animations, toasts) ticks continue every
//!   `FRAME`; otherwise the loop sleeps until the next input.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use viui::app_runner::ViApp;
use viui::event::{Event, Modifiers};
use viui::layout::Point;
use viui::renderer::{TargetRenderer, ViRenderer};
use viui::target::BufferTarget;
use viui::theme::SystemPalette;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Theme, Window, WindowAttributes, WindowId};

use crate::input;
use crate::Error;
use crate::present::Presenter;

/// Tick period while the app has running timers.
const FRAME: Duration = Duration::from_millis(16);

pub type MakeApp = dyn FnOnce(Box<dyn ViRenderer>, f32) -> ViApp;
/// Applied to the app when the window's DPI scale changes.
pub type Rescale = dyn Fn(&mut ViApp, f32);

pub struct App {
    attributes: WindowAttributes,
    make: Option<Box<MakeApp>>,
    rescale: Option<Box<Rescale>>,
    running: Option<Running>,
    pub error: Option<Error>,
}

struct Running {
    window: Rc<Window>,
    app: ViApp,
    presenter: Presenter,
    pending: Vec<Event>,
    cursor: Point,
    mods: Modifiers,
    last_frame: Instant,
    theme_serial: u32,
    /// We asked for the next `RedrawRequested` (input, resize, timers).
    requested: bool,
}

impl App {
    pub fn new(
        attributes: WindowAttributes,
        make: Box<MakeApp>,
        rescale: Option<Box<Rescale>>,
    ) -> Self {
        Self {
            attributes,
            make: Some(make),
            rescale,
            running: None,
            error: None,
        }
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let Some(make) = self.make.take() else {
            return Ok(());
        };
        let window = event_loop
            .create_window(self.attributes.clone())
            .map_err(|e| Error::Window(e.to_string()))?;
        let window = Rc::new(window);
        let back = Rc::new(RefCell::new(BufferTarget::new(1, 1)));
        let mut presenter =
            Presenter::new(window.clone(), back.clone()).map_err(|e| Error::Surface(e.to_string()))?;
        let size = window.inner_size();
        presenter.resize(size.width, size.height);
        let renderer = Box::new(TargetRenderer::from_shared(back));
        let mut running = Running {
            app: make(renderer, window.scale_factor() as f32),
            window,
            presenter,
            pending: Vec::new(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            last_frame: Instant::now(),
            theme_serial: 0,
            requested: false,
        };
        running.set_theme(running.window.theme());
        running.redraw();
        self.running = Some(running);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error = Some(error);
        event_loop.exit();
    }
}

impl Running {
    fn redraw(&mut self) {
        self.requested = true;
        self.window.request_redraw();
    }

    /// Linux reports no window theme (X11) or only an app-chosen one
    /// (Wayland), so it stays Light there.
    fn set_theme(&mut self, theme: Option<Theme>) {
        let palette = match theme {
            Some(Theme::Dark) => SystemPalette::Dark,
            _ => SystemPalette::Light,
        };
        self.theme_serial = self.theme_serial.wrapping_add(1);
        viui::theme::set_system(palette, self.theme_serial);
    }

    fn frame(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let asked = std::mem::take(&mut self.requested);
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_millis();
        self.last_frame = now;
        let events = std::mem::take(&mut self.pending);
        let rendered = self
            .app
            .tick_with_dt(&events, u32::try_from(dt).unwrap_or(u32::MAX));
        self.window.pre_present_notify();
        if rendered {
            self.presenter.present()
        } else if !asked {
            self.presenter.present_all()
        } else {
            Ok(())
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.start(event_loop) {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if run.presenter.resize(size.width, size.height) {
                    run.app.mark_dirty();
                    run.redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(rescale) = &self.rescale {
                    rescale(&mut run.app, scale_factor as f32);
                    run.redraw();
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                run.set_theme(Some(theme));
                run.redraw();
            }
            WindowEvent::ModifiersChanged(m) => run.mods = input::modifiers(m.state()),
            WindowEvent::CursorMoved { position, .. } => {
                run.cursor = Point::new(position.x as f32, position.y as f32);
                run.pending.push(Event::MouseMove { pos: run.cursor });
            }
            WindowEvent::CursorLeft { .. } => {
                // Off every widget, so hover ends.
                run.cursor = Point::new(-1.0, -1.0);
                run.pending.push(Event::MouseMove { pos: run.cursor });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                run.pending
                    .extend(input::button(button, state, run.cursor));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                run.pending.push(input::scroll(delta, run.cursor));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event.text.as_deref();
                let mods = run.mods;
                run.pending
                    .extend(input::key(&event.logical_key, event.state, text, mods));
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = run.frame() {
                    self.fail(event_loop, Error::Present(e.to_string()));
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        if !run.pending.is_empty() {
            run.redraw();
        }
        if run.app.has_timers() {
            let next = run.last_frame + FRAME;
            if Instant::now() >= next {
                run.redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
