// SPDX-License-Identifier: MIT OR Apache-2.0
//! FlexBox sizing and placement.
//!
//! Children are only *measured* while sizes are worked out (results are
//! cached per child for the current layout pass), then each child is laid out
//! exactly once at its final origin. Nested FlexBoxes therefore cost one walk
//! per level instead of one per measurement (it was 3–4× per level).
//!
//! Unbounded axes (`f32::INFINITY`) have no free space: flex children take
//! their natural size, `Justify`/`AlignContent` add nothing, and the box takes
//! its natural size on that axis.

extern crate alloc;
use alloc::{vec, vec::Vec};

use super::{AlignContent, AlignItems, FlexBox, FlexDirection, FlexWrap, Justify};
use crate::layout::{Constraints, LayoutCx, Length, Point, Rect, Size, UNBOUNDED};

/// One `measure` result, valid for its layout pass only.
#[derive(Clone, Copy)]
struct Measured {
    pass: u32,
    min: Size,
    max: Size,
    size: Size,
}

/// The last two measurements of one child: a pass asks for its natural size,
/// then for its size at the final main extent.
#[derive(Clone, Copy, Default)]
pub(super) struct MeasureCache([Option<Measured>; 2]);

/// Maps main/cross coordinates to x/y for the box's direction.
#[derive(Clone, Copy)]
struct Axis {
    row: bool,
}

impl Axis {
    fn main(self, s: Size) -> f32 {
        if self.row {
            s.w
        } else {
            s.h
        }
    }
    fn cross(self, s: Size) -> f32 {
        if self.row {
            s.h
        } else {
            s.w
        }
    }
    fn size(self, main: f32, cross: f32) -> Size {
        if self.row {
            Size::new(main, cross)
        } else {
            Size::new(cross, main)
        }
    }
    fn point(self, main: f32, cross: f32) -> Point {
        if self.row {
            Point::new(main, cross)
        } else {
            Point::new(cross, main)
        }
    }
}

fn gaps(gap: f32, n: usize) -> f32 {
    if n > 1 {
        gap * (n - 1) as f32
    } else {
        0.0
    }
}

