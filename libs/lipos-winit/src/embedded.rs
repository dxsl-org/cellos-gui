// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Embedded`]: one Lipos `App` in a window of an event loop the host owns.
//!
//! Frame contract:
//! - input is buffered as Lipos events and [`Embedded::about_to_wait`] asks
//!   for a redraw;
//! - `RedrawRequested` ticks the app and presents what it damaged; a redraw we
//!   did not ask for (the window system lost the contents) presents the whole
//!   frame;
//! - while the app has timers (animations, toasts) ticks continue every
//!   `FRAME`; otherwise the window sleeps until the next input.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lipos::event::{Event, Modifiers};
use lipos::layout::Point;
use lipos::render::{BufferTarget, Renderer, SharedTarget, TargetRenderer};
use lipos::App;
use winit::event::{ElementState, WindowEvent};
use winit::window::{Theme, Window, WindowId};

use crate::geometry::{self, WindowGeometry};
use crate::input;
use crate::platform::WinitPlatform;
use crate::present::Present;
use crate::system_appearance::{self, Attachment};
use crate::Backend;
use crate::{Error, WindowOpener};

/// What [`Embedded::on_geometry`] calls.
type OnGeometry = dyn FnMut(&WindowGeometry);

/// Tick period while the app has running timers.
const FRAME: Duration = Duration::from_millis(16);

/// A Lipos `App` attached to a winit window the host created, for hosts that
/// run their own event loop (several windows, custom user events, windows
/// drawn by other means beside it).
///
/// The host owns the loop and the window's lifetime; per window it:
/// - forwards that window's events to [`handle_event`](Self::handle_event);
/// - calls [`about_to_wait`](Self::about_to_wait) from its own
///   `about_to_wait` and sleeps no later than the earliest deadline returned;
/// - calls [`wake`](Self::wake) when the `wake` callback given to
///   [`new`](Self::new) fired (it may fire on any thread);
/// - closes the window on `CloseRequested` or when
///   [`take_close_request`](Self::take_close_request) is true, by dropping
///   the `Embedded` (and its window).
///
/// ```no_run
/// use std::rc::Rc;
/// use lipos::prelude::*;
/// # fn host(window: winit::window::Window) -> Result<(), lipos_winit::Error> {
/// let mut ui = lipos_winit::Embedded::new(
///     Rc::new(window),
///     |renderer| App::new(Text::new("Hello").into_node(), renderer)
///         .with_font(lipos_fonts::INTER_REGULAR, 16.0),
///     || { /* send a user event; its handler calls `ui.wake()` */ },
/// )?;
/// // In `window_event` for `ui.id()`:      ui.handle_event(&event)?;
/// // In `about_to_wait`:                   let next = ui.about_to_wait();
/// # let _ = &mut ui; Ok(()) }
/// ```
pub struct Embedded {
    /// Before `window`: a GPU surface goes before the window it shows in.
    presenter: Box<dyn Present>,
    /// Presents that showed something, for diagnostics and benches.
    presented: u64,
    /// Which presenter that is (`Cpu` or `Gpu`).
    backend: Backend,
    /// What Lipos draws into and the presenter shows.
    back: SharedTarget<BufferTarget>,
    window: Rc<Window>,
    app: App,
    pending: Vec<Event>,
    /// Files dragged or dropped since the last flush.
    files: crate::files::FileBatch,
    cursor: Point,
    mods: Modifiers,
    /// Which typed text an input method leaves to key events.
    ime: crate::ime_gate::ImeGate,
    last_frame: Instant,
    /// We asked for the next `RedrawRequested` (input, resize, timers).
    requested: bool,
    /// UI code asked to close; reported once by `take_close_request`.
    close: bool,
    /// The scale the presenter's buffer was sized for.
    scale: f64,
    on_geometry: Option<Box<OnGeometry>>,
    /// The system material behind the window, kept on the theme's.
    backdrop: crate::backdrop::WindowBackdrop,
    /// Follows the system appearance until dropped with the window.
    _appearance: Attachment,
    /// What wakes this window's loop from another thread.
    #[cfg(feature = "accesskit")]
    wake: Arc<dyn Fn() + Send + Sync>,
    /// The screen-reader adapter, once enabled.
    #[cfg(feature = "accesskit")]
    access: Option<crate::access::Access>,
}

