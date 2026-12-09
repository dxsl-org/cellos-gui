use super::*;
use winit::dpi::PhysicalPosition;
use winit::keyboard::SmolStr;

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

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
    let ctrl = Modifiers { ctrl: true, ..NONE };
    assert!(key(&a, ElementState::Pressed, Some("ế"), ctrl).is_empty());
    // macOS Option and Windows AltGr (Ctrl+Alt) compose characters.
    let at = Key::Character(SmolStr::new("@"));
    let alt = Modifiers { alt: true, ..NONE };
    assert_eq!(chars(&key(&at, ElementState::Pressed, Some("@"), alt)), "@");
    let altgr = Modifiers {
        ctrl: true,
        alt: true,
        ..NONE
    };
    assert_eq!(
        chars(&key(&at, ElementState::Pressed, Some("@"), altgr)),
        "@"
    );
    let shift = Modifiers {
        shift: true,
        ..NONE
    };
    assert_eq!(
        chars(&key(&a, ElementState::Pressed, Some("Ế"), shift)),
        "Ế"
    );
    // A released character key reports nothing, like the Cellos adapter.
    assert!(key(&a, ElementState::Released, None, NONE).is_empty());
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
fn wheel_lines_and_pixels_share_one_unit() {
    let pos = Point::new(1.0, 2.0);
    let line = scroll(MouseScrollDelta::LineDelta(0.0, 2.0), pos);
    assert!(matches!(line, Event::Scroll { delta_y, .. } if delta_y == 2.0));
    let pixels = scroll(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -40.0)),
        pos,
    );
    assert!(matches!(pixels, Event::Scroll { delta_y, .. } if delta_y == -2.0));
}

#[test]
fn modifier_state_maps_shift_ctrl_alt() {
    let m = modifiers(ModifiersState::SHIFT | ModifiersState::ALT);
    assert!(m.shift && m.alt && !m.ctrl);
}
