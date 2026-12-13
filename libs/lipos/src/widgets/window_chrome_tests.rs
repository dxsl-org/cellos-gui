// SPDX-License-Identifier: MIT OR Apache-2.0
//! Window chrome widgets: what they ask the platform for and report to it.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use super::{DragRegion, FlexBox, ResizeBorder, Text, TitleBarButtons};
use crate::event::Event;
use crate::layout::{Point, Rect};
use crate::platform::{ChromeRegions, CursorIcon, Platform, ResizeEdge, WindowState};
use crate::testing::Harness;

/// Records what widgets ask of the window.
#[derive(Clone, Default)]
struct Window {
    calls: Rc<RefCell<Vec<String>>>,
    state: Rc<RefCell<Option<WindowState>>>,
    regions: Rc<RefCell<Vec<ChromeRegions>>>,
}

impl Platform for Window {
    fn clipboard_text(&self) -> Option<String> {
        None
    }
    fn set_clipboard_text(&self, _text: &str) {}
    fn set_text_input(&self, _area: Option<Rect>) {}
    fn set_cursor(&self, cursor: CursorIcon) {
        self.calls
            .borrow_mut()
            .push(alloc::format!("cursor {cursor:?}"));
    }
    fn begin_window_drag(&self) {
        self.calls.borrow_mut().push(String::from("drag"));
    }
    fn begin_window_resize(&self, edge: ResizeEdge) {
        self.calls
            .borrow_mut()
            .push(alloc::format!("resize {edge:?}"));
    }
    fn set_window_state(&self, state: WindowState) {
        self.calls
            .borrow_mut()
            .push(alloc::format!("state {state:?}"));
        *self.state.borrow_mut() = Some(state);
    }
    fn window_state(&self) -> WindowState {
        self.state.borrow().unwrap_or(WindowState::Restored)
    }
    fn set_chrome_regions(&self, regions: &ChromeRegions) {
        self.regions.borrow_mut().push(regions.clone());
    }
}

fn harness(root: impl crate::node::IntoNode, size: (u32, u32)) -> (Harness, Window) {
    let mut h = Harness::new(root, size);
    let window = Window::default();
    h.app().set_platform(Box::new(window.clone()));
    h.app().mark_dirty();
    h.frame();
    (h, window)
}

fn title_bar() -> FlexBox {
    FlexBox::row()
        .child(DragRegion::new(Text::new("Title").width(200.0)))
        .child(TitleBarButtons::new())
}

#[test]
fn drag_region_press_begins_drag() {
    let (mut h, window) = harness(title_bar(), (400, 100));
    h.click(20.0, 10.0);
    assert_eq!(window.calls.borrow().as_slice(), ["drag"]);
}

#[test]
fn drag_region_double_click_toggles_maximize() {
    let (mut h, window) = harness(title_bar(), (400, 100));
    h.double_click(20.0, 10.0);
    assert!(window
        .calls
        .borrow()
        .contains(&String::from("state Maximized")));
    h.advance(1_000);
    h.double_click(20.0, 10.0);
    assert!(window
        .calls
        .borrow()
        .contains(&String::from("state Restored")));
}

#[test]
fn resize_border_corner_picks_nwse() {
    let (mut h, window) = harness(
        ResizeBorder::new(Text::new("Content")).width(6.0),
        (300, 200),
    );
    h.send(&[Event::MouseMove {
        pos: Point::new(298.0, 198.0),
    }]);
    h.click(298.0, 198.0);
    h.click(150.0, 2.0);
    let calls = window.calls.borrow();
    assert!(
        calls.contains(&String::from("cursor ResizeNwse")),
        "{calls:?}"
    );
    assert!(
        calls.contains(&String::from("resize SouthEast")),
        "{calls:?}"
    );
    assert!(calls.contains(&String::from("resize North")), "{calls:?}");
}

#[test]
fn resize_border_hidden_when_maximized() {
    let (mut h, window) = harness(ResizeBorder::new(Text::new("Content")), (300, 200));
    *window.state.borrow_mut() = Some(WindowState::Maximized);
    h.click(1.0, 100.0);
    assert!(!window
        .calls
        .borrow()
        .iter()
        .any(|c| c.starts_with("resize")));
}

#[test]
fn title_buttons_reflect_state() {
    let (mut h, window) = harness(TitleBarButtons::new(), (138, 32));
    let restored = h.frame();
    h.app().set_window_state(WindowState::Maximized);
    let maximized = h.frame();
    assert!(restored != maximized, "the maximize glyph did not change");
    h.app().mark_dirty();
    assert!(h.frame() == maximized);
    h.click(23.0, 16.0); // minimize
    h.click(69.0, 16.0); // maximize/restore
    let calls = window.calls.borrow();
    assert!(calls.contains(&String::from("state Minimized")));
    assert!(
        calls.contains(&String::from("state Maximized"))
            || calls.contains(&String::from("state Restored"))
    );
}

#[test]
fn chrome_regions_reported_on_layout_change_only() {
    let (mut h, window) = harness(title_bar(), (400, 100));
    let first = window.regions.borrow().last().cloned().expect("reported");
    assert_eq!(first.caption.len(), 1);
    let max = first.maximize_button.expect("a maximize button");
    // After the 200 px caption and the 46 px minimize button.
    assert!(max.x >= 246.0 && max.w == 46.0, "{max:?}");
    let count = window.regions.borrow().len();
    h.app().mark_dirty();
    h.frame();
    h.send(&[Event::MouseMove {
        pos: Point::new(300.0, 10.0),
    }]);
    h.frame();
    assert_eq!(
        window.regions.borrow().len(),
        count,
        "same layout, reported again"
    );
}
