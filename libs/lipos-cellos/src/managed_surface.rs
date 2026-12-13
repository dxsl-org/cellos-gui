// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lifecycle adapter for one compositor-managed Lipos surface.
//!
//! The adapter owns a [`lipos::App`] and handles compositor
//! events with [`WindowLifecycle`] before each tick. A resize marks the app for
//! a full relayout; a failed configure leaves the previous Grant and layout.

extern crate alloc;

use alloc::{boxed::Box, rc::Rc};
use core::cell::RefCell;
use display_proto::{WindowCloseRequest, WindowConfigure};
use ostd::display::{poll_surface_events, ViSurface};

use lipos::event::Event;
use lipos::render::{Renderer, SharedTarget, TargetRenderer};
use lipos::App;
use lipos::IntoNode;

use crate::window_lifecycle::{ClosePolicy, WindowEvent, WindowLifecycle};
use crate::Surface;

/// Result of advancing a managed surface by one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManagedTick {
    /// A frame was rendered and submitted.
    Rendered,
    /// No frame was needed or the surface is minimized.
    Idle,
    /// A close request was accepted and acknowledged.
    Closed,
}

/// One Lipos application connected to one compositor-managed surface.
pub struct ManagedSurfaceApp {
    app: App,
    surface: SharedTarget<Surface>,
    lifecycle: WindowLifecycle,
}

impl ManagedSurfaceApp {
    /// Show the tree `root` on `surface`. Close requests are rejected until
    /// [`accept_close_requests`](Self::accept_close_requests).
    pub fn new(root: impl IntoNode, surface: ViSurface) -> Self {
        Self::from_app(surface, |renderer| App::new(root.into_node(), renderer))
    }

    /// Like [`new`](Self::new), but `make` builds the `App` from the surface's
    /// renderer, like `lipos_winit::Window::run_app`. Cellos surfaces are drawn
    /// at scale 1, in Cellos's design ([`crate::design`]) unless `make` set
    /// another.
    pub fn from_app(surface: ViSurface, make: impl FnOnce(Box<dyn Renderer>) -> App) -> Self {
        let surface = Rc::new(RefCell::new(Surface::new(surface)));
        let renderer = TargetRenderer::from_shared(surface.clone());
        let mut app = make(Box::new(renderer));
        if app.design().is_none() {
            app.set_design(crate::design::design());
        }
        Self {
            app,
            surface,
            lifecycle: WindowLifecycle::new(ClosePolicy::Reject),
        }
    }

    /// Whether a compositor close request closes the app (`true`) or is
    /// refused (`false`, the default). There is no app loop to ask, so the
    /// answer is fixed here.
    pub fn accept_close_requests(&mut self, accept: bool) {
        let policy = if accept {
            ClosePolicy::Accept
        } else {
            ClosePolicy::Reject
        };
        self.lifecycle.set_close_policy(policy);
    }

    /// Return the app for configuration that must happen before ticking.
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    /// Return whether a matching close request was accepted.
    pub const fn is_closed(&self) -> bool {
        self.lifecycle.is_closed()
    }

    /// Poll lifecycle events and process input using zero elapsed animation time.
    pub fn tick(&mut self, events: &[Event]) -> ManagedTick {
        self.tick_with_dt(events, 0)
    }

    /// Poll lifecycle events and advance the contained app by `dt_ms`.
    pub fn tick_with_dt(&mut self, events: &[Event], dt_ms: u32) -> ManagedTick {
        self.process_lifecycle_events();
        if self.lifecycle.is_closed() {
            return ManagedTick::Closed;
        }
        if self.lifecycle.is_minimized() {
            return ManagedTick::Idle;
        }
        let rendered = self.app.tick_with_dt(events, dt_ms);
        // UI code asked to close (`App::close_handle`): the caller shuts down.
        if self.app.take_close_request() {
            return ManagedTick::Closed;
        }
        if rendered {
            ManagedTick::Rendered
        } else {
            ManagedTick::Idle
        }
    }

    /// Consume a closed managed app and release its compositor surface.
    ///
    /// Call this after [`ManagedTick::Closed`] before dropping the app. The
    /// contained renderer is dropped first, leaving this adapter as the only
    /// surface owner; it then sends the normal `ViSurface` destruction sequence.
    pub fn shutdown(self) {
        let Self { app, surface, .. } = self;
        drop(app);
        match Rc::try_unwrap(surface) {
            Ok(surface) => surface.into_inner().into_inner().destroy(),
            Err(_) => unreachable!("managed surface handles are crate-private"),
        }
    }

    fn process_lifecycle_events(&mut self) {
        let cap = self.surface.borrow().cap();
        for event in poll_surface_events(8) {
            let surface = &self.surface;
            let mut apply = |configure: WindowConfigure| {
                let mut surface = surface.borrow_mut();
                surface
                    .apply_configure(configure)
                    .ok()
                    .map(|()| (surface.width(), surface.height()))
            };
            let mut respond = |request: WindowCloseRequest, accept: bool| {
                surface
                    .borrow()
                    .respond_close(request.serial, accept)
                    .is_ok()
            };
            let mut relayout = false;
            self.lifecycle
                .handle_event(cap, event, &mut apply, &mut respond, &mut |event| {
                    relayout |=
                        matches!(event, WindowEvent::Resized { .. } | WindowEvent::Restored);
                });
            if relayout {
                self.app.mark_dirty();
            }
        }
        crate::appearance::sync();
    }
}
