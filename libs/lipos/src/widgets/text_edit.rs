// SPDX-License-Identifier: MIT OR Apache-2.0
//! TextEdit — a text field: one line or several, with a caret, selection,
//! clipboard, undo and the system input method.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use super::editor::Editor;
use super::text_edit_view::{Look, View};
use crate::canvas::Radii;
use crate::dirty::{DirtyRegion, Measure};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{SubscriptionHandle, WeakSignal};
use crate::text::FontFamily;
use crate::value::Value;
use crate::FocusHandle;

/// Space above and below the text, and left and right of it until the first
/// layout reads the theme's `field_pad_x`.
pub(super) const PADDING: f32 = 4.0;

/// Called with the field's text.
type TextHandler = Box<dyn Fn(&str)>;

/// A text field.
///
/// Focus is owned by `App`: it sends `Focus`/`Blur`, and keys, characters and
/// input-method text reach the field only while it is focused. A click
/// focuses it (through `App`) and moves the caret; a drag selects, a double
/// click selects a word.
///
/// Keys: arrows move by character (`Ctrl`: by word), `Home`/`End` to the line
/// ends (`Ctrl`: the text ends), `Up`/`Down` between lines; `Shift` with any
/// of them selects. `Ctrl+A` selects all, `Ctrl+C`/`X`/`V` copy, cut and
/// paste, `Ctrl+Z` undoes and `Ctrl+Shift+Z` or `Ctrl+Y` redoes. `Ctrl` is
/// also the logo (Command) key. `Enter` submits a single line; in a multiline
/// field it starts a line and `Ctrl+Enter` submits.
///
/// ```
/// use lipos::prelude::*;
///
/// let notes = Signal::new(String::new());
/// let field = TextEdit::new(&notes)
///     .multiline(true)
///     .height(120.0)
///     .placeholder("Notes")
///     .on_edited(|text| println!("{} characters", text.chars().count()));
/// # let _ = field;
/// ```
pub struct TextEdit {
    pub(crate) text: Value<String>,
    pub(crate) placeholder: Value<String>,
    pub(super) on_submit: Option<TextHandler>,
    pub(super) on_edit: Option<TextHandler>,
    pub(super) editor: Rc<RefCell<Editor>>,
    pub(super) view: Rc<RefCell<View>>,
    pub(super) look: Rc<Look>,
    pub(super) read_only: bool,
    width: Length,
    height: Option<Length>,
    pub(super) focused: Cell<bool>,
    pub(super) dragging: bool,
    /// The input method's composition and its cursor.
    pub(super) preedit: Option<(String, Option<(usize, usize)>)>,
    pub(super) focus: Option<FocusHandle>,
    pub(super) bounds: Cell<Rect>,
    /// The caret on screen at the last paint, for the input method.
    caret_area: Cell<Option<Rect>>,
    /// Space left and right of the text: the theme's `field_pad_x`, taken at
    /// layout so events and paint use the laid-out geometry.
    pad_x: Cell<f32>,
}

