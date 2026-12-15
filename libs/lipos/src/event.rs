// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input event types delivered to `Node` widgets.

extern crate alloc;
use crate::dirty::DirtyRegion;
use crate::layout::{Point, Rect};
use crate::node::IntoNode;
use crate::overlay::{ActionQueue, OverlayAction, OverlayEntry};
use crate::platform::Platform;
use crate::widgets::toast::ToastConfig;

// ─── Input types ─────────────────────────────────────────────────────────────

/// A mouse button Lipos distinguishes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MouseButton {
    /// Primary (usually left) button.
    Left,
    /// Secondary (usually right) button.
    Right,
    /// Middle button or wheel click.
    Middle,
}

/// A key, as `KeyPress`/`KeyRelease` report it. Text input arrives
/// separately as `Event::Char`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum KeyCode {
    /// A key that types a character, as its unshifted lower-case character
    /// (`Char('s')` for S, also with Ctrl held), for shortcuts.
    Char(char),
    /// The space bar.
    Space,
    /// Backspace: deletes before the cursor.
    Backspace,
    /// Delete: deletes after the cursor.
    Delete,
    /// Enter or Return.
    Enter,
    /// Tab.
    Tab,
    /// Escape.
    Escape,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Function key by number: `F(1)` is F1.
    F(u8),
}

/// Modifier keys held with a key press.
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub ctrl: bool,
    /// Alt (Option on macOS).
    pub alt: bool,
    /// The logo key: Super, Windows or Command.
    pub logo: bool,
}

impl Modifiers {
    /// No modifier held.
    pub const NONE: Self = Self::new(false, false, false, false);

    /// Modifiers with each key's state.
    pub const fn new(shift: bool, ctrl: bool, alt: bool, logo: bool) -> Self {
        Self {
            shift,
            ctrl,
            alt,
            logo,
        }
    }
}

// ─── Event ───────────────────────────────────────────────────────────────────

