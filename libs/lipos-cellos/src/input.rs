// SPDX-License-Identifier: MIT OR Apache-2.0
//! Converts `ostd::input` events to `lipos::event::Event`.
//!
//! `request_input_focus` and `collect_input_events` delegate to `ostd::input`
//! for service-discovery and IPC; this module handles only the
//! `wire::input::InputEvent` → `lipos::Event` mapping.
//!
//! A Pressed/Repeated key with a printable character emits BOTH `KeyPress` AND
//! `Char(c)` so text-edit widgets and shortcut handlers both fire. A Released
//! key emits `KeyRelease` so apps can detect key-up (e.g. held-key state).

extern crate alloc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use lipos::event::{Event, KeyCode, Modifiers, MouseButton};
use lipos::layout::Point;
use wire::input::{InputEvent, KeyEvent, KeyState};

// ─── Modifier bit constants (wire::input::Modifiers bitmask) ──────────────────

const MOD_SHIFT: u8 = 0b0000_0001;
const MOD_CTRL: u8 = 0b0000_0010;
const MOD_ALT: u8 = 0b0000_0100;
const MOD_META: u8 = 0b0000_1000;

// ─── Public API ──────────────────────────────────────────────────────────────

/// Register this cell as the focused input receiver.
///
/// Delegates to `ostd::input::request_focus`. The input service uses the
/// kernel-verified sender TID, preventing TID impersonation.
/// Returns `true` when focus is granted; `false` on boot race or error.
pub fn request_input_focus() -> bool {
    ostd::input::request_focus()
}

/// Drain pending input events from the input service (non-blocking).
///
/// Calls `ostd::input::poll_events(max_events)` then maps each
/// `wire::input::InputEvent` to the equivalent `lipos::Event`(s).
/// Typically called once per frame before `App::tick_with_dt`.
///
/// The input service sends buttons and wheel steps without a position; they
/// get the pointer position of the last move seen in this cell.
pub fn collect_input_events(max_events: usize) -> Vec<Event> {
    let mut cursor = load_cursor();
    let events = ostd::input::poll_events(max_events)
        .iter()
        .flat_map(|ev| input_event_to_lipos(ev, &mut cursor))
        .collect();
    store_cursor(cursor);
    crate::appearance::sync();
    events
}

/// Last pointer position (`x << 32 | y`, both clamped to >= 0).
static CURSOR: AtomicU64 = AtomicU64::new(0);

fn load_cursor() -> Point {
    let packed = CURSOR.load(Ordering::Relaxed);
    Point::new((packed >> 32) as u32 as f32, packed as u32 as f32)
}

fn store_cursor(pos: Point) {
    let packed = (u64::from(pos.x as u32) << 32) | u64::from(pos.y as u32);
    CURSOR.store(packed, Ordering::Relaxed);
}

// ─── wire::input::InputEvent → lipos::Event conversion ────────────────────────

fn input_event_to_lipos(ev: &InputEvent, cursor: &mut Point) -> Vec<Event> {
    match ev {
        InputEvent::Key(k) => convert_key(k),
        InputEvent::MouseMove { x, y, .. } => {
            *cursor = Point::new((*x).max(0) as f32, (*y).max(0) as f32);
            alloc::vec![Event::MouseMove { pos: *cursor }]
        }
        InputEvent::MouseButton { button, state } => convert_mouse_button(button, state, *cursor),
        InputEvent::MouseScroll { dx, dy } => alloc::vec![Event::Scroll {
            delta_x: *dx as f32,
            pos: *cursor,
            delta_y: *dy as f32,
            unit: lipos::event::ScrollUnit::Lines,
        }],
    }
}

/// Convert a `KeyEvent` into lipos events.
///
/// - Released → `KeyRelease { key }`
/// - Pressed/Repeated → `KeyPress { key, modifiers }` + optional `Char(c)`
fn convert_key(k: &KeyEvent) -> Vec<Event> {
    let mods = decode_modifiers(k.modifiers.0);
    let keysym_u32 = k.keysym as u32;

    match k.state {
        KeyState::Released => {
            match keysym_to_keycode(keysym_u32).or_else(|| typed_key(k.character)) {
                Some(key) => alloc::vec![Event::KeyRelease { key }],
                None => Vec::new(),
            }
        }
        KeyState::Pressed | KeyState::Repeated => {
            let mut events = Vec::with_capacity(2);
            if let Some(key) = keysym_to_keycode(keysym_u32).or_else(|| typed_key(k.character)) {
                events.push(Event::KeyPress {
                    key,
                    modifiers: mods,
                });
            }
            // Emit Char for printable characters; skip if Ctrl/Alt held (shortcuts).
            if k.character != 0 && !mods.ctrl && !mods.alt {
                if let Some(c) = char::from_u32(k.character) {
                    events.push(Event::Char(c));
                }
            }
            events
        }
    }
}

