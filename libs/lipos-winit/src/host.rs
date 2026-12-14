// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Host`]: an event loop running any number of windows, each with its own
//! Lipos app, and [`WindowOpener`], which opens more of them from UI code.
//! The loop ends when the last window closes or UI code calls
//! [`WindowOpener::exit`].

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use lipos::render::Renderer;
use lipos::{App, IntoNode, Platform};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use crate::host_windows::{Make, Pending, Shared, Slot, Windows};
use crate::platform::WinitPlatform;
use crate::{Embedded, Error, Window};

/// Several windows on one event loop.
///
/// ```no_run
/// use lipos::prelude::*;
///
/// let host = lipos_winit::Host::new();
/// let opener = host.opener();
/// host.opener().open(lipos_winit::Window::new("Main", (480, 320)), move || {
///     let opener = opener.clone();
///     Button::new("New window").on_clicked(move || {
///         opener.open(lipos_winit::Window::new("Another", (320, 200)), || Text::new("Hi"));
///     })
/// });
/// host.run().unwrap();
/// ```
#[derive(Default)]
pub struct Host {
    shared: Rc<Shared>,
}

impl Host {
    /// A host with no windows yet: open the first ones through
    /// [`opener`](Self::opener) before [`run`](Self::run).
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens windows on this host, now (they appear once the loop runs) or
    /// later from UI code.
    pub fn opener(&self) -> WindowOpener {
        WindowOpener {
            shared: self.shared.clone(),
        }
    }

    /// Run until the last window closes or [`WindowOpener::exit`] is called;
    /// returns at once when no window was opened. Errors: the event loop could
    /// not start, or a window or its surface could not be made or presented
    /// to (the loop ends at the first such error).
    pub fn run(self) -> Result<(), Error> {
        let event_loop = EventLoop::<Wake>::with_user_event()
            .build()
            .map_err(|e| Error::EventLoop(e.to_string()))?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let mut runner = Runner {
            windows: Windows::new(self.shared),
            proxy: event_loop.create_proxy(),
            resumed: false,
            error: None,
        };
        event_loop
            .run_app(&mut runner)
            .map_err(|e| Error::EventLoop(e.to_string()))?;
        runner.error.map_or(Ok(()), Err)
    }
}

/// Opens windows on a [`Host`] from the loop's thread, e.g. from a button.
/// A window opened during a turn of the loop is created at the end of that
/// turn; its [`WindowHandle`] has its id from then on.
#[derive(Clone)]
pub struct WindowOpener {
    shared: Rc<Shared>,
}

impl WindowOpener {
    /// Open `window` showing the tree `root` builds, like [`Window::run`].
    pub fn open<F, N>(&self, window: Window, root: F) -> WindowHandle
    where
        F: FnOnce() -> N + 'static,
        N: IntoNode,
    {
        let make = window.maker(root);
        self.push(window, make)
    }

    /// Open `window` with the `App` `make` builds, like [`Window::run_app`].
    pub fn open_app<F>(&self, window: Window, make: F) -> WindowHandle
    where
        F: FnOnce(Box<dyn Renderer>) -> App + 'static,
    {
        self.push(window, Box::new(make))
    }

    /// End the loop after this turn, closing every window.
    pub fn exit(&self) {
        self.shared.exit.set(true);
    }

    /// Open a window the host drives but Lipos does not draw: `make`
    /// creates it on the loop (a winit window and what shows in it, such as
    /// a webview) and returns its id with what handles its events, or `None`
    /// to show nothing after all (it was cancelled, or could not be made and
    /// said so its own way). `make` gets an opener of this host (to close
    /// the window later, say). Errors `make` returns end the loop, as for
    /// any window.
    pub fn open_window(
        &self,
        make: impl FnOnce(
                &ActiveEventLoop,
                &WindowOpener,
            ) -> Result<Option<(WindowId, Box<dyn HostWindow>)>, Error>
            + 'static,
    ) -> WindowHandle {
        self.queue(Make::Custom(Box::new(make)))
    }

    /// Close window `id` (any kind) at the end of this turn of the loop;
    /// the host forgets it and drops what drives it.
    pub fn close(&self, id: WindowId) {
        self.shared.closing.borrow_mut().push(id);
    }

    fn push(&self, window: Window, make: Box<crate::host_windows::MakeApp>) -> WindowHandle {
        self.queue(Make::App(window, make))
    }

    fn queue(&self, make: Make) -> WindowHandle {
        let handle = WindowHandle::default();
        self.shared.queue.borrow_mut().push_back(Pending {
            make,
            id: handle.0.clone(),
        });
        handle
    }
}

/// A window a [`WindowOpener`] opened.
#[derive(Clone, Debug, Default)]
pub struct WindowHandle(Rc<Cell<Option<WindowId>>>);

