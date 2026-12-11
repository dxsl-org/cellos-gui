// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

const WINDOW: Size = Size { w: 400.0, h: 300.0 };

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn at(p: Point) -> (f32, f32) {
    (p.x, p.y)
}

#[test]
fn below_fits_under_the_anchor() {
    let p = place(
        rect(10.0, 20.0, 80.0, 30.0),
        Size::new(100.0, 60.0),
        WINDOW,
        Placement::Below,
    );
    assert_eq!(at(p), (10.0, 50.0));
}

#[test]
fn below_flips_above_at_the_bottom_edge() {
    let anchor = rect(10.0, 250.0, 80.0, 30.0);
    let p = place(anchor, Size::new(100.0, 60.0), WINDOW, Placement::Below);
    assert_eq!(at(p), (10.0, 190.0));
}

#[test]
fn with_room_on_neither_side_the_popup_stays_inside_the_window() {
    let anchor = rect(10.0, 100.0, 80.0, 30.0);
    let p = place(anchor, Size::new(100.0, 250.0), WINDOW, Placement::Below);
    assert_eq!(
        at(p),
        (10.0, 50.0),
        "pulled up from 130 to end at the bottom edge"
    );
    let p = place(anchor, Size::new(100.0, 400.0), WINDOW, Placement::Below);
    assert_eq!(p.y, 0.0, "taller than the window: starts at the top");
}

#[test]
fn a_popup_at_the_right_edge_is_pulled_left() {
    let p = place(
        rect(350.0, 20.0, 40.0, 20.0),
        Size::new(120.0, 50.0),
        WINDOW,
        Placement::Below,
    );
    assert_eq!(at(p), (280.0, 40.0));
}

#[test]
fn right_flips_left_without_room() {
    let anchor = rect(300.0, 40.0, 80.0, 24.0);
    assert_eq!(
        at(place(
            anchor,
            Size::new(90.0, 50.0),
            WINDOW,
            Placement::Right
        )),
        (210.0, 40.0)
    );
    let anchor = rect(20.0, 40.0, 80.0, 24.0);
    assert_eq!(
        at(place(
            anchor,
            Size::new(90.0, 50.0),
            WINDOW,
            Placement::Right
        )),
        (100.0, 40.0)
    );
    assert_eq!(
        at(place(
            anchor,
            Size::new(90.0, 50.0),
            WINDOW,
            Placement::Left
        )),
        (100.0, 40.0)
    );
}

#[test]
fn above_prefers_over_the_anchor() {
    let anchor = rect(10.0, 100.0, 80.0, 30.0);
    assert_eq!(
        place(anchor, Size::new(50.0, 60.0), WINDOW, Placement::Above).y,
        40.0
    );
    let anchor = rect(10.0, 20.0, 80.0, 30.0);
    assert_eq!(
        place(anchor, Size::new(50.0, 60.0), WINDOW, Placement::Above).y,
        50.0
    );
}

#[test]
fn at_a_point_opens_leftwards_and_upwards_near_the_far_edges() {
    let zero = Rect::ZERO;
    let size = Size::new(100.0, 80.0);
    assert_eq!(
        at(place(
            zero,
            size,
            WINDOW,
            Placement::At(Point::new(50.0, 60.0))
        )),
        (50.0, 60.0)
    );
    assert_eq!(
        at(place(
            zero,
            size,
            WINDOW,
            Placement::At(Point::new(350.0, 260.0))
        )),
        (250.0, 180.0)
    );
}

mod handle {
    use alloc::rc::Rc;
    use core::cell::Cell;

    use crate::event::{Event, KeyCode};
    use crate::popup::PopupHandle;
    use crate::testing::Harness;
    use crate::widgets::{PopupAnchor, Space, TouchArea};

    /// A 60×20 anchor at (0, 0); its popup is a 40×30 target counting taps.
    fn anchored(menu: &PopupHandle, taps: &Rc<Cell<u32>>) -> Harness {
        let taps = taps.clone();
        let root = PopupAnchor::new(Space::new(60.0, 20.0)).popup(menu, move || {
            let taps = taps.clone();
            TouchArea::new(Space::new(40.0, 30.0)).on_tapped(move || taps.set(taps.get() + 1))
        });
        let mut h = Harness::new(root, (200, 100));
        h.frame();
        h
    }

    #[test]
    fn show_opens_below_the_anchor_and_escape_closes() {
        let (menu, taps) = (PopupHandle::new(), Rc::new(Cell::new(0)));
        let mut h = anchored(&menu, &taps);
        menu.show();
        h.frame();
        assert!(menu.is_open());
        h.click(10.0, 25.0);
        assert_eq!(taps.get(), 1, "the popup sits under the anchor");
        h.press(KeyCode::Escape);
        h.frame();
        assert!(!menu.is_open());
    }

    #[test]
    fn show_at_opens_at_a_point_of_the_anchor_and_reopening_moves_it() {
        let (menu, taps) = (PopupHandle::new(), Rc::new(Cell::new(0)));
        let mut h = anchored(&menu, &taps);
        menu.show_at(50.0, 10.0);
        h.frame();
        h.click(55.0, 15.0);
        assert_eq!(taps.get(), 1);
        menu.show_at(150.0, 50.0);
        h.frame();
        h.click(155.0, 55.0);
        assert_eq!(taps.get(), 2, "the second show moved the one popup");
        h.click(55.0, 15.0);
        assert!(!menu.is_open(), "a press outside closed it");
        assert_eq!(taps.get(), 2);
    }

    #[test]
    fn close_from_code() {
        let (menu, taps) = (PopupHandle::new(), Rc::new(Cell::new(0)));
        let mut h = anchored(&menu, &taps);
        menu.show();
        h.frame();
        menu.close();
        h.frame();
        assert!(!menu.is_open());
        h.send(&[Event::MouseMove {
            pos: crate::layout::Point::new(10.0, 25.0),
        }]);
        h.click(10.0, 25.0);
        assert_eq!(taps.get(), 0);
    }
}
