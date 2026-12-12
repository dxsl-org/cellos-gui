// SPDX-License-Identifier: MIT OR Apache-2.0
//! An app-chosen palette that UI code can switch (a dark-mode toggle).

extern crate alloc;
use alloc::rc::Rc;
use core::cell::Cell;

use crate::app_runner::App;
use crate::signal::SubscriptionHandle;
use crate::theme::{SystemPalette, Theme};
use crate::value::Value;

/// The palette an app follows, and whether it changed since the last frame.
#[derive(Default)]
pub(crate) struct PaletteFollow {
    palette: Option<(Value<SystemPalette>, SubscriptionHandle)>,
    changed: Rc<Cell<bool>>,
}

impl PaletteFollow {
    /// The theme to draw with when the app set none of its own.
    pub(crate) fn theme(&self) -> &'static dyn Theme {
        match &self.palette {
            Some((p, _)) => p.get().system_theme(),
            None => crate::theme::system(),
        }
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
}
