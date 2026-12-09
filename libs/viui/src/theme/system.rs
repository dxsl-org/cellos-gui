//! The system theme: one palette for every ViUI app in the session.
//!
//! The platform adapter reports the session palette with [`set_system`] (on
//! Cellos: the palette the compositor announces). Runners, `RenderCtx` and the
//! surface components default to [`system`] and repaint when [`serial`]
//! changes. An app that wants its own look passes its theme explicitly
//! (`ViApp::set_theme`) or draws itself.

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use super::{SystemPalette, ViTheme, DARK_THEME, LIGHT_THEME, PAPER_THEME};

static PALETTE: AtomicU8 = AtomicU8::new(SystemPalette::Light as u8);
static SERIAL: AtomicU32 = AtomicU32::new(0);

impl SystemPalette {
    /// The shared theme instance for this palette.
    pub fn theme(self) -> &'static dyn ViTheme {
        match self {
            Self::Light => &LIGHT_THEME,
            Self::Dark => &DARK_THEME,
            Self::Paper => &PAPER_THEME,
        }
    }
}

/// Record the session palette; `serial` must change whenever `palette` does.
///
/// Single-threaded contract: readers may see the new serial with the old
/// palette for one call at most, which only delays a repaint by one frame.
pub fn set_system(palette: SystemPalette, serial: u32) {
    PALETTE.store(palette.as_u8(), Ordering::Relaxed);
    SERIAL.store(serial, Ordering::Relaxed);
}

/// Palette currently chosen for the session (Light before any report).
pub fn system_palette() -> SystemPalette {
    crate::cellos_bridge::sync_system_theme();
    SystemPalette::from_u8(PALETTE.load(Ordering::Relaxed))
}

/// Theme for the session palette.
pub fn system() -> &'static dyn ViTheme {
    system_palette().theme()
}

/// Changes whenever the session palette changes; compare with the value seen
/// at the last paint to know when to repaint.
pub fn serial() -> u32 {
    crate::cellos_bridge::sync_system_theme();
    SERIAL.load(Ordering::Relaxed)
}
