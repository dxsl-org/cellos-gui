// SPDX-License-Identifier: MIT OR Apache-2.0
//! `DropArea` and file drag events.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec, vec::Vec};
use core::cell::RefCell;

use super::{DropArea, FlexBox, Text};
use crate::event::Event;
use crate::layout::Point;
use crate::platform::{LocalPlatform, Platform};
use crate::testing::Harness;

/// Which area (1 top, 2 bottom) got which paths.
type Drops = Rc<RefCell<Vec<(u8, Vec<String>)>>>;

fn dropped() -> (Drops, FlexBox) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (a, b) = (log.clone(), log.clone());
    let root = FlexBox::column()
        .child(
            DropArea::new(Text::new("Top").height(50.0))
                .on_drop(move |p| a.borrow_mut().push((1, p))),
        )
        .child(
            DropArea::new(Text::new("Bottom").height(50.0))
                .on_drop(move |p| b.borrow_mut().push((2, p))),
        );
    (log, root)
}

fn paths() -> Vec<String> {
    vec![String::from("/tmp/a.png"), String::from("/tmp/b.txt")]
}

#[test]
fn file_drop_routes_to_widget_under_pointer() {
    let (log, root) = dropped();
    let mut h = Harness::new(root, (200, 120));
    h.frame();
    h.send(&[Event::FileDrop {
        pos: Some(Point::new(20.0, 70.0)),
        paths: paths(),
    }]);
    assert_eq!(*log.borrow(), [(2, paths())]);
}

#[test]
fn file_hover_cancel_clears_highlight() {
    let hover = |y: f32| Event::FileHover {
        pos: Some(Point::new(20.0, y)),
        paths: paths(),
    };
    // Only the bottom area lit, for reference.
    let (_l, root) = dropped();
    let mut only_bottom = Harness::new(root, (200, 120));
    only_bottom.send(&[hover(70.0)]);
    let bottom_lit = only_bottom.frame();

    let (_log, root) = dropped();
    let mut h = Harness::new(root, (200, 120));
    let idle = h.frame();
    h.send(&[hover(20.0)]);
    assert!(h.frame() != idle, "no hover highlight");
    h.send(&[hover(70.0)]);
    assert!(h.frame() == bottom_lit, "the top area kept its highlight");
    h.send(&[Event::FileHoverCancel]);
    assert!(h.frame() == idle, "the highlight stayed");
}

#[test]
fn a_drop_without_a_position_goes_to_one_area() {
    let (log, root) = dropped();
    let mut h = Harness::new(root, (200, 120));
    h.frame();
    h.send(&[Event::FileDrop {
        pos: None,
        paths: paths(),
    }]);
    assert_eq!(log.borrow().len(), 1, "{:?}", log.borrow());
}

#[test]
fn a_platform_handle_reaches_the_platform_installed_later() {
    use crate::platform::ChromeRegions;
    struct Opens(Rc<RefCell<Vec<String>>>);
    impl Platform for Opens {
        fn clipboard_text(&self) -> Option<String> {
            None
        }
        fn set_clipboard_text(&self, _t: &str) {}
        fn set_text_input(&self, _a: Option<crate::layout::Rect>) {}
        fn open_url(&self, url: &str) -> bool {
            self.0.borrow_mut().push(String::from(url));
            true
        }
        fn set_chrome_regions(&self, _r: &ChromeRegions) {}
    }
    let mut h = Harness::new(Text::new("x"), (50, 20));
    let handle = h.app().platform();
    let opened = Rc::new(RefCell::new(Vec::new()));
    h.app()
        .set_platform(alloc::boxed::Box::new(Opens(opened.clone())));
    assert!(handle.open_url("https://lipos.dev"));
    assert_eq!(*opened.borrow(), ["https://lipos.dev"]);
}

#[test]
fn file_events_scaled_logical() {
    let (log, root) = dropped();
    let mut h = Harness::with_scale(root, (400, 240), 2.0);
    h.frame();
    // Physical (40, 140) is logical (20, 70): the bottom area.
    h.send(&[Event::FileDrop {
        pos: Some(Point::new(40.0, 140.0)),
        paths: paths(),
    }]);
    assert_eq!(log.borrow()[0].0, 2);
}

#[test]
fn platform_defaults_return_none() {
    let p = LocalPlatform::default();
    assert!(!p.open_url("https://example.org"));
    assert!(p.clipboard_image().is_none());
}
