// SPDX-License-Identifier: MIT OR Apache-2.0
//! Minimal tick-based app runner for Lipos.
//!
//! # Repaint strategy
//!
//! - `dirty_region`: signal subscriptions and `EventCx::repaint` mark the
//!   area to repaint; nothing else is laid out or painted.
//! - Text signals queue a measure probe (`DirtyRect::mark_measure`); the
//!   runner re-measures that text and lays out only if its size changed.
//! - `layout_dirty`: structural changes (overlays, toasts, theme, font,
//!   `EventCx::relayout`, `mark_dirty()`) trigger layout + Signal
//!   re-subscribe + full repaint.
//!
//! Consuming an event only stops its propagation; it implies no repaint.

#[path = "app_access.rs"]
mod app_access;
#[cfg(feature = "std")]
#[path = "app_channels.rs"]
mod app_channels;
#[path = "app_close.rs"]
mod app_close;
#[path = "app_focus.rs"]
mod app_focus;
#[path = "app_input.rs"]
mod app_input;
#[path = "app_keys.rs"]
mod app_keys;
#[path = "app_motion.rs"]
mod app_motion;
#[path = "app_scale.rs"]
mod app_scale;
#[path = "app_window.rs"]
mod app_window;

extern crate alloc;
use crate::canvas::Radii;
use alloc::{boxed::Box, collections::VecDeque, rc::Rc, vec::Vec};
use core::cell::RefCell;

use crate::dirty::{DirtyRect, DirtyRegion};
use crate::event::{Event, EventCx, KeyCode, Modifiers};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::overlay::{ActionQueue, OverlayAction, OverlayEntry};
use crate::render_ctx::RenderCtx;
use crate::renderer::Renderer;
use crate::theme::Theme;
use app_focus::FocusState;

// ─── Key repeat ──────────────────────────────────────────────────────────────

/// Delay before the first software repeat fires (milliseconds).
const KEY_REPEAT_DELAY_MS: u64 = 500;

/// Interval between subsequent software repeat events (milliseconds).
const KEY_REPEAT_INTERVAL_MS: u64 = 50;

/// Tracks which key is currently held for software key-repeat injection.
///
/// # Hardware vs software repeat
/// The input service already sends `state=Repeated` events for hardware
/// auto-repeat. The platform adapter (Cellos: `lipos_cellos::input`)
/// treats those identically to `Pressed`, so hardware repeat already works without
/// this struct. `KeyRepeatState` provides *software* repeat for platforms that do NOT
/// forward hardware repeat (serial consoles, touch keyboards, synthetic input in tests).
/// When hardware repeat arrives it naturally resets `held_ms` via the Pressed arm, so
/// the two paths do not fight.
struct KeyRepeatState {
    /// The key currently held, or `None` when no key is pressed.
    held_key: Option<KeyCode>,
    /// Modifier state captured at the moment the key was pressed.
    held_mods: Modifiers,
    /// Accumulated milliseconds since the key was first pressed (reset on new press).
    held_ms: u64,
    /// Accumulated milliseconds since the last repeat event fired (reset on each fire).
    since_last_ms: u64,
}

impl KeyRepeatState {
    const fn new() -> Self {
        Self {
            held_key: None,
            held_mods: Modifiers::NONE,
            held_ms: 0,
            since_last_ms: 0,
        }
    }
}

/// Tick-based app runner.
///
/// Call `tick()` or `tick_with_dt()` from the platform's main loop, passing any
/// buffered input events and — for animation — the milliseconds elapsed since
/// the last call.
///
/// ```rust
/// use lipos::prelude::*;
/// use lipos::{BufferTarget, TargetRenderer};
///
/// let count = Signal::new(0i32);
/// let c = count.clone();
/// let root = lipos::column![
///     Text::new(count.map(|n| format!("Count: {n}"))),
///     Button::new("Increment").on_clicked(move || c.update(|n| *n += 1)),
/// ];
///
/// let renderer = TargetRenderer::new(BufferTarget::new(320, 240));
/// let mut app = App::new(root, Box::new(renderer));
/// // A platform calls this once per frame with the input it collected.
/// app.tick(&[]);
/// ```
pub struct App {
    root: Box<dyn Node>,
    renderer: Box<dyn Renderer>,
    /// Physical pixels per logical pixel (`set_scale`).
    scale: f32,
    /// Close requests from UI code (`close_handle`).
    close: crate::close::CloseHandle,
    font_ctx: FontContext,
    dirty_region: DirtyRegion,
    subscriptions: app_scoped::Subscriptions,
    /// Root paths that laid out in place this tick (scroll areas that moved).
    scrolled_paths: Vec<crate::tree::NodePath>,
    /// Chrome regions last given to the platform.
    chrome: crate::platform::ChromeRegions,
    layout_dirty: bool,
    /// How far past its bounds any node paints, from the last layout.
    cull_margin: f32,
    /// App-chosen design tokens; `None` follows the system theme.
    /// Widgets read colors/spacing from `cx.theme`.
    theme: Option<Box<dyn Theme>>,
    /// System theme serial seen at the last layout; a change repaints.
    theme_serial: u32,
    /// The palette the app follows instead of the system's (`follow_palette`).
    pub(crate) palette: crate::app_theme::PaletteFollow,
    /// Software key-repeat state. See `KeyRepeatState` for rationale.
    key_repeat: KeyRepeatState,
    /// The keyboard focus owner (see `app_focus`). Re-checked after every layout.
    focus: FocusState,
    /// Stack of overlay widgets (dialogs, drop-down popups). Rendered and
    /// dispatched on top of `root`; topmost entry wins events first.
    overlays: Vec<OverlayEntry>,
    /// Deferred overlay mutations queued by widgets during `event()`.
    /// Drained once per frame after all input events are processed.
    action_queue: ActionQueue,
    /// Active toast notifications, in chronological order.
    toast_entries: VecDeque<crate::widgets::toast::ToastEntry>,
    /// Clipboard and input method.
    platform: Rc<dyn crate::platform::Platform>,
    /// The platform as `App::platform` handles see it: replaced in place by
    /// `set_platform`, so a handle taken earlier reaches the new one.
    platform_slot: Rc<RefCell<Rc<dyn crate::platform::Platform>>>,
    /// Where text was last reported typed.
    text_input: Option<crate::layout::Rect>,
    /// The last left press, for double clicks.
    clicks: app_input::Clicks,
    /// The mouse cursor last shown.
    cursor: crate::platform::CursorIcon,
    /// Minimised / maximised / restored, as the adapter last reported it.
    window_state: crate::signal::Signal<crate::platform::WindowState>,
    /// The window's keyboard shortcuts.
    shortcuts: crate::shortcuts::Shortcuts,
    /// Closed overlays fading out.
    fading: Vec<app_motion::Fading>,
    /// Focus-ring and access-key visibility from recent input.
    cues: app_keys::InputCues,
    /// The accessibility tree, once an adapter asked for it.
    access: app_access::AccessState,
    /// Receivers of values from other threads, and what wakes the adapter.
    #[cfg(feature = "std")]
    inboxes: Vec<crate::channel::Inbox>,
    #[cfg(feature = "std")]
    waker: crate::channel::Waker,
}

