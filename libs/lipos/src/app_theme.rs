// SPDX-License-Identifier: MIT OR Apache-2.0
//! An app-chosen palette and design that UI code can switch (a dark-mode
//! toggle, a design picker).

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

use crate::app_runner::App;
use crate::signal::SubscriptionHandle;
use crate::theme::{Design, SystemPalette, SystemTheme};
use crate::value::Value;

/// The palette and design an app follows, and whether either changed since
/// the last frame.
#[derive(Default)]
pub(crate) struct PaletteFollow {
    palette: Option<(Value<SystemPalette>, SubscriptionHandle)>,
    pub(crate) design: Option<(Value<&'static dyn Design>, SubscriptionHandle)>,
    changed: Rc<Cell<bool>>,
}

impl PaletteFollow {
    /// The theme to draw with when the app set none of its own.
    pub(crate) fn theme(&self) -> SystemTheme {
        let palette = match &self.palette {
            Some((p, _)) => *p.get(),
            None => crate::theme::system_palette(),
        };
        SystemTheme::of(palette, self.design())
    }

    pub(crate) fn design(&self) -> Option<&'static dyn Design> {
        self.design.as_ref().map(|(d, _)| *d.get())
    }

    pub(crate) fn take_changed(&self) -> bool {
        self.changed.replace(false)
    }
}

impl App {
    /// Draw with the theme of `palette` instead of the system palette, and
    /// repaint whenever it changes: give it a signal a settings switch sets
    /// (`dark.map(|d| if *d { SystemPalette::Dark } else { SystemPalette::Light })`).
    /// A theme set with [`set_theme`](Self::set_theme) still wins;
    /// [`follow_system_theme`](Self::follow_system_theme) drops both.
    pub fn follow_palette(&mut self, palette: impl Into<Value<SystemPalette>>) {
        let palette = palette.into();
        let changed = self.palette.changed.clone();
        let handle = palette.subscribe(move || changed.set(true));
        self.palette.palette = Some((palette, handle));
        self.palette.changed.set(true);
    }

    /// Draw in `design`'s look and colours, still following the system (or
    /// [`follow_palette`](Self::follow_palette)) palette, accent and contrast.
    /// A theme set with [`set_theme`](Self::set_theme) still wins.
    pub fn set_design(&mut self, design: &'static dyn Design) {
        self.follow_design(Value::constant(design));
    }

    /// Like [`set_design`](Self::set_design), repainting whenever `design`
    /// changes: give it a signal a design picker sets.
    pub fn follow_design(&mut self, design: impl Into<Value<&'static dyn Design>>) {
        let design = design.into();
        let changed = self.palette.changed.clone();
        let handle = design.subscribe(move || changed.set(true));
        self.palette.design = Some((design, handle));
        self.palette.changed.set(true);
    }

    /// The design the app draws in, if it set one.
    pub fn design(&self) -> Option<&'static dyn Design> {
        self.palette.design()
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::Harness;
    use crate::theme::SystemPalette;

    #[test]
    fn a_followed_palette_switches_the_theme_from_ui_code() {
        let dark = Signal::new(false);
        let mut h = Harness::new(Text::new("Theme"), (80, 30));
        h.app().follow_palette(dark.map(|d| {
            if *d {
                SystemPalette::Dark
            } else {
                SystemPalette::Light
            }
        }));
        let light = h.frame();
        dark.set(true);
        let dimmed = h.frame();
        assert_ne!(
            light, dimmed,
            "setting the signal repaints in the dark theme"
        );
        dark.set(false);
        assert_eq!(h.frame(), light);
    }

    #[test]
    fn a_dark_mode_switch_repaints_in_the_frame_of_its_click() {
        let dark = Signal::new(false);
        let mut h = Harness::new(crate::column![Switch::new(dark.clone())], (120, 60));
        h.app().follow_palette(dark.map(|d| {
            if *d {
                SystemPalette::Dark
            } else {
                SystemPalette::Light
            }
        }));
        h.frame();
        h.click(10.0, 12.0);
        assert!(*dark.get(), "the click flipped the switch");
        // A runner ticks again only on the next event: the click's own frame
        // must already be the dark one.
        assert!(!h.app().tick(&[]), "the window was left half repainted");
    }
}
