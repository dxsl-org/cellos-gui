// SPDX-License-Identifier: MIT OR Apache-2.0
use std::cell::RefCell;

use super::*;

const LIGHT: Color = Color::rgb(0xF3, 0xF3, 0xF3);
const DARK: Color = Color::rgb(0x20, 0x20, 0x20);

/// A presenter that takes keys (or refuses them, like the GPU one) and
/// records each it was given.
struct Keys {
    takes: bool,
    set: Vec<Option<[u8; 3]>>,
}

impl Present for Keys {
    fn resize(&mut self, _: u32, _: u32) -> bool {
        false
    }
    fn present(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn present_all(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn set_backdrop_key(&mut self, key: Option<[u8; 3]>) -> bool {
        self.set.push(key);
        self.takes || key.is_none()
    }
}

fn keys(takes: bool) -> Keys {
    Keys {
        takes,
        set: Vec::new(),
    }
}

/// A system that shows materials (or not) and records what it was asked.
#[derive(Default)]
struct System {
    refuses: bool,
    calls: RefCell<Vec<String>>,
}

impl SystemBackdrop for System {
    fn show(&self, material: Backdrop, dark: bool) -> bool {
        self.calls
            .borrow_mut()
            .push(format!("show {material:?} {dark}"));
        !self.refuses
    }
    fn hide(&self) {
        self.calls.borrow_mut().push("hide".into());
    }
    fn keep(&self, dark: bool) {
        self.calls.borrow_mut().push(format!("keep {dark}"));
    }
}

#[test]
fn a_material_goes_live_with_the_fill_as_key_and_tints_by_lightness() {
    let (mut b, sys, mut p) = (WindowBackdrop::default(), System::default(), keys(true));
    assert!(b.sync(&sys, (Backdrop::Mica, DARK), &mut p));
    assert_eq!(p.set, [Some([0x20, 0x20, 0x20])]);
    assert_eq!(*sys.calls.borrow(), ["show Mica true"]);
    // A lighter theme re-keys and re-tints: the whole frame goes out again.
    assert!(b.sync(&sys, (Backdrop::Mica, LIGHT), &mut p));
    assert_eq!(p.set.last(), Some(&Some([0xF3; 3])));
    assert_eq!(sys.calls.borrow().last().unwrap(), "show Mica false");
}

#[test]
fn the_same_theme_again_only_keeps_the_tint_and_reset_applies_it_anew() {
    let (mut b, sys, mut p) = (WindowBackdrop::default(), System::default(), keys(true));
    b.sync(&sys, (Backdrop::Mica, LIGHT), &mut p);
    assert!(!b.sync(&sys, (Backdrop::Mica, LIGHT), &mut p));
    assert_eq!(p.set.len(), 1);
    assert_eq!(sys.calls.borrow().last().unwrap(), "keep false");
    b.reset();
    assert!(b.sync(&sys, (Backdrop::Mica, LIGHT), &mut p));
    assert_eq!(p.set.len(), 2);
}

#[test]
fn leaving_the_material_hides_it_once_and_drops_the_key() {
    let (mut b, sys, mut p) = (WindowBackdrop::default(), System::default(), keys(true));
    b.sync(&sys, (Backdrop::Mica, LIGHT), &mut p);
    assert!(b.sync(&sys, (Backdrop::None, LIGHT), &mut p));
    assert_eq!(p.set.last(), Some(&None));
    assert!(!b.sync(&sys, (Backdrop::None, DARK), &mut p));
    let hides = sys.calls.borrow().iter().filter(|c| *c == "hide").count();
    assert_eq!(hides, 1);
}

#[test]
fn no_frame_goes_out_keyed_when_the_presenter_or_the_system_cannot() {
    // The GPU presenter refuses the key: the system is not even asked.
    let (mut b, sys, mut gpu) = (WindowBackdrop::default(), System::default(), keys(false));
    assert!(!b.sync(&sys, (Backdrop::Mica, LIGHT), &mut gpu));
    assert!(sys.calls.borrow().is_empty());
    assert_eq!(gpu.set.last(), Some(&None));
    // Windows 10 refuses the attribute: the key is dropped before a present.
    let refuses = System {
        refuses: true,
        ..System::default()
    };
    let (mut b, mut cpu) = (WindowBackdrop::default(), keys(true));
    assert!(!b.sync(&refuses, (Backdrop::Acrylic, LIGHT), &mut cpu));
    assert_eq!(cpu.set, [Some([0xF3; 3]), None]);
    assert!(!b.sync(&NoBackdrop, (Backdrop::Vibrancy, DARK), &mut cpu));
    assert_eq!(cpu.set.last(), Some(&None));
}