impl App {
    /// Create a new app using bundled Inter at 16px.
    ///
    /// The first tick always renders a full frame.
    pub fn new(root: impl crate::node::IntoNode, renderer: Box<dyn Renderer>) -> Self {
        Self::with_fonts(root, renderer, crate::text::Fonts::new())
    }

    /// [`new`](Self::new) drawing with `fonts`, such as
    /// [`Fonts::with_faces`](crate::text::Fonts::with_faces) for a program that
    /// links only the bundled faces it uses. Text is 16px.
    pub fn with_fonts(
        root: impl crate::node::IntoNode,
        renderer: Box<dyn Renderer>,
        fonts: crate::text::Fonts,
    ) -> Self {
        let dirty_region: DirtyRegion = Rc::new(RefCell::new(DirtyRect::new()));
        let window_state = crate::signal::Signal::new(crate::platform::WindowState::Restored);
        dirty_region
            .borrow_mut()
            .set_window_state(window_state.clone());
        let shortcuts = crate::shortcuts::Shortcuts::default();
        dirty_region.borrow_mut().set_shortcuts(shortcuts.clone());
        Self {
            root: root.into_node(),
            renderer,
            scale: 1.0,
            close: crate::close::CloseHandle::default(),
            font_ctx: {
                let mut ctx = FontContext::from_fonts(fonts);
                ctx.set_text_scale(crate::theme::system_appearance().text_scale);
                ctx
            },
            dirty_region,
            subscriptions: app_scoped::Subscriptions::default(),
            scrolled_paths: Vec::new(),
            chrome: crate::platform::ChromeRegions::default(),
            layout_dirty: true,
            cull_margin: 0.0,
            theme: None,
            theme_serial: crate::theme::system_serial(),
            palette: Default::default(),
            key_repeat: KeyRepeatState::new(),
            focus: FocusState::new(),
            overlays: Vec::new(),
            action_queue: ActionQueue::default(),
            toast_entries: VecDeque::new(),
            platform: Rc::new(crate::platform::LocalPlatform::default()),
            platform_slot: Rc::new(RefCell::new(Rc::new(
                crate::platform::LocalPlatform::default(),
            ))),
            text_input: None,
            clicks: app_input::Clicks::default(),
            cursor: crate::platform::CursorIcon::Default,
            window_state,
            shortcuts,
            fading: Vec::new(),
            cues: app_keys::InputCues::default(),
            access: Default::default(),
            #[cfg(feature = "std")]
            inboxes: Vec::new(),
            #[cfg(feature = "std")]
            waker: alloc::sync::Arc::default(),
        }
    }

    // ── Overlay API ──────────────────────────────────────────────────────────

    /// Whether ticks must keep coming without input: an animation is running
    /// or a toast is counting down. Idle animations do not count.
    pub fn has_timers(&self) -> bool {
        self.next_deadline().is_some()
    }

    /// Milliseconds until something needs a tick: `Some(0)` while an
    /// animation runs (tick every frame), the time to the next timer or toast
    /// change, or `None` when nothing is pending and the app can sleep until
    /// input arrives.
    pub fn next_deadline(&self) -> Option<u32> {
        let toasts = self
            .toast_entries
            .iter()
            .filter(|t| t.config.duration_ms > 0)
            .map(|t| t.config.duration_ms.saturating_sub(t.elapsed_ms));
        let clocks = self.dirty_region.borrow_mut().clocks();
        // A layout asked for after this tick's (a popup following its
        // scrolled anchor) needs the next tick at once.
        let pending =
            (self.layout_dirty || self.dirty_region.borrow().layout_pending()).then_some(0);
        let motion = self.motion_running().then_some(0).or(pending);
        toasts
            .chain(clocks.iter().filter_map(|c| c.next_deadline()))
            .chain(motion)
            .min()
    }

    /// Show `widget` as a modal overlay: it takes every input and the
    /// keyboard focus until it is popped (Escape pops it).
    pub fn push_modal(&mut self, widget: impl crate::node::IntoNode) {
        self.overlays.push(OverlayEntry::modal(widget.into_node()));
        self.layout_dirty = true;
    }

    /// Show `widget` as a popup: input it does not use passes to the tree
    /// below, and a press outside it closes it.
    pub fn push_popup(&mut self, widget: impl crate::node::IntoNode) {
        self.overlays.push(OverlayEntry::popup(widget.into_node()));
        self.layout_dirty = true;
    }

    /// Pop the topmost overlay. No-op when the overlay stack is empty.
    pub fn pop_overlay(&mut self) {
        self.pop_top();
    }

    /// Show a transient toast notification.
    ///
    /// Toasts are rendered above all content and auto-dismiss after
    /// `config.duration_ms` milliseconds (`0` = never auto-dismiss).
    pub fn show_toast(&mut self, config: crate::widgets::toast::ToastConfig) {
        let widget = crate::widgets::toast::Toast::new(&config);
        self.toast_entries
            .push_back(crate::widgets::toast::ToastEntry {
                config,
                elapsed_ms: 0,
                widget,
            });
        self.layout_dirty = true;
    }

