// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use winit::dpi::PhysicalPosition;
use winit::keyboard::SmolStr;

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::new(false, true, false, false);

fn chars(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Char(c) => Some(*c),
            _ => None,
        })
        .collect()
}

#[test]
fn named_keys_press_and_release() {
    let enter = Key::Named(NamedKey::Enter);
    let pressed = key(&enter, ElementState::Pressed, Some("\r"), NONE);
    assert!(matches!(
        pressed.as_slice(),
        [Event::KeyPress {
            key: KeyCode::Enter,
            ..
        }]
    ));
    let released = key(&enter, ElementState::Released, None, NONE);
    assert!(matches!(
        released.as_slice(),
        [Event::KeyRelease {
            key: KeyCode::Enter
        }]
    ));
    let f5 = key(&Key::Named(NamedKey::F5), ElementState::Pressed, None, NONE);
    assert!(matches!(
        f5.as_slice(),
        [Event::KeyPress {
            key: KeyCode::F(5),
            ..
        }]
    ));
}

#[test]
fn typed_text_becomes_chars_except_ctrl_shortcuts() {
    let a = Key::Character(SmolStr::new("ế"));
    assert_eq!(chars(&key(&a, ElementState::Pressed, Some("ế"), NONE)), "ế");
    // Ctrl+key is a shortcut: the key, no text.
    let shortcut = key(&a, ElementState::Pressed, Some("ế"), CTRL);
    assert!(chars(&shortcut).is_empty());
    assert!(matches!(
        shortcut.as_slice(),
        [Event::KeyPress {
            key: KeyCode::Char('ế'),
            ..
        }]
    ));
    // macOS Option and Windows AltGr (Ctrl+Alt) compose characters.
    let at = Key::Character(SmolStr::new("@"));
    let alt = Modifiers::new(false, false, true, false);
    assert_eq!(chars(&key(&at, ElementState::Pressed, Some("@"), alt)), "@");
    let altgr = Modifiers::new(false, true, true, false);
    assert_eq!(
        chars(&key(&at, ElementState::Pressed, Some("@"), altgr)),
        "@"
    );
    let shift = Modifiers::new(true, false, false, false);
    assert_eq!(
        chars(&key(&a, ElementState::Pressed, Some("Ế"), shift)),
        "Ế"
    );
    // A released character key reports its key, like the Cellos adapter.
    assert!(matches!(
        key(&a, ElementState::Released, None, NONE).as_slice(),
        [Event::KeyRelease {
            key: KeyCode::Char('ế')
        }]
    ));
}

#[test]
fn buttons_carry_the_cursor_position() {
    let pos = Point::new(12.0, 34.0);
    let press = button(winit::event::MouseButton::Left, ElementState::Pressed, pos);
    assert!(matches!(
        press,
        Some(Event::MousePress { pos: p, button: MouseButton::Left }) if p == pos
    ));
    let release = button(
        winit::event::MouseButton::Middle,
        ElementState::Released,
        pos,
    );
    assert!(matches!(
        release,
        Some(Event::MouseRelease {
            button: MouseButton::Middle,
            ..
        })
    ));
    assert!(button(winit::event::MouseButton::Back, ElementState::Pressed, pos).is_none());
}

#[test]
fn a_wheel_turns_lines_and_a_touchpad_pixels() {
    let pos = Point::new(1.0, 2.0);
    let line = scroll(MouseScrollDelta::LineDelta(1.0, 2.0), pos);
    assert!(
        matches!(line, Event::Scroll { delta_x, delta_y, unit: ScrollUnit::Lines, .. } if delta_x == 1.0 && delta_y == 2.0)
    );
    let pixels = scroll(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -40.0)),
        pos,
    );
    assert!(
        matches!(pixels, Event::Scroll { delta_y, unit: ScrollUnit::Pixels, .. } if delta_y == -40.0)
    );
}

#[test]
fn modifier_state_maps_shift_ctrl_alt_logo() {
    let m = modifiers(ModifiersState::SHIFT | ModifiersState::ALT | ModifiersState::SUPER);
    assert!(m.shift && m.alt && m.logo && !m.ctrl);
}

#[test]
fn input_method_events_become_compositions_and_commits() {
    use winit::event::Ime;
    let preedit = ime(Ime::Preedit(String::from("ni"), Some((2, 2))));
    assert!(
        matches!(&preedit[..], [Event::ImePreedit { text, cursor: Some((2, 2)) }] if text == "ni")
    );
    assert!(
        matches!(&ime(Ime::Commit(String::from("你")))[..], [Event::ImeCommit(t)] if t == "你")
    );
    assert!(
        matches!(&ime(Ime::Disabled)[..], [Event::ImePreedit { text, cursor: None }] if text.is_empty())
    );
    assert!(ime(Ime::Enabled).is_empty());
}
