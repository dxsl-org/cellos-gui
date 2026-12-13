// SPDX-License-Identifier: MIT OR Apache-2.0
//! What an app asks of the system it runs on: the clipboard, the input
//! method's window, the mouse cursor's shape and its window (moving,
//! resizing, minimising, maximising). An adapter (`lipos-winit`)
//! installs its own with [`App::set_platform`](crate::App::set_platform);
//! without one an app keeps an in-app clipboard ([`LocalPlatform`]).

extern crate alloc;
use alloc::string::String;
use core::any::Any;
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

    /// Start moving the window with the mouse, from a press on a custom title
    /// bar (call it from the left-button press). The default does nothing:
    /// a system without movable windows ignores it.
    fn begin_window_drag(&self) {}

    /// Start resizing the window from `edge` with the mouse, from a press on
    /// a custom border. The default does nothing.
    fn begin_window_resize(&self, _edge: ResizeEdge) {}

    /// Minimise, maximise or restore the window. The default does nothing.
    fn set_window_state(&self, _state: WindowState) {}

    /// The window's state now. The default: `Restored`.
    fn window_state(&self) -> WindowState {
        WindowState::Restored
    }

    /// Open `url` with the system's handler (a browser, the mail client, a
    /// file manager); `true` if one was asked to. Adapters accept only
    /// `http`, `https` and `mailto` URLs (never `file:`, which runs programs).
    /// The default: `false`.
    fn open_url(&self, _url: &str) -> bool {
        false
    }

    /// The clipboard's image, if it holds one (a screenshot, a copied
    /// picture). The default: `None`.
    fn clipboard_image(&self) -> Option<crate::canvas::Bitmap> {
        None
    }

    /// Put `image` on the clipboard. The default does nothing.
    fn set_clipboard_image(&self, _image: &crate::canvas::Bitmap) {}

    /// Where a self-drawn title bar's parts are, so the system can treat
    /// them as its own (on Windows: dragging with snapping from the caption,
    /// the snap layouts flyout on the maximize button, resizing from the
    /// edges). The chrome widgets report them after each layout that moved
    /// them. The default does nothing.
    fn set_chrome_regions(&self, _regions: &ChromeRegions) {}

    /// The adapter's own platform, for adapter-specific services
    /// (`lipos_winit::opener`). The default: `None`.
    fn as_any(&self) -> Option<&dyn Any> {
        None
    }
}

/// The parts of a self-drawn window frame, in logical pixels of the window
/// ([`Platform::set_chrome_regions`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ChromeRegions {
    /// Areas that move the window when dragged (title bar backgrounds).
    pub caption: alloc::vec::Vec<Rect>,
    /// The minimize button.
    pub minimize_button: Option<Rect>,
    /// The maximize/restore button (Windows shows snap layouts over it).
    pub maximize_button: Option<Rect>,
    /// The close button.
    pub close_button: Option<Rect>,
    /// Width of the band along the window's edges that resizes it; 0 for
    /// none.
    pub resize_border: f32,
}

/// The edge or corner of a window a resize starts from
/// ([`Platform::begin_window_resize`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResizeEdge {
    /// The top edge.
    North,
    /// The bottom edge.
    South,
    /// The right edge.
    East,
    /// The left edge.
    West,
    /// The top-right corner.
    NorthEast,
    /// The top-left corner.
    NorthWest,
    /// The bottom-right corner.
    SouthEast,
    /// The bottom-left corner.
    SouthWest,
}

/// Whether a window is minimised, maximised or neither
/// ([`Platform::set_window_state`], `App::window_state`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowState {
    /// Neither minimised nor maximised.
    #[default]
    Restored,
    /// Hidden to the taskbar or dock.
    Minimized,
    /// Filling the screen's work area.
    Maximized,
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
    /// Diagonal arrows, top-left to bottom-right: a corner that resizes.
    ResizeNwse,
    /// Diagonal arrows, top-right to bottom-left: a corner that resizes.
    ResizeNesw,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_defaults_are_noop() {
        let p = LocalPlatform::default();
        p.begin_window_drag();
        p.begin_window_resize(ResizeEdge::SouthEast);
        p.set_window_state(WindowState::Maximized);
        assert_eq!(p.window_state(), WindowState::Restored);
        assert!(p.as_any().is_none());
    }
}
