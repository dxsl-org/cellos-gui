// SPDX-License-Identifier: MIT OR Apache-2.0
//! TextEdit — single-line text input with cursor and keyboard editing.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::{DirtyRegion, Measure};
use crate::event::{Event, EventCx, KeyCode};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::value::Value;
use lipos_raster::CONTROL_RADIUS;

const PADDING: f32 = 4.0;

/// Callback invoked with the submitted line on Enter.
type SubmitHandler = Box<dyn Fn(&str)>;

/// Single-line text input field.
///
/// Focus is owned by `App`: it sends `Focus`/`Blur`, and keys and
/// characters reach the field only while it is focused. A click focuses it
/// (through `App`) and moves the caret.
///
/// # Cursor
///
/// Cursor position is a byte offset into the UTF-8 string. Navigation
/// (`Left`/`Right`/`Home`/`End`) advances by full Unicode scalar values.
pub struct TextEdit {
    /// Current text content.
    pub(crate) text: Value<String>,
    /// Hint shown when the field is empty and unfocused.
    pub(crate) placeholder: Value<String>,
    on_submit: Option<SubmitHandler>,
    /// Byte offset of the cursor in `text`.
    cursor_pos: Rc<Cell<usize>>,
    /// Mirrors `App`'s focus (`Focus`/`Blur`), for painting.
    focused: Cell<bool>,
    bounds_cache: Cell<Rect>,
    /// Cursor boundaries and their x offsets, for click hit-testing.
    cursor_positions: Rc<RefCell<Vec<(usize, f32)>>>,
    /// Width (natural: 200 px).
    width: Length,
}

impl TextEdit {
    /// Width of the widget (default: Fill).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// The cursor, valid for the current text.
    fn snapped_cursor(&self) -> usize {
        char_floor(&self.text.get(), self.cursor_pos.get())
    }

    /// An empty-placeholder field filling its width, editing `text`, cursor at the start.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            text: text.into(),
            placeholder: Value::constant(String::new()),
            on_submit: None,
            cursor_pos: Rc::new(Cell::new(0)),
            focused: Cell::new(false),
            bounds_cache: Cell::new(Rect::ZERO),
            width: Length::Fill,
            cursor_positions: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Hint shown while the field is empty and unfocused.
    pub fn placeholder(mut self, s: impl Into<Value<String>>) -> Self {
        self.placeholder = s.into();
        self
    }

    /// Callback fired with the current text when the user presses Enter.
    pub fn on_submit(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Box::new(f));
        self
    }

    /// Advance by a base scalar and all its following combining marks.
    fn advance_cursor(text: &str, pos: usize) -> usize {
        text[pos..]
            .char_indices()
            .skip(1)
            .find(|(_, ch)| !lipos_text::typography::is_combining_mark(*ch))
            .map_or(text.len(), |(i, _)| pos + i)
    }

    fn retreat_cursor(text: &str, pos: usize) -> usize {
        text[..pos]
            .char_indices()
            .rev()
            .find(|(_, ch)| !lipos_text::typography::is_combining_mark(*ch))
            .map_or(0, |(i, _)| i)
    }
}

/// Recompute cursor boundaries for `text` and snap the cursor onto one.
fn refresh_caret(
    text: &str,
    font: &mut FontContext,
    positions: &mut Vec<(usize, f32)>,
    cursor: &Cell<usize>,
) {
    font.cursor_positions(text, positions);
    let wanted = cursor.get().min(text.len());
    cursor.set(
        positions
            .iter()
            .rev()
            .find(|p| p.0 <= wanted)
            .map_or(0, |p| p.0),
    );
}

/// Refreshes the caret after the text changed. The field's size never
/// depends on its text, so it never asks for a layout.
struct CaretMeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: WeakSignal<String>,
    positions: Rc<RefCell<Vec<(usize, f32)>>>,
    cursor: Rc<Cell<usize>>,
}

impl Measure for CaretMeasure {
    fn changed(&self, font: &mut FontContext) -> bool {
        if let Some(text) = self.text.upgrade() {
            refresh_caret(
                &text.get(),
                font,
                &mut self.positions.borrow_mut(),
                &self.cursor,
            );
        }
        false
    }
}