impl Embedded {
    /// Attach a Lipos app to a window the host created. `make` builds the
    /// `App` from the window's renderer (the same maker as
    /// [`run_app`](crate::run_app)). `wake` is called from any thread when
    /// the app received a value from another thread; the host must then call
    /// [`wake`](Self::wake) on its loop thread (e.g. through its
    /// `EventLoopProxy`). Errors: the softbuffer surface could not be made.
    pub fn new(
        window: Rc<Window>,
        make: impl FnOnce(Box<dyn Renderer>) -> App,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        Self::attach(window, make, None, Backend::Auto, wake)
    }

    /// [`new`](Self::new), presenting with `backend`.
    pub fn with_backend(
        window: Rc<Window>,
        make: impl FnOnce(Box<dyn Renderer>) -> App,
        backend: Backend,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        Self::attach(window, make, None, backend, wake)
    }

    /// [`new`](Self::new) for a [`Host`](crate::Host) window, whose platform
    /// carries the host's opener.
    pub(crate) fn attach(
        window: Rc<Window>,
        make: impl FnOnce(Box<dyn Renderer>) -> App,
        opener: Option<WindowOpener>,
        backend: Backend,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let back = Rc::new(RefCell::new(BufferTarget::new(1, 1)));
        let (mut renderer, mut presenter, mut backend) =
            crate::backend::renderer_and_presenter(&window, &back, backend)?;
        let size = window.inner_size();
        if !presenter.fits(size.width, size.height) {
            presenter = crate::backend::cpu(&window, &back)?;
            renderer = Box::new(TargetRenderer::from_shared(back.clone()));
            backend = Backend::Cpu;
        }
        presenter.resize(size.width, size.height);
        let mut app = make(renderer);
        app.set_scale(window.scale_factor() as f32);
        app.set_window_state(geometry::state(&window));
        app.set_platform(Box::new(WinitPlatform::new(window.clone(), opener)));
        // Readers name the window by its title; X11 and Wayland report none
        // (`App::set_access_name` sets one).
        app.set_access_name(window.title());
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        app.set_waker({
            let wake = wake.clone();
            move || wake()
        });
        let appearance = system_appearance::attach(wake.clone(), dark(window.theme()));
        let mut embedded = Self {
            app,
            presenter,
            presented: 0,
            backend,
            back,
            pending: Vec::new(),
            files: Default::default(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            ime: Default::default(),
            last_frame: Instant::now(),
            requested: false,
            close: false,
            scale: window.scale_factor(),
            on_geometry: None,
            backdrop: Default::default(),
            _appearance: appearance,
            #[cfg(feature = "accesskit")]
            wake,
            #[cfg(feature = "accesskit")]
            access: None,
            window,
        };
        embedded.redraw();
        Ok(embedded)
    }

    /// Let screen readers read and drive the app (feature `accesskit`).
    /// Call it before the window is first shown: create the window with
    /// `WindowAttributes::with_visible(false)` (and not maximized: that
    /// shows it on Windows), attach, call this, then show it. The window's
    /// name for readers is its title; on X11 and Wayland set one with
    /// `app_mut().set_access_name`. [`Host`](crate::Host) windows have all
    /// this already. A second call does nothing.
    /// Errors: the window is already visible.
    #[cfg(feature = "accesskit")]
    pub fn enable_accessibility(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
    ) -> Result<(), Error> {
        if self.access.is_some() {
            return Ok(());
        }
        if self.window.is_visible() == Some(true) {
            return Err(Error::Window(String::from(
                "accessibility must be enabled before the window is shown",
            )));
        }
        let access = crate::access::Access::new(event_loop, &self.window, self.wake.clone());
        self.access = Some(access);
        Ok(())
    }

    /// How many frames were sent to the screen (a frame that changed
    /// nothing is not); idle windows present none.
    pub fn presented(&self) -> u64 {
        self.presented
    }

    /// The presenter in use: `Cpu` or `Gpu` (what was asked for, unless
    /// the GPU was unavailable).
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// The window the app is drawn in.
    pub fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// The id of [`window`](Self::window), to route events.
    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Where the window is and how big, to restore it next time through
    /// [`Window::position`](crate::Window::position),
    /// [`Window::maximized`](crate::Window::maximized) and its size.
    pub fn geometry(&self) -> WindowGeometry {
        geometry::geometry(&self.window)
    }

    /// Call `f` with the new [`geometry`](Self::geometry) whenever the window
    /// moved or was resized (maximising included), e.g. to save it.
    pub fn on_geometry(&mut self, f: impl FnMut(&WindowGeometry) + 'static) {
        self.on_geometry = Some(Box::new(f));
    }

    /// Feed one event of this window. `CloseRequested` is ignored (the host
    /// decides); `RedrawRequested` ticks the app and presents the frame.
    /// Errors: the frame could not be presented.
    pub fn handle_event(&mut self, event: &WindowEvent) -> Result<(), Error> {
        crate::ime_gate::log(event);
        #[cfg(feature = "accesskit")]
        if let Some(access) = &mut self.access {
            access.process_event(&self.window, event);
        }
        match event {
            WindowEvent::Resized(size) => {
                if self.resize(size.width, size.height)? {
                    self.app.mark_dirty();
                    self.redraw();
                }
                self.app.set_window_state(geometry::state(&self.window));
                self.geometry_changed();
            }
            WindowEvent::Moved(_) => self.geometry_changed(),
            WindowEvent::Occluded(_) => {
                self.app.set_window_state(geometry::state(&self.window));
                self.redraw();
            }
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                inner_size_writer,
            } => {
                // Keep the logical size: ask for it at the new scale and size
                // the buffer for it before the `Resized` that may follow.
                let size =
                    geometry::scaled_size(self.window.inner_size(), self.scale, *scale_factor);
                let _ = inner_size_writer.clone().request_inner_size(size);
                self.scale = *scale_factor;
                self.resize(size.width, size.height)?;
                self.app.set_scale(*scale_factor as f32);
                self.app.mark_dirty();
                self.redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                system_appearance::window_theme(dark(Some(*theme)));
                self.redraw();
            }
            WindowEvent::Focused(true) => system_appearance::focused(),
            WindowEvent::ModifiersChanged(m) => {
                self.mods = input::modifiers(m.state());
                self.pending.push(Event::ModifiersChanged(self.mods));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Point::new(position.x as f32, position.y as f32);
                self.pending.push(Event::MouseMove { pos: self.cursor });
            }
            WindowEvent::CursorLeft { .. } => {
                // Off every widget, so hover ends.
                self.cursor = Point::new(-1.0, -1.0);
                self.pending.push(Event::MouseMove { pos: self.cursor });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.pending
                    .extend(input::button(*button, *state, self.cursor));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.pending.push(input::scroll(*delta, self.cursor));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = match event.state {
                    ElementState::Pressed => self.ime.key_text(event.text.as_deref()),
                    ElementState::Released => None,
                };
                self.pending
                    .extend(input::key(&event.logical_key, event.state, text, self.mods));
            }
            WindowEvent::Ime(ime) => {
                self.ime.ime(ime);
                self.pending.extend(input::ime(ime.clone()));
            }
            WindowEvent::HoveredFile(path) => self.files.hovered(path),
            WindowEvent::DroppedFile(path) => self.files.dropped(path),
            WindowEvent::HoveredFileCancelled => self.files.cancelled(),
            WindowEvent::RedrawRequested => {
                self.frame().map_err(Error::Present)?;
                self.close |= self.app.take_close_request();
            }
            _ => {}
        }
        Ok(())
    }

