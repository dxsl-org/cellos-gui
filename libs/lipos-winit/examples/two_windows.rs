// SPDX-License-Identifier: MIT OR Apache-2.0
//! Two windows on one event loop the host owns, each with its own Lipos app
//! through `Embedded`: `cargo run --example two_windows`. Closing a window
//! drops its app; closing the last one ends the loop.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use lipos::prelude::*;
use lipos::Node;
use lipos_winit::Embedded;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

/// The host's user event: an app got a value from another thread.
#[derive(Debug)]
struct Wake(WindowId);

struct Host {
    proxy: EventLoopProxy<Wake>,
    windows: HashMap<WindowId, Embedded>,
    started: bool,
}

impl Host {
    fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        title: &str,
        root: impl FnOnce() -> Box<dyn Node>,
    ) -> Result<(), lipos_winit::Error> {
        let attributes = winit::window::Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(360, 240));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| lipos_winit::Error::Window(e.to_string()))?;
        let (id, proxy) = (window.id(), self.proxy.clone());
        let ui = Embedded::new(
            Rc::new(window),
            |renderer| App::new(root(), renderer).with_font(lipos_fonts::INTER_REGULAR, 16.0),
            move || {
                let _ = proxy.send_event(Wake(id));
            },
        )?;
        self.windows.insert(id, ui);
        Ok(())
    }
}

impl ApplicationHandler<Wake> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        let counter = || {
            let count = Signal::new(0);
            let inc = count.clone();
            lipos::column![
                Text::new(count.map(|n| format!("Count: {n}"))),
                Button::new("Increment").on_clicked(move || inc.update(|n| *n += 1)),
            ]
            .gap(8.0)
            .into_node()
        };
        let text = || Text::new("A second window, a second app.").into_node();
        for (title, root) in [
            ("Counter", &counter as &dyn Fn() -> Box<dyn Node>),
            ("Text", &text),
        ] {
            if let Err(error) = self.open(event_loop, title, root) {
                eprintln!("two_windows: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(ui) = self.windows.get_mut(&id) else {
            return;
        };
        let close = match event {
            WindowEvent::CloseRequested => true,
            _ => match ui.handle_event(&event) {
                Ok(()) => ui.take_close_request(),
                Err(error) => {
                    eprintln!("two_windows: {error}");
                    true
                }
            },
        };
        if close {
            // Dropping the `Embedded` drops its window.
            self.windows.remove(&id);
            if self.windows.is_empty() {
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, Wake(id): Wake) {
        if let Some(ui) = self.windows.get_mut(&id) {
            ui.wake();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let next: Option<Instant> = self
            .windows
            .values_mut()
            .filter_map(Embedded::about_to_wait)
            .min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<Wake>::with_user_event().build()?;
    let mut host = Host {
        proxy: event_loop.create_proxy(),
        windows: HashMap::new(),
        started: false,
    };
    event_loop.run_app(&mut host)?;
    Ok(())
}
