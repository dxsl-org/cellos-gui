// SPDX-License-Identifier: MIT OR Apache-2.0
//! The desktop's palette preference, ordered by revision.

use lipos::theme::SystemPalette;

use crate::shell_theme::{shell_theme, ShellTheme};

/// The session palette the desktop chose, with a revision so a late or
/// repeated update can never roll it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreferenceState {
    /// The chosen palette.
    pub palette: SystemPalette,
    /// Increases with every accepted change.
    pub revision: u32,
}

impl Default for ThemePreferenceState {
    fn default() -> Self {
        Self {
            palette: SystemPalette::Light, // Default system appearance is Light
            revision: 1,
        }
    }
}

impl ThemePreferenceState {
    /// A preference at `revision`.
    pub const fn new(palette: SystemPalette, revision: u32) -> Self {
        Self { palette, revision }
    }

    /// Apply an incoming theme update if its revision is strictly greater than current.
    /// Returns true if applied, false if rejected as stale or duplicate.
    pub fn apply_update(&mut self, new_palette: SystemPalette, new_revision: u32) -> bool {
        if new_revision > self.revision {
            self.palette = new_palette;
            self.revision = new_revision;
            true
        } else {
            false
        }
    }

    /// Update from a raw u8 mode (e.g. from IPC or config storage).
    /// Malformed or unknown mode falls back to documented default Light.
    pub fn update_from_raw(&mut self, raw_mode: u8, new_revision: u32) -> bool {
        let palette = SystemPalette::from_u8(raw_mode);
        self.apply_update(palette, new_revision)
    }

    /// The shell theme of the active palette.
    pub fn theme(&self) -> &'static dyn ShellTheme {
        shell_theme(self.palette)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_apply_only_with_a_newer_revision() {
        let mut state = ThemePreferenceState::default();
        // Documented default is Light at revision 1
        assert_eq!(state.palette, SystemPalette::Light);
        assert_eq!(state.revision, 1);

        assert!(state.apply_update(SystemPalette::Paper, 2));
        assert_eq!((state.palette, state.revision), (SystemPalette::Paper, 2));
        // Stale, duplicate or older revisions are rejected.
        assert!(!state.apply_update(SystemPalette::Dark, 2));
        assert!(!state.apply_update(SystemPalette::Dark, 1));
        assert_eq!((state.palette, state.revision), (SystemPalette::Paper, 2));
        // A corrupt raw mode falls back to Light.
        assert!(state.update_from_raw(255, 3));
        assert_eq!((state.palette, state.revision), (SystemPalette::Light, 3));
    }
}
