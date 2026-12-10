// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system theme: one palette for every Lipos app in the session.
//!
//! The platform adapter reports the session palette with [`set_system`] (on
//! Cellos: the palette the compositor announces). Runners, `RenderCtx` and the
//! surface components default to [`system`] and repaint when [`serial`]
//! changes. An app that wants its own look passes its theme explicitly
//! (`App::set_theme`) or draws itself.

use core::sync::atomic::{AtomicU32, Ordering};

use super::{SystemPalette, Theme, DARK_THEME, LIGHT_THEME, PAPER_THEME};

/// Palette (low 8 bits) and serial (high 24 bits) in one word, so a reader can
/// never pair a new serial with an old palette (it would never repaint again).
static SYSTEM: AtomicU32 = AtomicU32::new(SystemPalette::Light as u32);

impl SystemPalette {
    /// The shared theme instance for this palette.
    pub fn theme(self) -> &'static dyn Theme {
        match self {
            Self::Light => &LIGHT_THEME,
            Self::Dark => &DARK_THEME,
            Self::Paper => &PAPER_THEME,
        }
    }
}

/// Record the session palette; `serial` must change whenever `palette` does.
/// Only the low 24 bits of `serial` are kept (it wraps).
pub fn set_system(palette: SystemPalette, serial: u32) {
    SYSTEM.store(
        (serial << 8) | u32::from(palette.as_u8()),
        Ordering::Release,
    );
}

/// Palette currently chosen for the session (Light before any report).
pub fn system_palette() -> SystemPalette {
    SystemPalette::from_u8(SYSTEM.load(Ordering::Acquire) as u8)
}

/// Theme for the session palette.
pub fn system() -> &'static dyn Theme {
    system_palette().theme()
}

/// Changes whenever the session palette changes; compare with the value seen
/// at the last paint to know when to repaint.
pub fn serial() -> u32 {
    SYSTEM.load(Ordering::Acquire) >> 8
}
