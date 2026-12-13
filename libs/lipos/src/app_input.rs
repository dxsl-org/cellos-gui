// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input services of `App`: the platform (clipboard, input method), double
//! and triple clicks, and reporting where text is typed.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};

use super::App;
use crate::event::{Event, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::Platform;

/// Two left presses this close in time make a double click.
const DOUBLE_CLICK_MS: u32 = 500;
/// … and this close in place (pixels, each axis).
const DOUBLE_CLICK_SLOP: f32 = 4.0;

/// The last left press, for double and triple clicks.
#[derive(Default)]
pub(super) struct Clicks {
    last: Option<Point>,
    /// Milliseconds since `last`.
    since: u32,
    /// Presses in the current run (1 to 3).
    count: u8,
}

impl Clicks {
    pub(super) fn advance(&mut self, dt_ms: u32) {
        self.since = self.since.saturating_add(dt_ms);
    }

    /// Record a left press at `pos`; returns its place in a run of presses
    /// close in time and place: 1, 2 (double click) or 3 (triple click; a
    /// fourth press starts a new run).
    fn press(&mut self, pos: Point) -> u8 {
        let near = self.last.is_some_and(|p| {
            self.since <= DOUBLE_CLICK_MS
                && (p.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
                && (p.y - pos.y).abs() <= DOUBLE_CLICK_SLOP
        });
        self.count = if near && self.count < 3 {
            self.count + 1
        } else {
            1
        };
        self.last = Some(pos);
        self.since = 0;
        self.count
    }
}

impl App {
    /// Use `platform` for the clipboard and the input method (an adapter
    /// installs its own; the default keeps an in-app clipboard).
    pub fn set_platform(&mut self, platform: Box<dyn Platform>) {
        self.platform = Rc::from(platform);
        *self.platform_slot.borrow_mut() = Rc::clone(&self.platform);
        self.text_input = None;
        // The new platform hears where the chrome is at the next layout.
        self.chrome = crate::platform::ChromeRegions::default();
        self.layout_dirty = true;
    }

    /// The platform services (clipboard, URLs, window control), for app code
    /// outside a widget's event (a paste button's callback). The handle
    /// follows [`set_platform`](Self::set_platform): one taken before an
    /// adapter installs its platform reaches that platform.
    pub fn platform(&self) -> Rc<dyn Platform> {
        Rc::new(PlatformHandle(Rc::clone(&self.platform_slot)))
    }

    /// After a left press is routed: send `DoubleClick` if it was the second,
    /// `TripleClick` if the third.
    pub(super) fn after_press(&mut self, ev: &Event) {
        if let Event::MousePress {
            pos,
            button: MouseButton::Left,
        } = ev
        {
            match self.clicks.press(*pos) {
                2 => self.dispatch(&Event::DoubleClick { pos: *pos }),
                3 => self.dispatch(&Event::TripleClick { pos: *pos }),
                _ => {}
            }
        }
    }

    /// After a pointer move is routed: show the cursor the widget under the
    /// pointer asked for (`EventCx::set_cursor`), the arrow if none did.
    pub(super) fn after_move(&mut self, ev: &Event) {
        if !matches!(ev, Event::MouseMove { .. }) {
            return;
        }
        let cursor = self
            .dirty_region
            .borrow_mut()
            .take_cursor()
            .unwrap_or_default();
        if cursor != self.cursor {
            self.cursor = cursor;
            self.platform.set_cursor(cursor);
        }
    }

    /// Tell the platform where text is typed when that changed.
    pub(super) fn report_text_input(&mut self) {
        let area = self.focused_text_area();
        if area != self.text_input {
            self.text_input = area;
            let scale = self.scale;
            self.platform
                .set_text_input(area.map(|r| super::app_scale::physical_rect(r, scale)));
        }
    }

    fn focused_text_area(&self) -> Option<Rect> {
        let (layer, path) = self.focused_path()?;
        crate::tree::node_at(layer, path)?.text_input_area()
    }
}

impl App {
    /// Move the focus to a widget whose `FocusHandle` asked for it.
    pub(super) fn serve_focus_requests(&mut self) {
        if !self.dirty_region.borrow_mut().take_focus_request() {
            return;
        }
        let paths: alloc::vec::Vec<_> = self.focus_list().cloned().collect();
        let mut chosen = None;
        for path in paths {
            let asked = self.with_layer_node(&path, |node| node.take_focus_request());
            if asked == Some(true) && chosen.is_none() {
                chosen = Some(path);
            }
        }
        if chosen.is_some() {
            self.move_focus(chosen);
        }
    }
}

#[cfg(test)]
impl App {
    /// The clipboard's text, for tests.
    pub(crate) fn platform_clipboard(&self) -> Option<alloc::string::String> {
        self.platform.clipboard_text()
    }

    /// Where text was last reported typed, for tests.
    pub(crate) fn text_area(&self) -> Option<Rect> {
        self.text_input
    }
}

#[cfg(feature = "std")]
impl App {
    /// A way in from other threads: values sent through the returned
    /// [`Sender`](crate::Sender) reach `receive` on this thread at the next
    /// tick (it may set signals), and wake the adapter's event loop.
    ///
    /// ```
    /// use lipos::prelude::*;
    /// use lipos::render::{BufferTarget, TargetRenderer};
    ///
    /// let status = Signal::new(String::from("working"));
    /// let mut app = App::new(Text::new(&status), Box::new(TargetRenderer::new(BufferTarget::new(100, 20))));
    /// let done = app.channel({
    ///     let status = status.clone();
    ///     move |text: String| status.set(text)
    /// });
    /// std::thread::spawn(move || done.send(String::from("done"))).join().unwrap();
    /// app.tick(&[]);
    /// assert_eq!(*status.get(), "done");
    /// ```
    pub fn channel<T: Send + 'static>(
        &mut self,
        receive: impl Fn(T) + 'static,
    ) -> crate::Sender<T> {
        let (sender, inbox) = crate::channel::pair(receive, &self.waker);
        self.inboxes.push(inbox);
        sender
    }

    /// Run `wake` (from any thread) whenever a value is sent: an adapter
    /// asks its event loop for a tick.
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(alloc::sync::Arc::new(wake));
        }
    }
}

