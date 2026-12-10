// SPDX-License-Identifier: MIT OR Apache-2.0
//! `LayoutCx` — what `Node::measure` and `Node::layout` may read.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::font_context::FontContext;
use crate::theme::Theme;

/// Context for one layout pass.
///
/// Each `LayoutCx` is a new pass: results a container caches while measuring
/// its children (see `FlexBox`) are valid only within the pass that made them,
/// so text or theme changes between passes are always seen.
pub struct LayoutCx<'a> {
    /// Default text font and size.
    pub font: &'a mut FontContext,
    /// Design tokens of the app.
    pub theme: &'a dyn Theme,
    pass: u32,
}

static PASS: AtomicU32 = AtomicU32::new(1);

impl<'a> LayoutCx<'a> {
    /// A new pass with the system theme.
    pub fn new(font: &'a mut FontContext) -> Self {
        Self::with_theme(font, crate::theme::system())
    }

    /// A new pass with `theme`.
    pub fn with_theme(font: &'a mut FontContext, theme: &'a dyn Theme) -> Self {
        Self {
            font,
            theme,
            pass: PASS.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Identifies this pass; never 0, unique until it wraps after 2^32 passes.
    pub(crate) fn pass(&self) -> u32 {
        self.pass
    }
}