/// All input events delivered to widgets.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Event {
    // BottomUp — dispatched by hit-testing, bubbles from leaf to root
    /// Pointer moved. Adapters report a pointer leaving the window as a move
    /// to `(-1, -1)`, outside every widget, so hover ends.
    MouseMove {
        /// New pointer position, screen-space pixels.
        pos: Point,
    },
    /// Mouse button pressed.
    MousePress {
        /// Pointer position, screen-space pixels.
        pos: Point,
        /// Button pressed.
        button: MouseButton,
    },
    /// Also dispatched globally (GlobalRelease strategy) to clear PRESSED state.
    MouseRelease {
        /// Pointer position, screen-space pixels.
        pos: Point,
        /// Button released.
        button: MouseButton,
    },
    /// Wheel or touchpad scroll, in `unit`s; positive `delta_y` scrolls up
    /// (content moves down), positive `delta_x` scrolls left.
    Scroll {
        /// Pointer position, screen-space pixels.
        pos: Point,
        /// Horizontal scroll in `unit`s; positive scrolls left.
        delta_x: f32,
        /// Vertical scroll in `unit`s; positive scrolls up.
        delta_y: f32,
        /// What the deltas count: wheel notches (lines) or, from a touchpad,
        /// pixels — physical going into `App::tick` (as positions are),
        /// logical when widgets receive them.
        unit: ScrollUnit,
    },

    // Touch — same BottomUp routing as mouse. `finger_id` disambiguates contacts.
    /// First contact of a new touch (maps to MousePress for non-touch widgets).
    TouchBegin {
        /// Contact position, screen-space pixels.
        pos: Point,
        /// Identifier of this contact, stable until its `TouchEnd`.
        finger_id: u32,
    },
    /// Contact moved while touching (maps to MouseMove for non-touch widgets).
    TouchMove {
        /// Contact position, screen-space pixels.
        pos: Point,
        /// Identifier of the moving contact.
        finger_id: u32,
    },
    /// Contact lifted (maps to MouseRelease for non-touch widgets).
    TouchEnd {
        /// Last contact position, screen-space pixels.
        pos: Point,
        /// Identifier of the lifted contact.
        finger_id: u32,
    },

    // Direct — dispatched only to the focused widget
    /// Key pressed; sent to the focused widget.
    KeyPress {
        /// Key pressed.
        key: KeyCode,
        /// Modifiers held at the press.
        modifiers: Modifiers,
    },
    /// Key released; sent to the focused widget.
    KeyRelease {
        /// Key released.
        key: KeyCode,
    },
    /// Text input of one character; sent to the focused widget.
    Char(char),
    /// Text an input method is composing, not committed yet; sent to the
    /// focused widget. Empty `text` ends the composition.
    ImePreedit {
        /// The composition so far.
        text: alloc::string::String,
        /// Its selected byte range, if the input method shows one.
        cursor: Option<(usize, usize)>,
    },
    /// Text an input method committed; sent to the focused widget.
    ImeCommit(alloc::string::String),
    /// A second left press close in time and place to the first; follows that
    /// press, to the widgets under it.
    DoubleClick {
        /// Pointer position, screen-space pixels.
        pos: Point,
    },
    /// A third left press close in time and place to a double click; follows
    /// that press, to the widgets under it.
    TripleClick {
        /// Pointer position, screen-space pixels.
        pos: Point,
    },

    // File drag and drop. Systems do not all report where a drag is: `pos`
    // is `None` then, and the first drop target in event order takes it.
    /// Files are dragged over the window.
    FileHover {
        /// Pointer position (screen-space pixels), when known.
        pos: Option<Point>,
        /// The files' paths, as the system gave them.
        paths: alloc::vec::Vec<alloc::string::String>,
    },
    /// Files were dropped on the window.
    FileDrop {
        /// Pointer position (screen-space pixels), when known.
        pos: Option<Point>,
        /// The files' paths (untrusted: the app decides what to read).
        paths: alloc::vec::Vec<alloc::string::String>,
    },
    /// A file drag left the window or was cancelled.
    FileHoverCancel,

    /// The modifier keys held changed (Alt held shows access-key
    /// underlines). Adapters report it; the app handles it.
    ModifiersChanged(Modifiers),
    // Lifecycle events (Direct, fired on focus change)
    /// The widget gained keyboard focus.
    Focus,
    /// The widget lost keyboard focus.
    Blur,
    /// Assistive technology asked this node (or one of its parts) for
    /// something ([`App::access_action`](crate::App::access_action)); sent
    /// to that node only. Not consuming a `Click` on the node itself
    /// falls back to [`Node::activate`](crate::node::Node::activate).
    Access(crate::access::AccessRequest),
}

/// Pixels a line of scroll counts as when a widget wants lines from a
/// pixel delta ([`ScrollUnit::to_lines`]).
pub const PIXELS_PER_LINE: f32 = 20.0;

/// What a scroll delta counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScrollUnit {
    /// Wheel notches: each widget decides how far a line moves.
    #[default]
    Lines,
    /// Pixels (a touchpad or a precise wheel), to follow exactly; logical
    /// by the time a widget sees them.
    Pixels,
}

impl ScrollUnit {
    /// `delta` in pixels, a line moving `line` pixels.
    pub fn to_pixels(self, delta: f32, line: f32) -> f32 {
        match self {
            Self::Lines => delta * line,
            Self::Pixels => delta,
        }
    }

