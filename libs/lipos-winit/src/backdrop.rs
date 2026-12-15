// SPDX-License-Identifier: MIT OR Apache-2.0
//! The live window material (Mica, Acrylic) behind a window, kept on the
//! theme's [`Backdrop`] each frame. Lipos still fills the window with the
//! material's solid colour; the presenter makes exactly that colour
//! transparent, and the system draws the material there. Only where both
//! can: the CPU presenter (the GPU surface is opaque) on Windows 11
//! (`backdrop` feature). Everywhere else the solid colour stays.

use lipos::prelude::Color;
use lipos::theme::Backdrop;

use crate::present::Present;

/// The window system's side: draws a material behind one window.
pub(crate) trait SystemBackdrop {
    /// Draw `material`, tinted dark or light; `false` if the system cannot
    /// (the window is then as it was).
    fn show(&self, material: Backdrop, dark: bool) -> bool;
    /// Stop drawing it; the window is opaque and follows the system theme.
    fn hide(&self);
    /// Tint the material shown dark or light again if something (the
    /// toolkit, on a settings change) switched it.
    fn keep(&self, dark: bool);
}

/// What a window's backdrop shows; [`sync`](Self::sync) follows the theme.
#[derive(Default)]
pub(crate) struct WindowBackdrop {
    /// The theme's material and window fill at the last sync; `None` makes
    /// the next one apply them again.
    seen: Option<(Backdrop, Color)>,
    /// The system draws a material now.
    live: bool,
}

impl WindowBackdrop {
    /// The presenter was replaced: the next sync sets it up again.
    pub(crate) fn reset(&mut self) {
        self.seen = None;
    }

    /// Show `wanted` (what [`App::window_backdrop`](lipos::App::window_backdrop)
    /// returns) if `system` and `presenter` can, else the plain fill.
    /// `true` when the whole frame must go out again (its pixels'
    /// transparency changed).
    pub(crate) fn sync(
        &mut self,
        system: &dyn SystemBackdrop,
        wanted: (Backdrop, Color),
        presenter: &mut dyn Present,
    ) -> bool {
        let (material, fill) = wanted;
        if self.seen == Some(wanted) {
            if self.live {
                system.keep(is_dark(fill));
            }
            return false;
        }
        self.seen = Some(wanted);
        let key = key(material, fill);
        let live = key.is_some()
            && presenter.set_backdrop_key(key)
            && system.show(material, is_dark(fill));
        if !live {
            presenter.set_backdrop_key(None);
            if self.live {
                system.hide();
            }
        }
        let changed = live || self.live;
        self.live = live;
        changed
    }
}

/// The colour the presenter makes transparent for `material` (blue, green,
/// red of the window fill), or `None` for no material.
fn key(material: Backdrop, fill: Color) -> Option<[u8; 3]> {
    let [b, g, r, _] = fill.as_bgra_bytes();
    (material != Backdrop::None).then_some([b, g, r])
}

/// Whether the system should tint the material dark under `fill`.
fn is_dark(fill: Color) -> bool {
    let luma =
        0.2126 * f32::from(fill.r()) + 0.7152 * f32::from(fill.g()) + 0.0722 * f32::from(fill.b());
    luma < 127.5
}

/// The system backdrop of `window`.
pub(crate) fn system(window: &winit::window::Window) -> impl SystemBackdrop + '_ {
    #[cfg(all(windows, feature = "backdrop"))]
    return crate::windows_backdrop::Dwm(window);
    #[cfg(not(all(windows, feature = "backdrop")))]
    {
        let _ = window;
        NoBackdrop
    }
}

/// No system material here: the solid fill stays.
#[cfg(any(test, not(all(windows, feature = "backdrop"))))]
struct NoBackdrop;

#[cfg(any(test, not(all(windows, feature = "backdrop"))))]
impl SystemBackdrop for NoBackdrop {
    fn show(&self, _: Backdrop, _: bool) -> bool {
        false
    }
    fn hide(&self) {}
    fn keep(&self, _: bool) {}
}

#[cfg(test)]
#[path = "backdrop_tests.rs"]
mod tests;