impl WindowHandle {
    /// The window's id, once it was created (`None` before that, or if
    /// creating it failed).
    pub fn id(&self) -> Option<WindowId> {
        self.0.get()
    }
}

/// The [`WindowOpener`] of the host running the app whose platform this is
/// (`EventCx::platform()`); `None` for apps not run by a [`Host`].
pub fn opener(platform: &dyn Platform) -> Option<WindowOpener> {
    let winit = platform.as_any()?.downcast_ref::<WinitPlatform>()?;
    winit.opener().cloned()
}

/// A window a [`Host`] drives that Lipos does not draw (a webview), opened
/// with [`WindowOpener::open_window`]. Dropping it releases the window.
pub trait HostWindow {
    /// Feed one event of this window; `true` when it must close (the host
    /// then drops it). A close button sends `CloseRequested`.
    fn event(&mut self, event: &WindowEvent) -> bool;

    /// Called each turn of the loop before it sleeps: when it must wake up
    /// next for this window (`None`, the default: on input only).
    fn about_to_wait(&mut self) -> Option<Instant> {
        None
    }
}

/// The loop's user event: a window's app got a value from another thread.
pub(crate) struct Wake(WindowId);

/// An open window: a Lipos app (and whether to centre it after its first
/// frame), or a window drawn by other means.
enum Live {
    App { ui: Box<Embedded>, centre: bool },
    Custom(Box<dyn HostWindow>),
}

impl Slot for Live {
    fn event(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        let (ui, centre) = match self {
            Live::Custom(window) => return Ok(window.event(event)),
            Live::App { ui, centre } => (ui, centre),
        };
        if let WindowEvent::CloseRequested = event {
            return Ok(true);
        }
        ui.handle_event(event)?;
        if let WindowEvent::RedrawRequested = event {
            if std::mem::take(centre) {
                crate::geometry::centre_on_monitor(ui.window());
            }
        }
        Ok(ui.take_close_request())
    }

    fn wake(&mut self) {
        if let Live::App { ui, .. } = self {
            ui.wake();
        }
    }

    fn about_to_wait(&mut self) -> Option<Instant> {
        match self {
            Live::App { ui, .. } => ui.about_to_wait(),
            Live::Custom(window) => window.about_to_wait(),
        }
    }
}

struct Runner {
    windows: Windows<Live>,
    proxy: EventLoopProxy<Wake>,
    /// Windows may be created only once the loop resumed.
    resumed: bool,
    error: Option<Error>,
}

impl Runner {
    fn open_pending(&mut self, event_loop: &ActiveEventLoop) {
        let (proxy, shared) = (&self.proxy, &self.windows.shared.clone());
        let result = self.windows.open_pending(|pending| {
            let opener = WindowOpener {
                shared: shared.clone(),
            };
            let (spec, make) = match pending.make {
                Make::Custom(make) => {
                    let made = make(event_loop, &opener)?;
                    return Ok(made.map(|(id, window)| (id, Live::Custom(window))));
                }
                Make::App(spec, make) => (spec, make),
            };
            // Hidden until attached: the screen-reader adapter must exist
            // before the window first shows. Maximizing shows it on
            // Windows, so that waits too.
            let attributes = spec.attributes().with_visible(false).with_maximized(false);
            let window = event_loop
                .create_window(attributes)
                .map_err(|e| Error::Window(e.to_string()))?;
            let (id, proxy) = (window.id(), proxy.clone());
            let backend = spec.backend_choice();
            #[allow(unused_mut)]
            let mut ui =
                Embedded::attach(Rc::new(window), make, Some(opener), backend, move || {
                    let _ = proxy.send_event(Wake(id));
                })?;
            ui.app_mut().set_access_name(spec.title());
            #[cfg(feature = "accesskit")]
            ui.enable_accessibility(event_loop)?;
            ui.window().set_visible(true);
            if spec.is_maximized() {
                ui.window().set_maximized(true);
            }
            let centre = spec.is_centered();
            Ok(Some((
                id,
                Live::App {
                    ui: Box::new(ui),
                    centre,
                },
            )))
        });
        if let Err(error) = result {
            self.fail(event_loop, error);
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error.get_or_insert(error);
        event_loop.exit();
    }
}

impl ApplicationHandler<Wake> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.resumed = true;
        self.open_pending(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Err(error) = self.windows.event(id, &event) {
            self.fail(event_loop, error);
        } else if self.windows.finished() {
            event_loop.exit();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, Wake(id): Wake) {
        // A value arrived from another thread: tick to run its receiver.
        self.windows.wake(id);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.resumed {
            return;
        }
        // Closed windows go first: a window opened in the same turn must not
        // become key while one about to go is torn down (macOS).
        self.windows.close_requested();
        self.open_pending(event_loop);
        if self.windows.finished() {
            event_loop.exit();
            return;
        }
        let next = self.windows.about_to_wait();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