    /// `delta` in lines, [`PIXELS_PER_LINE`] pixels making one.
    pub fn to_lines(self, delta: f32) -> f32 {
        match self {
            Self::Lines => delta,
            Self::Pixels => delta / PIXELS_PER_LINE,
        }
    }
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
            | Self::TouchEnd { pos, .. }
            | Self::DoubleClick { pos }
            | Self::TripleClick { pos } => Some(*pos),
            Self::FileHover { pos, .. } | Self::FileDrop { pos, .. } => *pos,
            _ => None,
        }
    }

    /// True if this event should be dispatched globally (not just to the hit-target).
    pub fn is_global_release(&self) -> bool {
        matches!(self, Self::MouseRelease { .. } | Self::TouchEnd { .. })
    }

    /// The event with every position mapped by `map` and pixel scroll
    /// deltas multiplied by `pixel_scale` (other events unchanged).
    pub(crate) fn with_positions(&self, map: impl Fn(Point) -> Point, pixel_scale: f32) -> Event {
        let p = |pos: &Point| map(*pos);
        match self {
            Event::MouseMove { pos } => Event::MouseMove { pos: p(pos) },
            Event::MousePress { pos, button } => Event::MousePress {
                pos: p(pos),
                button: *button,
            },
            Event::MouseRelease { pos, button } => Event::MouseRelease {
                pos: p(pos),
                button: *button,
            },
            Event::DoubleClick { pos } => Event::DoubleClick { pos: p(pos) },
            Event::TripleClick { pos } => Event::TripleClick { pos: p(pos) },
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } => {
                let k = if *unit == ScrollUnit::Pixels {
                    pixel_scale
                } else {
                    1.0
                };
                Event::Scroll {
                    pos: p(pos),
                    delta_x: *delta_x * k,
                    delta_y: *delta_y * k,
                    unit: *unit,
                }
            }
            Event::FileHover { pos, paths } => Event::FileHover {
                pos: pos.as_ref().map(p),
                paths: paths.clone(),
            },
            Event::FileDrop { pos, paths } => Event::FileDrop {
                pos: pos.as_ref().map(p),
                paths: paths.clone(),
            },
            Event::TouchBegin { pos, finger_id } => Event::TouchBegin {
                pos: p(pos),
                finger_id: *finger_id,
            },
            Event::TouchMove { pos, finger_id } => Event::TouchMove {
                pos: p(pos),
                finger_id: *finger_id,
            },
            Event::TouchEnd { pos, finger_id } => Event::TouchEnd {
                pos: p(pos),
                finger_id: *finger_id,
            },
            other => other.clone(),
        }
    }

    /// Position of an event aimed at whatever lies under the pointer (press,
    /// touch begin, wheel). Containers deliver these only to children whose
    /// bounds contain it; moves and releases still reach every child so hover
    /// and press state can end outside the widget.
    pub fn press_pos(&self) -> Option<Point> {
        match self {
            Self::MousePress { pos, .. }
            | Self::TouchBegin { pos, .. }
            | Self::Scroll { pos, .. }
            | Self::DoubleClick { pos }
            | Self::TripleClick { pos } => Some(*pos),
            // File drags reach every child, like moves: a drop target the
            // pointer left must hear it.
            _ => None,
        }
    }
}

// ─── EventCx ─────────────────────────────────────────────────────────────────

/// What an event handler asks of the runner.
///
/// Returning `true` from `Node::event` only stops propagation. A widget
/// whose look changed asks for `repaint` of the area it paints; one whose
/// size or structure changed asks for `relayout`. Signal changes need neither:
/// their subscriptions mark the widget already.
pub struct EventCx<'a> {
    region: &'a DirtyRegion,
    actions: &'a ActionQueue,
    platform: &'a dyn Platform,
}

impl<'a> EventCx<'a> {
    pub(crate) fn new(region: &'a DirtyRegion, actions: &'a ActionQueue) -> Self {
        Self {
            region,
            actions,
            platform: &crate::platform::NO_PLATFORM,
        }
    }

