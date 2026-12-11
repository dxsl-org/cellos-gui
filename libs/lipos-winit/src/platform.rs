// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system clipboard, input method and mouse cursor for a Lipos app in a
//! winit window.

use std::cell::RefCell;
use std::rc::Rc;

use lipos::layout::Rect;
use lipos::platform::CursorIcon;
use lipos::Platform;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{CursorIcon as Shape, Window};

/// Clipboard through `arboard` (an in-app one when the system has none),
/// the input method through the window.
pub(crate) struct WinitPlatform {
    window: Rc<Window>,
    system: RefCell<Option<arboard::Clipboard>>,
    local: RefCell<Option<String>>,
}

impl WinitPlatform {
    pub(crate) fn new(window: Rc<Window>) -> Self {
        Self {
            window,
            system: RefCell::new(arboard::Clipboard::new().ok()),
            local: RefCell::new(None),
        }
    }
}

impl Platform for WinitPlatform {
    fn clipboard_text(&self) -> Option<String> {
        match self.system.borrow_mut().as_mut() {
            Some(clipboard) => clipboard.get_text().ok(),
            None => self.local.borrow().clone(),
        }
    }

    fn set_clipboard_text(&self, text: &str) {
        let stored = self
            .system
            .borrow_mut()
            .as_mut()
            .is_some_and(|c| c.set_text(text).is_ok());
        if !stored {
            *self.local.borrow_mut() = Some(text.to_owned());
        }
    }

    fn set_text_input(&self, area: Option<Rect>) {
        match area {
            Some(r) => {
                self.window.set_ime_allowed(true);
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(r.x as i32, r.y as i32),
                    PhysicalSize::new(r.w.max(1.0) as u32, r.h.max(1.0) as u32),
                );
            }
            None => self.window.set_ime_allowed(false),
        }
    }

    fn set_cursor(&self, cursor: CursorIcon) {
        self.window.set_cursor(shape(cursor));
    }
}

fn shape(cursor: CursorIcon) -> Shape {
    match cursor {
        CursorIcon::Pointer => Shape::Pointer,
        CursorIcon::Text => Shape::Text,
        CursorIcon::ResizeHorizontal => Shape::EwResize,
        CursorIcon::ResizeVertical => Shape::NsResize,
        CursorIcon::Move => Shape::Move,
        CursorIcon::NotAllowed => Shape::NotAllowed,
        _ => Shape::Default,
    }
}
