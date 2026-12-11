// SPDX-License-Identifier: MIT OR Apache-2.0
//! winit input → `lipos::event::Event`, with the same conventions as the Cellos
//! adapter: a pressed key yields `KeyPress` for named keys plus `Char` for
//! typed text; pointer events carry the last cursor position. Text typed with
//! Ctrl alone is a shortcut and dropped; Ctrl+Alt (Windows AltGr) and Alt
//! (macOS Option) still type characters such as `@` or `{`.

use lipos::event::{Event, KeyCode, Modifiers, MouseButton};
use lipos::layout::Point;
use winit::event::{ElementState, MouseScrollDelta};
use winit::keyboard::{Key, ModifiersState, NamedKey};

/// Pixels per wheel line for touchpads that report pixel deltas.
const PIXELS_PER_LINE: f32 = 20.0;

pub fn modifiers(state: ModifiersState) -> Modifiers {
    Modifiers::new(
        state.shift_key(),
        state.control_key(),
        state.alt_key(),
        state.super_key(),
    )
}

/// Events for one keyboard event; `text` is what the key typed, if anything.
pub fn key(key: &Key, state: ElementState, text: Option<&str>, mods: Modifiers) -> Vec<Event> {
    let code = match key {
        Key::Named(named) => key_code(*named),
        Key::Character(typed) => typed
            .chars()
            .next()
            .map(|c| KeyCode::Char(c.to_lowercase().next().unwrap_or(c))),
        _ => None,
    };
    match state {
        ElementState::Released => code
            .map(|key| Event::KeyRelease { key })
            .into_iter()
            .collect(),
        ElementState::Pressed => {
            let mut events: Vec<Event> = code
                .map(|key| Event::KeyPress {
                    key,
                    modifiers: mods,
                })
                .into_iter()
                .collect();
            if !(mods.ctrl && !mods.alt) {
                let typed = text.unwrap_or_default().chars().filter(|c| !c.is_control());
                events.extend(typed.map(Event::Char));
            }
            events
        }
    }
}

fn key_code(key: NamedKey) -> Option<KeyCode> {
    Some(match key {
        NamedKey::Space => KeyCode::Space,
        NamedKey::Backspace => KeyCode::Backspace,
        NamedKey::Delete => KeyCode::Delete,
        NamedKey::Enter => KeyCode::Enter,
        NamedKey::Tab => KeyCode::Tab,
        NamedKey::Escape => KeyCode::Escape,
        NamedKey::ArrowLeft => KeyCode::Left,
        NamedKey::ArrowRight => KeyCode::Right,
        NamedKey::ArrowUp => KeyCode::Up,
        NamedKey::ArrowDown => KeyCode::Down,
        NamedKey::Home => KeyCode::Home,
        NamedKey::End => KeyCode::End,
        NamedKey::PageUp => KeyCode::PageUp,
        NamedKey::PageDown => KeyCode::PageDown,
        NamedKey::F1 => KeyCode::F(1),
        NamedKey::F2 => KeyCode::F(2),
        NamedKey::F3 => KeyCode::F(3),
        NamedKey::F4 => KeyCode::F(4),
        NamedKey::F5 => KeyCode::F(5),
        NamedKey::F6 => KeyCode::F(6),
        NamedKey::F7 => KeyCode::F(7),
        NamedKey::F8 => KeyCode::F(8),
        NamedKey::F9 => KeyCode::F(9),
        NamedKey::F10 => KeyCode::F(10),
        NamedKey::F11 => KeyCode::F(11),
        NamedKey::F12 => KeyCode::F(12),
        _ => return None,
    })
}

/// Press or release of a Lipos mouse button at `pos`; other buttons yield nothing.
pub fn button(button: winit::event::MouseButton, state: ElementState, pos: Point) -> Option<Event> {
    let button = match button {
        winit::event::MouseButton::Left => MouseButton::Left,
        winit::event::MouseButton::Right => MouseButton::Right,
        winit::event::MouseButton::Middle => MouseButton::Middle,
        _ => return None,
    };
    Some(match state {
        ElementState::Pressed => Event::MousePress { pos, button },
        ElementState::Released => Event::MouseRelease { pos, button },
    })
}

/// Wheel lines, positive = scroll up (content moves down), as on Cellos.
pub fn scroll(delta: MouseScrollDelta, pos: Point) -> Event {
    let (delta_x, delta_y) = match delta {
        MouseScrollDelta::LineDelta(x, y) => (x, y),
        MouseScrollDelta::PixelDelta(d) => {
            (d.x as f32 / PIXELS_PER_LINE, d.y as f32 / PIXELS_PER_LINE)
        }
    };
    Event::Scroll {
        pos,
        delta_x,
        delta_y,
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;

/// Events for an input method event: compositions and committed text.
pub fn ime(ime: winit::event::Ime) -> Vec<Event> {
    use winit::event::Ime;
    match ime {
        Ime::Preedit(text, cursor) => vec![Event::ImePreedit { text, cursor }],
        Ime::Commit(text) => vec![Event::ImeCommit(text)],
        // A composition left open when the input method goes away ends.
        Ime::Disabled => vec![Event::ImePreedit {
            text: String::new(),
            cursor: None,
        }],
        Ime::Enabled => Vec::new(),
    }
}
