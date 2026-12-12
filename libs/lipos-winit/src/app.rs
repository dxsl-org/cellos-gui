// SPDX-License-Identifier: MIT OR Apache-2.0
//! The winit `ApplicationHandler` behind [`run`](crate::run): one window whose
//! [`Embedded`] app ends the loop when it closes. Event handling and frames
//! live in [`Embedded`].

use std::rc::Rc;

use lipos::render::Renderer;
use lipos::App;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::{Embedded, Error};

pub type MakeApp = dyn FnOnce(Box<dyn Renderer>) -> App;

pub struct Handler {
    attributes: WindowAttributes,
    make: Option<Box<MakeApp>>,
    /// Wakes the loop when another thread sends the app a value.
    proxy: EventLoopProxy<()>,
    running: Option<Embedded>,
    /// Centre the window after the next presented frame.
    centre_pending: bool,
    pub error: Option<Error>,
}

impl Handler {
    pub fn new(
        attributes: WindowAttributes,
        centered: bool,
        make: Box<MakeApp>,
        proxy: EventLoopProxy<()>,
    ) -> Self {
        Self {
            attributes,
            make: Some(make),
            proxy,
            running: None,
            centre_pending: centered,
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
        let proxy = self.proxy.clone();
        let embedded = Embedded::new(Rc::new(window), make, move || {
            let _ = proxy.send_event(());
        })?;
        self.running = Some(embedded);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.start(event_loop) {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        if let WindowEvent::CloseRequested = event {
            event_loop.exit();
            return;
        }
        if let Err(error) = run.handle_event(&event) {
            self.fail(event_loop, error);
            return;
        }
        if let WindowEvent::RedrawRequested = event {
            if std::mem::take(&mut self.centre_pending) {
                centre_on_monitor(run.window());
            }
            if run.take_close_request() {
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        // A value arrived from another thread: tick to run its receiver.
        if let Some(run) = self.running.as_mut() {
            run.wake();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        event_loop.set_control_flow(match run.about_to_wait() {
            Some(next) => ControlFlow::WaitUntil(next),
            None => ControlFlow::Wait,
        });
    }
}

/// Centre `window` on the monitor it opened on, in winit's own physical
/// coordinates (mixing in OS metrics breaks under DPI virtualisation). No-op
/// where the monitor or size is unknown, or positioning is not allowed
/// (Wayland).
fn centre_on_monitor(window: &Window) {
    let Some(monitor) = window.current_monitor() else {
        return;
    };
    let (screen, origin, size) = (monitor.size(), monitor.position(), window.outer_size());
    if screen.width == 0 || size.width == 0 {
        return;
    }
    let x = origin.x + ((screen.width as i32 - size.width as i32) / 2).max(0);
    let y = origin.y + ((screen.height as i32 - size.height as i32) / 2).max(0);
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}