fn convert_mouse_button(
    button: &wire::input::MouseButton,
    state: &KeyState,
    pos: Point,
) -> Vec<Event> {
    let btn = match button {
        wire::input::MouseButton::Left => MouseButton::Left,
        wire::input::MouseButton::Right => MouseButton::Right,
        wire::input::MouseButton::Middle => MouseButton::Middle,
        // Back/Forward have no lipos::MouseButton equivalent — drop silently.
        _ => return Vec::new(),
    };
    let ev = match state {
        KeyState::Released => Event::MouseRelease { pos, button: btn },
        KeyState::Pressed => Event::MousePress { pos, button: btn },
        _ => return Vec::new(),
    };
    alloc::vec![ev]
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn decode_modifiers(bits: u8) -> Modifiers {
    Modifiers::new(
        (bits & MOD_SHIFT) != 0,
        (bits & MOD_CTRL) != 0,
        (bits & MOD_ALT) != 0,
        (bits & MOD_META) != 0,
    )
}

/// The `KeyCode` of a key that types `character`: Space, or the character in
/// lower case. Ctrl+letter arrives as a control code (Ctrl+S = 0x13) and maps
/// back to its letter.
fn typed_key(character: u32) -> Option<KeyCode> {
    let c = char::from_u32(character)?;
    match c {
        '\0' => None,
        ' ' => Some(KeyCode::Space),
        '\u{1}'..='\u{1a}' => Some(KeyCode::Char((b'a' + character as u8 - 1) as char)),
        c if c.is_control() => None,
        c => Some(KeyCode::Char(c.to_lowercase().next().unwrap_or(c))),
    }
}

fn keysym_to_keycode(keysym: u32) -> Option<KeyCode> {
    match keysym {
        0x0003 => Some(KeyCode::Backspace),
        0x0005 => Some(KeyCode::Delete),
        0x0002 => Some(KeyCode::Enter),
        0x0004 => Some(KeyCode::Tab),
        0x0001 => Some(KeyCode::Escape),
        0x0012 => Some(KeyCode::Left),
        0x0013 => Some(KeyCode::Right),
        0x0010 => Some(KeyCode::Up),
        0x0011 => Some(KeyCode::Down),
        0x0020 => Some(KeyCode::Home),
        0x0021 => Some(KeyCode::End),
        0x0022 => Some(KeyCode::PageUp),
        0x0023 => Some(KeyCode::PageDown),
        k if k > 0x0100 && k <= 0x010C => Some(KeyCode::F((k - 0x0100) as u8)),
        0x8000 => None, // Printable — Char emitted by the caller
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_wheel_take_the_last_move_position_including_the_origin() {
        let mut cursor = Point::new(0.0, 0.0);
        let moved = input_event_to_lipos(
            &InputEvent::MouseMove {
                x: 40,
                y: 7,
                dx: 0,
                dy: 0,
            },
            &mut cursor,
        );
        assert!(matches!(moved[..], [Event::MouseMove { pos }] if pos == Point::new(40.0, 7.0)));
        let press = InputEvent::MouseButton {
            button: wire::input::MouseButton::Left,
            state: KeyState::Pressed,
        };
        let pressed = input_event_to_lipos(&press, &mut cursor);
        assert!(
            matches!(pressed[..], [Event::MousePress { pos, .. }] if pos == Point::new(40.0, 7.0))
        );
        let scrolled =
            input_event_to_lipos(&InputEvent::MouseScroll { dx: 0, dy: -2 }, &mut cursor);
        assert!(matches!(scrolled[..], [Event::Scroll { pos, delta_y, .. }]
            if pos == Point::new(40.0, 7.0) && delta_y == -2.0));
        // A real click at the origin stays at the origin.
        input_event_to_lipos(
            &InputEvent::MouseMove {
                x: -3,
                y: 0,
                dx: 0,
                dy: 0,
            },
            &mut cursor,
        );
        let at_origin = input_event_to_lipos(&press, &mut cursor);
        assert!(
            matches!(at_origin[..], [Event::MousePress { pos, .. }] if pos == Point::new(0.0, 0.0))
        );
    }

    #[test]
    fn typed_keys_report_their_letter_for_shortcuts() {
        assert_eq!(typed_key(0x13), Some(KeyCode::Char('s')), "Ctrl+S");
        assert_eq!(typed_key('A' as u32), Some(KeyCode::Char('a')));
        assert_eq!(typed_key(' ' as u32), Some(KeyCode::Space));
        assert_eq!(typed_key(0), None);
        assert_eq!(typed_key(0x7f), None, "DEL is not a typed key");
    }

    #[test]
    fn the_cursor_survives_between_batches() {
        store_cursor(Point::new(123.0, 456.0));
        assert_eq!(load_cursor(), Point::new(123.0, 456.0));
    }
}
