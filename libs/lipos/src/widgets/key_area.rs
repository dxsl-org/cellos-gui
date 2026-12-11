// SPDX-License-Identifier: MIT OR Apache-2.0
//! KeyArea — takes the keyboard focus and hands key presses to the app.

extern crate alloc;
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, Modifiers};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::FocusHandle;

/// A key as a [`KeyArea`] reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyEvent {
    /// What the key types (`"a"`, `"A"` with Shift); empty for named keys.
    pub text: String,
    /// The key's name: its character (`"a"`) or `"Enter"`, `"Escape"`, `"Tab"`,
    /// `"Space"`, `"Backspace"`, `"Delete"`, `"Left"`, `"Right"`, `"Up"`,
    /// `"Down"`, `"Home"`, `"End"`, `"PageUp"`, `"PageDown"`, `"F1"`…
    pub key: String,
    /// Shift held.
    pub shift: bool,
    /// Control held.
    pub ctrl: bool,
    /// Alt held.
    pub alt: bool,
    /// The logo key (Super, Windows, Command) held.
    pub logo: bool,
}

impl KeyEvent {
    fn new(key: KeyCode, m: Modifiers) -> Self {
        let (text, name) = match key {
            KeyCode::Char(c) => {
                let typed = if m.shift {
                    c.to_uppercase().next().unwrap_or(c)
                } else {
                    c
                };
                (String::from(typed), String::from(c))
            }
            KeyCode::Space => (String::from(" "), String::from("Space")),
            KeyCode::F(n) => (String::new(), format!("F{n}")),
            named => (String::new(), String::from(name(named))),
        };
        Self {
            text,
            key: name,
            shift: m.shift,
            ctrl: m.ctrl,
            alt: m.alt,
            logo: m.logo,
        }
    }
}

fn name(key: KeyCode) -> &'static str {
    match key {
        KeyCode::Backspace => "Backspace",
        KeyCode::Delete => "Delete",
        KeyCode::Enter => "Enter",
        KeyCode::Tab => "Tab",
        KeyCode::Escape => "Escape",
        KeyCode::Left => "Left",
        KeyCode::Right => "Right",
        KeyCode::Up => "Up",
        KeyCode::Down => "Down",
        KeyCode::Home => "Home",
        KeyCode::End => "End",
        KeyCode::PageUp => "PageUp",
        KeyCode::PageDown => "PageDown",
        _ => "",
    }
}

/// Called with a key; `true` when handled.
type KeyHandler = Box<dyn Fn(&KeyEvent) -> bool>;

/// Wraps `child`, can take the keyboard focus (a click or Tab), and reports
/// the keys pressed and released while it has it. A handler returns `true`
/// when it handled the key, so the app's defaults (Tab moves the focus,
/// Escape closes a dialog, Enter activates) do not run.
///
/// ```
/// use lipos::prelude::*;
///
/// let moves = Signal::new(0);
/// let board = KeyArea::new(Text::new("Use the arrows")).on_key_pressed({
///     let moves = moves.clone();
///     move |key| match key.key.as_str() {
///         "Left" | "Right" => {
///             moves.update(|n| *n += 1);
///             true
///         }
///         _ => false,
///     }
/// });
/// # let _ = board;
/// ```
pub struct KeyArea {
    child: Box<dyn Node>,
    on_pressed: Option<KeyHandler>,
    on_released: Option<KeyHandler>,
    focus: Option<FocusHandle>,
    focused: Cell<bool>,
    bounds: Cell<Rect>,
}

impl KeyArea {
    /// A key area around `child`.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            on_pressed: None,
            on_released: None,
            focus: None,
            focused: Cell::new(false),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Called with each key pressed (and repeated) while focused.
    pub fn on_key_pressed(mut self, f: impl Fn(&KeyEvent) -> bool + 'static) -> Self {
        self.on_pressed = Some(Box::new(f));
        self
    }

    /// Called with each key released while focused.
    pub fn on_key_released(mut self, f: impl Fn(&KeyEvent) -> bool + 'static) -> Self {
        self.on_released = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this area the keyboard focus.
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

impl Node for KeyArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(FocusHandle::take)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let handler = match event {
            Event::Focus | Event::Blur => {
                self.focused.set(matches!(event, Event::Focus));
                return true;
            }
            Event::KeyPress { key, modifiers } if self.focused.get() => self
                .on_pressed
                .as_ref()
                .map(|f| f(&KeyEvent::new(*key, *modifiers))),
            Event::KeyRelease { key } if self.focused.get() => self
                .on_released
                .as_ref()
                .map(|f| f(&KeyEvent::new(*key, Modifiers::NONE))),
            // Typed characters arrive as the key presses above.
            Event::Char(_) if self.focused.get() => return true,
            _ => return self.child.event(event, cx),
        };
        handler.unwrap_or(false)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region))
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::testing::Harness;
    use alloc::rc::Rc;
    use core::cell::RefCell;

    #[test]
    fn a_focused_key_area_reports_keys_and_says_whether_it_handled_them() {
        let seen: Rc<RefCell<Vec<KeyEvent>>> = Rc::default();
        let log = seen.clone();
        let area = KeyArea::new(Space::new(100.0, 40.0)).on_key_pressed(move |k| {
            log.borrow_mut().push(k.clone());
            k.key == "a"
        });
        let mut ui = Harness::new(area, (120, 60));
        ui.press(KeyCode::Char('a'));
        assert!(seen.borrow().is_empty(), "not focused yet");
        ui.click(10.0, 10.0);
        ui.press_with(
            KeyCode::Char('a'),
            Modifiers::new(true, false, false, false),
        );
        ui.press(KeyCode::F(5));
        let seen = seen.borrow();
        assert_eq!(
            (seen[0].text.as_str(), seen[0].key.as_str(), seen[0].shift),
            ("A", "a", true)
        );
        assert_eq!((seen[1].text.as_str(), seen[1].key.as_str()), ("", "F5"));
    }
}
