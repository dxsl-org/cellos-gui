// SPDX-License-Identifier: MIT OR Apache-2.0
//! The OS's appearance preferences, reported to `lipos::theme`.
//!
//! One record per process (the system appearance is process-wide):
//! - the window's light or dark theme from winit (`ThemeChanged`), always;
//! - with the `system-appearance` feature, the colour scheme, accent colour,
//!   contrast, reduced motion and text size (see `os`): the settings portal
//!   on Linux, UISettings on Windows, AppKit on macOS. Each is read again
//!   whenever a window gains focus or its theme changes, and on the change
//!   notices Linux and Windows send.
//!
//! Each change is reported with `set_system_appearance` under a new serial
//! (from whichever thread noticed it), then every attached window is woken so
//! its app ticks, sees the serial and repaints.

use std::sync::{Arc, Mutex, MutexGuard};

use lipos::render::Color;
use lipos::theme::{set_system_appearance, Contrast, SystemAppearance, SystemPalette};

/// What the OS reports; `None` where it reports nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Prefs {
    /// Dark (`true`) or light from the OS's colour scheme preference.
    pub dark: Option<bool>,
    /// The window's theme from winit, used when `dark` is unknown.
    pub window_dark: Option<bool>,
    pub accent: Option<Color>,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    /// The OS's text size factor (1: unchanged).
    pub text_scale: f32,
}

impl Prefs {
    const NONE: Self = Self {
        dark: None,
        window_dark: None,
        accent: None,
        high_contrast: false,
        reduced_motion: false,
        text_scale: 1.0,
    };
}

/// The Lipos appearance for what the OS reports.
pub(crate) fn to_appearance(p: &Prefs) -> SystemAppearance {
    let palette = if p.dark.or(p.window_dark) == Some(true) {
        SystemPalette::Dark
    } else {
        SystemPalette::Light
    };
    let contrast = if p.high_contrast {
        Contrast::High
    } else {
        Contrast::Normal
    };
    SystemAppearance::DEFAULT
        .with_palette(palette)
        .with_accent(p.accent)
        .with_contrast(contrast)
        .with_reduced_motion(p.reduced_motion)
        .with_text_scale(p.text_scale)
}

/// Whether a text colour is light (so the theme behind it is dark), by
/// Microsoft's documented luminance test.
#[cfg(any(windows, test))]
pub(crate) fn is_light(r: u8, g: u8, b: u8) -> bool {
    5 * u16::from(g) + 2 * u16::from(r) + u16::from(b) > 8 * 128
}

type Waker = Arc<dyn Fn() + Send + Sync>;

struct State {
    prefs: Prefs,
    /// Last reported, to skip reports that change nothing.
    reported: Option<SystemAppearance>,
    serial: u32,
    wakers: Vec<(u64, Waker)>,
    next_id: u64,
    #[cfg(feature = "system-appearance")]
    os: Option<os::Watch>,
}

static STATE: Mutex<State> = Mutex::new(State {
    prefs: Prefs::NONE,
    reported: None,
    serial: 0,
    wakers: Vec::new(),
    next_id: 0,
    #[cfg(feature = "system-appearance")]
    os: None,
});

fn state() -> MutexGuard<'static, State> {
    // A panic while holding it leaves plain data behind: keep going.
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Change the record with `f`; report and wake every window if the
/// appearance changed.
fn update(f: impl FnOnce(&mut Prefs)) {
    let wakers: Vec<Waker> = {
        let mut s = state();
        f(&mut s.prefs);
        let appearance = to_appearance(&s.prefs);
        if s.reported == Some(appearance) {
            return;
        }
        s.reported = Some(appearance);
        s.serial = s.serial.wrapping_add(1);
        set_system_appearance(&appearance, s.serial);
        s.wakers.iter().map(|(_, w)| w.clone()).collect()
    };
    // Outside the lock: a waker may run app code on this thread.
    for wake in wakers {
        wake();
    }
}

/// A window following the system appearance; detaches when dropped.
pub(crate) struct Attachment(u64);

impl Drop for Attachment {
    fn drop(&mut self) {
        state().wakers.retain(|(id, _)| *id != self.0);
    }
}

/// Follow the system appearance in a window whose app `wake` ticks, starting
/// with its winit theme. Call on the main thread (macOS reads its
/// preferences there).
pub(crate) fn attach(wake: Waker, window_dark: Option<bool>) -> Attachment {
    let id = {
        let mut s = state();
        let id = s.next_id;
        s.next_id += 1;
        s.wakers.push((id, wake));
        id
    };
    // Started without the lock: a watcher may report at once, and reports
    // take the lock. Windows are attached on the main thread, one at a time.
    #[cfg(feature = "system-appearance")]
    if state().os.is_none() {
        let watch = os::Watch::start();
        state().os = Some(watch);
    }
    update(|p| p.window_dark = window_dark);
    Attachment(id)
}

/// The window's winit theme changed (the OS's may have too).
pub(crate) fn window_theme(dark: Option<bool>) {
    update(|p| p.window_dark = dark);
    refresh();
}

/// A window gained focus: the user may have changed settings meanwhile.
pub(crate) fn focused() {
    refresh();
}

/// Ask the OS reader to read again, outside the lock (macOS reads and
/// reports on this thread).
fn refresh() {
    #[cfg(feature = "system-appearance")]
    {
        let watch = state().os.clone();
        if let Some(watch) = watch {
            watch.refresh();
        }
    }
}

#[cfg(all(feature = "system-appearance", target_os = "linux"))]
#[path = "system_appearance/linux.rs"]
mod os;

#[cfg(all(feature = "system-appearance", windows))]
#[path = "system_appearance/windows.rs"]
mod os;

#[cfg(all(feature = "system-appearance", target_os = "macos"))]
#[path = "system_appearance/macos.rs"]
mod os;

/// Other systems report nothing beyond the window's theme.
#[cfg(all(
    feature = "system-appearance",
    not(any(target_os = "linux", windows, target_os = "macos"))
))]
mod os {
    #[derive(Clone)]
    pub(super) struct Watch;

    impl Watch {
        pub(super) fn start() -> Self {
            Self
        }

        pub(super) fn refresh(&self) {}
    }
}

#[cfg(test)]
#[path = "system_appearance_tests.rs"]
mod tests;