/// [`App::platform`]: whatever platform the app has now.
struct PlatformHandle(Rc<core::cell::RefCell<Rc<dyn Platform>>>);

impl PlatformHandle {
    fn now(&self) -> Rc<dyn Platform> {
        Rc::clone(&self.0.borrow())
    }
}

impl Platform for PlatformHandle {
    fn clipboard_text(&self) -> Option<alloc::string::String> {
        self.now().clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str) {
        self.now().set_clipboard_text(text)
    }
    fn set_text_input(&self, area: Option<Rect>) {
        self.now().set_text_input(area)
    }
    fn set_cursor(&self, cursor: crate::platform::CursorIcon) {
        self.now().set_cursor(cursor)
    }
    fn begin_window_drag(&self) {
        self.now().begin_window_drag()
    }
    fn begin_window_resize(&self, edge: crate::platform::ResizeEdge) {
        self.now().begin_window_resize(edge)
    }
    fn set_window_state(&self, state: crate::platform::WindowState) {
        self.now().set_window_state(state)
    }
    fn window_state(&self) -> crate::platform::WindowState {
        self.now().window_state()
    }
    fn open_url(&self, url: &str) -> bool {
        self.now().open_url(url)
    }
    fn clipboard_image(&self) -> Option<crate::canvas::Bitmap> {
        self.now().clipboard_image()
    }
    fn set_clipboard_image(&self, image: &crate::canvas::Bitmap) {
        self.now().set_clipboard_image(image)
    }
    fn set_chrome_regions(&self, regions: &crate::platform::ChromeRegions) {
        self.now().set_chrome_regions(regions)
    }
}
