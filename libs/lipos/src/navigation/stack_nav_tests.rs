// SPDX-License-Identifier: MIT OR Apache-2.0
//! StackNavigator driven by its Navigator, inside an app's tree.

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

use super::StackNavigator;
use crate::navigation::{Navigator, Router};
use crate::node::IntoNode;
use crate::testing::Harness;
use crate::widgets::Button;

type Page = alloc::boxed::Box<dyn crate::node::Node>;

fn page(clicks: &Rc<Cell<u32>>) -> impl Fn(&Navigator<&'static str>) -> Page {
    let clicks = Rc::clone(clicks);
    move |_| {
        let clicks = Rc::clone(&clicks);
        Button::new("Page")
            .on_clicked(move || clicks.set(clicks.get() + 1))
            .into_node()
    }
}

#[test]
fn the_navigator_slides_between_pages_on_the_apps_frames() {
    let (home, detail) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let mut router = Router::new("home");
    router.register("home", page(&home));
    router.register("detail", page(&detail));
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    h.click(10.0, 10.0);
    assert_eq!((home.get(), detail.get()), (1, 0), "the initial page");

    assert!(nav.push("detail"));
    h.frame();
    assert!(h.app().has_timers(), "the slide asks for frames");
    h.click(10.0, 10.0);
    assert_eq!(
        (home.get(), detail.get()),
        (1, 0),
        "input waits for the slide"
    );

    h.advance(250);
    h.frame();
    assert!(!h.app().has_timers(), "the slide ended");
    h.click(10.0, 10.0);
    assert_eq!(detail.get(), 1, "the pushed page");
    assert_eq!(*nav.current().get(), "detail");
    assert!(nav.can_pop());

    assert!(nav.pop());
    h.frame();
    h.advance(250);
    h.frame();
    h.click(10.0, 10.0);
    assert_eq!(home.get(), 2, "back on the first page");
    assert!(!nav.can_pop());
}

#[test]
fn a_page_moves_its_navigator_with_the_handle_its_builder_got() {
    let mut router = Router::new("home");
    router.register("home", |nav: &Navigator<&'static str>| {
        let nav = nav.clone();
        Button::new("Next")
            .on_clicked(move || {
                nav.push("detail");
            })
            .into_node()
    });
    router.register("detail", |_: &Navigator<&'static str>| {
        Button::new("Detail").into_node()
    });
    let stack = StackNavigator::new(router);
    let current = stack.navigator().current();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    h.click(10.0, 10.0);
    h.frame();
    assert_eq!(*current.get(), "detail");
}

#[test]
fn replace_swaps_the_page_at_once_and_unknown_keys_change_nothing() {
    let (home, detail) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let mut router = Router::new("home");
    router.register("home", page(&home));
    router.register("detail", page(&detail));
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    assert!(!nav.push("nowhere"));
    assert!(nav.replace("detail"));
    h.frame();
    assert!(!h.app().has_timers(), "no slide");
    h.click(10.0, 10.0);
    assert_eq!((home.get(), detail.get()), (0, 1));
    assert!(!nav.can_pop(), "replace adds no history");
    assert_eq!(*nav.current().get(), "detail");
}

#[test]
fn a_builder_sees_the_history_it_is_built_for() {
    let backs: Rc<Cell<Option<bool>>> = Rc::default();
    let mut router = Router::new("a");
    router.register("a", |_: &Navigator<&'static str>| {
        Button::new("A").into_node()
    });
    router.register("b", {
        let backs = Rc::clone(&backs);
        move |nav: &Navigator<&'static str>| {
            backs.set(Some(nav.can_pop()));
            assert_eq!(*nav.current().get(), "b", "the key it is built for");
            Button::new("B").into_node()
        }
    });
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    assert!(nav.push("b"));
    assert_eq!(backs.get(), Some(true), "a pushed page can go back");
}

#[test]
fn the_last_of_several_navigations_shows_and_input_waits_out_each_slide() {
    let (a, b, c) = (
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
    );
    let mut router = Router::new("a");
    router.register("a", page(&a));
    router.register("b", page(&b));
    router.register("c", page(&c));
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    nav.push("b");
    nav.push("c");
    h.frame();
    h.advance(100);
    // Mid-slide: a new navigation starts a new slide from there.
    nav.pop();
    h.frame();
    h.click(10.0, 10.0);
    assert_eq!((a.get(), b.get(), c.get()), (0, 0, 0), "input waits");
    h.advance(250);
    h.frame();
    h.click(10.0, 10.0);
    assert_eq!((a.get(), b.get(), c.get()), (0, 1, 0), "back on b");
}

#[test]
fn a_stack_in_a_hugging_column_takes_the_new_pages_size() {
    let mut router = Router::new("small");
    router.register("small", |_: &Navigator<&'static str>| {
        crate::widgets::Space::new(40.0, 20.0).into_node()
    });
    router.register("big", |_: &Navigator<&'static str>| {
        crate::widgets::Space::new(40.0, 60.0).into_node()
    });
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let below = Rc::new(Cell::new(0));
    let button = Button::new("Below").on_clicked({
        let below = Rc::clone(&below);
        move || below.set(below.get() + 1)
    });
    let mut h = Harness::new(crate::column![stack, button].gap(0.0), (200, 160));
    h.frame();
    nav.replace("big");
    h.frame();
    h.click(10.0, 70.0);
    assert_eq!(below.get(), 1, "the button moved below the taller page");
}

#[test]
fn the_page_sliding_out_takes_no_shortcuts() {
    use crate::event::{KeyCode, Modifiers};
    use crate::shortcuts::KeyCombo;
    let runs = Rc::new(Cell::new(0));
    let mut router = Router::new("a");
    router.register("a", {
        let runs = Rc::clone(&runs);
        move |_: &Navigator<&'static str>| {
            let runs = Rc::clone(&runs);
            crate::widgets::ShortcutArea::new(Button::new("A"))
                .shortcut(KeyCombo::parse("Ctrl+N").unwrap(), move || {
                    runs.set(runs.get() + 1)
                })
                .into_node()
        }
    });
    router.register("b", |_: &Navigator<&'static str>| {
        Button::new("B").into_node()
    });
    let stack = StackNavigator::new(router);
    let nav = stack.navigator();
    let mut h = Harness::new(stack, (200, 100));
    h.frame();
    let ctrl = Modifiers::new(false, true, false, false);
    h.press_with(KeyCode::Char('n'), ctrl);
    assert_eq!(runs.get(), 1);
    nav.push("b");
    h.frame();
    h.press_with(KeyCode::Char('n'), ctrl);
    assert_eq!(runs.get(), 1, "page a is leaving: its keys are gone");
}