impl Node for TextEdit {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        refresh_caret(
            &self.text.get(),
            cx.font,
            &mut self.cursor_positions.borrow_mut(),
            &self.cursor_pos,
        );
        let size = constraints.constrain(Size {
            w: self.width.resolve(constraints.max.w, 200.0),
            h: cx.font.line_height() + PADDING * 2.0,
        });
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds_cache.get();

        let focused = self.focused.get();
        let (bg, border) = if focused {
            (cx.theme.input_focused_bg(), cx.theme.input_focused_border())
        } else {
            (cx.theme.input_bg(), cx.theme.border())
        };
        cx.canvas.fill_round_rect(b, CONTROL_RADIUS, bg);
        cx.canvas.stroke_round_rect(b, CONTROL_RADIUS, border);

        let ty = b.y + (b.h - cx.line_height()) * 0.5;

        // Clip text content to the inner area
        cx.canvas.clip_push(Rect {
            x: b.x + 1.0,
            y: b.y + 1.0,
            w: b.w - 2.0,
            h: b.h - 2.0,
        });

        let text = self.text.get();
        if text.is_empty() && !self.focused.get() {
            // Show placeholder
            let ph = self.placeholder.get();
            if !ph.is_empty() {
                let color = cx.theme.text_secondary();
                cx.draw_text(Point::new(b.x + PADDING, ty.max(b.y)), &ph, color);
            }
        } else {
            // Draw the text content
            let color = cx.theme.text_primary();
            cx.draw_text(Point::new(b.x + PADDING, ty.max(b.y)), &text, color);

            // Draw cursor bar while focused
            if self.focused.get() {
                let cursor_byte = char_floor(&text, self.cursor_pos.get());
                let cursor_x = b.x + PADDING + cx.measure(&text[..cursor_byte]);
                cx.canvas.draw_line(
                    Point::new(cursor_x, b.y + 3.0),
                    Point::new(cursor_x, b.y + b.h - 3.0),
                    color,
                );
            }
        }

        cx.canvas.clip_pop();
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let consumed = match event {
            Event::Focus => {
                self.focused.set(true);
                true
            }
            Event::Blur => {
                self.focused.set(false);
                true
            }

            // Character input — insert at cursor
            // Guarded too: a caller may hand keys to a whole subtree.
            Event::Char(ch) if self.focused.get() => {
                let pos = self.snapped_cursor();
                let byte_len = ch.len_utf8();
                self.text.update(|s| {
                    s.insert(pos, *ch);
                });
                self.cursor_pos.set(pos + byte_len);
                true
            }

            // Structural keys
            Event::KeyPress { key, .. } if self.focused.get() => {
                match key {
                    KeyCode::Backspace => {
                        let pos = self.snapped_cursor();
                        if pos > 0 {
                            // Need a snapshot for retreat calculation before mutating
                            let new_pos = {
                                let text = self.text.get();
                                Self::retreat_cursor(&text, pos)
                            };
                            self.text.update(|s| {
                                s.replace_range(new_pos..pos, "");
                            });
                            self.cursor_pos.set(new_pos);
                        }
                        true
                    }
                    KeyCode::Delete => {
                        let pos = self.snapped_cursor();
                        let len = self.text.get().len();
                        if pos < len {
                            let end = Self::advance_cursor(&self.text.get(), pos);
                            self.text.update(|s| {
                                s.replace_range(pos..end, "");
                            });
                        }
                        true
                    }
                    KeyCode::Left => {
                        let pos = self.snapped_cursor();
                        let new_pos = {
                            let text = self.text.get();
                            Self::retreat_cursor(&text, pos)
                        };
                        self.cursor_pos.set(new_pos);
                        true
                    }
                    KeyCode::Right => {
                        let pos = self.snapped_cursor();
                        let new_pos = {
                            let text = self.text.get();
                            Self::advance_cursor(&text, pos)
                        };
                        self.cursor_pos.set(new_pos);
                        true
                    }
                    KeyCode::Home => {
                        self.cursor_pos.set(0);
                        true
                    }
                    KeyCode::End => {
                        let len = self.text.get().len();
                        self.cursor_pos.set(len);
                        true
                    }
                    KeyCode::Enter => {
                        // Clone text before calling callback to release the Ref
                        let text_snap: String = (*self.text.get()).clone();
                        if let Some(cb) = &self.on_submit {
                            cb(&text_snap);
                        }
                        true
                    }
                    _ => false,
                }
            }

            // The caret follows a click; `App` has already focused the field.
            Event::MousePress { pos, .. } if self.bounds_cache.get().contains(*pos) => {
                self.cursor_pos
                    .set(crate::font_context::FontContext::hit_position(
                        &self.cursor_positions.borrow(),
                        pos.x - self.bounds_cache.get().x - PADDING,
                    ));
                true
            }

            _ => false,
        };
        // Focus, caret and text changes all stay inside the field.
        if consumed {
            cx.repaint(self.bounds_cache.get());
        }
        consumed
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds_cache.get();
        let probe: Rc<dyn Measure> = Rc::new(CaretMeasure {
            text: self.text.downgrade(),
            positions: self.cursor_positions.clone(),
            cursor: self.cursor_pos.clone(),
        });
        let h = self.text.subscribe(move || {
            region.borrow_mut().mark_measure(bounds, probe.clone());
        });
        alloc::vec![h]
    }
}

