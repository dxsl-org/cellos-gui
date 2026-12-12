// SPDX-License-Identifier: MIT OR Apache-2.0
//! macOS: the app's effective appearance, the accent colour and the
//! workspace's accessibility options, read through AppKit on the main thread
//! (AppKit requires it): when the first window attaches, when a window gains
//! focus or its theme changes, and when AppKit announces that the system
//! colours or the accessibility display options changed. macOS has no app
//! text size setting.

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use lipos::render::Color;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{sel, ClassType};
use objc2_app_kit::{
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSColor, NSColorSpace,
    NSSystemColorsDidChangeNotification, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSNotification, NSNotificationCenter, NSNotificationName,
    NSObjectProtocol, NSOperationQueue,
};

use super::{update, Prefs};

type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

thread_local! {
    /// The main thread's notification observers, kept for its life: the
    /// centres stop calling them once they are released.
    static OBSERVERS: RefCell<Vec<Observer>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub(super) struct Watch;

impl Watch {
    pub(super) fn start() -> Self {
        if let Some(main) = MainThreadMarker::new() {
            observe(main);
        }
        Self.refresh();
        Self
    }

    /// Reads only on the main thread, where windows are attached and their
    /// events and the observers' calls arrive.
    pub(super) fn refresh(&self) {
        if let Some(main) = MainThreadMarker::new() {
            update(|p| read(main, p));
        }
    }
}

/// Re-read when AppKit announces a change, on the main queue.
fn observe(_main: MainThreadMarker) {
    let workspace_center = NSWorkspace::sharedWorkspace().notificationCenter();
    let default_center = NSNotificationCenter::defaultCenter();
    // SAFETY: AppKit's constant notification names, valid for the process.
    let (colours, accessibility) = unsafe {
        (
            NSSystemColorsDidChangeNotification,
            NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
        )
    };
    let observers = [
        add(&default_center, colours),
        add(&workspace_center, accessibility),
    ];
    OBSERVERS.with_borrow_mut(|kept| kept.extend(observers));
}

fn add(center: &NSNotificationCenter, name: &NSNotificationName) -> Observer {
    let block = RcBlock::new(|_: NonNull<NSNotification>| Watch.refresh());
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: the block takes no references and runs on the main queue,
    // where `refresh` reads AppKit; the returned observer is kept alive.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block)
    }
}

fn read(main: MainThreadMarker, p: &mut Prefs) {
    // Appearances and the accent colour arrived in macOS 10.14; on older
    // systems their selectors do not exist (sending one would abort).
    if NSApplication::class().responds_to(sel!(effectiveAppearance)) {
        // SAFETY: AppKit's constant appearance names, valid for the process.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[light, dark]);
        p.dark = NSApplication::sharedApplication(main)
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names)
            .map(|best| &*best == dark);
    }
    // A class method: ask the metaclass.
    if NSColor::class()
        .metaclass()
        .responds_to(sel!(controlAccentColor))
    {
        p.accent = NSColor::controlAccentColor()
            .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            .and_then(|c| rgb(c.redComponent(), c.greenComponent(), c.blueComponent()));
    }
    let workspace = NSWorkspace::sharedWorkspace();
    p.high_contrast = workspace.accessibilityDisplayShouldIncreaseContrast();
    p.reduced_motion = workspace.accessibilityDisplayShouldReduceMotion();
}

fn rgb(r: f64, g: f64, b: f64) -> Option<Color> {
    let channel = |c: f64| (0.0..=1.0).contains(&c).then(|| (c * 255.0).round() as u8);
    Some(Color::rgb(channel(r)?, channel(g)?, channel(b)?))
}
