// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system appearance: one palette, accent, contrast, motion and text size
//! for every Lipos app in the session.
//!
//! The platform adapter reports it with [`set_system_appearance`] (on Cellos:
//! the palette the compositor announces; on the desktop: what `lipos-winit`
//! reads from the OS). Runners, `RenderCtx` and the surface components
//! default to [`system`] and repaint when [`serial`] changes. An app that
//! wants its own look passes its theme explicitly (`App::set_theme`) or
//! draws itself; the motion and text size preferences still apply to it.

use core::sync::atomic::{AtomicU32, Ordering};

use super::appearance::{accent_pair, Contrast, SystemAppearance};
use super::{
    Backdrop, BoxShadow, Color, Design, Elevation, FocusRing, Look, Metrics, Shape, StateLayer,
    SystemPalette, Theme, DARK_THEME, LIGHT_THEME, PAPER_THEME,
};

/// Palette (low 8 bits) and serial (high 24 bits) in one word, so a reader can
/// never pair a new serial with an old palette (it would never repaint again).
/// Written last: a reader that loads it (Acquire) sees the words below as
/// stored with it.
static SYSTEM: AtomicU32 = AtomicU32::new(SystemPalette::Light as u32);
/// Bit 0: high contrast; bit 1: reduced motion; bits 16..32: text scale ×1000.
static FLAGS: AtomicU32 = AtomicU32::new(1000 << 16);
/// The reported accent as opaque BGRA, 0 for none.
static ACCENT: AtomicU32 = AtomicU32::new(0);
/// Per palette (by `SystemPalette::as_u8`): the guarded accent and link
/// colours, 0 when the palette keeps its own.
static GUARDED: [[AtomicU32; 2]; PALETTES.len()] = [
    [AtomicU32::new(0), AtomicU32::new(0)],
    [AtomicU32::new(0), AtomicU32::new(0)],
    [AtomicU32::new(0), AtomicU32::new(0)],
];

const PALETTES: [SystemPalette; 3] = [
    SystemPalette::Light,
    SystemPalette::Dark,
    SystemPalette::Paper,
];
const HIGH_CONTRAST: u32 = 1;
const REDUCED_MOTION: u32 = 2;

impl SystemPalette {
    /// The palette's own theme, without the system's accent or contrast.
    pub fn theme(self) -> &'static dyn Theme {
        match self {
            Self::Light => &LIGHT_THEME,
            Self::Dark => &DARK_THEME,
            Self::Paper => &PAPER_THEME,
        }
    }

    /// The palette's theme with the system accent and contrast applied: what
    /// [`system`] returns when this palette is the session's.
    pub fn system_theme(self) -> &'static dyn Theme {
        &SYSTEM_THEMES[self.as_u8() as usize]
    }

    /// `design`'s theme for this palette with the system accent and contrast
    /// applied.
    pub fn design_theme(self, design: &'static dyn Design) -> SystemTheme {
        SystemTheme {
            palette: self,
            design: Some(design),
        }
    }
}

/// Record the session appearance; `serial` must change whenever any part of
/// it does. Only the low 24 bits of `serial` are kept (it wraps). Callable
/// from any thread.
pub fn set_system_appearance(appearance: &SystemAppearance, serial: u32) {
    let accent = appearance.accent.map_or(0, |c| c.with_alpha(255).0);
    ACCENT.store(accent, Ordering::Relaxed);
    let scale = appearance.with_text_scale(appearance.text_scale).text_scale;
    let mut flags = ((scale * 1000.0 + 0.5) as u32) << 16;
    if appearance.contrast == Contrast::High {
        flags |= HIGH_CONTRAST;
    }
    if appearance.reduced_motion {
        flags |= REDUCED_MOTION;
    }
    FLAGS.store(flags, Ordering::Relaxed);
    for (palette, slots) in PALETTES.iter().zip(&GUARDED) {
        let (a, l) = accent_pair(palette.theme(), appearance).map_or((0, 0), |(a, l)| (a.0, l.0));
        slots[0].store(a, Ordering::Relaxed);
        slots[1].store(l, Ordering::Relaxed);
    }
    SYSTEM.store(
        (serial << 8) | u32::from(appearance.palette.as_u8()),
        Ordering::Release,
    );
}

/// The appearance last recorded ([`SystemAppearance::DEFAULT`] before any).
pub fn system_appearance() -> SystemAppearance {
    let palette = system_palette();
    let flags = FLAGS.load(Ordering::Relaxed);
    let accent = ACCENT.load(Ordering::Relaxed);
    SystemAppearance {
        palette,
        accent: (accent != 0).then_some(Color(accent)),
        contrast: if flags & HIGH_CONTRAST != 0 {
            Contrast::High
        } else {
            Contrast::Normal
        },
        reduced_motion: flags & REDUCED_MOTION != 0,
        text_scale: (flags >> 16) as f32 / 1000.0,
    }
}

/// Palette currently chosen for the session (Light before any report).
pub fn system_palette() -> SystemPalette {
    SystemPalette::from_u8(SYSTEM.load(Ordering::Acquire) as u8)
}

/// Theme for the session: its palette with the system accent and contrast.
pub fn system() -> &'static dyn Theme {
    system_palette().system_theme()
}

/// Changes whenever the session appearance changes; compare with the value
/// seen at the last paint to know when to repaint.
pub fn serial() -> u32 {
    SYSTEM.load(Ordering::Acquire) >> 8
}