/// The last char boundary at or before `pos` in `text` (clamped to its end).
/// The cursor can be stale: the text may have been replaced (e.g. cleared by a
/// button) earlier in the same tick.
fn char_floor(text: &str, pos: usize) -> usize {
    let mut pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font_context::FontContext;
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, lines, paint_node, strokes, text_color};

    #[test]
    fn typing_after_the_text_was_replaced_in_the_same_tick_does_not_panic() {
        let text = Signal::new(String::from("héllo"));
        let mut edit = TextEdit::new(text.clone());
        send(&mut edit, &Event::Focus);
        send(
            &mut edit,
            &Event::KeyPress {
                key: KeyCode::End,
                modifiers: Default::default(),
            },
        );
        // A "Clear" button runs earlier in the same event batch.
        text.set(String::new());
        send(&mut edit, &Event::Char('x'));
        assert_eq!(&*text.get(), "x");
        // A cursor left inside a multi-byte char snaps back to its start.
        text.set(String::from("é"));
        edit.cursor_pos.set(1);
        send(
            &mut edit,
            &Event::KeyPress {
                key: KeyCode::Backspace,
                modifiers: Default::default(),
            },
        );
        send(
            &mut edit,
            &Event::KeyPress {
                key: KeyCode::Delete,
                modifiers: Default::default(),
            },
        );
        assert_eq!(&*text.get(), "");
    }

    #[test]
    fn field_text_placeholder_and_focus_use_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut edit = TextEdit::new(Signal::new(String::new())).placeholder("Search");
            let buf = paint_node(&mut edit, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.input_bg());
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(text_color(&buf, "Search"), Some(theme.text_secondary()));

            let mut edit = TextEdit::new(Signal::new(String::from("cellos")));
            send(&mut edit, &Event::Focus);
            let buf = paint_node(&mut edit, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.input_focused_bg());
            assert_eq!(strokes(&buf), [theme.input_focused_border()]);
            assert_eq!(text_color(&buf, "cellos"), Some(theme.text_primary()));
            assert_eq!(lines(&buf), [theme.text_primary()]);
        }
    }

    #[test]
    fn clicking_proportional_text_places_cursor_at_measured_boundary() {
        let text = Signal::new(String::from("Wiii"));
        let mut edit = TextEdit::new(text.clone());
        let mut font = FontContext::default();
        edit.layout(
            Constraints::root(Size::new(200.0, 80.0)),
            &mut crate::layout::LayoutCx::new(&mut font),
        );
        send(&mut edit, &Event::Focus); // `App` focuses before the press
        send(
            &mut edit,
            &Event::MousePress {
                pos: Point::new(PADDING + font.measure("W"), 6.0),
                button: crate::event::MouseButton::Left,
            },
        );
        assert_eq!(edit.cursor_pos.get(), 1);
        send(&mut edit, &Event::Char('x'));
        assert_eq!(&*text.get(), "Wxiii");
    }

    #[test]
    fn vietnamese_navigation_and_deletion_keep_combining_sequence_whole() {
        let text = Signal::new(String::from("e\u{0302}\u{0301}W"));
        let mut edit = TextEdit::new(text.clone());
        edit.focused.set(true);
        edit.cursor_pos.set("e\u{0302}\u{0301}".len());
        send(
            &mut edit,
            &Event::KeyPress {
                key: KeyCode::Backspace,
                modifiers: crate::event::Modifiers::default(),
            },
        );
        assert_eq!(&*text.get(), "W");
        assert_eq!(edit.cursor_pos.get(), 0);
    }
}
