//! Input event types delivered to `ViNode` widgets.

use crate::dirty::DirtyRegion;
use crate::layout::{Point, Rect};

// ─── Input types ─────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum KeyCode {
    Backspace,
    Delete,
    Enter,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
}

#[derive(Copy, Clone, Default, Debug)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

// ─── Event ───────────────────────────────────────────────────────────────────

/// All input events delivered to widgets.
#[derive(Clone, Debug)]
pub enum Event {
    // BottomUp — dispatched by hit-testing, bubbles from leaf to root
    MouseMove {
        pos: Point,
    },
    MousePress {
        pos: Point,
        button: MouseButton,
    },
    /// Also dispatched globally (GlobalRelease strategy) to clear PRESSED state.
    MouseRelease {
        pos: Point,
        button: MouseButton,
    },
    Scroll {
        pos: Point,
        delta_y: f32,
    },

    // Touch — same BottomUp routing as mouse. `finger_id` disambiguates contacts.
    /// First contact of a new touch (maps to MousePress for non-touch widgets).
    TouchBegin {
        pos: Point,
        finger_id: u32,
    },
    /// Contact moved while touching (maps to MouseMove for non-touch widgets).
    TouchMove {
        pos: Point,
        finger_id: u32,
    },
    /// Contact lifted (maps to MouseRelease for non-touch widgets).
    TouchEnd {
        pos: Point,
        finger_id: u32,
    },

    // Direct — dispatched only to the focused widget
    KeyPress {
        key: KeyCode,
        modifiers: Modifiers,
    },
    KeyRelease {
        key: KeyCode,
    },
    Char(char),

    // Lifecycle events (Direct, fired on focus change)
    Focus,
    Blur,
}

impl Event {
    /// Returns the pointer position for pointer events, `None` for keyboard/lifecycle.
    pub fn pointer_pos(&self) -> Option<Point> {
        match self {
            Self::MouseMove { pos }
            | Self::MousePress { pos, .. }
            | Self::MouseRelease { pos, .. }
            | Self::Scroll { pos, .. }
            | Self::TouchBegin { pos, .. }
            | Self::TouchMove { pos, .. }
            | Self::TouchEnd { pos, .. } => Some(*pos),
            _ => None,
        }
    }

    /// True if this event should be dispatched globally (not just to the hit-target).
    pub fn is_global_release(&self) -> bool {
        matches!(self, Self::MouseRelease { .. } | Self::TouchEnd { .. })
    }

    /// Position of an event aimed at whatever lies under the pointer (press,
    /// touch begin, wheel). Containers deliver these only to children whose
    /// bounds contain it; moves and releases still reach every child so hover
    /// and press state can end outside the widget.
    pub fn press_pos(&self) -> Option<Point> {
        match self {
            Self::MousePress { pos, .. }
            | Self::TouchBegin { pos, .. }
            | Self::Scroll { pos, .. } => Some(*pos),
            _ => None,
        }
    }
}

// ─── EventCx ─────────────────────────────────────────────────────────────────

/// What an event handler asks of the runner.
///
/// Returning `true` from `ViNode::event` only stops propagation. A widget
/// whose look changed asks for `repaint` of the area it paints; one whose
/// size or structure changed asks for `relayout`. Signal changes need neither:
/// their subscriptions mark the widget already.
pub struct EventCx<'a> {
    region: &'a DirtyRegion,
}

impl<'a> EventCx<'a> {
    pub fn new(region: &'a DirtyRegion) -> Self {
        Self { region }
    }

    /// Repaint `rect` this frame; no layout.
    pub fn repaint(&self, rect: Rect) {
        self.region.borrow_mut().mark(rect);
    }

    /// Lay the tree out again and repaint everything.
    pub fn relayout(&self) {
        self.region.borrow_mut().request_layout();
    }

    /// Lay out again only the nodes whose `ViNode::layout_in_place` reports a
    /// pending change (a scroll offset), keeping the rest of the tree. The node
    /// still asks for the repaint it needs.
    pub fn relayout_in_place(&self) {
        self.region.borrow_mut().request_layout_in_place();
    }
}
