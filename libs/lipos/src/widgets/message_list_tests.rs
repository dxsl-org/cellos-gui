// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MessageList`: realizing, keys, anchoring, following the end, handles.

extern crate alloc;
use alloc::{boxed::Box, collections::BTreeMap, format, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::{KeyedProvider, Markdown, MarkdownSource, MessageList, ScrollAlign};
use crate::event::{Event, EventCx, ScrollUnit};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::model::ModelNotify;
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::testing::Harness;

/// Where each row was last placed, by key.
type Places = Rc<RefCell<BTreeMap<u64, Rect>>>;
/// Each row's key and (changeable) height.
type Heights = Rc<RefCell<Vec<(u64, Rc<Cell<f32>>)>>>;

/// A row of a fixed height that records its place.
struct Row {
    live: Rc<Cell<u32>>,
    paints: Rc<Cell<u32>>,
    key: u64,
    h: Rc<Cell<f32>>,
    bounds: Rect,
    places: Places,
}

impl Drop for Row {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
    }
}

impl Node for Row {
    fn layout(&mut self, c: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.bounds = Rect::new(c.origin.x, c.origin.y, c.max.w, self.h.get());
        self.places.borrow_mut().insert(self.key, self.bounds);
        self.bounds.size()
    }
    fn bounds(&self) -> Rect {
        self.bounds
    }
    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        self.places.borrow_mut().insert(self.key, self.bounds);
        true
    }
    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.paints.set(self.paints.get() + 1);
        let shade = (self.key * 37 % 200) as u8;
        cx.canvas.fill_rect(
            self.bounds,
            crate::canvas::Color::rgb(shade, 100, 200 - shade),
        );
    }
    fn event(&mut self, _e: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }
}

/// Rows `(key, height)`, changeable from the test.
#[derive(Clone)]
struct Rows {
    rows: Heights,
    notify: Rc<ModelNotify>,
    places: Places,
    /// Rows alive now.
    live: Rc<Cell<u32>>,
    /// Row paints so far.
    paints: Rc<Cell<u32>>,
    /// A Markdown row for this key, if any.
    markdown: Option<(u64, MarkdownSource)>,
}

impl Rows {
    fn new(n: u64, h: f32) -> Self {
        let rows: Vec<_> = (0..n).map(|k| (k, Rc::new(Cell::new(h)))).collect();
        Self {
            notify: Rc::new(ModelNotify::new(rows.len())),
            rows: Rc::new(RefCell::new(rows)),
            places: Places::default(),
            live: Rc::default(),
            paints: Rc::default(),
            markdown: None,
        }
    }

    fn prepend(&self, keys: core::ops::Range<u64>, h: f32) {
        let added: Vec<_> = keys.map(|k| (k, Rc::new(Cell::new(h)))).collect();
        let n = added.len();
        self.rows.borrow_mut().splice(0..0, added);
        self.notify.rows_inserted(0, n);
    }

    fn place(&self, key: u64) -> Rect {
        self.places.borrow()[&key]
    }
}

impl KeyedProvider for Rows {
    fn len(&self) -> usize {
        self.rows.borrow().len()
    }
    fn key(&self, i: usize) -> u64 {
        self.rows.borrow()[i].0
    }
    fn build(&self, i: usize) -> Box<dyn Node> {
        let (key, h) = self.rows.borrow()[i].clone();
        match &self.markdown {
            Some((k, source)) if *k == key => Box::new(Markdown::from_source(source)),
            _ => {
                self.live.set(self.live.get() + 1);
                Box::new(Row {
                    live: self.live.clone(),
                    paints: self.paints.clone(),
                    key,
                    h,
                    bounds: Rect::ZERO,
                    places: self.places.clone(),
                })
            }
        }
    }
    fn estimate(&self, _i: usize) -> f32 {
        30.0
    }
    fn notify(&self) -> Option<&ModelNotify> {
        Some(&self.notify)
    }
}