    /// Override bundled Inter with a scalable custom TTF used for layout and paint.
    ///
    /// `font_bytes`: raw TTF/OTF data (use `include_bytes!` for embedded fonts).
    /// `size_px`: default text height in pixels.
    /// Returns `self` unchanged when the font bytes are invalid.
    pub fn with_font(mut self, font_bytes: &[u8], size_px: f32) -> Self {
        self.set_font(font_bytes, size_px);
        self
    }

    /// Replace the default font (e.g. after a DPI change); the next tick lays
    /// out and repaints everything. Invalid bytes keep the current font.
    pub fn set_font(&mut self, font_bytes: &[u8], size_px: f32) {
        if self.font_ctx.set_default_font(font_bytes, size_px) {
            self.layout_dirty = true;
        }
    }

    /// The default text size in pixels, as set (the system text scale is
    /// applied on top when drawing).
    pub fn font_size(&self) -> f32 {
        self.font_ctx.base_size_px()
    }

    /// Draw the default font at `size_px` (e.g. after a DPI change); the next
    /// tick lays out and repaints everything. A size outside (0, 128] is
    /// ignored.
    pub fn set_font_size(&mut self, size_px: f32) {
        if self.font_ctx.set_size_px(size_px) {
            self.layout_dirty = true;
        }
    }

    /// Make a font usable by name (`font_family: "name"` in `.lipos`,
    /// [`FontFamily::Named`](crate::text::FontFamily) in Rust); `None` if the
    /// bytes are not a usable TrueType/OpenType font. Register `name-bold`,
    /// `name-italic` and `name-bold-italic` for its other faces.
    pub fn register_font(&mut self, name: &str, font_bytes: &[u8]) -> Option<crate::text::FontId> {
        let id = self.font_ctx.fonts_mut().register(name, font_bytes)?;
        self.layout_dirty = true;
        Some(id)
    }

    /// Draw characters the requested font lacks from `font` (for example a
    /// registered CJK font), after the fallbacks added before it.
    pub fn add_fallback_font(&mut self, font: crate::text::FontId) {
        self.font_ctx.fonts_mut().add_fallback(font);
        self.layout_dirty = true;
    }