impl TextEdit {
    /// A one-line field editing `text`, as wide as its parent allows.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            text: text.into(),
            placeholder: Value::constant(String::new()),
            on_submit: None,
            on_edit: None,
            editor: Rc::default(),
            view: Rc::default(),
            look: Rc::default(),
            read_only: false,
            width: Length::Fill,
            height: None,
            focused: Cell::new(false),
            dragging: false,
            preedit: None,
            focus: None,
            bounds: Cell::new(Rect::ZERO),
            caret_area: Cell::new(None),
            pad_x: Cell::new(PADDING),
        }
    }

    fn look(mut self, f: impl FnOnce(&mut Look)) -> Self {
        f(Rc::get_mut(&mut self.look).expect("set while building"));
        self
    }

    /// Hint shown while the field is empty and unfocused.
    pub fn placeholder(mut self, s: impl Into<Value<String>>) -> Self {
        self.placeholder = s.into();
        self
    }

    /// Called with the text on `Enter` (`Ctrl+Enter` when multiline).
    pub fn on_submitted(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Box::new(f));
        self
    }

    /// Called with the new text after every edit the user makes.
    pub fn on_edited(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_edit = Some(Box::new(f));
        self
    }

    /// Several lines: `Enter` starts a line, long lines wrap at words.
    pub fn multiline(self, multiline: bool) -> Self {
        self.look(|l| l.multiline = multiline)
    }

    /// Show `•` for every character; copying and cutting are off.
    pub fn password(self, password: bool) -> Self {
        self.look(|l| l.password = password)
    }

    /// The text can be selected and copied, not changed.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Most characters the user can enter.
    pub fn max_length(self, chars: usize) -> Self {
        self.editor.borrow_mut().max_chars = Some(chars);
        self
    }

    /// Text size in pixels.
    pub fn font_size(self, px: f32) -> Self {
        self.look(|l| l.style.size = Some(px))
    }

    /// Text family: `"ui"`, `"mono"` or a registered font name.
    pub fn font_family(self, family: impl Into<FontFamily>) -> Self {
        let family = family.into();
        self.look(|l| l.style.family = family)
    }

    /// Width of the field (default: fill).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the field (default: its lines); a multiline field scrolls
    /// inside it.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Let `handle.focus()` give this field the keyboard focus.
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// Where the text starts on screen (scroll applied).
    pub(super) fn origin(&self) -> Point {
        let b = self.bounds.get();
        let view = self.view.borrow();
        let top = self.top(b, view.line_height());
        Point::new(
            b.x + self.pad_x.get() - view.scroll.x,
            b.y + top - view.scroll.y,
        )
    }

    /// The space above the text: a single line sits in the middle of a field
    /// taller than it needs (a theme's minimum control height), otherwise
    /// [`PADDING`].
    fn top(&self, b: Rect, line_height: f32) -> f32 {
        if self.look.multiline {
            PADDING
        } else {
            ((b.h - line_height) * 0.5).max(PADDING)
        }
    }

    /// The field's size for `width` pixels across.
    fn size(
        &self,
        text: &str,
        font: &FontContext,
        constraints: Constraints,
        min_height: f32,
        pad_x: f32,
    ) -> Size {
        let w = self.width.resolve(constraints.max.w, 200.0);
        let line = font.fonts().line_height(
            self.look.style.font(font.fonts()),
            self.look.style.size.unwrap_or(font.size_px()),
        );
        let lines = if self.look.multiline {
            View::build(text, None, &self.look, font, inner(w, pad_x))
                .layout
                .lines
                .len()
                .max(1)
        } else {
            1
        };
        let natural = lines as f32 * line + PADDING * 2.0;
        let natural = if self.look.multiline {
            natural
        } else {
            natural.max(min_height)
        };
        let h = self
            .height
            .map_or(natural, |h| h.resolve(constraints.max.h, natural));
        constraints.constrain(Size::new(w, h))
    }
}

/// The text area's width inside a field `w` wide with `pad_x` either side.
pub(super) fn inner(w: f32, pad_x: f32) -> f32 {
    (w - pad_x * 2.0).max(0.0)
}

/// After the text changed: snap the caret onto it, and ask for a layout when
/// a growing multiline field needs another height.
struct Remeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: WeakSignal<String>,
    editor: Rc<RefCell<Editor>>,
    look: Rc<Look>,
    grows: bool,
    lines: Rc<Cell<usize>>,
    width: f32,
    /// The widget's node path when it subscribed.
    path: Option<alloc::vec::Vec<usize>>,
}

impl Measure for Remeasure {
    fn node_path(&self) -> Option<&[usize]> {
        self.path.as_deref()
    }

    fn changed(&self, font: &mut FontContext) -> bool {
        let Some(text) = self.text.upgrade() else {
            return false;
        };
        let text = text.get();
        self.editor.borrow_mut().clamp(&text);
        if !self.grows {
            return false;
        }
        let lines = View::build(&text, None, &self.look, font, self.width)
            .layout
            .lines
            .len();
        lines != self.lines.get()
    }
}

impl Node for TextEdit {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let text = self.text.get().clone();
        self.editor.borrow_mut().clamp(&text);
        let m = cx.theme.metrics();
        self.pad_x.set(m.field_pad_x);
        let size = self.size(
            &text,
            cx.font,
            constraints,
            m.control_min_height,
            m.field_pad_x,
        );
        let view = View::build(
            &text,
            None,
            &self.look,
            cx.font,
            inner(size.w, m.field_pad_x),
        );
        *self.view.borrow_mut() = view;
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.size(
            &self.text.get(),
            cx.font,
            constraints,
            m.control_min_height,
            m.field_pad_x,
        )
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::TextInput);
        node.placeholder.clone_from(&self.placeholder.get());
        node.protected = self.look.password;
        // A password's text never leaves the field.
        node.value = (!node.protected).then(|| self.text.get().clone());
        node.multiline = self.look.multiline;
        node.read_only = self.read_only;
        node.editable = !self.read_only;
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        theme.look().text_field(cx, b, self.focused.get());
        let edge = theme.shape().border_width;
        let area = Rect::new(
            b.x + edge,
            b.y + edge,
            (b.w - edge * 2.0).max(0.0),
            (b.h - edge * 2.0).max(0.0),
        );
        cx.canvas.push_clip(area, Radii::ZERO);
        self.paint_text(cx);
        cx.canvas.pop_clip();
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Field
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.caret_area.get().filter(|_| !self.look.password)
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(FocusHandle::take)
    }

    fn event(&mut self, event: &crate::event::Event, cx: &crate::event::EventCx<'_>) -> bool {
        if let crate::event::Event::MouseMove { pos } = event {
            if self.bounds.get().contains(*pos) {
                cx.set_cursor(crate::platform::CursorIcon::Text);
            }
        }
        self.handle(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds.get();
        let grows = self.look.multiline && self.height.is_none();
        let probe: Rc<dyn Measure> = Rc::new(Remeasure {
            text: self.text.downgrade(),
            editor: self.editor.clone(),
            look: self.look.clone(),
            grows,
            lines: Rc::new(Cell::new(self.view.borrow().layout.lines.len())),
            width: inner(bounds.w, self.pad_x.get()),
            path: region.borrow().subscribing_path(),
        });
        let mark = region.clone();
        let mut handles = alloc::vec![self.text.subscribe(move || {
            mark.borrow_mut().mark_measure(bounds, probe.clone());
        })];
        if let Some(focus) = &self.focus {
            handles.extend(focus.watch(&region));
        }
        handles
    }
}