impl FlexBox {
    /// Size the box for `constraints`; with `place`, also lay every child out
    /// once and cache the box's bounds.
    pub(super) fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let ax = Axis {
            row: matches!(self.direction, FlexDirection::Row),
        };
        let pad = self.padding;
        let n = self.children.len();
        if n == 0 {
            let empty = |len: Length, max: f32| len.resolve(max, 2.0 * pad);
            let size = constraints.constrain(Size::new(
                empty(self.width, constraints.max.w),
                empty(self.height, constraints.max.h),
            ));
            if place {
                self.bounds_cache
                    .set(Rect::from_origin_size(constraints.origin, size));
            }
            return size;
        }
        self.measured.resize(n, MeasureCache::default());
        // A fixed width or height is the room the children get on that axis.
        let room = |len: Length, max: f32| match len {
            Length::Fixed(v) => v.min(max),
            _ => max,
        };
        let (main_fixed, cross_fixed) = if ax.row {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        let avail_main = (room(main_fixed, ax.main(constraints.max)) - 2.0 * pad).max(0.0);
        let avail_cross = (room(cross_fixed, ax.cross(constraints.max)) - 2.0 * pad).max(0.0);

        let lines = self.compute_lines(avail_main, ax, cx);
        let mut line_mains = Vec::with_capacity(lines.len());
        let mut line_cross = Vec::with_capacity(lines.len());
        let mut natural_main = 0.0f32;
        for indices in &lines {
            let mains = self.line_mains(indices, avail_main, avail_cross, ax, cx);
            let mut cross = 0.0f32;
            for (&ci, &main) in indices.iter().zip(&mains) {
                let (min, max) = self.item_bounds(ci, main, avail_cross, ax);
                cross = cross.max(ax.cross(self.measure_child(ci, min, max, cx)));
            }
            natural_main =
                natural_main.max(mains.iter().sum::<f32>() + gaps(self.gap_main, mains.len()));
            line_mains.push(mains);
            line_cross.push(cross);
        }

        // One line in a box of set cross size spans that size, so `align_items`
        // places children against the box's edges, not the widest child's.
        if line_cross.len() == 1
            && avail_cross.is_finite()
            && !matches!(cross_fixed, Length::Shrink)
        {
            line_cross[0] = line_cross[0].max(avail_cross);
        }
        // An unbounded cross axis has exactly the room the lines need.
        let cross_space = if avail_cross.is_finite() {
            avail_cross
        } else {
            line_cross.iter().sum::<f32>() + gaps(self.gap_cross, line_cross.len())
        };
        let line_cross = self.effective_line_cross_sizes(&line_cross, cross_space);
        let cross_offsets = self.align_content_offsets(&line_cross, cross_space);

        let (main_len, cross_len) = if ax.row {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        // The box's own main extent: justify spreads only what it holds.
        let box_main = main_len
            .resolve(ax.main(constraints.max), natural_main + 2.0 * pad)
            .min(ax.main(constraints.max));
        let o = Size::new(constraints.origin.x, constraints.origin.y);
        let (main0, cross0) = (ax.main(o) + pad, ax.cross(o) + pad);
        for (li, indices) in lines.iter().enumerate() {
            let mains = &line_mains[li];
            let used = mains.iter().sum::<f32>() + gaps(self.gap_main, mains.len());
            let free = box_main - 2.0 * pad - used;
            let (start, between) = self.justify_offsets(free, mains.len());
            let mut pos = main0 + start;
            for (&ci, &main) in indices.iter().zip(mains) {
                let align = self.children[ci].align_self.unwrap_or(self.align_items);
                let child_cross = if align == AlignItems::Stretch {
                    line_cross[li]
                } else {
                    avail_cross
                };
                let (min, max) = self.item_bounds(ci, main, child_cross, ax);
                let size = self.measure_child(ci, min, max, cx);
                let off = self.cross_offset(ax.cross(size), line_cross[li], align);
                if place {
                    let at = ax.point(pos, cross0 + cross_offsets[li] + off);
                    self.children[ci].node.layout(
                        Constraints {
                            origin: at,
                            min,
                            max,
                        },
                        cx,
                    );
                }
                pos += main + self.gap_main + between;
            }
        }

        if place {
            // Collapsed children still learn they are hidden.
            for item in self.children.iter_mut().filter(|c| c.node.is_collapsed()) {
                item.node
                    .layout(Constraints::new(constraints.origin, Size::ZERO), cx);
            }
        }

        let total_cross = match (cross_offsets.last(), line_cross.last()) {
            (Some(o), Some(c)) => o + c,
            _ => 0.0,
        };
        let cross = cross_len.resolve(ax.cross(constraints.max), total_cross + 2.0 * pad);
        let size = constraints.constrain(ax.size(box_main, cross));
        if place {
            self.bounds_cache
                .set(Rect::from_origin_size(constraints.origin, size));
        }
        size
    }

    /// `measure` of child `i`, reusing a result from this pass.
    ///
    /// A result measured with a larger `max` is reused when it already fits
    /// the smaller one: a widget that took `size` given `max` takes `size`
    /// given anything between them (it hugs its content or fills `max`, and
    /// a filling widget's `size` is its `max`). Without this, the final
    /// "main = natural size" measure would differ from the natural one at
    /// every level and nested boxes would cost 2^depth.
    fn measure_child(&mut self, i: usize, min: Size, max: Size, cx: &mut LayoutCx<'_>) -> Size {
        let pass = cx.pass();
        let cache = &mut self.measured[i].0;
        let within = |m: &Measured| {
            m.size.w <= max.w && max.w <= m.max.w && m.size.h <= max.h && max.h <= m.max.h
        };
        let hit = cache
            .iter()
            .flatten()
            .find(|m| m.pass == pass && m.min == min && within(m));
        if let Some(m) = hit {
            return m.size;
        }
        let constraints = Constraints {
            origin: Point::ZERO,
            min,
            max,
        };
        let size = self.children[i].node.measure(constraints, cx);
        let cache = &mut self.measured[i].0;
        cache[1] = cache[0];
        cache[0] = Some(Measured {
            pass,
            min,
            max,
            size,
        });
        size
    }

    /// Min/max for child `ci` given its main extent: a growing child is held
    /// at exactly that extent.
    fn item_bounds(&self, ci: usize, main: f32, cross: f32, ax: Axis) -> (Size, Size) {
        let min_main = if self.children[ci].flex_grow > 0.0 {
            main
        } else {
            0.0
        };
        (ax.size(min_main, 0.0), ax.size(main, cross))
    }

    /// Main-axis extent of each item on one line: natural sizes, then grow or
    /// shrink into the free space (none when the main axis is unbounded).
    fn line_mains(
        &mut self,
        indices: &[usize],
        avail_main: f32,
        avail_cross: f32,
        ax: Axis,
        cx: &mut LayoutCx<'_>,
    ) -> Vec<f32> {
        let inner_main = (avail_main - gaps(self.gap_main, indices.len())).max(0.0);
        let bounded = inner_main.is_finite();
        let mut base: Vec<Option<f32>> = vec![None; indices.len()];
        let mut fixed_sum = 0.0f32;
        for (slot, &ci) in indices.iter().enumerate() {
            let grows = self.children[ci].flex_grow > 0.0;
            if grows && bounded {
                continue;
            }
            // A stack (`column!`/`row!`) gives each item in order what the
            // earlier ones and the gaps before it left, so a filling item (a
            // ScrollArea) takes the rest instead of squeezing its siblings.
            // A plain FlexBox offers every item the whole line and shrinks
            // them in proportion when they overflow, like CSS.
            let room = if grows {
                UNBOUNDED
            } else if self.stack {
                (avail_main - fixed_sum - slot as f32 * self.gap_main).max(0.0)
            } else {
                inner_main
            };
            let natural =
                ax.main(self.measure_child(ci, Size::ZERO, ax.size(room, avail_cross), cx));
            let item = &self.children[ci];
            let capped = item.max_size.map_or(natural, |mx| natural.min(mx));
            let m = capped.max(item.min_size);
            base[slot] = Some(m);
            fixed_sum += m;
        }

        if bounded {
            let free = inner_main - fixed_sum;
            let total_grow: f32 = indices.iter().map(|&ci| self.children[ci].flex_grow).sum();
            if free > 0.0 && total_grow > 0.0 {
                for (slot, &ci) in indices.iter().enumerate() {
                    let item = &self.children[ci];
                    if item.flex_grow > 0.0 {
                        let share = free * item.flex_grow / total_grow;
                        let capped = item.max_size.map_or(share, |mx| share.min(mx));
                        base[slot] = Some(capped.max(item.min_size));
                    }
                }
            } else if free < 0.0 {
                // Shrink in proportion to flex_shrink × base size.
                let shrink_total: f32 = indices
                    .iter()
                    .zip(&base)
                    .map(|(&ci, b)| self.children[ci].flex_shrink * b.unwrap_or(0.0))
                    .sum();
                if shrink_total > 0.0 {
                    for (slot, &ci) in indices.iter().enumerate() {
                        let item = &self.children[ci];
                        let sz = base[slot].unwrap_or(0.0);
                        let weight = item.flex_shrink * sz / shrink_total;
                        base[slot] = Some((sz + free * weight).max(item.min_size));
                    }
                }
            }
        }
        indices
            .iter()
            .zip(base)
            .map(|(&ci, b)| b.unwrap_or(self.children[ci].min_size))
            .collect()
    }

    /// Group children into lines by greedy wrapping (one line for `NoWrap`).
    /// An item too long for any line gets a line of its own.
    fn compute_lines(
        &mut self,
        avail_main: f32,
        ax: Axis,
        cx: &mut LayoutCx<'_>,
    ) -> Vec<Vec<usize>> {
        // A collapsed child takes no slot: no size, no gap.
        let shown: Vec<usize> = (0..self.children.len())
            .filter(|&i| !self.children[i].node.is_collapsed())
            .collect();
        if shown.is_empty() {
            return Vec::new();
        }
        if self.wrap == FlexWrap::NoWrap {
            return vec![shown];
        }
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut current: Vec<usize> = Vec::new();
        let mut current_main = 0.0f32;
        for i in shown {
            let max = ax.size(avail_main, UNBOUNDED);
            let item_main = ax.main(self.measure_child(i, Size::ZERO, max, cx));
            if !current.is_empty() && current_main + self.gap_main + item_main > avail_main {
                lines.push(core::mem::take(&mut current));
                current_main = 0.0;
            }
            // The first item of a line has no gap before it.
            let gap = if current.is_empty() {
                0.0
            } else {
                self.gap_main
            };
            current.push(i);
            current_main += gap + item_main;
        }
        if !current.is_empty() {
            lines.push(current);
        }
        if self.wrap == FlexWrap::WrapReverse {
            lines.reverse();
        }
        lines
    }

    /// `(start_offset, extra_between)` along the main axis for `Justify`.
    fn justify_offsets(&self, free: f32, n: usize) -> (f32, f32) {
        if n == 0 {
            return (0.0, 0.0);
        }
        let free = free.max(0.0);
        match self.justify {
            Justify::Start => (0.0, 0.0),
            Justify::End => (free, 0.0),
            Justify::Center => (free / 2.0, 0.0),
            Justify::SpaceBetween if n <= 1 => (0.0, 0.0),
            Justify::SpaceBetween => (0.0, free / (n - 1) as f32),
            Justify::SpaceAround => {
                let slot = free / n as f32;
                (slot / 2.0, slot)
            }
            Justify::SpaceEvenly => {
                let slot = free / (n + 1) as f32;
                (slot, slot)
            }
        }
    }

    /// Cross-axis offset of one item inside its line.
    fn cross_offset(&self, item_cross: f32, line_cross: f32, align: AlignItems) -> f32 {
        match align {
            AlignItems::Start | AlignItems::Stretch => 0.0,
            AlignItems::End => (line_cross - item_cross).max(0.0),
            AlignItems::Center => ((line_cross - item_cross) / 2.0).max(0.0),
        }
    }

    /// Cross-axis start of each line for `AlignContent`.
    fn align_content_offsets(&self, lines_cross: &[f32], available_cross: f32) -> Vec<f32> {
        let n = lines_cross.len();
        if n == 0 {
            return Vec::new();
        }
        let total: f32 = lines_cross.iter().sum::<f32>() + gaps(self.gap_cross, n);
        let free = (available_cross - total).max(0.0);
        let (mut cursor, between) = match self.align_content {
            AlignContent::Start | AlignContent::Stretch => (0.0, 0.0),
            AlignContent::End => (free, 0.0),
            AlignContent::Center => (free / 2.0, 0.0),
            AlignContent::SpaceBetween if n > 1 => (0.0, free / (n - 1) as f32),
            AlignContent::SpaceBetween => (0.0, 0.0),
            AlignContent::SpaceAround => (free / n as f32 / 2.0, free / n as f32),
        };
        lines_cross
            .iter()
            .map(|&lc| {
                let at = cursor;
                cursor += lc + self.gap_cross + between;
                at
            })
            .collect()
    }

    /// For `AlignContent::Stretch`, share the free cross space among lines.
    fn effective_line_cross_sizes(&self, natural: &[f32], available_cross: f32) -> Vec<f32> {
        if self.align_content != AlignContent::Stretch || natural.is_empty() {
            return natural.to_vec();
        }
        let n = natural.len();
        let total: f32 = natural.iter().sum::<f32>() + gaps(self.gap_cross, n);
        let bonus = (available_cross - total).max(0.0) / n as f32;
        natural.iter().map(|&lc| lc + bonus).collect()
    }
}