/// Whether animations should jump to their end.
pub(crate) fn reduced_motion() -> bool {
    FLAGS.load(Ordering::Relaxed) & REDUCED_MOTION != 0
}

/// A palette's theme (the basic one, or a design's) with the system accent
/// and contrast on top.
#[derive(Clone, Copy)]
pub struct SystemTheme {
    palette: SystemPalette,
    design: Option<&'static dyn Design>,
}

static SYSTEM_THEMES: [SystemTheme; PALETTES.len()] = [
    SystemTheme {
        palette: SystemPalette::Light,
        design: None,
    },
    SystemTheme {
        palette: SystemPalette::Dark,
        design: None,
    },
    SystemTheme {
        palette: SystemPalette::Paper,
        design: None,
    },
];

impl SystemTheme {
    /// `palette`'s theme in `design` (none: the basic themes).
    pub(crate) fn of(palette: SystemPalette, design: Option<&'static dyn Design>) -> Self {
        Self { palette, design }
    }

    fn base(&self) -> &'static dyn Theme {
        match self.design {
            Some(design) => design.theme(self.palette),
            None => self.palette.theme(),
        }
    }

    /// The guarded (accent, link) pair, or `None` to keep the palette's.
    fn accent(&self) -> Option<(Color, Color)> {
        if self.design.is_some_and(|d| !d.follows_system_accent()) {
            return None;
        }
        let slots = &GUARDED[self.palette.as_u8() as usize];
        match slots[0].load(Ordering::Relaxed) {
            0 => None,
            a => Some((Color(a), Color(slots[1].load(Ordering::Relaxed)))),
        }
    }

    fn high_contrast(&self) -> bool {
        FLAGS.load(Ordering::Relaxed) & HIGH_CONTRAST != 0
    }
}

impl Theme for SystemTheme {
    fn bg(&self) -> Color {
        self.base().bg()
    }
    fn surface(&self) -> Color {
        self.base().surface()
    }
    fn border(&self) -> Color {
        if self.high_contrast() {
            self.base().text_secondary()
        } else {
            self.base().border()
        }
    }
    fn text_primary(&self) -> Color {
        self.base().text_primary()
    }
    fn text_secondary(&self) -> Color {
        self.base().text_secondary()
    }
    fn accent(&self) -> Color {
        SystemTheme::accent(self).map_or_else(|| self.base().accent(), |(a, _)| a)
    }
    fn button_normal(&self) -> Color {
        self.base().button_normal()
    }
    fn button_hovered(&self) -> Color {
        self.base().button_hovered()
    }
    fn button_pressed(&self) -> Color {
        self.base().button_pressed()
    }
    fn input_bg(&self) -> Color {
        self.base().input_bg()
    }
    fn input_focused_bg(&self) -> Color {
        self.base().input_focused_bg()
    }
    fn input_focused_border(&self) -> Color {
        SystemTheme::accent(self).map_or_else(|| self.base().input_focused_border(), |(a, _)| a)
    }
    fn padding_sm(&self) -> f32 {
        self.base().padding_sm()
    }
    fn padding_md(&self) -> f32 {
        self.base().padding_md()
    }
    fn padding_lg(&self) -> f32 {
        self.base().padding_lg()
    }
    fn font_size_body(&self) -> u16 {
        self.base().font_size_body()
    }
    fn font_size_heading(&self) -> u16 {
        self.base().font_size_heading()
    }
    fn progress_fill(&self) -> Color {
        SystemTheme::accent(self).map_or_else(|| self.base().progress_fill(), |(a, _)| a)
    }
    fn slider_track(&self) -> Color {
        self.base().slider_track()
    }
    fn list_selected_bg(&self) -> Color {
        SystemTheme::accent(self)
            .map_or_else(|| self.base().list_selected_bg(), |(a, _)| a.with_alpha(60))
    }
    fn list_selected_fg(&self) -> Color {
        self.base().list_selected_fg()
    }
    fn check_color(&self) -> Color {
        SystemTheme::accent(self).map_or_else(|| self.base().check_color(), |(a, _)| a)
    }
    fn divider(&self) -> Color {
        self.base().divider()
    }
    fn shape(&self) -> Shape {
        let shape = self.base().shape();
        if self.high_contrast() {
            shape.with_border_width(shape.border_width.max(2.0))
        } else {
            shape
        }
    }
    fn metrics(&self) -> Metrics {
        self.base().metrics()
    }
    fn state_layer(&self) -> StateLayer {
        self.base().state_layer()
    }
    fn focus_ring(&self) -> FocusRing {
        let mut ring = self.base().focus_ring();
        if let Some((accent, _)) = SystemTheme::accent(self) {
            ring.color = accent;
        }
        if self.high_contrast() {
            ring.width = ring.width.max(3.0);
        }
        ring
    }
    fn elevation(&self, level: Elevation) -> Option<BoxShadow> {
        self.base().elevation(level)
    }
    fn window_backdrop(&self) -> Backdrop {
        self.base().window_backdrop()
    }
    fn look(&self) -> &dyn Look {
        self.base().look()
    }
    fn badge_dirty(&self) -> Color {
        self.base().badge_dirty()
    }
    fn badge_attention(&self) -> Color {
        self.base().badge_attention()
    }
    fn badge_error(&self) -> Color {
        self.base().badge_error()
    }
    fn badge_success(&self) -> Color {
        self.base().badge_success()
    }
    fn link(&self) -> Color {
        SystemTheme::accent(self).map_or_else(|| self.base().link(), |(_, l)| l)
    }
}
