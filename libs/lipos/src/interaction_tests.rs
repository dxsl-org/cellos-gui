// SPDX-License-Identifier: MIT OR Apache-2.0
//! Window shortcuts, access keys, focus-visible, tooltip delay, popovers
//! following their anchor, overlay transitions.

extern crate alloc;
use alloc::{rc::Rc, string::String};
use core::cell::Cell;

use crate::event::{Event, KeyCode, Modifiers};
use crate::layout::Point;
use crate::prelude::*;
use crate::shortcuts::{KeyCombo, ShortcutPolicy};
use crate::testing::Harness;
use crate::widgets::{Menu, MenuBar, MenuItem, ScrollArea, Space, TextEdit, Tooltip};

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let n = Rc::new(Cell::new(0));
    let m = Rc::clone(&n);
    (n, move || m.set(m.get() + 1))
}

const CTRL: Modifiers = Modifiers::new(false, true, false, false);
const ALT: Modifiers = Modifiers::new(false, false, true, false);

#[test]
fn shortcut_fires_before_focused_button() {
    let (clicks, click) = counter();
    let (fired, fire) = counter();
    let mut h = Harness::new(Button::new("Go").on_clicked(click), (100, 40));
    h.frame();
    h.press(KeyCode::Tab);
    h.app().shortcuts().add_with_policy(
        KeyCombo::parse("Enter").unwrap(),
        ShortcutPolicy::Always,
        fire,
    );
    h.press(KeyCode::Enter);
    assert_eq!((fired.get(), clicks.get()), (1, 0));
}

#[test]
fn plain_key_shortcut_yields_to_focused_text_edit() {
    let text = Signal::new(String::new());
    let (fired, fire) = counter();
    let mut h = Harness::new(
        crate::column![TextEdit::new(&text), Button::new("x")],
        (200, 80),
    );
    h.frame();
    h.app().shortcuts().add(KeyCombo::parse("/").unwrap(), fire);
    h.press(KeyCode::Tab);
    h.send(&[
        Event::KeyPress {
            key: KeyCode::Char('/'),
            modifiers: Modifiers::NONE,
        },
        Event::Char('/'),
    ]);
    assert_eq!(
        (fired.get(), text.get().as_str()),
        (0, "/"),
        "the field types it"
    );
    h.press(KeyCode::Tab);
    h.press(KeyCode::Char('/'));
    assert_eq!(fired.get(), 1, "with a button focused the shortcut runs");
}

#[test]
fn removed_shortcut_no_longer_fires() {
    let (fired, fire) = counter();
    let mut h = Harness::new(Text::new("x"), (40, 20));
    let id = h
        .app()
        .shortcuts()
        .add(KeyCombo::parse("Ctrl+S").unwrap(), fire);
    h.press_with(KeyCode::Char('s'), CTRL);
    h.app().shortcuts().remove(id);
    h.press_with(KeyCode::Char('s'), CTRL);
    assert_eq!(fired.get(), 1);
}

#[test]
fn shortcuts_scoped_per_app() {
    let (a, fire_a) = counter();
    let mut first = Harness::new(Text::new("a"), (40, 20));
    let mut second = Harness::new(Text::new("b"), (40, 20));
    first
        .app()
        .shortcuts()
        .add(KeyCombo::parse("Ctrl+K").unwrap(), fire_a);
    second.press_with(KeyCode::Char('k'), CTRL);
    assert_eq!(a.get(), 0, "another window's shortcut");
    first.press_with(KeyCode::Char('k'), CTRL);
    assert_eq!(a.get(), 1);
}

fn file_menu(save: impl Fn() + 'static) -> MenuBar {
    MenuBar::new([
        Menu::new("&File").item(MenuItem::new("&Save").shortcut("Ctrl+S").on_activated(save))
    ])
}

#[test]
fn menu_item_shortcut_activates_without_open_menu() {
    let (saved, save) = counter();
    let mut h = Harness::new(
        crate::column![file_menu(save), Text::new("body")],
        (240, 100),
    );
    h.frame();
    h.press_with(KeyCode::Char('s'), CTRL);
    assert_eq!(saved.get(), 1);
}

