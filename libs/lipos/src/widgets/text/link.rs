// SPDX-License-Identifier: MIT OR Apache-2.0
//! Link hit-testing and press/release handling for text with link spans.

extern crate alloc;
use alloc::string::String;

use crate::event::{Event, MouseButton};
use crate::layout::{Point, Rect};

/// What a press or release means for a widget with links.
pub(crate) enum LinkPress {
    Ignored,
    Consumed,
    Fire(String),
}

/// A link fires on a left release (or touch end) over the link it was pressed
/// on, like a button; moving off cancels. `find` maps a point to the link under
/// it, as an owned URL so no widget state stays borrowed while the app's
/// handler runs (it may well change the text).
pub(crate) fn link_press(
    event: &Event,
    bounds: Rect,
    pressed: &mut Option<String>,
    find: impl Fn(Point) -> Option<String>,
) -> LinkPress {
    match *event {
        Event::MousePress {
            pos,
            button: MouseButton::Left,
        }
        | Event::TouchBegin { pos, .. }
            if bounds.contains(pos) =>
        {
            *pressed = find(pos);
            if pressed.is_some() {
                LinkPress::Consumed
            } else {
                LinkPress::Ignored
            }
        }
        Event::MouseRelease {
            pos,
            button: MouseButton::Left,
        }
        | Event::TouchEnd { pos, .. } => match pressed.take() {
            Some(url) if bounds.contains(pos) && find(pos).as_ref() == Some(&url) => {
                LinkPress::Fire(url)
            }
            Some(_) => LinkPress::Consumed,
            None => LinkPress::Ignored,
        },
        _ => LinkPress::Ignored,
    }
}
