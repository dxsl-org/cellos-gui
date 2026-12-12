// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows: `UISettings` and `AccessibilitySettings` (WinRT), read on a
//! thread of their own when they announce a change and whenever a window
//! asks (focus, theme change). windows-core joins the thread to the COM
//! multithreaded apartment itself.

use std::sync::mpsc::{self, Sender};

use lipos::render::Color;
use windows::core::Ref;
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{AccessibilitySettings, UIColorType, UISettings};

use super::{update, Prefs};

#[derive(Clone)]
pub(super) struct Watch(Sender<()>);

impl Watch {
    pub(super) fn start() -> Self {
        let (requests, received) = mpsc::channel::<()>();
        let events = requests.clone();
        let _ = std::thread::Builder::new()
            .name("lipos-appearance".into())
            .spawn(move || {
                // Kept for the thread's (the process's) life: their change
                // handlers stay registered with them.
                let ui = UISettings::new().ok();
                let accessibility = AccessibilitySettings::new().ok();
                subscribe(ui.as_ref(), accessibility.as_ref(), &events);
                loop {
                    update(|p| read(ui.as_ref(), accessibility.as_ref(), p));
                    if received.recv().is_err() {
                        return;
                    }
                    // Coalesce a burst of notices into one read.
                    while received.try_recv().is_ok() {}
                }
            });
        Self(requests)
    }

    pub(super) fn refresh(&self) {
        let _ = self.0.send(());
    }
}

/// Ask for a read on each change notice. A notice an older Windows lacks
/// (animations: Windows 11) is skipped; focus still re-reads.
fn subscribe(
    ui: Option<&UISettings>,
    accessibility: Option<&AccessibilitySettings>,
    to: &Sender<()>,
) {
    fn ping<S: windows::core::RuntimeType + 'static, A: windows::core::RuntimeType + 'static>(
        to: &Sender<()>,
    ) -> TypedEventHandler<S, A> {
        let to = to.clone();
        TypedEventHandler::new(move |_: Ref<S>, _: Ref<A>| {
            let _ = to.send(());
            Ok(())
        })
    }
    if let Some(ui) = ui {
        let _ = ui.ColorValuesChanged(&ping(to));
        let _ = ui.TextScaleFactorChanged(&ping(to));
        let _ = ui.AnimationsEnabledChanged(&ping(to));
    }
    if let Some(accessibility) = accessibility {
        let _ = accessibility.HighContrastChanged(&ping(to));
    }
}

fn read(ui: Option<&UISettings>, accessibility: Option<&AccessibilitySettings>, p: &mut Prefs) {
    if let Some(ui) = ui {
        // Microsoft's documented test: a light text colour means dark mode.
        if let Ok(text) = ui.GetColorValue(UIColorType::Foreground) {
            p.dark = Some(super::is_light(text.R, text.G, text.B));
        }
        p.accent = ui
            .GetColorValue(UIColorType::Accent)
            .ok()
            .map(|c| Color::rgb(c.R, c.G, c.B));
        if let Ok(on) = ui.AnimationsEnabled() {
            p.reduced_motion = !on;
        }
        if let Ok(scale) = ui.TextScaleFactor() {
            p.text_scale = scale as f32;
        }
    }
    if let Some(on) = accessibility.and_then(|a| a.HighContrast().ok()) {
        p.high_contrast = on;
    }
}
