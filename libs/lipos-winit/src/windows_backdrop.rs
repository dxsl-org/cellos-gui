// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows 11: the system backdrop (`DWMWA_SYSTEMBACKDROP_TYPE`, build
//! 22621 and later) draws Mica or Acrylic behind a window whose pixels are
//! transparent. DWM reads the alpha of what the CPU presenter copies once
//! the window has an empty blur-behind region (what winit does for
//! `with_transparent`, here switched on and off at run time). Older
//! systems refuse the attribute and keep the solid fill.

use core::ffi::c_void;

use lipos::theme::Backdrop;
use windows::core::BOOL;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmEnableBlurBehindWindow, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMSBT_AUTO,
    DWMSBT_MAINWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DWM_BB_BLURREGION, DWM_BB_ENABLE,
    DWM_BLURBEHIND,
};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::backdrop::SystemBackdrop;

/// DWM's backdrop of one winit window. The material's tint follows the
/// window's dark mode, which is set to the app's lightness while a
/// material shows and given back to the system theme (as winit set it)
/// once it does not.
pub(crate) struct Dwm<'a>(pub(crate) &'a Window);

impl SystemBackdrop for Dwm<'_> {
    /// `false` before Windows 11 22H2 (the attribute is refused) and for a
    /// material DWM lacks (vibrancy).
    fn show(&self, material: Backdrop, dark: bool) -> bool {
        let kind = match material {
            Backdrop::Mica => DWMSBT_MAINWINDOW,
            Backdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
            _ => return false,
        };
        let Some(hwnd) = hwnd(self.0) else {
            return false;
        };
        if set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, kind.0).is_err() {
            return false;
        }
        let _ = set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
        if blur_behind(hwnd, true) {
            return true;
        }
        self.restore(hwnd);
        false
    }

    fn hide(&self) {
        if let Some(hwnd) = hwnd(self.0) {
            blur_behind(hwnd, false);
            self.restore(hwnd);
        }
    }

    /// winit sets the system's dark mode again on every settings change,
    /// without an event: put the app's back (only when it differs, so an
    /// idle frame costs one read).
    fn keep(&self, dark: bool) {
        let Some(hwnd) = hwnd(self.0) else {
            return;
        };
        let mut now = 0i32;
        // SAFETY: winit's live window; the attribute writes one i32.
        let read = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw mut now).cast(),
                size_of::<i32>() as u32,
            )
        };
        if read.is_err() || (now != 0) != dark {
            let _ = set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
        }
    }
}

impl Dwm<'_> {
    /// No material, and the dark mode of the system theme winit follows.
    fn restore(&self, hwnd: HWND) {
        let _ = set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO.0);
        let dark = self.0.theme() == Some(winit::window::Theme::Dark);
        let _ = set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
    }
}

fn hwnd(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

fn set(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: i32) -> windows::core::Result<()> {
    // SAFETY: `hwnd` is winit's live window; the attribute reads one i32.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        )
    }
}

/// An empty blur-behind region: DWM composes the window with the alpha of
/// its pixels (and blurs nothing). `on == false` makes it opaque again.
fn blur_behind(hwnd: HWND, on: bool) -> bool {
    // SAFETY: plain GDI/DWM calls on winit's live window; the region is
    // ours and deleted once DWM has copied it.
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        let bb = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: BOOL::from(on),
            hRgnBlur: region,
            fTransitionOnMaximized: BOOL::from(false),
        };
        let ok = DwmEnableBlurBehindWindow(hwnd, &bb).is_ok();
        let _ = DeleteObject(region.into());
        ok
    }
}