fn wheel(h: &mut Harness, lines: f32) {
    h.send(&[Event::Scroll {
        pos: Point::new(50.0, 100.0),
        delta_x: 0.0,
        delta_y: lines,
        unit: ScrollUnit::Lines,
    }]);
    for _ in 0..20 {
        h.advance(16); // the glide ends within a few frames
    }
}

fn pixels(h: &mut Harness, px: f32) {
    h.send(&[Event::Scroll {
        pos: Point::new(50.0, 100.0),
        delta_x: 0.0,
        delta_y: px,
        unit: ScrollUnit::Pixels,
    }]);
}

#[test]
fn message_list_realizes_only_visible() {
    let rows = Rows::new(5_000, 50.0);
    let mut h = Harness::new(MessageList::new(rows.clone()), (300, 400));
    h.frame();
    // 400 px viewport + 400 px overscan above (at the bottom) = 16 rows of 50.
    let live = rows.live.get();
    assert!(live <= 17, "{live} rows realized");
    assert!(rows.place(4_999).y + 50.0 <= 400.5, "starts at the end");
}

#[test]
fn unchanged_key_not_rebuilt_on_scroll() {
    let rows = Rows::new(1_000, 50.0);
    let list = MessageList::new(rows.clone());
    let builds = list.build_counter();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    let before = builds();
    pixels(&mut h, 100.0); // two rows up
    h.frame();
    assert_eq!(
        builds() - before,
        2,
        "only the rows coming into range are built"
    );
    let frame = h.frame();
    h.app().mark_dirty();
    assert!(
        h.frame() == frame,
        "the blitted scroll differs from a full repaint"
    );
}

#[test]
fn rows_measured_off_their_estimate_still_scroll_by_moving_pixels() {
    // Rows are 50 px but estimated at 30: every row built in the overscan
    // while scrolling measures differently, which moves no row in view.
    let rows = Rows::new(1_000, 50.0);
    let mut h = Harness::new(MessageList::new(rows.clone()), (300, 400));
    h.frame();
    // Up from the end (building rows above the view), then back down.
    for (step, px) in (0..60).map(|s| (s, if s < 30 { 40.0 } else { -40.0 })) {
        let before = rows.paints.get();
        pixels(&mut h, px);
        let frame = h.frame();
        let painted = rows.paints.get() - before;
        // The 40 px strip touches at most two 50 px rows; a full repaint
        // paints the 9 rows in view.
        assert!(painted <= 2, "step {step}: {painted} rows repainted");
        h.app().mark_dirty();
        assert!(
            h.frame() == frame,
            "step {step}: the moved frame differs from a full repaint"
        );
    }
}

#[test]
fn scrolling_at_scale_2_with_fractional_rows_matches_a_full_repaint() {
    let rows = Rows::new(1_000, 50.5);
    let mut h = Harness::with_scale(MessageList::new(rows.clone()), (600, 800), 2.0);
    h.frame();
    for (step, px) in (0..40).map(|s| (s, if s < 20 { 40.0 } else { -40.0 })) {
        pixels(&mut h, px);
        let frame = h.frame();
        h.app().mark_dirty();
        assert!(
            h.frame() == frame,
            "step {step}: the moved frame differs from a full repaint"
        );
    }
}

