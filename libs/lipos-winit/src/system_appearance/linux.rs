// SPDX-License-Identifier: MIT OR Apache-2.0
//! Linux: the settings portal, on a thread of its own (zbus blocks it). The
//! portal announces every change, so there is nothing to re-read on request.

use super::update;
use crate::portal;
use crate::portal_appearance::{Settings, KEYS};

#[derive(Clone)]
pub(super) struct Watch;

impl Watch {
    pub(super) fn start() -> Self {
        let _ = std::thread::Builder::new()
            .name("lipos-appearance".into())
            .spawn(|| {
                let mut settings = Settings::new();
                portal::watch(&KEYS, |batch| update(|p| settings.apply(batch, p)));
            });
        Self
    }

    pub(super) fn refresh(&self) {}
}
