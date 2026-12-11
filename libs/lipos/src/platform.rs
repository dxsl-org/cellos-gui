// SPDX-License-Identifier: MIT OR Apache-2.0
//! What an app asks of the system it runs on: the clipboard, the input
//! method's window and the mouse cursor's shape. An adapter (`lipos-winit`)
//! installs its own with [`App::set_platform`](crate::App::set_platform);
//! without one an app keeps an in-app clipboard ([`LocalPlatform`]).

extern crate alloc;
use alloc::string::String;
use core::cell::RefCell;

use crate::layout::Rect;

/// System services widgets use through
/// [`EventCx::platform`](crate::node::EventCx::platform).
pub trait Platform {
    /// The clipboard's text, if it holds text.
    fn clipboard_text(&self) -> Option<String>;

    /// Put `text` on the clipboard.
    fn set_clipboard_text(&self, text: &str);

    /// Where text is being typed: the caret rectangle of the focused editor,
    /// so the input method's window can sit next to it; `None` when no text
    /// field has the focus (input methods may switch off).
    fn set_text_input(&self, area: Option<Rect>);

    /// Show `cursor` as the mouse cursor. The default does nothing: a system
    /// without a mouse cursor ignores it.
    fn set_cursor(&self, _cursor: CursorIcon) {}
}

/// The shape of the mouse cursor over a widget
/// ([`EventCx::set_cursor`](crate::node::EventCx::set_cursor)).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CursorIcon {
    /// The system's arrow.
    #[default]
    Default,
    /// A hand: something to click.
    Pointer,
    /// An I-beam: text to select or type in.
    Text,
    /// Left-right arrows: an edge that resizes horizontally.
    ResizeHorizontal,
    /// Up-down arrows: an edge that resizes vertically.
    ResizeVertical,
    /// Four arrows: something to move.
    Move,
    /// A barred circle: an action that is not allowed here.
    NotAllowed,
}

/// A clipboard inside the app and no input method: the default.
#[derive(Default)]
pub struct LocalPlatform {
    clipboard: RefCell<Option<String>>,
}

impl Platform for LocalPlatform {
    fn clipboard_text(&self) -> Option<String> {
        self.clipboard.borrow().clone()
    }

    fn set_clipboard_text(&self, text: &str) {
        *self.clipboard.borrow_mut() = Some(String::from(text));
    }

    fn set_text_input(&self, _area: Option<Rect>) {}
}

/// No services at all: what an event context outside an `App` reaches.
pub(crate) struct NoPlatform;

impl Platform for NoPlatform {
    fn clipboard_text(&self) -> Option<String> {
        None
    }

    fn set_clipboard_text(&self, _text: &str) {}

    fn set_text_input(&self, _area: Option<Rect>) {}
}

pub(crate) static NO_PLATFORM: NoPlatform = NoPlatform;
