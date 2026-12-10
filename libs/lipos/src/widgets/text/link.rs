// SPDX-License-Identifier: MIT OR Apache-2.0
//! Link hit-testing and press/release handling for text with link spans.

extern crate alloc;
use alloc::string::String;

use super::span::TextSpan;
use super::wrap::Word;
use crate::event::{Event, MouseButton};
use crate::layout::{Point, Rect};

/// The link under `pos`, for words laid out with their top-left at `origin`.
pub(crate) fn link_at<'a>(
    words: &[Word],
    spans: &'a [TextSpan],
    origin: Point,
    pos: Point,
) -> Option<&'a str> {
    words
        .iter()
        .find(|w| w.rect.offset(origin.x, origin.y).contains(pos))
        .and_then(|w| spans.get(w.span as usize)?.link.as_deref())
}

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