    /// Draw with `theme` instead of the system theme. The next frame will
    /// render with the new tokens.
    pub fn set_theme<T: Theme + 'static>(&mut self, theme: T) {
        self.theme = Some(Box::new(theme));
        self.layout_dirty = true;
    }

    /// Return to the system theme (the default), in the design set with
    /// [`set_design`](Self::set_design) if any.
    pub fn follow_system_theme(&mut self) {
        self.theme = None;
        let design = self.palette.design.take();
        self.palette = Default::default();
        self.palette.design = design;
        self.layout_dirty = true;
    }

    /// Process events and render if dirty. Returns `true` if a frame was rendered.
    ///
    /// Equivalent to `tick_with_dt(events, 0)` — animations are not advanced.
    pub fn tick(&mut self, events: &[Event]) -> bool {
        self.tick_with_dt(events, 0)
    }

    /// Process events, advance animations by `dt_ms` milliseconds, and render
    /// if dirty. Returns `true` if a frame was rendered.
    ///
    /// `dt_ms`: milliseconds elapsed since the last call. Pass `0` to skip
    /// animation advancement (useful for initial render or event-only ticks).
    pub fn tick_with_dt(&mut self, events: &[Event], dt_ms: u32) -> bool {
        let focus = self.access.tracks().then(|| self.focus.current.clone());
        let rendered = self.tick_frame(events, dt_ms);
        if rendered || focus.is_some_and(|f| f != self.focus.current) {
            self.access.stale = true;
        }
        rendered
    }

    fn tick_frame(&mut self, events: &[Event], dt_ms: u32) -> bool {
        // Pointer positions arrive in physical pixels; widgets work in logical ones.
        let logical: Vec<Event>;
        let events = if self.scale == 1.0 {
            events
        } else {
            logical = events
                .iter()
                .map(|e| app_scale::logical_event(e, self.scale))
                .collect();
            &logical[..]
        };
        // ── Follow the system appearance ──────────────────────────────────────
        let serial = crate::theme::system_serial();
        if serial != self.theme_serial {
            self.theme_serial = serial;
            if self.theme.is_none() {
                self.layout_dirty = true;
            }
            // The text size preference applies to every app, themed or not.
            let scale = crate::theme::system_appearance().text_scale;
            if self.font_ctx.set_text_scale(scale) {
                self.layout_dirty = true;
            }
        }
        self.clicks.advance(dt_ms);
        #[cfg(feature = "std")]
        for inbox in &mut self.inboxes {
            inbox();
        }
        // ── Advance timers and animations in the tree ─────────────────────────
        if dt_ms > 0 {
            self.advance_motion(dt_ms);
            // Taken out first: a timer's handler may change signals.
            let clocks = self.dirty_region.borrow_mut().clocks();
            for clock in clocks {
                clock.advance(dt_ms);
            }
        }

        // ── Drain action queue from previous frame ────────────────────────────
        // Widgets may have pushed actions during the last tick's event pass.
        // Drain before the new event pass so actions are visible immediately.
        self.drain_action_queue();
        // Text changed since the last frame refreshes its metrics before input
        // is hit-tested against them.
        self.remeasure();
        // Focus asked for from code since the last tick takes this tick's keys.
        self.serve_focus_requests();

        // ── Process input events ──────────────────────────────────────────────
        for ev in events {
            self.note_input(ev);
            if let Event::ModifiersChanged(_) = ev {
                continue;
            }
            // Keys and characters go to the focused node only.
            if let Event::KeyPress { key, modifiers } = ev {
                self.key_repeat.held_key = Some(*key);
                self.key_repeat.held_mods = *modifiers;
                self.key_repeat.held_ms = 0;
                self.key_repeat.since_last_ms = 0;
            }
            if let Event::KeyRelease { .. } = ev {
                self.key_repeat.held_key = None;
            }
            if matches!(
                ev,
                Event::KeyPress { .. }
                    | Event::KeyRelease { .. }
                    | Event::Char(_)
                    | Event::ImePreedit { .. }
                    | Event::ImeCommit(_)
            ) {
                self.route_key(ev);
                continue;
            }

            // A press outside the topmost dismissable (non-blocking) overlay closes
            // it *before* the press is routed, so the press reaches what is under
            // it: clicking another dropdown's trigger opens that one instead of
            // its push being undone by a later pop. The popup's own event()
            // ignores outside presses; this is the only place they dismiss it.
            if self.overlays.last().is_some_and(|top| {
                !top.blocking && top.dismiss_outside && {
                    let bounds = top.widget.bounds();
                    match ev {
                        Event::MousePress { pos, .. } | Event::TouchBegin { pos, .. } => {
                            !bounds.contains(*pos)
                        }
                        _ => false,
                    }
                }
            }) {
                self.pop_top();
            }

            // A press focuses what is under it before that widget sees it.
            if let Event::MousePress {
                pos,
                button: crate::event::MouseButton::Left,
            } = ev
            {
                self.focus_at(*pos);
            }

            // Route event: topmost overlay wins, then falls through if non-blocking.
            self.dispatch(ev);
            self.after_press(ev);
            self.after_move(ev);
        }

        // ── Software key-repeat injection ─────────────────────────────────────
        // Only runs when time is advancing (dt_ms > 0) and a key is held.
        // Platforms that send hardware repeat events (a `Repeated` key state)
        // already inject repeats through their adapter, so this path fires only when
        // held_ms crosses the thresholds without hardware-repeat interruption.
        // A tick that delivers the press itself starts the hold: its `dt` is time
        // spent before the press (an idle wait), not time the key was held.
        let pressed_now = events.iter().any(|e| matches!(e, Event::KeyPress { .. }));
        if dt_ms > 0 && !pressed_now {
            if let Some(key) = self.key_repeat.held_key {
                self.key_repeat.held_ms += dt_ms as u64;
                self.key_repeat.since_last_ms += dt_ms as u64;

                if self.key_repeat.held_ms >= KEY_REPEAT_DELAY_MS
                    && self.key_repeat.since_last_ms >= KEY_REPEAT_INTERVAL_MS
                {
                    self.key_repeat.since_last_ms = 0;
                    let repeat_event = Event::KeyPress {
                        key,
                        modifiers: self.key_repeat.held_mods,
                    };
                    self.route_key(&repeat_event);
                }
            }
        }

        // ── Drain action queue (widgets may have queued actions this frame) ────
        self.drain_action_queue();

        // ── Advance toast timers ──────────────────────────────────────────────
        if dt_ms > 0 && !self.toast_entries.is_empty() {
            let prev_len = self.toast_entries.len();
            for entry in &mut self.toast_entries {
                entry.elapsed_ms = entry.elapsed_ms.saturating_add(dt_ms);
            }
            self.toast_entries.retain(|entry| {
                entry.config.duration_ms == 0 || entry.elapsed_ms < entry.config.duration_ms
            });
            if self.toast_entries.len() != prev_len {
                self.layout_dirty = true;
            }
        }

        // After the events: a dark-mode switch or design picker flipped this
        // frame repaints in this frame, not at the next event.
        if self.palette.take_changed() && self.theme.is_none() {
            self.layout_dirty = true;
        }
        self.layout_dirty |= self.dirty_region.borrow_mut().take_layout_dirty();
        if self.layout_dirty {
            // Layout measures everything anyway.
            drop(self.dirty_region.borrow_mut().take_measures());
        } else {
            self.remeasure();
        }
        // ── Path A: structural change → full layout + re-subscribe ────────────
        if self.layout_dirty {
            self.layout_dirty = false;
            let (w, h) = self.logical_size();
            let screen = Constraints::root(Size::new(w, h));

            // Layout root widget.
            let system_theme = self.palette.theme();
            let theme: &dyn Theme = match &self.theme {
                Some(theme) => &**theme,
                None => &system_theme,
            };
            let mut lcx = crate::layout::LayoutCx::with_theme(&mut self.font_ctx, theme);
            self.root.layout(screen, &mut lcx);

            // Layout all overlay widgets (they need fresh screen constraints).
            for entry in &mut self.overlays {
                entry.widget.layout(screen, &mut lcx);
            }

            // Layout toast widgets.
            for entry in &mut self.toast_entries {
                entry.widget.layout(screen, &mut lcx);
            }

            self.refresh_focus();
            self.resubscribe();
            self.dirty_region.borrow_mut().take_layout_in_place();
            self.cull_margin = self.overflow();
            self.dirty_region.borrow_mut().mark_all(w, h);
        } else if self.dirty_region.borrow_mut().take_layout_in_place() {
            // ── Path A': nodes moved content inside themselves (scrolling) ──
            // Only they lay out again; their own repaint requests are the damage.
            let system_theme = self.palette.theme();
            let theme: &dyn Theme = match &self.theme {
                Some(theme) => &**theme,
                None => &system_theme,
            };
            let mut lcx = crate::layout::LayoutCx::with_theme(&mut self.font_ctx, theme);
            let mut moved = Vec::new();
            crate::tree::layout_in_place(&mut *self.root, &mut lcx, &mut Vec::new(), &mut moved);
            let mut overlay_moved = Vec::new();
            for entry in &mut self.overlays {
                crate::tree::layout_in_place(
                    &mut *entry.widget,
                    &mut lcx,
                    &mut Vec::new(),
                    &mut overlay_moved,
                );
            }
            let ring = self
                .focus
                .current_bounds()
                .filter(|_| self.focused_draws_ring());
            // Only what moved subscribes again and refreshes its tab stops.
            if overlay_moved.is_empty() {
                for path in &moved {
                    self.refresh_focus_under(path);
                    self.resubscribe_under(path);
                }
            } else {
                self.refresh_focus();
                self.resubscribe();
            }
            self.repaint_focus(ring);
            self.scrolled_paths = moved;
        }

        self.serve_focus_requests();
        self.follow_focused_bounds();
        self.report_text_input();
        // Content drawn farther out than at the last layout (a transform).
        self.cull_margin = self
            .cull_margin
            .max(self.dirty_region.borrow_mut().take_overflow());

        // ── Path B: render accumulated dirty region ───────────────────────────
        // Scrolled content: move what is drawn, repaint the uncovered strip.
        let scrolls = self.dirty_region.borrow_mut().take_scrolls();
        for (rect, dy) in scrolls {
            self.blit_or_repaint(rect, dy);
        }
        self.scrolled_paths.clear();
        // Each disjoint damaged rectangle is painted (and presented) apart.
        let rects = self.dirty_region.borrow_mut().take_rects();
        if rects.is_empty() {
            return false;
        }

        // Snapshot focus bounds before the borrow split — Option<Rect> is Copy.
        let focused = self
            .focused_path()
            .and_then(|(layer, path)| crate::tree::node_at(layer, path));
        let focus_bounds = self
            .focus
            .current_bounds()
            .filter(|_| focused.is_none_or(|n| n.draws_focus_ring()))
            // Only after keyboard use (focus-visible), not after a click.
            .filter(|_| self.cues.focus_visible)
            .map(|b| {
                let kind = focused.map_or(crate::theme::ControlKind::Other, |n| n.control_kind());
                (b, kind)
            });

        // Split borrows: renderer, font_ctx, theme, root, overlays, and
        // toast_entries are all disjoint struct fields.
        let motion_ms = self.transition_ms();
        let renderer = &mut self.renderer;
        let font_ctx = &mut self.font_ctx;
        let system_theme = self.palette.theme();
        let theme: &dyn Theme = match &self.theme {
            Some(theme) => &**theme,
            None => &system_theme,
        };
        let root = &self.root;
        let overlays = &self.overlays;
        let fading = &self.fading;
        let toast_entries = &self.toast_entries;
        let scale = self.scale;
        let cues = crate::render_ctx::FrameCues {
            cull_margin: self.cull_margin,
            focus_visible: self.cues.focus_visible,
            mnemonics_visible: self.cues.mnemonics_visible,
        };

        // Whole physical pixels: the clip and the culling then cover exactly
        // the pixels the repaint clears (a fractional edge would clear a
        // pixel row whose widget the culling skips).
        let snap = |r: Rect| {
            let (x0, y0) = (libm::floorf(r.x * scale), libm::floorf(r.y * scale));
            let (x1, y1) = (
                libm::ceilf((r.x + r.w) * scale),
                libm::ceilf((r.y + r.h) * scale),
            );
            Rect::new(x0 / scale, y0 / scale, (x1 - x0) / scale, (y1 - y0) / scale)
        };
        for damage in rects.into_iter().map(|r| Some(snap(r))) {
            // Damage is logical; the renderer presents physical pixels.
            let physical = damage.map(|d| app_scale::physical_rect(d, scale));
            renderer.render(physical, &mut |target| {
                let mut scaled;
                let canvas: &mut dyn crate::canvas::Canvas = if scale == 1.0 {
                    target
                } else {
                    scaled = crate::canvas::ScaledCanvas::new(target, scale);
                    &mut scaled
                };
                let surface = crate::layout::Rect::new(
                    0.0,
                    0.0,
                    canvas.width() as f32,
                    canvas.height() as f32,
                );
                let repaint = damage.unwrap_or(surface);
                canvas.push_clip(repaint, Radii::ZERO);
                canvas.fill_rect(repaint, crate::theme::window_fill(theme));
                let mut cx = RenderCtx {
                    canvas,
                    font: font_ctx,
                    theme,
                    frame: cues,
                };
                root.paint(&mut cx);

                // Closed overlays fading out, then the live ones bottom-to-top,
                // each `p` of the way in.
                let gone = fading
                    .iter()
                    .map(|f| (&*f.widget, f.blocking, f.progress()));
                let live = overlays.iter().map(|e| {
                    (
                        &*e.widget,
                        e.blocking,
                        app_motion::progress(e.age_ms, motion_ms),
                    )
                });
                for (widget, blocking, p) in gone.chain(live) {
                    if blocking {
                        // Dim the background with a semi-transparent scrim.
                        let (sw, sh) = (cx.canvas.width() as f32, cx.canvas.height() as f32);
                        cx.canvas.fill_rect(
                            crate::layout::Rect::new(0.0, 0.0, sw, sh),
                            crate::canvas::Color::bgra(0, 0, 0, (160.0 * p) as u8),
                        );
                    }
                    app_motion::paint_at(widget, p, &mut cx);
                }

                // Paint toasts above all overlays.
                for entry in toast_entries.iter() {
                    entry.widget.paint(&mut cx);
                }

                // Post-paint focus ring — drawn on top of all widget content.
                if let Some((b, kind)) = focus_bounds {
                    let theme = cx.theme;
                    theme.look().focus_ring(&mut cx, b, kind);
                }
                cx.canvas.pop_clip();
            });
        }
        true
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    /// Drain the action queue and apply each `OverlayAction` to `self`.
    ///
    /// Called twice per frame: once before event processing (to apply actions
    /// from the previous frame) and once after (to apply actions queued this
    /// frame). The double drain ensures single-frame round-trip latency.
    fn drain_action_queue(&mut self) {
        // Collect into a local vec to release the borrow on action_queue before
        // mutating `self.overlays` / `self.toast_entries`.
        let mut actions: Vec<OverlayAction> = self.action_queue.borrow_mut().drain(..).collect();
        // Popups opened or closed through their handles, in or out of events.
        actions.extend(self.dirty_region.borrow_mut().take_overlay_actions());
        for action in actions {
            match action {
                OverlayAction::Push(entry) => {
                    self.overlays.push(entry);
                    self.layout_dirty = true;
                }
                OverlayAction::Pop => self.pop_top(),
                OverlayAction::Close(id) => {
                    let closed: Vec<_> = self
                        .overlays
                        .extract_if(.., |o| {
                            o.owner.as_ref().is_some_and(|owner| owner.id() == id)
                        })
                        .collect();
                    for entry in closed {
                        self.retire(entry);
                    }
                }
                OverlayAction::ShowToast(config) => {
                    let widget = crate::widgets::toast::Toast::new(&config);
                    self.toast_entries
                        .push_back(crate::widgets::toast::ToastEntry {
                            config,
                            elapsed_ms: 0,
                            widget,
                        });
                    self.layout_dirty = true;
                }
            }
        }
    }

    /// Force a full repaint on the next `tick()` call.
    pub fn mark_dirty(&mut self) {
        self.layout_dirty = true;
    }

    /// Route `ev`: the topmost overlay first; a non-blocking overlay passes
    /// on what it does not consume, a blocking one keeps everything.
    fn dispatch(&mut self, ev: &Event) {
        // A file drag is at one drop target at a time: the others drop their
        // highlight first (and every one after a drop).
        if matches!(ev, Event::FileHover { .. }) {
            self.dispatch_to_tree(&Event::FileHoverCancel);
        }
        self.dispatch_to_tree(ev);
        if matches!(ev, Event::FileDrop { .. }) {
            self.dispatch_to_tree(&Event::FileHoverCancel);
        }
    }

    fn dispatch_to_tree(&mut self, ev: &Event) {
        let platform = Rc::clone(&self.platform);
        let cx = EventCx::new(&self.dirty_region, &self.action_queue).with_platform(&*platform);
        if let Some(top) = self.overlays.last_mut() {
            if top.widget.event(ev, &cx) || top.blocking {
                return;
            }
        }
        self.root.event(ev, &cx);
    }

    /// Repaint the focus ring's old and new place; focus never moves layout.
    fn repaint_focus(&mut self, old: Option<crate::layout::Rect>) {
        let new = self
            .focus
            .current_bounds()
            .filter(|_| self.focused_draws_ring());
        let reach = crate::theme::look::FOCUS_RING_REACH;
        let mut dirty = self.dirty_region.borrow_mut();
        for b in [old, new].into_iter().flatten() {
            dirty.mark(crate::layout::Rect::new(
                b.x - reach,
                b.y - reach,
                b.w + reach * 2.0,
                b.h + reach * 2.0,
            ));
        }
    }

    /// Whether the focused node (if any) has the app draw its focus ring.
    pub(super) fn focused_draws_ring(&self) -> bool {
        self.focused_path()
            .and_then(|(layer, path)| crate::tree::node_at(layer, path))
            .is_none_or(|n| n.draws_focus_ring())
    }

    /// The largest distance any node of the root, the overlays or the toasts
    /// paints past its bounds.
    fn overflow(&self) -> f32 {
        let overlays = self.overlays.iter().map(|e| &*e.widget);
        let toasts = self.toast_entries.iter().map(|e| &e.widget as &dyn Node);
        core::iter::once(&*self.root)
            .chain(overlays)
            .chain(toasts)
            .map(crate::tree::paint_overflow)
            .fold(0.0, f32::max)
    }
}

