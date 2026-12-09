// SPDX-License-Identifier: MIT
//! The winit `ApplicationHandler` that drives one `ViApp` in one window.
//!
//! Frame contract: input is buffered as viUI events; `about_to_wait` asks for
//! a redraw when something is pending; `RedrawRequested` ticks the app and
//! presents what it damaged. A rendered frame asks for one more redraw, so
//! animations keep running and an idle app goes back to waiting.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use viui::app_runner::ViApp;
use viui::event::{Event, Modifiers};
use viui::layout::Point;
use viui::node::ViNode;
use viui::renderer::TargetRenderer;
use viui::target::BufferTarget;
use viui::theme::SystemPalette;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Theme, Window, WindowAttributes, WindowId};

use crate::events;
use crate::present::Presenter;

/// Default text size in logical pixels; scaled by the window's DPI factor.
const TEXT_PX: f32 = 16.0;

pub struct App<F: FnOnce() -> Box<dyn ViNode>> {
    attributes: WindowAttributes,
    root: Option<F>,
    running: Option<Running>,
    pub error: Option<String>,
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
}

impl<F: FnOnce() -> Box<dyn ViNode>> App<F> {
    pub fn new(attributes: WindowAttributes, root: F) -> Self {
        Self {
            attributes,
            root: Some(root),
            running: None,
            error: None,
        }
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let Some(root) = self.root.take() else {
            return Ok(());
        };
        let window = event_loop
            .create_window(self.attributes.clone())
            .map_err(|e| format!("create window: {e}"))?;
        let window = Rc::new(window);
        let back = Rc::new(RefCell::new(BufferTarget::new(1, 1)));
        let mut presenter =
            Presenter::new(window.clone(), back.clone()).map_err(|e| format!("softbuffer: {e}"))?;
        let size = window.inner_size();
        presenter.resize(size.width, size.height);
        let mut running = Running {
            app: ViApp::new(root(), Box::new(TargetRenderer::from_shared(back))).with_font(
                viui_fonts::INTER_REGULAR,
                TEXT_PX * window.scale_factor() as f32,
            ),
            window,
            presenter,
            pending: Vec::new(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            last_frame: Instant::now(),
            theme_serial: 0,
        };
        running.set_theme(running.window.theme());
        running.window.request_redraw();
        self.running = Some(running);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: String) {
        self.error = Some(error);
        event_loop.exit();
    }
}

impl Running {
    fn set_theme(&mut self, theme: Option<Theme>) {
        let palette = match theme {
            Some(Theme::Dark) => SystemPalette::Dark,
            _ => SystemPalette::Light,
        };
        self.theme_serial = self.theme_serial.wrapping_add(1);
        viui::theme::set_system(palette, self.theme_serial);
    }

    fn frame(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_millis();
        self.last_frame = now;
        let events = std::mem::take(&mut self.pending);
        if self
            .app
            .tick_with_dt(&events, u32::try_from(dt).unwrap_or(u32::MAX))
        {
            self.presenter.present()?;
            self.window.request_redraw();
        }
        Ok(())
    }
}

impl<F: FnOnce() -> Box<dyn ViNode>> ApplicationHandler for App<F> {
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
                    run.window.request_redraw();
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                run.set_theme(Some(theme));
                run.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(m) => run.mods = events::modifiers(m.state()),
            WindowEvent::CursorMoved { position, .. } => {
                run.cursor = Point::new(position.x as f32, position.y as f32);
                run.pending.push(Event::MouseMove { pos: run.cursor });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                run.pending
                    .extend(events::button(button, state, run.cursor));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                run.pending.push(events::scroll(delta, run.cursor));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event.text.as_deref();
                let mods = run.mods;
                run.pending
                    .extend(events::key(&event.logical_key, event.state, text, mods));
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = run.frame() {
                    self.fail(event_loop, format!("present: {e}"));
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(run) = &self.running {
            if !run.pending.is_empty() {
                run.window.request_redraw();
            }
        }
    }
}