#[test]
fn prepend_keeps_anchor_row_on_screen() {
    let rows = Rows::new(200, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    handle.scroll_to_key(100, ScrollAlign::Start);
    h.frame();
    let before = rows.place(100);
    assert_eq!(before.y, 0.0);
    rows.prepend(10_000..10_050, 70.0); // older history loaded above
    h.frame();
    assert_eq!(rows.place(100).y, before.y, "the view jumped");
}

#[test]
fn stick_to_bottom_follows_growth() {
    let source = MarkdownSource::new("Streaming");
    let mut rows = Rows::new(50, 40.0);
    rows.rows.borrow_mut().push((999, Rc::new(Cell::new(0.0))));
    rows.markdown = Some((999, source.clone()));
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    for i in 0..10 {
        source.append(&format!("\n\nParagraph {i} of a reply that keeps growing."));
        h.frame();
    }
    assert!(*handle.is_at_bottom().get());
    // The newest text is on screen: the row above the reply scrolled off.
    assert!(rows.place(49).y < 0.0, "{:?}", rows.place(49));
    let grown = h.frame();
    h.app().mark_dirty();
    assert!(h.frame() == grown);
}

#[test]
fn scroll_up_disengages_stick() {
    let rows = Rows::new(100, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    wheel(&mut h, 2.0);
    assert!(!*handle.is_at_bottom().get());
    let place = rows.place(95);
    rows.rows
        .borrow_mut()
        .push((5_000, Rc::new(Cell::new(40.0))));
    rows.notify.rows_inserted(100, 1);
    h.frame();
    assert_eq!(rows.place(95), place, "a new row moved a scrolled-up view");
    handle.scroll_to_bottom();
    h.frame();
    assert!(*handle.is_at_bottom().get());
    assert_eq!(rows.place(5_000).y + 40.0, 400.0);
}

#[test]
fn scroll_to_key_aligns_start_center_end() {
    let rows = Rows::new(300, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    for (align, y) in [
        (ScrollAlign::Start, 0.0),
        (ScrollAlign::Center, 180.0),
        (ScrollAlign::End, 360.0),
    ] {
        handle.scroll_to_key(150, align);
        h.frame();
        assert_eq!(rows.place(150).y, y, "{align:?}");
    }
}

#[test]
fn invalidate_remeasures_row() {
    let rows = Rows::new(20, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    let tall = rows.rows.borrow()[19].1.clone();
    tall.set(120.0);
    handle.invalidate(19);
    h.frame();
    assert_eq!(rows.place(19).h, 120.0);
    assert_eq!(rows.place(19).y + 120.0, 400.0, "still at the end");
}

#[test]
fn a_wheel_notch_glides() {
    let rows = Rows::new(100, 40.0);
    let mut h = Harness::new(MessageList::new(rows.clone()), (300, 400));
    h.frame();
    let start = rows.place(99).y;
    h.send(&[Event::Scroll {
        pos: Point::new(50.0, 100.0),
        delta_x: 0.0,
        delta_y: 1.0,
        unit: ScrollUnit::Lines,
    }]);
    h.advance(16);
    let partway = rows.place(99).y - start;
    for _ in 0..20 {
        h.advance(16);
    }
    let done = rows.place(99).y - start;
    assert!(partway > 0.0 && partway < done, "{partway} of {done}");
    assert_eq!(done, 48.0, "a notch is one line");
}

/// Rows `0..n` of `h` px whose provider guesses `estimate`.
struct Guessed(Rows, f32);

impl KeyedProvider for Guessed {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn key(&self, i: usize) -> u64 {
        self.0.key(i)
    }
    fn build(&self, i: usize) -> Box<dyn Node> {
        self.0.build(i)
    }
    fn estimate(&self, _i: usize) -> f32 {
        self.1
    }
    fn notify(&self) -> Option<&ModelNotify> {
        self.0.notify()
    }
}

#[test]
fn scrolling_into_unmeasured_rows_moves_the_view_by_the_scroll_only() {
    let rows = Rows::new(500, 50.0);
    let list = MessageList::new(Guessed(rows.clone(), 30.0));
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    handle.scroll_to_key(250, ScrollAlign::Start);
    h.frame();
    let before = rows.place(250).y;
    pixels(&mut h, 100.0);
    h.frame();
    assert_eq!(rows.place(250).y, before + 100.0);
    // Older rows arriving above in the same tick as a scroll: still anchored.
    pixels(&mut h, 10.0);
    rows.prepend(10_000..10_050, 70.0);
    h.frame();
    assert_eq!(rows.place(250).y, before + 110.0);
}

#[test]
fn rows_measured_after_the_last_pass_leave_no_gaps() {
    let rows = Rows::new(1_000, 10.0);
    let list = MessageList::new(Guessed(rows.clone(), 30.0));
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    handle.scroll_to_key(500, ScrollAlign::Start);
    h.frame();
    assert_eq!(rows.place(500).y, 0.0);
    for k in 500..530 {
        assert_eq!(
            rows.place(k + 1).y,
            rows.place(k).y + 10.0,
            "gap below row {k}"
        );
    }
}

#[test]
fn focus_stays_on_its_row_while_rows_come_and_go() {
    use crate::event::KeyCode;
    use crate::model::VecModel;
    use crate::widgets::{Button, ModelRows};
    let pressed = Rc::new(Cell::new(u64::MAX));
    let model = Rc::new(VecModel::from((0..500u64).collect::<Vec<_>>()));
    let sink = pressed.clone();
    let rows = ModelRows::new(
        model,
        |k: &u64| *k,
        move |k: &u64| -> Box<dyn Node> {
            let (sink, k) = (sink.clone(), *k);
            Box::new(Button::new(format!("Row {k}")).on_clicked(move || sink.set(k)))
        },
    );
    let mut h = Harness::new(MessageList::new(rows), (300, 400));
    h.frame();
    h.click(30.0, 380.0); // the last row
    let clicked = pressed.get();
    pressed.set(u64::MAX);
    pixels(&mut h, 200.0);
    h.frame();
    h.press(KeyCode::Enter);
    assert_eq!(pressed.get(), clicked, "Enter went to another row");
}

#[test]
fn a_changed_model_row_is_built_again() {
    use crate::model::{Model, VecModel};
    use crate::widgets::{ModelRows, Text};
    type Msg = (u64, alloc::string::String);
    let built = Rc::new(RefCell::new(Vec::<alloc::string::String>::new()));
    let log = built.clone();
    let model = Rc::new(VecModel::from(
        (0..10u64)
            .map(|i| (i, format!("row {i}")))
            .collect::<Vec<Msg>>(),
    ));
    let rows = ModelRows::new(
        model.clone(),
        |m: &Msg| m.0,
        move |m: &Msg| -> Box<dyn Node> {
            log.borrow_mut().push(m.1.clone());
            Box::new(Text::new(m.1.clone()))
        },
    );
    let mut h = Harness::new(MessageList::new(rows), (300, 400));
    h.frame();
    model.set_row_data(1, (1, alloc::string::String::from("row 1 changed")));
    h.frame();
    assert!(built.borrow().iter().any(|s| s == "row 1 changed"));
}

#[test]
fn a_wheel_up_on_short_content_keeps_following() {
    let rows = Rows::new(3, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    wheel(&mut h, 1.0);
    rows.rows
        .borrow_mut()
        .extend((100..120).map(|k| (k, Rc::new(Cell::new(40.0)))));
    rows.notify.rows_inserted(3, 20);
    h.frame();
    assert!(*handle.is_at_bottom().get());
    assert_eq!(rows.place(119).y + 40.0, 400.0);
}

#[test]
fn a_full_layout_keeps_a_pending_scroll() {
    let rows = Rows::new(100, 40.0);
    let list = MessageList::new(rows.clone());
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    let before = rows.place(95).y;
    pixels(&mut h, 40.0);
    h.app().mark_dirty(); // the same tick lays the whole tree out
    h.frame();
    assert_eq!(rows.place(95).y, before + 40.0);
}

#[test]
fn scrolling_to_the_last_row_follows_the_end() {
    let rows = Rows::new(100, 40.0);
    let list = MessageList::new(rows.clone());
    let handle = list.handle();
    let mut h = Harness::new(list, (300, 400));
    h.frame();
    handle.scroll_to_key(10, ScrollAlign::Start);
    h.frame();
    handle.scroll_to_key(99, ScrollAlign::End);
    h.frame();
    assert!(*handle.is_at_bottom().get());
    rows.rows.borrow_mut().push((500, Rc::new(Cell::new(40.0))));
    rows.notify.rows_inserted(100, 1);
    h.frame();
    assert_eq!(
        rows.place(500).y + 40.0,
        400.0,
        "did not follow the new row"
    );
}