impl TextEdit {
    /// Placeholder or text, selection, composition and caret.
    fn paint_text(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let text = self.text.get().clone();
        let focused = self.focused.get();
        if text.is_empty() && !focused && self.preedit.is_none() {
            let hint = self.placeholder.get();
            if !hint.is_empty() {
                let run = cx.font.shape(&hint);
                let color = cx.theme.text_secondary();
                let top = self.top(b, run.line_height);
                cx.draw_run(Point::new(b.x + self.pad_x.get(), b.y + top), &run, color);
            }
            self.caret_area.set(None);
            return;
        }
        let editor = self.editor.borrow();
        let cursor = editor.cursor;
        let preedit = self.preedit.as_ref().map(|(p, _)| (p.as_str(), cursor));
        let mut view = View::build(
            &text,
            preedit,
            &self.look,
            cx.font,
            inner(b.w, self.pad_x.get()),
        );
        let caret_at = match &self.preedit {
            // The caret sits in the composition, after its cursor.
            Some((p, c)) => {
                View::build(
                    &text,
                    None,
                    &self.look,
                    cx.font,
                    inner(b.w, self.pad_x.get()),
                )
                .caret(cursor)
                .x + {
                    let end = c.map_or(p.len(), |c| c.1.min(p.len()));
                    let o = cx.font.options(&self.look.style);
                    cx.font
                        .fonts()
                        .shape_spaced(&p[..end], o.font, o.px, o.letter_spacing)
                        .width
                }
            }
            None => view.caret(cursor).x,
        };
        let mut caret = view.caret(cursor);
        caret.x = caret_at;
        view.scroll = self.view.borrow().scroll;
        let room = (inner(b.w, self.pad_x.get()), (b.h - PADDING * 2.0).max(0.0));
        view.reveal(caret, room, self.look.multiline);
        let top = self.top(b, view.line_height());
        let origin = Point::new(
            b.x + self.pad_x.get() - view.scroll.x,
            b.y + top - view.scroll.y,
        );
        let lh = view.line_height();
        if focused && editor.has_selection() {
            let fill = cx.theme.accent().with_alpha(90);
            for (row, x0, x1) in view.spans(editor.selection()) {
                let r = Rect::new(origin.x + x0, origin.y + row as f32 * lh, x1 - x0, lh);
                cx.canvas.fill_rect(r, fill);
            }
        }
        let color = cx.theme.text_primary();
        for (row, line) in view.layout.lines.iter().enumerate() {
            let at = Point::new(origin.x, origin.y + row as f32 * lh);
            cx.draw_run(at, &line.run, color);
        }
        if let Some(range) = &view.preedit {
            // Underline the composition.
            for (row, line) in view.layout.lines.iter().enumerate() {
                let x: Vec<f32> = line
                    .run
                    .glyphs
                    .iter()
                    .filter(|g| range.contains(&(line.range.start + g.cluster as usize)))
                    .map(|g| g.x)
                    .collect();
                if let (Some(&x0), Some(_)) = (x.first(), x.last()) {
                    let y = origin.y + (row as f32 + 1.0) * lh - 1.0;
                    let x1 = origin.x + caret_at.max(x0 + 1.0);
                    cx.canvas
                        .draw_line(Point::new(origin.x + x0, y), Point::new(x1, y), color);
                }
            }
        }
        let screen = caret.offset(origin.x, origin.y);
        if focused {
            cx.canvas.draw_line(
                Point::new(screen.x, screen.y + 1.0),
                Point::new(screen.x, screen.y + screen.h - 2.0),
                color,
            );
        }
        self.caret_area.set(focused.then_some(screen));
        drop(editor);
        *self.view.borrow_mut() = view;
    }
}

#[cfg(test)]
#[path = "text_edit_tests.rs"]
mod tests;
