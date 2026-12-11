// SPDX-License-Identifier: MIT OR Apache-2.0
//! Headless UI tests: run a widget tree in an [`App`] that renders into a
//! [`BufferTarget`], feed it input, and compare the frames it draws.
//!
//! ```rust
//! use lipos::prelude::*;
//! use lipos::testing::Harness;
//!
//! let count = Signal::new(0);
//! let c = count.clone();
//! let mut ui = Harness::new(
//!     lipos::column![
//!         Button::new("+").on_clicked(move || c.update(|n| *n += 1)),
//!         Text::new(count.map(|n| format!("{n}"))),
//!     ],
//!     (160, 120),
//! );
//! let before = ui.frame();
//! ui.click(8.0, 8.0);
//! assert_eq!(*count.get(), 1);
//! assert_ne!(ui.frame(), before);
//! ```
//!
//! Frames are BGRA bytes, row after row; two trees that draw the same pixels
//! give equal frames, which is how a `.lipos` component is checked against the
//! Rust it stands for.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::app_runner::App;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::layout::Point;
use crate::node::IntoNode;
use crate::renderer::TargetRenderer;
use crate::target::BufferTarget;

/// A widget tree running without a window.
///
/// Each method that sends input runs one tick, so the frame it leaves behind
/// already shows the effect of the input.
pub struct Harness {
    app: App,
    target: Rc<RefCell<BufferTarget>>,
}

impl Harness {
    /// Runs `root` on a `width` × `height` pixel buffer and draws its first frame.
    pub fn new(root: impl IntoNode, size: (u32, u32)) -> Self {
        Self::with_scale(root, size, 1.0)
    }

    /// Like [`new`](Self::new) on a display with `scale` physical pixels per
    /// logical pixel: `width` × `height` are physical; clicks are given in
    /// physical pixels too, as a platform sends them.
    pub fn with_scale(root: impl IntoNode, (width, height): (u32, u32), scale: f32) -> Self {
        let target = Rc::new(RefCell::new(BufferTarget::new(width, height)));
        let renderer = TargetRenderer::from_shared(Rc::clone(&target));
        let mut app = App::new(root, Box::new(renderer));
        app.set_scale(scale);
        app.tick(&[]);
        Self { app, target }
    }

    /// Runs one tick (signals set since the last one repaint) and returns the
    /// whole frame.
    pub fn frame(&mut self) -> Vec<u8> {
        self.app.tick(&[]);
        self.target.borrow().pixels().to_vec()
    }

    /// Delivers `events` in one tick.
    pub fn send(&mut self, events: &[Event]) {
        self.app.tick(events);
    }

    /// Advances time by `dt_ms` milliseconds (animations, timers) in one tick.
    pub fn advance(&mut self, dt_ms: u32) {
        self.app.tick_with_dt(&[], dt_ms);
    }

    /// A left click at (`x`, `y`): press and release in one tick.
    pub fn click(&mut self, x: f32, y: f32) {
        let pos = Point::new(x, y);
        let button = MouseButton::Left;
        self.send(&[
            Event::MousePress { pos, button },
            Event::MouseRelease { pos, button },
        ]);
    }

    /// Types `text` into the focused widget, one `Char` event per character
    /// (`\n` presses Enter).
    pub fn type_text(&mut self, text: &str) {
        // A keyboard sends Enter, not a newline character.
        let mut events = Vec::new();
        for c in text.chars() {
            if c == '\n' {
                events.push(Event::KeyPress {
                    key: KeyCode::Enter,
                    modifiers: Modifiers::default(),
                });
                events.push(Event::KeyRelease {
                    key: KeyCode::Enter,
                });
            } else {
                events.push(Event::Char(c));
            }
        }
        self.send(&events);
    }

    /// Presses and releases `key` with no modifiers.
    pub fn press(&mut self, key: KeyCode) {
        self.press_with(key, Modifiers::default());
    }

    /// Presses and releases `key` with `modifiers` held (`Ctrl+C`:
    /// `press_with(KeyCode::Char('c'), Modifiers::new(false, true, false, false))`).
    pub fn press_with(&mut self, key: KeyCode, modifiers: Modifiers) {
        self.send(&[
            Event::KeyPress { key, modifiers },
            Event::KeyRelease { key },
        ]);
    }

    /// The bounding box of every region repainted since the last call (`None`:
    /// nothing was), in pixels.
    pub fn take_damage(&mut self) -> Option<crate::render::PixelRect> {
        self.target.borrow_mut().take_damage()
    }

    /// The running app, for what the methods above do not cover (overlays,
    /// focus, themes).
    pub fn app(&mut self) -> &mut App {
        &mut self.app
    }
}

/// The first frame `root` draws on a `width` × `height` buffer.
pub fn render(root: impl IntoNode, size: (u32, u32)) -> Vec<u8> {
    let harness = Harness::new(root, size);
    let pixels = harness.target.borrow().pixels().to_vec();
    pixels
}
