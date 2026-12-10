// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colours of the Cellos shell chrome: browser tabs, taskbar, Spotlight and
//! reader mode. They extend `lipos::theme::Theme` for the system palettes;
//! Lipos widgets never use them.

use lipos::render::Color;
use lipos::theme::{DarkTheme, LightTheme, PaperTheme, SystemPalette, Theme};

/// Shell chrome tokens on top of a Lipos theme. The defaults derive from the
/// theme's core tokens; the system palettes override them.
pub trait ShellTheme: Theme {
    /// Background of the active browser tab.
    fn tab_active_bg(&self) -> Color {
        self.surface()
    }

    /// Text and icons of the active browser tab.
    fn tab_active_fg(&self) -> Color {
        self.text_primary()
    }

    /// Background of an inactive browser tab.
    fn tab_inactive_bg(&self) -> Color {
        self.bg()
    }

    /// Text and icons of an inactive browser tab.
    fn tab_inactive_fg(&self) -> Color {
        self.text_secondary()
    }

    /// Line between tabs and the window header.
    fn tab_border(&self) -> Color {
        self.border()
    }

    /// Hover highlight of a tab's close button.
    fn tab_close_hover(&self) -> Color {
        self.button_hovered()
    }

    /// Background of the taskbar.
    fn taskbar_bg(&self) -> Color {
        self.surface()
    }

    /// Text and icons on the taskbar.
    fn taskbar_fg(&self) -> Color {
        self.text_primary()
    }

    /// Line along the taskbar's top edge.
    fn taskbar_border(&self) -> Color {
        self.border()
    }

    /// Background of the Spotlight panel.
    fn spotlight_bg(&self) -> Color {
        self.surface()
    }

    /// Outline of the Spotlight panel.
    fn spotlight_border(&self) -> Color {
        self.accent()
    }

    /// Page background in reader mode.
    fn reader_bg(&self) -> Color {
        self.bg()
    }

    /// Body text in reader mode.
    fn reader_text(&self) -> Color {
        self.text_primary()
    }

    /// Captions and secondary text in reader mode.
    fn reader_subtext(&self) -> Color {
        self.text_secondary()
    }
}

impl ShellTheme for DarkTheme {
    fn tab_active_bg(&self) -> Color {
        Color::rgb(38, 38, 52)
    }
    fn tab_active_fg(&self) -> Color {
        Color::rgb(245, 245, 250)
    }
    fn tab_inactive_bg(&self) -> Color {
        Color::rgb(22, 22, 30)
    }
    fn tab_inactive_fg(&self) -> Color {
        Color::rgb(150, 155, 170)
    }
    fn taskbar_bg(&self) -> Color {
        Color::rgb(22, 22, 30)
    }
    fn taskbar_fg(&self) -> Color {
        Color::rgb(240, 240, 245)
    }
    fn spotlight_bg(&self) -> Color {
        Color::rgb(28, 28, 38)
    }
    fn spotlight_border(&self) -> Color {
        Color::rgb(80, 130, 240)
    }
    fn reader_bg(&self) -> Color {
        Color::rgb(22, 22, 30)
    }
    fn reader_text(&self) -> Color {
        Color::rgb(240, 240, 245)
    }
    fn reader_subtext(&self) -> Color {
        Color::rgb(155, 160, 175)
    }
}

impl ShellTheme for LightTheme {
    fn tab_active_bg(&self) -> Color {
        Color::WHITE
    }
    fn tab_active_fg(&self) -> Color {
        Color::rgb(20, 20, 28)
    }
    fn tab_inactive_bg(&self) -> Color {
        Color::rgb(235, 237, 242)
    }
    fn tab_inactive_fg(&self) -> Color {
        Color::rgb(90, 95, 110)
    }
    fn taskbar_bg(&self) -> Color {
        Color::rgb(240, 242, 246)
    }
    fn taskbar_fg(&self) -> Color {
        Color::rgb(20, 20, 28)
    }
    fn spotlight_bg(&self) -> Color {
        Color::WHITE
    }
    fn spotlight_border(&self) -> Color {
        Color::rgb(35, 90, 215)
    }
    fn reader_bg(&self) -> Color {
        Color::WHITE
    }
    fn reader_text(&self) -> Color {
        Color::rgb(20, 20, 28)
    }
    fn reader_subtext(&self) -> Color {
        Color::rgb(95, 100, 115)
    }
}

impl ShellTheme for PaperTheme {
    fn tab_active_bg(&self) -> Color {
        Color::rgb(250, 248, 243)
    }
    fn tab_active_fg(&self) -> Color {
        Color::rgb(43, 43, 42)
    }
    fn tab_inactive_bg(&self) -> Color {
        Color::rgb(232, 228, 218)
    }
    fn tab_inactive_fg(&self) -> Color {
        Color::rgb(96, 94, 90)
    }
    fn taskbar_bg(&self) -> Color {
        Color::rgb(236, 232, 223)
    }
    fn taskbar_fg(&self) -> Color {
        Color::rgb(43, 43, 42)
    }
    fn spotlight_bg(&self) -> Color {
        Color::rgb(250, 248, 243)
    }
    fn spotlight_border(&self) -> Color {
        Color::rgb(156, 91, 40)
    }
    fn reader_bg(&self) -> Color {
        Color::rgb(246, 243, 235)
    }
    fn reader_text(&self) -> Color {
        Color::rgb(43, 43, 42)
    }
    fn reader_subtext(&self) -> Color {
        Color::rgb(96, 94, 90)
    }
}

/// The shell theme of a system palette.
pub fn shell_theme(palette: SystemPalette) -> &'static dyn ShellTheme {
    match palette {
        SystemPalette::Light => &lipos::theme::LIGHT_THEME,
        SystemPalette::Dark => &lipos::theme::DARK_THEME,
        SystemPalette::Paper => &lipos::theme::PAPER_THEME,
        _ => &lipos::theme::LIGHT_THEME,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// WCAG 2.1 contrast ratio of two sRGB colours.
    fn contrast(a: Color, b: Color) -> f64 {
        let lum = |c: Color| {
            let ch = |v: u8| {
                let s = f64::from(v) / 255.0;
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn shell_text_meets_wcag_aa_on_every_palette() {
        for palette in [
            SystemPalette::Light,
            SystemPalette::Dark,
            SystemPalette::Paper,
        ] {
            let t = shell_theme(palette);
            let pairs = [
                ("reader text", t.reader_text(), t.reader_bg(), 4.5),
                ("reader subtext", t.reader_subtext(), t.reader_bg(), 4.5),
                ("reader link", t.link(), t.reader_bg(), 5.0),
                ("active tab", t.tab_active_fg(), t.tab_active_bg(), 4.5),
                (
                    "inactive tab",
                    t.tab_inactive_fg(),
                    t.tab_inactive_bg(),
                    4.5,
                ),
                ("taskbar", t.taskbar_fg(), t.taskbar_bg(), 4.5),
            ];
            for (what, fg, bg, min) in pairs {
                let ratio = contrast(fg, bg);
                assert!(ratio >= min, "{palette:?} {what}: {ratio:.2} < {min}");
            }
        }
    }
}