#[path = "app_scoped.rs"]
mod app_scoped;

#[cfg(test)]
#[path = "app_scoped_tests.rs"]
mod app_scoped_tests;

#[cfg(test)]
#[path = "app_runner_bench.rs"]
mod bench;

#[cfg(test)]
#[path = "app_runner_bench_markdown.rs"]
mod bench_markdown;

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::App;
    use alloc::{boxed::Box, rc::Rc, vec::Vec};
    use core::cell::Cell;

    use crate::dirty::DirtyRegion;
    use crate::event::{Event, EventCx, KeyCode, Modifiers};
    use crate::layout::{Constraints, Point, Rect, Size};
    use crate::node::Node;
    use crate::render_ctx::RenderCtx;
    use crate::renderer::TargetRenderer;
    use crate::signal::{Signal, SubscriptionHandle};
    use crate::target::BufferTarget;

    struct ProbeStats {
        layouts: Cell<u32>,
        paints: Cell<u32>,
        events: Cell<u32>,
    }

    /// What the probe does with an event.
    #[derive(Clone, Copy)]
    enum Reaction {
        Ignore,
        Consume,
        Repaint,
        Relayout,
    }

    struct ProbeNode {
        signal: Signal<u8>,
        stats: Rc<ProbeStats>,
        bounds: Rect,
        reaction: Reaction,
        focusable: bool,
    }

    impl ProbeNode {
        fn new(signal: Signal<u8>, stats: Rc<ProbeStats>, reaction: Reaction) -> Self {
            Self {
                signal,
                stats,
                bounds: Rect::ZERO,
                reaction,
                focusable: false,
            }
        }
    }

    impl Node for ProbeNode {
        fn layout(
            &mut self,
            constraints: Constraints,
            _cx: &mut crate::layout::LayoutCx<'_>,
        ) -> Size {
            self.stats.layouts.set(self.stats.layouts.get() + 1);
            // A fixed-height row, so probes stack inside a column.
            let size = Size::new(constraints.max.w, constraints.max.h.min(10.0));
            self.bounds = Rect::from_origin_size(constraints.origin, size);
            size
        }

        fn bounds(&self) -> Rect {
            self.bounds
        }

        fn is_focusable(&self) -> bool {
            self.focusable
        }

        fn paint(&self, _cx: &mut RenderCtx<'_>) {
            self.stats.paints.set(self.stats.paints.get() + 1);
        }

        fn event(&mut self, _event: &Event, cx: &EventCx<'_>) -> bool {
            self.stats.events.set(self.stats.events.get() + 1);
            match self.reaction {
                Reaction::Ignore => false,
                Reaction::Consume => true,
                Reaction::Repaint => {
                    cx.repaint(self.bounds);
                    true
                }
                Reaction::Relayout => {
                    cx.relayout();
                    true
                }
            }
        }

        fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
            let bounds = self.bounds;
            alloc::vec![self
                .signal
                .subscribe(move || region.borrow_mut().mark(bounds))]
        }
    }

    fn stats() -> Rc<ProbeStats> {
        Rc::new(ProbeStats {
            layouts: Cell::new(0),
            paints: Cell::new(0),
            events: Cell::new(0),
        })
    }

    fn app_with_probe(signal: Signal<u8>, stats: Rc<ProbeStats>, reaction: Reaction) -> App {
        App::new(
            ProbeNode::new(signal, stats, reaction),
            Box::new(TargetRenderer::new(BufferTarget::new(32, 24))),
        )
    }

    #[test]
    fn a_press_on_another_dropdown_opens_it_instead_of_reselecting_the_first() {
        use crate::{widgets::Dropdown, IntoNode};
        use alloc::string::String;
        let items = || alloc::vec![String::from("one"), String::from("two")];
        let (a, b) = (
            Signal::new(String::from("one")),
            Signal::new(String::from("one")),
        );
        let root = crate::row![
            Dropdown::new(a.clone(), items()),
            Dropdown::new(b.clone(), items())
        ];
        let mut app = App::new(
            root.into_node(),
            Box::new(TargetRenderer::new(BufferTarget::new(500, 300))),
        );
        let click = |app: &mut App, x: f32, y: f32| {
            let pos = Point::new(x, y);
            let button = crate::event::MouseButton::Left;
            app.tick(&[
                Event::MousePress { pos, button },
                Event::MouseRelease { pos, button },
            ]);
            app.tick(&[]);
        };
        app.tick(&[]);
        click(&mut app, 10.0, 10.0); // open A
        click(&mut app, 210.0, 10.0); // B's trigger: closes A, opens B
        click(&mut app, 250.0, 89.0); // B's second row
        assert_eq!(&*b.get(), "two");
        assert_eq!(&*a.get(), "one");
    }

    #[test]
    fn a_press_after_an_idle_wait_is_not_repeated_in_the_same_tick() {
        let stats = stats();
        let mut probe = ProbeNode::new(Signal::new(0), stats.clone(), Reaction::Consume);
        probe.focusable = true;
        let mut app = App::new(
            probe,
            Box::new(TargetRenderer::new(BufferTarget::new(32, 24))),
        );
        app.tick(&[]);
        let tab = KeyCode::Tab;
        app.tick(&[
            Event::KeyPress {
                key: tab,
                modifiers: Modifiers::default(),
            },
            Event::KeyRelease { key: tab },
        ]);
        let focused = stats.events.get(); // Focus, then the Tab release
        let press = Event::KeyPress {
            key: KeyCode::Backspace,
            modifiers: Modifiers::default(),
        };
        app.tick_with_dt(&[press], 900);
        assert_eq!(
            stats.events.get(),
            focused + 1,
            "the press alone, no software repeat"
        );
        // Still held 600 ms later: past the repeat delay, so one repeat fires.
        app.tick_with_dt(&[], 600);
        assert_eq!(stats.events.get(), focused + 2);
    }

    #[test]
    fn initial_tick_renders_once_and_idle_tick_skips_work() {
        let signal = Signal::new(0);
        let stats = stats();
        let mut app = app_with_probe(signal, Rc::clone(&stats), Reaction::Ignore);

        assert!(app.tick(&[]));
        assert_eq!(stats.layouts.get(), 1);
        assert_eq!(stats.paints.get(), 1);

        assert!(!app.tick(&[]));
        assert_eq!(stats.layouts.get(), 1);
        assert_eq!(stats.paints.get(), 1);
    }

    #[test]
    fn consuming_an_event_requests_no_work_by_itself() {
        let stats = stats();
        let mut app = app_with_probe(Signal::new(0), Rc::clone(&stats), Reaction::Consume);
        app.tick(&[]);

        assert!(!app.tick(&[Event::MouseMove {
            pos: Point::new(1.0, 1.0)
        }]));
        assert_eq!(stats.events.get(), 1);
        assert_eq!(stats.layouts.get(), 1);
        assert_eq!(stats.paints.get(), 1);
    }

    #[test]
    fn event_requests_repaint_or_relayout_exactly_as_asked() {
        let stats = self::stats();
        let mut app = app_with_probe(Signal::new(0), Rc::clone(&stats), Reaction::Repaint);
        app.tick(&[]);
        assert!(app.tick(&[Event::MouseMove {
            pos: Point::new(1.0, 1.0)
        }]));
        assert_eq!((stats.layouts.get(), stats.paints.get()), (1, 2));

        let stats = self::stats();
        let mut app = app_with_probe(Signal::new(0), Rc::clone(&stats), Reaction::Relayout);
        app.tick(&[]);
        assert!(app.tick(&[Event::MouseMove {
            pos: Point::new(1.0, 1.0)
        }]));
        assert_eq!((stats.layouts.get(), stats.paints.get()), (2, 2));
    }

    #[test]
    fn signal_update_repaints_cached_layout_without_relayout() {
        let signal = Signal::new(0);
        let stats = stats();
        let mut app = app_with_probe(signal.clone(), Rc::clone(&stats), Reaction::Ignore);
        app.tick(&[]);

        signal.set(1);

        assert!(app.tick(&[]));
        assert_eq!(stats.layouts.get(), 1);
        assert_eq!(stats.paints.get(), 2);
    }

    #[test]
    fn default_gui_font_relayouts_reactive_proportional_text() {
        let text = Signal::new(alloc::string::String::from("iii"));
        let root = crate::widgets::Text::new(text.clone());
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(200, 60))),
        );
        assert_eq!(app.font_ctx.size_px(), 16.0);
        assert!(app.tick(&[]));
        let initial = app.root.bounds();
        assert_eq!(initial.w, app.font_ctx.measure("iii"));
        assert_eq!(initial.h, app.font_ctx.line_height());
        text.set(alloc::string::String::from("WWW"));
        assert!(app.tick(&[]));
        assert!(app.root.bounds().w > initial.w);
        assert_eq!(app.root.bounds().w, app.font_ctx.measure("WWW"));
        assert!(!app.tick(&[]));
    }

    /// Layout counter around `inner`, plus its cached bounds.
    fn spy<N: Node>(inner: N) -> (super::bench::Spy<N>, Rc<Cell<Rect>>, Rc<Cell<u32>>) {
        let bounds = Rc::new(Cell::new(Rect::ZERO));
        let layouts = Rc::new(Cell::new(0));
        let spy = super::bench::Spy {
            inner,
            bounds: bounds.clone(),
            layouts: layouts.clone(),
        };
        (spy, bounds, layouts)
    }

    #[test]
    fn a_wheel_notch_lays_out_only_the_scrolled_content() {
        let (content, content_bounds, content_layouts) =
            spy(crate::widgets::space::Space::new(100.0, 1000.0));
        let (root, _, root_layouts) = spy(crate::column![crate::widgets::ScrollArea::new(content)]);
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(200, 100))),
        );
        app.tick(&[]);
        let (before, laid) = (content_bounds.get(), content_layouts.get());
        let notch = Event::Scroll {
            delta_x: 0.0,
            pos: Point::new(50.0, 50.0),
            delta_y: -1.0,
            unit: crate::event::ScrollUnit::Lines,
        };
        assert!(app.tick(&[notch]), "the viewport repaints");
        assert_eq!(root_layouts.get(), 1, "no full layout");
        assert_eq!(content_layouts.get(), laid + 1, "only the content moves");
        assert_eq!(content_bounds.get().y, before.y - 30.0);
    }

    #[test]
    fn text_change_of_the_same_size_repaints_without_layout() {
        let text = Signal::new(alloc::string::String::from("Count: 7"));
        let (root, _, layouts) = spy(crate::widgets::Text::new(text.clone()));
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(200, 60))),
        );
        app.tick(&[]);

        text.set(alloc::string::String::from("Count: 7"));
        assert!(app.tick(&[]), "the label repaints");
        assert_eq!(layouts.get(), 1, "same measured size, no layout");

        text.set(alloc::string::String::from("Count: 7777"));
        assert!(app.tick(&[]));
        assert_eq!(layouts.get(), 2, "a wider label lays the tree out");
    }

    #[test]
    fn a_signal_change_paints_only_the_children_it_damaged() {
        let (first, second) = (Signal::new(0u8), Signal::new(0u8));
        let (one, two) = (stats(), stats());
        let column = crate::widgets::FlexBox::column()
            .hug()
            .with_children(alloc::vec![
                Box::new(ProbeNode::new(
                    first.clone(),
                    Rc::clone(&one),
                    Reaction::Ignore
                )) as Box<dyn Node>,
                Box::new(ProbeNode::new(second, Rc::clone(&two), Reaction::Ignore)),
            ]);
        let mut app = App::new(
            column,
            Box::new(TargetRenderer::new(BufferTarget::new(32, 40))),
        );
        app.tick(&[]);

        first.set(1);
        assert!(app.tick(&[]));
        assert_eq!((one.paints.get(), two.paints.get()), (2, 1));
    }

    #[test]
    fn clicking_and_hovering_buttons_never_lays_out() {
        use crate::event::MouseButton;
        use crate::widgets::button::Button;
        let (a, a_bounds, _) = spy(Button::new("A"));
        let (b, b_bounds, _) = spy(Button::new("B"));
        let row = crate::widgets::FlexBox::row()
            .hug()
            .with_children(alloc::vec![Box::new(a) as Box<dyn Node>, Box::new(b),]);
        let (root, _, layouts) = spy(row);
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(200, 60))),
        );
        app.tick(&[]);

        let centre = |r: Rect| Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (pa, pb) = (centre(a_bounds.get()), centre(b_bounds.get()));
        assert!(app.tick(&[Event::MouseMove { pos: pa }]), "hover repaints");
        assert!(app.tick(&[
            Event::MouseMove { pos: pb },
            Event::MousePress {
                pos: pb,
                button: MouseButton::Left
            },
            Event::MouseRelease {
                pos: pb,
                button: MouseButton::Left
            },
        ]));
        assert_eq!(layouts.get(), 1);
    }

    struct CapturedRenderer {
        surface: TargetRenderer<BufferTarget>,
        pixels: Rc<core::cell::RefCell<Vec<u8>>>,
    }

    impl crate::renderer::Renderer for CapturedRenderer {
        fn render(
            &mut self,
            damage: Option<Rect>,
            draw: &mut dyn FnMut(&mut dyn crate::canvas::Canvas),
        ) {
            crate::renderer::Renderer::render(&mut self.surface, damage, draw);
            *self.pixels.borrow_mut() = self.surface.target().pixels().to_vec();
        }

        fn size(&self) -> (u32, u32) {
            (200, 60)
        }
    }

    fn captured_label(
        text: Signal<alloc::string::String>,
    ) -> (App, Rc<core::cell::RefCell<Vec<u8>>>) {
        let pixels = Rc::new(core::cell::RefCell::new(Vec::new()));
        let renderer = CapturedRenderer {
            surface: TargetRenderer::new(BufferTarget::new(200, 60)),
            pixels: pixels.clone(),
        };
        let root = crate::widgets::Text::new(text);
        (App::new(root, Box::new(renderer)), pixels)
    }

    #[test]
    fn retained_antialiased_text_repaint_is_idempotent_and_erases_old_ink() {
        let text = Signal::new(alloc::string::String::from("WWW Việt"));
        let (mut app, pixels) = captured_label(text.clone());
        app.tick(&[]);
        let first = pixels.borrow().clone();
        app.mark_dirty();
        app.tick(&[]);
        assert_eq!(
            *pixels.borrow(),
            first,
            "coverage accumulated on repeated paint"
        );

        // A paint-only dirty region still clears before blending, and leaves
        // unaffected surface bytes untouched.
        app.dirty_region.borrow_mut().mark(app.root.bounds());
        app.tick(&[]);
        assert_eq!(
            *pixels.borrow(),
            first,
            "partial paint accumulated coverage"
        );

        text.set(alloc::string::String::from("i"));
        app.tick(&[]);
        let (mut fresh, expected) = captured_label(Signal::new(alloc::string::String::from("i")));
        fresh.tick(&[]);
        assert_eq!(
            *pixels.borrow(),
            *expected.borrow(),
            "shorter label retained old glyph ink"
        );
    }
}