    /// The app got a value from another thread: schedule a tick to run its
    /// receiver.
    pub fn wake(&mut self) {
        #[cfg(feature = "accesskit")]
        if let Some(access) = &mut self.access {
            access.serve(&mut self.app);
        }
        self.redraw();
    }

    /// Call from the host's `about_to_wait`. Requests a redraw if input is
    /// pending or a timer is due, and returns when the host must wake up next
    /// for timers and animations (`None`: only on input). A host with several
    /// windows sleeps until the earliest deadline of all of them.
    pub fn about_to_wait(&mut self) -> Option<Instant> {
        // One event per drag step, whatever number of files winit reported.
        // The pointer's place if it is in the window (it left it when the
        // drag started in another app).
        let inside = self.cursor.x >= 0.0 && self.cursor.y >= 0.0;
        let files = self.files.take(inside.then_some(self.cursor));
        self.pending.extend(files);
        if !self.pending.is_empty()
            || (self.backend == Backend::Gpu && self.presenter.device_failed())
        {
            self.redraw();
        }
        let ms = self.app.next_deadline()?;
        // Animations tick every frame; timers sleep until they are due.
        let next = self.last_frame + Duration::from_millis(u64::from(ms)).max(FRAME);
        if Instant::now() >= next {
            self.redraw();
        }
        Some(next)
    }

