// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shortcuts and their parsing.

use super::{KeyCombo, ShortcutPolicy};
use crate::event::{KeyCode, Modifiers};

#[test]
fn combos_parse_as_menus_write_them() {
    let ctrl_shift_k = KeyCombo::new(KeyCode::Char('k'), Modifiers::new(true, true, false, false));
    assert_eq!(KeyCombo::parse("Ctrl+Shift+K"), Some(ctrl_shift_k));
    assert_eq!(KeyCombo::parse("ctrl + shift + k"), Some(ctrl_shift_k));
    assert_eq!(KeyCombo::parse("F5").map(|c| c.key), Some(KeyCode::F(5)));
    assert_eq!(
        KeyCombo::parse("Ctrl++").map(|c| c.key),
        Some(KeyCode::Char('+'))
    );
    assert_eq!(
        KeyCombo::parse("Alt+Enter").map(|c| c.key),
        Some(KeyCode::Enter)
    );
    assert_eq!(KeyCombo::parse("Hyper+X"), None);
    assert_eq!(KeyCombo::parse("Ctrl+Nope"), None);
    let _ = ShortcutPolicy::Always;
}