    /// The region repaints are reported to.
    pub(crate) fn region(&self) -> &'a DirtyRegion {
        self.region
    }

    /// The same context reporting to `region` (a transformed subtree's).
    pub(crate) fn with_region<'b>(&'b self, region: &'b DirtyRegion) -> EventCx<'b> {
        EventCx {
            region,
            actions: self.actions,
            platform: self.platform,
        }
    }

    pub(crate) fn with_platform(mut self, platform: &'a dyn Platform) -> Self {
        self.platform = platform;
        self
    }

    /// The clipboard and input method of the system the app runs on.
    pub fn platform(&self) -> &dyn Platform {
        self.platform
    }

    /// Repaint `rect` this frame; no layout.
    pub fn repaint(&self, rect: Rect) {
        self.region.borrow_mut().mark(rect);
    }

    /// Repaint `rect`, whose content moved down by `dy` pixels (up when
    /// negative) and is otherwise unchanged (a scroll): the app may move the
    /// pixels already drawn and repaint only the strip that uncovers.
    pub fn repaint_scrolled(&self, rect: Rect, dy: f32) {
        self.region.borrow_mut().scroll(rect, dy);
    }

    /// Lay the tree out again and repaint everything.
    pub fn relayout(&self) {
        self.region.borrow_mut().request_layout();
    }

    /// Lay out again only the nodes whose `Node::layout_in_place` reports a
    /// pending change (a scroll offset), keeping the rest of the tree. The node
    /// still asks for the repaint it needs.
    pub fn relayout_in_place(&self) {
        self.region.borrow_mut().request_layout_in_place();
    }

    /// Show `widget` as a modal overlay after this event pass: it takes every
    /// input and the keyboard focus until it is popped (Escape pops it).
    pub fn push_modal(&self, widget: impl IntoNode) {
        self.push(OverlayEntry::modal(widget.into_node()));
    }

    /// Show `widget` as a popup after this event pass: input it does not use
    /// passes to the tree below, and a press outside it closes it.
    pub fn push_popup(&self, widget: impl IntoNode) {
        self.push(OverlayEntry::popup(widget.into_node()));
    }

    /// [`push_popup`](Self::push_popup), with `widget` at its own size where
    /// `placement` puts it next to `anchor` (flipping and kept in the window).
    pub fn push_popup_at(
        &self,
        anchor: Rect,
        placement: crate::popup::Placement,
        widget: impl IntoNode,
    ) {
        let placed = crate::popup::Placed::new(widget, anchor, placement);
        self.push(OverlayEntry::popup(alloc::boxed::Box::new(placed)));
    }

    /// [`push_popup_at`](Self::push_popup_at) for a popup that takes the
    /// keys while it is on top, before the focused widget: a menu or a
    /// picker.
    pub fn push_menu_at(
        &self,
        anchor: Rect,
        placement: crate::popup::Placement,
        widget: impl IntoNode,
    ) {
        let placed = crate::popup::Placed::new(widget, anchor, placement);
        self.push(OverlayEntry::menu(alloc::boxed::Box::new(placed)));
    }

    /// Show `cursor` while the pointer is over this widget: call it while
    /// handling a `MouseMove` inside the widget. The arrow returns when no
    /// widget asks.
    pub fn set_cursor(&self, cursor: crate::platform::CursorIcon) {
        self.region.borrow_mut().set_cursor(cursor);
    }

    /// Close the topmost overlay after this event pass.
    pub fn pop_overlay(&self) {
        self.actions.borrow_mut().push(OverlayAction::Pop);
    }

    /// Show a toast after this event pass. The returned id dismisses it
    /// early ([`dismiss_toast`](Self::dismiss_toast)); a toast with
    /// `duration_ms: 0` stays until then.
    pub fn show_toast(&self, config: ToastConfig) -> crate::widgets::ToastId {
        let id = crate::widgets::ToastId::next();
        self.actions
            .borrow_mut()
            .push(OverlayAction::ShowToast(id, config));
        id
    }

    /// Remove the toast `id` names after this event pass (nothing if it
    /// is gone).
    pub fn dismiss_toast(&self, id: crate::widgets::ToastId) {
        self.actions
            .borrow_mut()
            .push(OverlayAction::DismissToast(id));
    }

    fn push(&self, entry: OverlayEntry) {
        self.actions.borrow_mut().push(OverlayAction::Push(entry));
    }
}