    /// True once after UI code asked to close through `App::close_handle`.
    pub fn take_close_request(&mut self) -> bool {
        std::mem::take(&mut self.close) | self.app.take_close_request()
    }

    /// The app, e.g. to mark it dirty after changing state from outside.
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    fn geometry_changed(&mut self) {
        if let Some(f) = self.on_geometry.as_mut() {
            f(&geometry::geometry(&self.window));
        }
    }

    fn redraw(&mut self) {
        self.requested = true;
        self.window.request_redraw();
    }

    fn frame(&mut self) -> Result<(), String> {
        let asked = std::mem::take(&mut self.requested);
        if self.backend == Backend::Gpu && self.presenter.device_failed() {
            let size = self.window.inner_size();
            crate::backend::fallback_to_cpu(
                &mut self.presenter,
                &mut self.backend,
                &mut self.app,
                (&self.window, &self.back),
                (size.width, size.height),
                "GPU device lost or error",
            )
            .map_err(|e| e.to_string())?;
            self.backdrop.reset();
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_millis();
        self.last_frame = now;
        let events = std::mem::take(&mut self.pending);
        let rendered = self
            .app
            .tick_with_dt(&events, u32::try_from(dt).unwrap_or(u32::MAX));
        let mut fell_back = false;
        if self.backend == Backend::Gpu && self.presenter.device_failed() {
            let size = self.window.inner_size();
            crate::backend::fallback_to_cpu(
                &mut self.presenter,
                &mut self.backend,
                &mut self.app,
                (&self.window, &self.back),
                (size.width, size.height),
                "GPU device lost or error",
            )
            .map_err(|e| e.to_string())?;
            self.backdrop.reset();
            let _ = self.app.tick_with_dt(&[], 0);
            fell_back = true;
        }
        #[cfg(feature = "accesskit")]
        if let Some(access) = &mut self.access {
            access.after_frame(&mut self.app);
        }
        let backdrop = self.app.window_backdrop();
        let system = crate::backdrop::system(&self.window);
        let rekeyed = self.backdrop.sync(&system, backdrop, &mut *self.presenter);
        // A redraw nobody asked for: the window system lost the contents.
        let present_res = if fell_back || rekeyed || (!rendered && !asked) {
            self.presenter.present_all()
        } else {
            self.presenter.present()
        };
        let shown = match present_res {
            Ok(shown) => shown,
            Err(err) if self.backend == Backend::Gpu => {
                let size = self.window.inner_size();
                crate::backend::fallback_to_cpu(
                    &mut self.presenter,
                    &mut self.backend,
                    &mut self.app,
                    (&self.window, &self.back),
                    (size.width, size.height),
                    &err,
                )
                .map_err(|e| e.to_string())?;
                self.backdrop.reset();
                // Repaint immediately on CPU so no black frame is ever shown.
                let _ = self.app.tick_with_dt(&[], 0);
                self.presenter.present_all()?
            }
            Err(err) => return Err(err),
        };
        self.presented += u64::from(shown);
        Ok(())
    }

    /// Size the presenter for the window; see [`crate::backend::resize`].
    fn resize(&mut self, width: u32, height: u32) -> Result<bool, Error> {
        let sources = (&self.window, &self.back);
        let before = self.backend;
        let resized = crate::backend::resize(
            &mut self.presenter,
            &mut self.backend,
            Some(&mut self.app),
            sources,
            width,
            height,
        );
        if self.backend != before {
            // A new presenter knows no backdrop key.
            self.backdrop.reset();
        }
        resized
    }
}

/// Whether a winit window theme is dark. Linux reports no window theme (X11)
/// or only an app-chosen one (Wayland): `None` there.
fn dark(theme: Option<Theme>) -> Option<bool> {
    theme.map(|t| t == Theme::Dark)
}
