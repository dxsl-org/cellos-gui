// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a `TextEdit` does with input: keys, characters, the input method,
//! presses, drags and double clicks.

extern crate alloc;
use alloc::string::String;

use super::editor::Motion;
use super::text_edit::TextEdit;
use crate::event::{Event, EventCx, KeyCode, Modifiers, MouseButton};
use crate::layout::Point;

/// What an input did to the field.
enum Outcome {
    /// Not for the field.
    Ignored,
    /// Caret, selection, focus or composition changed.
    Moved,
    /// The text changed.
    Edited,
}

impl TextEdit {
    pub(super) fn handle(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let outcome = match event {
            Event::Focus => {
                self.focused.set(true);
                Outcome::Moved
            }
            Event::Blur => {
                self.focused.set(false);
                self.dragging = false;
                self.preedit = None;
                Outcome::Moved
            }
            Event::Char(c) if self.focused.get() && !c.is_control() => {
                let mut buf = [0u8; 4];
                self.edit(|e, t| e.insert(t, c.encode_utf8(&mut buf), true))
            }
            Event::ImeCommit(s) if self.focused.get() => {
                self.preedit = None;
                self.edit(|e, t| e.insert(t, s, false))
            }
            Event::Access(crate::access::AccessRequest {
                action: crate::access::AccessAction::SetValue(value),
                part: None,
            }) => {
                // As a paste would: a one-line field keeps one line.
                let value = if self.look.multiline {
                    value.clone()
                } else {
                    value.replace(['\n', '\r'], " ")
                };
                self.edit(|e, t| {
                    e.select_all(t);
                    e.insert(t, &value, false)
                })
            }
            Event::ImePreedit { text, cursor } if self.focused.get() => {
                self.preedit = (!text.is_empty()).then(|| (text.clone(), *cursor));
                Outcome::Moved
            }
            Event::KeyPress { key, modifiers } if self.focused.get() => {
                self.key(*key, *modifiers, cx)
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.get().contains(*pos) => {
                let at = self.hit(*pos);
                self.editor
                    .borrow_mut()
                    .move_to(&self.text.get(), at, false);
                self.dragging = true;
                Outcome::Moved
            }
            Event::MouseMove { pos } if self.dragging => {
                let at = self.hit(*pos);
                self.editor.borrow_mut().move_to(&self.text.get(), at, true);
                Outcome::Moved
            }
            Event::MouseRelease { .. } if self.dragging => {
                self.dragging = false;
                Outcome::Moved
            }
            Event::DoubleClick { pos } if self.bounds.get().contains(*pos) => {
                let at = self.hit(*pos);
                self.editor
                    .borrow_mut()
                    .select_word_at(&self.text.get(), at);
                Outcome::Moved
            }
            _ => Outcome::Ignored,
        };
        match outcome {
            Outcome::Ignored => return false,
            Outcome::Edited => {
                if let Some(f) = &self.on_edit {
                    let text = self.text.get().clone();
                    f(&text);
                }
            }
            Outcome::Moved => {}
        }
        // Everything stays inside the field.
        cx.repaint(self.bounds.get());
        true
    }

    /// The source byte under a screen point.
    fn hit(&self, pos: Point) -> usize {
        let o = self.origin();
        self.view.borrow().hit(Point::new(pos.x - o.x, pos.y - o.y))
    }

    /// Run an edit on the text (nothing when read only).
    fn edit(&self, f: impl FnOnce(&mut super::editor::Editor, &mut String) -> bool) -> Outcome {
        if self.read_only {
            return Outcome::Moved;
        }
        let mut changed = false;
        let mut editor = self.editor.borrow_mut();
        // Write only when something changes: an unchanged signal stays quiet.
        let mut text = self.text.get().clone();
        editor.clamp(&text);
        if f(&mut editor, &mut text) {
            changed = true;
            drop(editor);
            self.text.set(text);
        }
        if changed {
            Outcome::Edited
        } else {
            Outcome::Moved
        }
    }

    fn key(&mut self, key: KeyCode, m: Modifiers, cx: &EventCx<'_>) -> Outcome {
        let cmd = m.ctrl || m.logo;
        let shift = m.shift;
        let text = self.text.get().clone();
        let multiline = self.look.multiline;
        let motion = |e: &mut super::editor::Editor, motion| {
            e.clamp(&text);
            e.motion(&text, motion, shift);
            Outcome::Moved
        };
        let mut editor = self.editor.borrow_mut();
        match key {
            KeyCode::Left | KeyCode::Right
                if !cmd && (shift || !editor.has_selection()) && self.view.borrow().is_bidi() =>
            {
                editor.clamp(&text);
                let view = self.view.borrow();
                let right = key == KeyCode::Right;
                let at = editor.cursor;
                let target = view.visual_step(at, right).or_else(|| {
                    let (row, _) = view.locate(at);
                    view.step_off_line(row, right)
                });
                editor.move_to(&text, target.unwrap_or(at), shift);
                Outcome::Moved
            }
            KeyCode::Left => motion(
                &mut editor,
                if cmd { Motion::WordLeft } else { Motion::Left },
            ),
            KeyCode::Right => motion(
                &mut editor,
                if cmd {
                    Motion::WordRight
                } else {
                    Motion::Right
                },
            ),
            KeyCode::Home => motion(
                &mut editor,
                if cmd || !multiline {
                    Motion::Start
                } else {
                    Motion::LineStart
                },
            ),
            KeyCode::End => motion(
                &mut editor,
                if cmd || !multiline {
                    Motion::End
                } else {
                    Motion::LineEnd
                },
            ),
            KeyCode::Up | KeyCode::Down if multiline => {
                editor.clamp(&text);
                let view = self.view.borrow();
                let (row, x) = view.locate(editor.cursor);
                let target = match key {
                    KeyCode::Up if row == 0 => 0,
                    KeyCode::Up => view.hit_in_line(row - 1, x),
                    _ if row + 1 >= view.stops.len() => text.len(),
                    _ => view.hit_in_line(row + 1, x),
                };
                editor.move_to(&text, target, shift);
                Outcome::Moved
            }
            KeyCode::Char('a') if cmd => {
                editor.select_all(&text);
                Outcome::Moved
            }
            KeyCode::Char('c' | 'x') if cmd => {
                if self.look.password || !editor.has_selection() {
                    return Outcome::Moved;
                }
                cx.platform().set_clipboard_text(editor.selected(&text));
                drop(editor);
                if key == KeyCode::Char('x') {
                    return self.edit(|e, t| e.delete_selection(t));
                }
                Outcome::Moved
            }
            KeyCode::Char('v') if cmd => {
                let Some(mut paste) = cx.platform().clipboard_text() else {
                    return Outcome::Moved;
                };
                if !multiline {
                    paste = paste.replace(['\n', '\r'], " ");
                }
                drop(editor);
                self.edit(|e, t| e.insert(t, &paste, false))
            }
            KeyCode::Char('z') if cmd && shift => {
                drop(editor);
                self.edit(|e, t| e.redo(t))
            }
            KeyCode::Char('z') if cmd => {
                drop(editor);
                self.edit(|e, t| e.undo(t))
            }
            KeyCode::Char('y') if cmd => {
                drop(editor);
                self.edit(|e, t| e.redo(t))
            }
            KeyCode::Backspace => {
                drop(editor);
                self.edit(|e, t| e.delete_back(t, cmd))
            }
            KeyCode::Delete => {
                drop(editor);
                self.edit(|e, t| e.delete_forward(t, cmd))
            }
            KeyCode::Enter if multiline && !cmd => {
                drop(editor);
                self.edit(|e, t| e.insert(t, "\n", false))
            }
            KeyCode::Enter => {
                drop(editor);
                if let Some(f) = &self.on_submit {
                    f(&text);
                }
                Outcome::Moved
            }
            _ => Outcome::Ignored,
        }
    }
}
