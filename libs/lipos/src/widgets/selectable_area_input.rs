// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SelectableArea` input: pointer selection, click counts and keys.

extern crate alloc;

use super::selectable_area::{SelPoint, SelectableArea};
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::Point;
use crate::widgets::text::SelectableText;

impl SelectableArea {
    fn set(&mut self, anchor: SelPoint, focus: SelPoint, cx: &EventCx<'_>) {
        (self.anchor, self.focus) = (Some(anchor), Some(focus));
        cx.repaint(self.bounds);
    }

    /// Selects the range `pick` gives around the place under `p`.
    fn select_around(
        &mut self,
        p: Point,
        pick: fn(&dyn SelectableText, usize) -> core::ops::Range<usize>,
        cx: &EventCx<'_>,
    ) -> bool {
        let Some(at) = self.point_at(p) else {
            return false;
        };
        let range = pick(self.texts()[at.index], at.pos);
        let (a, f) = (at.index, at.index);
        self.set(
            SelPoint {
                index: a,
                pos: range.start,
            },
            SelPoint {
                index: f,
                pos: range.end,
            },
            cx,
        );
        true
    }

    /// Moves the focus one grapheme, or to its widget's start or end, crossing
    /// into the neighbouring widget at an edge.
    fn move_focus(&mut self, key: KeyCode, cx: &EventCx<'_>) -> bool {
        let Some(focus) = self.focus else {
            return false;
        };
        let texts = self.texts();
        let Some(t) = texts.get(focus.index) else {
            return false;
        };
        let len = t.text_len();
        let pos = focus.pos.min(len);
        let to = match key {
            KeyCode::Left if pos == 0 && focus.index > 0 => {
                let index = focus.index - 1;
                SelPoint {
                    index,
                    pos: texts[index].text_len(),
                }
            }
            KeyCode::Right if pos >= len && focus.index + 1 < texts.len() => SelPoint {
                index: focus.index + 1,
                pos: 0,
            },
            KeyCode::Left => SelPoint {
                pos: t.step(pos, false),
                ..focus
            },
            KeyCode::Right => SelPoint {
                pos: t.step(pos, true),
                ..focus
            },
            KeyCode::Home => SelPoint { pos: 0, ..focus },
            KeyCode::End => SelPoint { pos: len, ..focus },
            _ => return false,
        };
        let anchor = self.anchor.unwrap_or(focus);
        self.set(anchor, to, cx);
        true
    }

    pub(super) fn key(&mut self, key: KeyCode, shift: bool, cmd: bool, cx: &EventCx<'_>) -> bool {
        match key {
            KeyCode::Char('c') if cmd => {
                if self.ordered().is_none() {
                    return false;
                }
                let copied = self.copied();
                let text = match &self.on_copy {
                    Some(f) => f(&copied),
                    None => Some(copied.text),
                };
                if let Some(text) = text {
                    cx.platform().set_clipboard_text(&text);
                }
                true
            }
            KeyCode::Char('a') if cmd => {
                let texts = self.texts();
                let Some(last) = texts.len().checked_sub(1) else {
                    return false;
                };
                let end = SelPoint {
                    index: last,
                    pos: texts[last].text_len(),
                };
                self.set(SelPoint { index: 0, pos: 0 }, end, cx);
                true
            }
            KeyCode::Escape if self.ordered().is_some() => {
                (self.anchor, self.focus) = (None, None);
                cx.repaint(self.bounds);
                true
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End if shift => {
                self.move_focus(key, cx)
            }
            _ => false,
        }
    }

    pub(super) fn pointer(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match *event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.contains(pos) => {
                let Some(at) = self.point_at(pos) else {
                    return false;
                };
                self.dragging = true;
                self.set(at, at, cx);
                true
            }
            Event::MouseMove { pos } if self.dragging => {
                if let Some(at) = self.point_at(pos) {
                    if self.focus != Some(at) {
                        self.focus = Some(at);
                        cx.repaint(self.bounds);
                    }
                }
                true
            }
            Event::MouseRelease {
                button: MouseButton::Left,
                ..
            } if self.dragging => {
                self.dragging = false;
                true
            }
            Event::DoubleClick { pos } if self.bounds.contains(pos) => {
                self.select_around(pos, |t, at| t.word_at(at), cx)
            }
            Event::TripleClick { pos } if self.bounds.contains(pos) => {
                self.select_around(pos, |t, at| t.block_at(at), cx)
            }
            _ => false,
        }
    }
}