#[test]
fn alt_f_opens_file_menu() {
    let (saved, save) = counter();
    let mut h = Harness::new(
        crate::column![file_menu(save), Text::new("body")],
        (240, 140),
    );
    h.frame();
    h.press_with(KeyCode::Char('f'), ALT);
    h.frame();
    assert_eq!(h.app().overlay_rects().len(), 1, "the File menu is open");
    h.send(&[Event::KeyPress {
        key: KeyCode::Char('s'),
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(saved.get(), 1, "S chose Save");
}

#[test]
fn alt_shows_mnemonic_underline() {
    let mut h = Harness::new(Button::new("&Save"), (100, 40));
    let plain = h.frame();
    h.send(&[Event::ModifiersChanged(ALT)]);
    let held = h.frame();
    assert!(held != plain, "an underline appears");
    h.send(&[Event::ModifiersChanged(Modifiers::NONE)]);
    assert!(h.frame() == plain, "and goes with Alt");
}

#[test]
fn alt_letter_clicks_a_button_and_types_nothing() {
    let text = Signal::new(String::new());
    let (clicks, click) = counter();
    let mut h = Harness::new(
        crate::column![TextEdit::new(&text), Button::new("&Send").on_clicked(click)],
        (200, 80),
    );
    h.frame();
    h.press(KeyCode::Tab);
    h.send(&[
        Event::KeyPress {
            key: KeyCode::Char('s'),
            modifiers: ALT,
        },
        Event::Char('s'),
    ]);
    assert_eq!((clicks.get(), text.get().as_str()), (1, ""));
}

#[test]
fn focus_ring_hidden_after_click_shown_after_tab() {
    let mut h = Harness::new(
        crate::column![Button::new("A"), Button::new("B")].padding(10.0),
        (120, 100),
    );
    let plain = h.frame();
    h.click(20.0, 20.0);
    assert!(h.frame() == plain, "no ring after a click");
    h.press(KeyCode::Tab);
    let ring = h.frame();
    assert!(ring != plain, "a ring after Tab");
}

#[test]
fn tooltip_respects_custom_delay() {
    let root = crate::column![
        Tooltip::new(Text::new("Save"), "Ctrl+S").delay_ms(100),
        Space::new(200.0, 100.0)
    ];
    let mut h = Harness::new(root, (300, 200));
    let plain = h.frame();
    h.send(&[Event::MouseMove {
        pos: Point::new(10.0, 8.0),
    }]);
    assert_eq!(h.app().next_deadline(), Some(100));
    h.advance(100);
    assert!(h.frame() != plain, "shown after 100 ms");
}

/// A scroll area of `rows` tall content with a button opening a popup.
fn scrolled_popup(pad_top: f32) -> (PopupHandle, Harness) {
    let popup = PopupHandle::new();
    let anchor = PopupAnchor::new(Button::new("Open")).popup(&popup, || Space::new(80.0, 60.0));
    let content = crate::column![Space::new(10.0, pad_top), anchor, Space::new(10.0, 600.0)];
    let mut h = Harness::new(ScrollArea::new(content), (200, 200));
    h.frame();
    popup.show();
    h.frame();
    (popup, h)
}

#[test]
fn popover_follows_anchor_on_scroll() {
    let (_popup, mut h) = scrolled_popup(20.0);
    let before = h.app().overlay_rects()[0];
    h.scroll(50.0, 100.0, 0.0, -1.0);
    h.frame();
    h.frame();
    let after = h.app().overlay_rects()[0];
    assert!(
        after.y < before.y,
        "the popup moved up with its button: {before:?} → {after:?}"
    );
}

#[test]
fn popover_reflips_at_window_edge() {
    // The button starts low in the window; scrolled up, its popup opens
    // below it; scrolled back down, there is no room below any more.
    let popup = PopupHandle::new();
    let anchor = PopupAnchor::new(Button::new("Open")).popup(&popup, || Space::new(80.0, 60.0));
    let content = crate::column![Space::new(10.0, 140.0), anchor, Space::new(10.0, 600.0)];
    let mut h = Harness::new(ScrollArea::new(content), (200, 200));
    h.frame();
    h.scroll(50.0, 100.0, 0.0, -2.0);
    h.frame();
    popup.show();
    h.frame();
    let below = h.app().overlay_rects()[0];
    h.scroll(50.0, 100.0, 0.0, 2.0);
    h.frame();
    h.frame();
    let above = h.app().overlay_rects()[0];
    // The button moved down, the popup up: it flipped to the other side.
    assert!(
        above.y < below.y,
        "flipped above the button: {below:?} → {above:?}"
    );
    assert!(above.y >= 0.0);
}

/// The light theme with overlay transitions of `ms`.
struct Moving(u32);

impl crate::Theme for Moving {
    fn bg(&self) -> Color {
        crate::theme::LIGHT_THEME.bg()
    }
    fn border(&self) -> Color {
        crate::theme::LIGHT_THEME.border()
    }
    fn text_primary(&self) -> Color {
        crate::theme::LIGHT_THEME.text_primary()
    }
    fn text_secondary(&self) -> Color {
        crate::theme::LIGHT_THEME.text_secondary()
    }
    fn accent(&self) -> Color {
        crate::theme::LIGHT_THEME.accent()
    }
    fn button_normal(&self) -> Color {
        crate::theme::LIGHT_THEME.button_normal()
    }
    fn button_hovered(&self) -> Color {
        crate::theme::LIGHT_THEME.button_hovered()
    }
    fn button_pressed(&self) -> Color {
        crate::theme::LIGHT_THEME.button_pressed()
    }
    fn input_bg(&self) -> Color {
        crate::theme::LIGHT_THEME.input_bg()
    }
    fn input_focused_bg(&self) -> Color {
        crate::theme::LIGHT_THEME.input_focused_bg()
    }
    fn surface(&self) -> Color {
        crate::theme::LIGHT_THEME.surface()
    }
    fn input_focused_border(&self) -> Color {
        crate::theme::LIGHT_THEME.input_focused_border()
    }
    fn overlay_transition_ms(&self) -> u32 {
        self.0
    }
}

#[test]
fn overlay_exit_keeps_node_until_fade_done() {
    let mut h = Harness::new(Text::new("x"), (200, 120));
    h.app().set_theme(Moving(100));
    let plain = h.frame();
    h.app().push_popup(Card::new(Text::new("Popup")));
    h.frame();
    assert_eq!(h.app().next_deadline(), Some(0), "fading in");
    h.advance(100);
    let open = h.frame();
    assert!(open != plain);
    h.app().pop_overlay();
    assert_eq!(
        (h.app().overlay_rects().len(), h.app().fading_count()),
        (0, 1)
    );
    h.advance(50);
    let half = h.frame();
    assert!(half != plain && half != open, "halfway out");
    h.advance(50);
    assert_eq!(h.app().fading_count(), 0);
    assert!(h.frame() == plain, "gone");
}

const SHIFT: Modifiers = Modifiers::new(true, false, false, false);

fn field_and_menu(text: &Signal<String>, save: impl Fn() + 'static) -> Harness {
    let mut h = Harness::new(
        crate::column![file_menu(save), TextEdit::new(text)],
        (240, 160),
    );
    h.frame();
    h.press(KeyCode::Tab);
    h.press(KeyCode::Tab);
    h
}

#[test]
fn a_menu_access_key_types_nothing_into_the_field() {
    let text = Signal::new(String::from("a"));
    let (saved, save) = counter();
    let mut h = field_and_menu(&text, save);
    h.send(&[
        Event::KeyPress {
            key: KeyCode::Char('f'),
            modifiers: ALT,
        },
        Event::Char('f'),
    ]);
    h.send(&[
        Event::KeyPress {
            key: KeyCode::Char('s'),
            modifiers: Modifiers::NONE,
        },
        Event::Char('s'),
    ]);
    h.frame();
    assert_eq!((saved.get(), text.get().as_str()), (1, "a"));
}

#[test]
fn alt_shift_letter_eats_its_capital() {
    let text = Signal::new(String::new());
    let (clicks, click) = counter();
    let mut h = Harness::new(
        crate::column![TextEdit::new(&text), Button::new("&Send").on_clicked(click)],
        (200, 80),
    );
    h.frame();
    h.press(KeyCode::Tab);
    let alt_shift = Modifiers::new(true, false, true, false);
    h.send(&[
        Event::KeyPress {
            key: KeyCode::Char('S'),
            modifiers: alt_shift,
        },
        Event::Char('S'),
    ]);
    assert_eq!((clicks.get(), text.get().as_str()), (1, ""));
}

#[test]
fn a_disabled_items_shortcut_leaves_the_key_to_the_field() {
    let text = Signal::new(String::new());
    let (ran, run) = counter();
    let menu = MenuBar::new([Menu::new("&Edit").item(
        MenuItem::new("Select &All")
            .shortcut("Ctrl+A")
            .enabled(false)
            .on_activated(run),
    )]);
    let mut h = Harness::new(crate::column![menu, TextEdit::new(&text)], (240, 120));
    h.frame();
    h.press(KeyCode::Tab);
    h.press(KeyCode::Tab);
    h.type_text("abc");
    h.press_with(KeyCode::Char('a'), CTRL);
    h.type_text("x");
    assert_eq!(
        (ran.get(), text.get().as_str()),
        (0, "x"),
        "Ctrl+A selected all in the field"
    );
}

#[test]
fn shortcuts_wait_behind_a_modal() {
    let (saved, save) = counter();
    let mut h = Harness::new(
        crate::column![file_menu(save), Text::new("body")],
        (240, 140),
    );
    h.frame();
    h.app().push_modal(Card::new(Text::new("Sure?")));
    h.frame();
    h.press_with(KeyCode::Char('s'), CTRL);
    assert_eq!(saved.get(), 0);
}

#[test]
fn shifted_symbol_shortcuts_fire() {
    let (fired, fire) = counter();
    let mut h = Harness::new(Text::new("x"), (40, 20));
    h.app()
        .shortcuts()
        .add(KeyCombo::parse("Ctrl++").unwrap(), fire);
    h.press_with(KeyCode::Char('+'), Modifiers::new(true, true, false, false));
    assert_eq!(fired.get(), 1);
    let _ = SHIFT;
}

#[test]
fn a_scrolled_popover_moves_in_the_next_tick_without_input() {
    let (_popup, mut h) = scrolled_popup(20.0);
    let before = h.app().overlay_rects()[0];
    h.scroll(50.0, 100.0, 0.0, -1.0);
    assert_eq!(h.app().next_deadline(), Some(0), "a layout is pending");
    h.frame();
    assert!(h.app().overlay_rects()[0].y < before.y);
}

fn moving(ms: u32, root: impl IntoNode, size: (u32, u32)) -> Harness {
    let mut h = Harness::new(root, size);
    h.app().set_theme(Moving(ms));
    h
}

#[test]
fn a_fading_menu_does_not_keep_its_bar_open() {
    let (_, save) = counter();
    let mut h = moving(
        100,
        crate::column![file_menu(save), Space::new(10.0, 100.0)],
        (240, 160),
    );
    let closed = h.frame();
    h.click(20.0, 14.0);
    h.advance(100);
    h.frame();
    assert_eq!(h.app().overlay_rects().len(), 1, "open");
    h.click(20.0, 14.0);
    h.frame();
    assert_eq!(
        h.app().overlay_rects().len(),
        0,
        "a second click on the title closes it"
    );
    h.advance(100);
    h.send(&[Event::MouseMove {
        pos: Point::new(200.0, 150.0),
    }]);
    assert!(h.frame() == closed, "the title is no longer lit");
}

#[test]
fn a_modal_scrim_fades_in_and_out_everywhere() {
    let mut h = moving(100, Text::new("x"), (300, 200));
    let plain = h.frame();
    let corner = |f: &[u8]| f[(190 * 300 + 290) * 4..][..4].to_vec();
    h.app().push_modal(Card::new(Text::new("Sure?")));
    h.frame();
    h.advance(100);
    let open = h.frame();
    assert!(corner(&open) != corner(&plain), "the scrim dims the corner");
    h.app().pop_overlay();
    h.frame();
    h.advance(100);
    assert!(corner(&h.frame()) == corner(&plain), "and leaves it");
}

#[test]
fn changing_the_theme_mid_fade_is_safe() {
    let mut h = moving(100, Text::new("x"), (200, 120));
    h.app().push_popup(Card::new(Text::new("Popup")));
    h.frame();
    h.advance(100);
    h.app().pop_overlay();
    h.advance(20);
    h.app().set_theme(Moving(0));
    h.frame();
    h.advance(100);
    h.frame();
    assert_eq!(h.app().fading_count(), 0);
}
