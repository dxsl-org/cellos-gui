// SPDX-License-Identifier: MIT OR Apache-2.0
//! Screen readers (feature `accesskit`): one AccessKit adapter per window,
//! fed from the app's accessibility tree (`lipos::access`).
//!
//! The adapter calls back on any thread (the platform decides): the
//! callbacks only note what was asked in an inbox and wake the window,
//! whose loop thread then builds the tree ([`Access::serve`]) or applies
//! the requests. Nothing is built until an assistive technology asks.

use std::sync::{Arc, Mutex};

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use lipos::App;

use crate::access_convert::{action, tree_update};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

type Wake = Arc<dyn Fn() + Send + Sync>;

/// What the adapter asked since the loop last looked.
#[derive(Default)]
struct Inbox {
    /// Send the whole tree (again).
    activate: bool,
    deactivate: bool,
    actions: Vec<ActionRequest>,
}

struct Handler {
    inbox: Arc<Mutex<Inbox>>,
    wake: Wake,
}

impl Handler {
    fn note(&self, f: impl FnOnce(&mut Inbox)) {
        if let Ok(mut inbox) = self.inbox.lock() {
            f(&mut inbox);
        }
        (self.wake)();
    }
}

impl ActivationHandler for Handler {
    /// `None`: the tree follows from the loop thread, through `serve`.
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.note(|inbox| {
            inbox.activate = true;
            inbox.deactivate = false;
        });
        None
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        self.note(|inbox| inbox.actions.push(request));
    }
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        self.note(|inbox| {
            inbox.deactivate = true;
            inbox.activate = false;
        });
    }
}

/// One window's adapter.
pub(crate) struct Access {
    adapter: accesskit_winit::Adapter,
    inbox: Arc<Mutex<Inbox>>,
    /// The adapter has had a full tree since it last (re)activated: only
    /// then may partial updates follow (a first update without the tree's
    /// description makes the platform adapter panic).
    live: bool,
}

impl Access {
    /// The adapter for `window`, which must not have been shown yet (the
    /// caller checks). `wake` brings the loop back to [`serve`](Self::serve).
    pub(crate) fn new(event_loop: &ActiveEventLoop, window: &Window, wake: Wake) -> Self {
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let handler = || Handler {
            inbox: inbox.clone(),
            wake: wake.clone(),
        };
        let adapter = accesskit_winit::Adapter::with_direct_handlers(
            event_loop,
            window,
            handler(),
            handler(),
            handler(),
        );
        Self {
            adapter,
            inbox,
            live: false,
        }
    }

    /// Show the adapter every window event (focus, size, position).
    pub(crate) fn process_event(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
    }

    /// Do what the adapter asked: send the tree, drop it, or run requests.
    /// Returns `true` when requests ran (the window must draw).
    pub(crate) fn serve(&mut self, app: &mut App) -> bool {
        let inbox = match self.inbox.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return false,
        };
        if inbox.deactivate {
            app.access_deactivate();
            self.live = false;
        }
        if inbox.activate {
            let tree = app.access_tree();
            self.adapter.update_if_active(|| tree_update(tree, true));
            self.live = true;
        }
        let mut ran = false;
        for request in inbox.actions {
            if let Some(action) = action(&request) {
                ran |= app.access_action(request.target_node.0, action);
            }
        }
        ran
    }

    /// After a frame: send what changed, if an assistive technology listens.
    pub(crate) fn after_frame(&mut self, app: &mut App) {
        // A pending (re)activation: `serve` sends the full tree first.
        let pending = self.inbox.lock().map_or(true, |inbox| inbox.activate);
        if !self.live || pending {
            return;
        }
        if let Some(update) = app.access_update() {
            self.adapter.update_if_active(|| tree_update(update, false));
        }
    }
}
