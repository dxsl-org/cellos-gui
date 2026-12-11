// SPDX-License-Identifier: MIT OR Apache-2.0
//! QrCode — text drawn as a QR code (feature `qr`).

extern crate alloc;
use alloc::{string::String, vec, vec::Vec};
use core::cell::RefCell;

use qrcodegen_no_heap::{QrCode as Encoder, QrCodeEcc, Version};

use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// How much of a damaged code can still be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QrErrorCorrection {
    /// About 7%.
    Low,
    /// About 15%.
    #[default]
    Medium,
    /// About 25%.
    Quartile,
    /// About 30%.
    High,
}

/// A code's side length and dark cells, row by row.
type Modules = (usize, Vec<bool>);

/// The modules of `text`: side length and dark cells row by row; `None`
/// when the text is too long for any QR code.
pub(crate) fn encode(text: &str, ecc: QrErrorCorrection) -> Option<Modules> {
    let ecl = match ecc {
        QrErrorCorrection::Low => QrCodeEcc::Low,
        QrErrorCorrection::Medium => QrCodeEcc::Medium,
        QrErrorCorrection::Quartile => QrCodeEcc::Quartile,
        QrErrorCorrection::High => QrCodeEcc::High,
    };
    let len = Version::MAX.buffer_len();
    let (mut temp, mut out) = (vec![0u8; len], vec![0u8; len]);
    let qr = Encoder::encode_text(
        text,
        &mut temp,
        &mut out,
        ecl,
        Version::MIN,
        Version::MAX,
        None,
        true,
    )
    .ok()?;
    let n = qr.size();
    let cells = (0..n)
        .flat_map(|y| (0..n).map(move |x| (x, y)))
        .map(|(x, y)| qr.get_module(x, y))
        .collect();
    Some((n as usize, cells))
}

/// `data` as a QR code: dark modules on a light square with the standard
/// four-module quiet zone, `cell_size` pixels per module (default 4). Text
/// too long for a QR code draws an empty square.
pub struct QrCode {
    data: Value<String>,
    ecc: QrErrorCorrection,
    cell: f32,
    bounds: Rect,
    /// The last text encoded, and its modules.
    cache: RefCell<Option<(String, Option<Modules>)>>,
}

const QUIET: usize = 4;

impl QrCode {
    /// A QR code of `data`.
    pub fn new(data: impl Into<Value<String>>) -> Self {
        Self {
            data: data.into(),
            ecc: QrErrorCorrection::Medium,
            cell: 4.0,
            bounds: Rect::ZERO,
            cache: RefCell::new(None),
        }
    }

    /// Pixels per module.
    pub fn cell_size(mut self, px: f32) -> Self {
        self.cell = px.max(1.0);
        self
    }

    /// The error correction level (default medium).
    pub fn error_correction(mut self, level: QrErrorCorrection) -> Self {
        self.ecc = level;
        self
    }

    /// The side in modules, quiet zone included.
    fn side(&self) -> usize {
        self.refresh();
        let modules = self
            .cache
            .borrow()
            .as_ref()
            .and_then(|(_, m)| m.as_ref().map(|m| m.0));
        modules.unwrap_or(21) + 2 * QUIET
    }

    fn refresh(&self) {
        let text = self.data.get();
        let stale = !matches!(&*self.cache.borrow(), Some((t, _)) if *t == *text);
        if stale {
            *self.cache.borrow_mut() = Some((text.clone(), encode(&text, self.ecc)));
        }
    }
}

impl Node for QrCode {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let side = self.side() as f32 * self.cell;
        let size = constraints.constrain(Size::new(side, side));
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.refresh();
        let b = self.bounds;
        cx.canvas.fill_rect(b, Color::rgb(255, 255, 255));
        let cache = self.cache.borrow();
        let Some((_, Some((n, cells)))) = &*cache else {
            return;
        };
        let dark = Color::rgb(0, 0, 0);
        for (i, _) in cells.iter().enumerate().filter(|(_, d)| **d) {
            let (x, y) = ((i % n + QUIET) as f32, (i / n + QUIET) as f32);
            let r = Rect::new(
                b.x + x * self.cell,
                b.y + y * self.cell,
                self.cell,
                self.cell,
            );
            cx.canvas.fill_rect(r, dark);
        }
    }

    fn event(&mut self, _event: &crate::event::Event, _cx: &crate::event::EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        // A new text can change the code's size.
        vec![self
            .data
            .subscribe(move || region.borrow_mut().request_layout())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_texts_give_their_version_size_and_finder_patterns() {
        let (n, cells) = encode("HELLO", QrErrorCorrection::Medium).unwrap();
        assert_eq!(n, 21, "version 1");
        let at = |x: usize, y: usize| cells[y * n + x];
        // Each finder: a dark 7×7 ring around a light ring around a dark 3×3.
        for (fx, fy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
            assert!(at(fx, fy) && at(fx + 6, fy + 6) && !at(fx + 1, fy + 1) && at(fx + 3, fy + 3));
        }
        let long: String = core::iter::repeat_n('x', 200).collect();
        assert!(encode(&long, QrErrorCorrection::High).unwrap().0 > 21);
        let too_long: String = core::iter::repeat_n('x', 3000).collect();
        assert!(encode(&too_long, QrErrorCorrection::High).is_none());
    }
}
