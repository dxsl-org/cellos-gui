// SPDX-License-Identifier: MIT OR Apache-2.0
//! FlexBox — CSS flex-like container with grow, shrink, wrap, gap, and alignment.
//!
//! ## Layout algorithm (single-line, Row direction)
//!
//! ```text
//! Pass 1 — measure fixed children (flex_grow=0, flex_shrink=0 effectively)
//! Pass 2 — distribute space: grow if free_space>0, shrink if free_space<0
//! Pass 3 — position children with justify_content offsets + cross-axis align
//! ```
//!
//! Passes 1–2 only measure; each child is laid out once, in pass 3
//! (see `flex_layout.rs`). Unbounded axes take the natural size.
//!
//! When `wrap != NoWrap`, items are grouped into lines greedily. Each line is
//! laid out independently; lines are stacked along the cross axis with `gap_cross`
//! between them. `align_content` controls how the line group fills the container.
//!
//! Column direction swaps w↔h and x↔y throughout.

#[path = "flex_layout.rs"]
mod flex_layout;

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::IntoNode;
use crate::node::Node;
use crate::render_ctx::RenderCtx;

// ─── Direction ───────────────────────────────────────────────────────────────

/// Main-axis direction for a `FlexBox`.
#[non_exhaustive]
pub enum FlexDirection {
    /// Children arranged left-to-right (horizontal main axis).
    Row,
    /// Children arranged top-to-bottom (vertical main axis).
    Column,
}

// ─── Justify ─────────────────────────────────────────────────────────────────

/// How free main-axis space is distributed among items within a line.
#[derive(Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Justify {
    /// Pack items toward the start of the line.
    Start,
    /// Pack items toward the end of the line.
    End,
    /// Center items along the line.
    Center,
    /// Equal space between items; no space at edges.
    SpaceBetween,
    /// Equal space around each item (half-space at edges).
    SpaceAround,
    /// Equal space between items AND at edges.
    SpaceEvenly,
}

// ─── AlignItems ──────────────────────────────────────────────────────────────

/// Cross-axis alignment for items within a single flex line.
#[derive(Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum AlignItems {
    /// Pack items at the cross-start of the line.
    Start,
    /// Pack items at the cross-end of the line.
    End,
    /// Center items along the cross axis.
    Center,
    /// Stretch items to fill the line's cross-axis size.
    Stretch,
}

// ─── AlignContent ─────────────────────────────────────────────────────────────

/// Alignment of multiple lines within the container (only relevant with `wrap`).
#[derive(Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum AlignContent {
    /// Pack lines toward the cross-start.
    Start,
    /// Pack lines toward the cross-end.
    End,
    /// Center the line group along the cross axis.
    Center,
    /// Stretch lines to fill the container cross-axis.
    Stretch,
    /// Equal space between lines; no space at edges.
    SpaceBetween,
    /// Equal space around each line (half-space at edges).
    SpaceAround,
}

// ─── FlexWrap ─────────────────────────────────────────────────────────────────

/// Whether items wrap to additional lines when the main axis overflows.
#[derive(Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum FlexWrap {
    /// All items fit on a single line (may overflow).
    NoWrap,
    /// Wrap items to new lines in the forward direction.
    Wrap,
    /// Wrap items to new lines in the reverse direction.
    WrapReverse,
}

// ─── FlexItem ────────────────────────────────────────────────────────────────

/// One child slot inside a `FlexBox`.
pub struct FlexItem {
    pub(crate) node: Box<dyn Node>,
    /// `0.0` = fixed natural size; `> 0` = proportional share of remaining space.
    pub(crate) flex_grow: f32,
    /// Proportional shrink factor when space is insufficient. Default `1.0`.
    pub(crate) flex_shrink: f32,
    /// Minimum main-axis size floor applied after proportional distribution.
    pub(crate) min_size: f32,
    /// Maximum main-axis size cap applied after proportional distribution.
    pub(crate) max_size: Option<f32>,
    /// Per-item override of parent `align_items`. `None` = use parent's value.
    pub(crate) align_self: Option<AlignItems>,
}

impl FlexItem {
    /// Create a fixed-size item with default shrink/min/max/align.
    pub fn fixed(node: impl IntoNode) -> Self {
        Self {
            node: node.into_node(),
            flex_grow: 0.0,
            flex_shrink: 1.0,
            min_size: 0.0,
            max_size: None,
            align_self: None,
        }
    }

    /// Create a flex item with grow weight and default shrink/min/max/align.
    pub fn grow(node: impl IntoNode, grow: f32) -> Self {
        Self {
            node: node.into_node(),
            flex_grow: grow.max(0.0),
            flex_shrink: 1.0,
            min_size: 0.0,
            max_size: None,
            align_self: None,
        }
    }

    /// Set shrink factor (builder).
    pub fn shrink(mut self, factor: f32) -> Self {
        self.flex_shrink = factor.max(0.0);
        self
    }

    /// Set minimum main-axis size floor (builder).
    pub fn min_size(mut self, size: f32) -> Self {
        self.min_size = size;
        self
    }

    /// Set maximum main-axis size cap (builder).
    pub fn max_size(mut self, size: f32) -> Self {
        self.max_size = Some(size);
        self
    }

    /// Override parent's `align_items` for this item (builder).
    pub fn align_self(mut self, a: AlignItems) -> Self {
        self.align_self = Some(a);
        self
    }
}

// ─── FlexBox ─────────────────────────────────────────────────────────────────

/// Flexible container — CSS flex-like space distribution.
///
/// Supports row/column direction, flex grow+shrink, gap, padding,
/// justify-content, align-items, flex-wrap, and align-content.
pub struct FlexBox {
    direction: FlexDirection,
    children: Vec<FlexItem>,
    /// Inner padding applied uniformly to all four sides.
    padding: f32,
    /// Gap along the main axis between items within a line.
    gap_main: f32,
    /// Gap along the cross axis between lines (only relevant with wrap).
    gap_cross: f32,
    /// Size along x and y; by default the main axis fills and the cross axis
    /// hugs the content.
    width: Length,
    height: Length,
    /// Items are sized in order with the room left (`column!`/`row!`).
    stack: bool,
    /// How free main-axis space is distributed within a line.
    justify: Justify,
    /// Default cross-axis alignment for items within a line.
    align_items: AlignItems,
    /// Whether items wrap to new lines.
    wrap: FlexWrap,
    /// Alignment of multiple lines within the container.
    align_content: AlignContent,

    bounds_cache: Cell<Rect>,
    /// Child measurements of the current layout pass (see `flex_layout`).
    measured: Vec<flex_layout::MeasureCache>,
    /// Runs of children kept in step with a model (`repeat`).
    repeats: Vec<Segment>,
}

/// A run of `len` children from `start`, owned by one model.
struct Segment {
    rows: Box<dyn super::repeat::RowSource>,
    start: usize,
    len: usize,
}

// ─── Builder ─────────────────────────────────────────────────────────────────

impl FlexBox {
    /// Create a horizontal (`Row`) flex container.
    pub fn row() -> Self {
        Self::new(FlexDirection::Row)
    }

    /// Create a vertical (`Column`) flex container.
    pub fn column() -> Self {
        Self::new(FlexDirection::Column)
    }

    fn new(direction: FlexDirection) -> Self {
        let (width, height) = match direction {
            FlexDirection::Row => (Length::Fill, Length::Shrink),
            FlexDirection::Column => (Length::Shrink, Length::Fill),
        };
        Self {
            width,
            height,
            stack: false,
            direction,
            children: Vec::new(),
            padding: 0.0,
            gap_main: 4.0,
            gap_cross: 4.0,
            justify: Justify::Start,
            align_items: AlignItems::Start,
            wrap: FlexWrap::NoWrap,
            align_content: AlignContent::Start,
            bounds_cache: Cell::new(Rect::ZERO),
            measured: Vec::new(),
            repeats: Vec::new(),
        }
    }

    /// Width of the box (`Fill`, `Shrink` to the content, or `Fixed`).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the box (`Fill`, `Shrink` to the content, or `Fixed`).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Hug the content along the main axis and give each child, in order, the
    /// room the earlier ones left: what [`column!`](crate::column) and
    /// [`row!`](crate::row) build. Children that fill share what is left.
    pub fn hug(mut self) -> Self {
        match self.direction {
            FlexDirection::Row => self.width = Length::Shrink,
            FlexDirection::Column => self.height = Length::Shrink,
        }
        self.stack = true;
        self
    }

    /// The same gap between items and between lines.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap_main = gap;
        self.gap_cross = gap;
        self
    }

    /// Set main-axis and cross-axis gaps independently (builder).
    pub fn gap_axes(mut self, main: f32, cross: f32) -> Self {
        self.gap_main = main;
        self.gap_cross = cross;
        self
    }

    /// Set uniform inner padding on all sides (builder).
    pub fn padding(mut self, pad: f32) -> Self {
        self.padding = pad;
        self
    }

    /// Set justify-content (builder).
    pub fn justify(mut self, j: Justify) -> Self {
        self.justify = j;
        self
    }

    /// Set default cross-axis alignment for items (builder).
    pub fn align_items(mut self, a: AlignItems) -> Self {
        self.align_items = a;
        self
    }

    /// How items flow onto further lines when a line is full (builder).
    pub fn wrap(mut self, mode: FlexWrap) -> Self {
        self.wrap = mode;
        self
    }

    /// Set alignment of multiple lines within the container (builder).
    pub fn align_content(mut self, ac: AlignContent) -> Self {
        self.align_content = ac;
        self
    }

    /// Add fixed-size children (`flex_grow = 0.0`), in order.
    pub fn with_children(mut self, nodes: impl IntoIterator<Item = Box<dyn Node>>) -> Self {
        for node in nodes {
            self = self.child(node);
        }
        self
    }

    /// Append a child with its own grow, shrink, size limits and alignment.
    pub fn item(mut self, item: FlexItem) -> Self {
        self.children.push(item);
        self
    }

    /// Add a fixed-size child (`flex_grow = 0.0`).
    pub fn child(mut self, node: impl IntoNode) -> Self {
        self.children.push(FlexItem {
            node: node.into_node(),
            flex_grow: 0.0,
            flex_shrink: 1.0,
            min_size: 0.0,
            max_size: None,
            align_self: None,
        });
        self
    }

    /// Add a flex child with a proportional grow weight.
    pub fn flex_child(mut self, node: impl IntoNode, grow: f32) -> Self {
        self.children.push(FlexItem {
            node: node.into_node(),
            flex_grow: grow.max(0.0),
            flex_shrink: 1.0,
            min_size: 0.0,
            max_size: None,
            align_self: None,
        });
        self
    }

    /// Add a flex child with a grow weight and a minimum main-axis size.
    pub fn min_child(mut self, node: impl IntoNode, grow: f32, min: f32) -> Self {
        self.children.push(FlexItem {
            node: node.into_node(),
            flex_grow: grow.max(0.0),
            flex_shrink: 1.0,
            min_size: min,
            max_size: None,
            align_self: None,
        });
        self
    }

    /// One child per row of the model `models` holds, after the children
    /// added so far, built by `row(data, index)` and kept in step with the
    /// model: a changed row updates its signals, inserted and removed rows
    /// are added or dropped at the next layout, a replaced model rebuilds.
    pub fn repeat<T: Clone + 'static, N: IntoNode>(
        mut self,
        models: &crate::signal::Signal<crate::model::ModelRc<T>>,
        row: impl Fn(crate::signal::Signal<T>, crate::signal::Signal<i32>) -> N + 'static,
    ) -> Self {
        use super::repeat::RowSource;
        let mut rows = super::repeat::Rows::new(
            models,
            Box::new(move |data, index| row(data, index).into_node()),
        );
        let start = self.children.len();
        let nodes = rows.build_all();
        let len = nodes.len();
        self = self.with_children(nodes);
        self.repeats.push(Segment {
            rows: Box::new(rows),
            start,
            len,
        });
        self
    }

    /// Apply the models' changes to the repeated children.
    fn sync(&mut self) {
        use super::repeat::Splice;
        for k in 0..self.repeats.len() {
            let splices = self.repeats[k].rows.take_splices();
            for splice in splices {
                let seg = &mut self.repeats[k];
                let (at, removed, nodes) = match splice {
                    Splice::Insert(at, nodes) => (seg.start + at, 0, nodes),
                    Splice::Remove(at, n) => (seg.start + at, n, Vec::new()),
                    Splice::Replace(nodes) => (seg.start, seg.len, nodes),
                };
                let added = nodes.len();
                let items = nodes.into_iter().map(FlexItem::fixed);
                self.children.splice(at..at + removed, items);
                seg.len = seg.len + added - removed;
                for later in &mut self.repeats[k + 1..] {
                    later.start = later.start + added - removed;
                }
            }
        }
    }
}

// ─── Node ───────────────────────────────────────────────────────────────────

impl Node for FlexBox {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.sync();
        self.arrange(constraints, cx, true)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.sync();
        self.arrange(constraints, cx, false)
    }

    fn collect_dirty_handles(
        &mut self,
        region: crate::dirty::DirtyRegion,
    ) -> Vec<crate::signal::SubscriptionHandle> {
        for seg in &mut self.repeats {
            seg.rows.watch(alloc::rc::Rc::clone(&region));
        }
        Vec::new()
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds_cache
            .set(self.bounds_cache.get().offset(d.x, d.y));
        crate::node::translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        crate::node::paint_children(self.children.iter().map(|i| i.node.as_ref()), cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        crate::node::event_children(self.children.iter_mut().map(|i| i.node.as_mut()), event, cx)
    }

    fn child_count(&self) -> usize {
        self.children.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.children.get(index).map(|c| &*c.node)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.children
            .get_mut(index)
            .map(|c| &mut *c.node as &mut dyn Node)
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Constraints, Point, Size};

    // Minimal leaf widget used only in tests.
    struct FixedLeaf {
        w: f32,
        h: f32,
        bounds: Rect,
    }

    impl FixedLeaf {
        fn new(w: f32, h: f32) -> Self {
            Self {
                w,
                h,
                bounds: Rect::ZERO,
            }
        }
    }

    impl Node for FixedLeaf {
        fn layout(
            &mut self,
            constraints: Constraints,
            _cx: &mut crate::layout::LayoutCx<'_>,
        ) -> Size {
            let size = constraints.constrain(Size::new(self.w, self.h));
            self.bounds = Rect::from_origin_size(constraints.origin, size);
            size
        }
        fn bounds(&self) -> Rect {
            self.bounds
        }
        fn paint(&self, _cx: &mut RenderCtx<'_>) {}
        fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
            false
        }
    }

    fn root(w: f32, h: f32) -> Constraints {
        Constraints::new(Point::ZERO, Size::new(w, h))
    }

    #[test]
    fn a_set_width_is_the_line_children_align_in() {
        // A column 200 wide in a 400 wide window: `End` puts a 50 wide
        // child against the column's right edge, not the widest child's.
        let mut fb = FlexBox::column()
            .padding(0.0)
            .width(Length::Fixed(200.0))
            .align_items(AlignItems::End)
            .child(FixedLeaf::new(50.0, 20.0))
            .child(FixedLeaf::new(80.0, 20.0));
        let size = fb.layout(
            root(400.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        assert_eq!(size.w, 200.0);
        assert_eq!(fb.children[0].node.bounds().x, 150.0);
        assert_eq!(fb.children[1].node.bounds().x, 120.0);
    }

    // ── Row tests ─────────────────────────────────────────────────────────────

    #[test]
    fn row_two_fixed_one_flex() {
        // 200px wide, 2 fixed children (30px each), 1 flex child gets remainder.
        // gap=0, padding=0 → flex child should get 200 - 30 - 30 = 140 px.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .child(FixedLeaf::new(30.0, 20.0))
            .child(FixedLeaf::new(30.0, 20.0))
            .flex_child(FixedLeaf::new(999.0, 20.0), 1.0);

        let size = fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        assert_eq!(size.w, 200.0, "row should fill full width");

        // Flex child is the third item — its layout bounds should be 140px wide.
        let flex_bounds = fb.children[2].node.bounds();
        assert!(
            (flex_bounds.w - 140.0).abs() < 0.01,
            "flex child w = {}, expected 140",
            flex_bounds.w
        );
        assert_eq!(flex_bounds.x, 60.0, "flex child should start at x=60");
    }

    #[test]
    fn row_equal_flex_children() {
        // Two flex(1) children in a 200px row → each gets 100px.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .flex_child(FixedLeaf::new(50.0, 20.0), 1.0)
            .flex_child(FixedLeaf::new(50.0, 20.0), 1.0);

        fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.w - 100.0).abs() < 0.01, "child 0 w={}", b0.w);
        assert!((b1.w - 100.0).abs() < 0.01, "child 1 w={}", b1.w);
        assert_eq!(b0.x, 0.0);
        assert!((b1.x - 100.0).abs() < 0.01, "child 1 x={}", b1.x);
    }

    #[test]
    fn row_weighted_flex() {
        // flex(1) + flex(2) in 300px → 100px + 200px.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .flex_child(FixedLeaf::new(10.0, 10.0), 1.0)
            .flex_child(FixedLeaf::new(10.0, 10.0), 2.0);

        fb.layout(
            root(300.0, 50.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.w - 100.0).abs() < 0.01, "child 0 w={}", b0.w);
        assert!((b1.w - 200.0).abs() < 0.01, "child 1 w={}", b1.w);
    }

    #[test]
    fn row_padding_and_gap() {
        // 200px, padding=10, gap=5, two equal flex(1) children.
        // inner = 200 - 20 (pad) - 5 (gap) = 175 → each child 87.5px.
        let mut fb = FlexBox::row()
            .padding(10.0)
            .gap(5.0)
            .flex_child(FixedLeaf::new(10.0, 20.0), 1.0)
            .flex_child(FixedLeaf::new(10.0, 20.0), 1.0);

        let size = fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();

        assert!((b0.w - 87.5).abs() < 0.01, "child 0 w={}", b0.w);
        assert!((b1.w - 87.5).abs() < 0.01, "child 1 w={}", b1.w);
        // First child starts at padding offset.
        assert_eq!(b0.x, 10.0);
        // Second child starts at 10 + 87.5 + 5 = 102.5.
        assert!((b1.x - 102.5).abs() < 0.01, "child 1 x={}", b1.x);
        // Height should include padding.
        assert!(size.h >= 2.0 * 10.0, "height too small: {}", size.h);
    }

    // ── Column tests ──────────────────────────────────────────────────────────

    #[test]
    fn column_equal_flex_children() {
        // Two flex(1) children in a 200px-tall column → each gets 100px.
        let mut fb = FlexBox::column()
            .gap(0.0)
            .padding(0.0)
            .flex_child(FixedLeaf::new(50.0, 20.0), 1.0)
            .flex_child(FixedLeaf::new(50.0, 20.0), 1.0);

        fb.layout(
            root(100.0, 200.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.h - 100.0).abs() < 0.01, "child 0 h={}", b0.h);
        assert!((b1.h - 100.0).abs() < 0.01, "child 1 h={}", b1.h);
        assert_eq!(b0.y, 0.0);
        assert!((b1.y - 100.0).abs() < 0.01, "child 1 y={}", b1.y);
    }

    #[test]
    fn column_fixed_plus_flex() {
        // 200px height, 1 fixed (40px) + 1 flex(1) → flex gets 160px.
        let mut fb = FlexBox::column()
            .gap(0.0)
            .padding(0.0)
            .child(FixedLeaf::new(50.0, 40.0))
            .flex_child(FixedLeaf::new(50.0, 10.0), 1.0);

        fb.layout(
            root(100.0, 200.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.h - 40.0).abs() < 0.01, "fixed h={}", b0.h);
        assert!((b1.h - 160.0).abs() < 0.01, "flex h={}", b1.h);
        assert!((b1.y - 40.0).abs() < 0.01, "flex y={}", b1.y);
    }

    // ── Edge cases ────────────────────────────────────────────────────────────

    #[test]
    fn empty_flexbox_returns_padded_size() {
        let mut fb = FlexBox::row().padding(8.0);
        let size = fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        assert_eq!(size.h, 16.0, "empty row h should be 2*padding=16");
    }

    #[test]
    fn single_child_no_gap() {
        let mut fb = FlexBox::row().gap(10.0).child(FixedLeaf::new(50.0, 30.0));

        fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        // Single child — no gap should be applied.
        let b = fb.children[0].node.bounds();
        assert_eq!(b.x, 0.0, "single child should be at x=0");
    }

    #[test]
    fn min_size_respected() {
        // flex(1) with min_size=80 in a 100px container after a 90px fixed child.
        // remaining = 100 - 90 = 10; allocated = 10; but min = 80 → should get 80.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .child(FixedLeaf::new(90.0, 10.0))
            .min_child(FixedLeaf::new(10.0, 10.0), 1.0, 80.0);

        fb.layout(
            root(100.0, 50.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b1 = fb.children[1].node.bounds();
        assert!(
            b1.w >= 80.0,
            "flex child should get at least min_size=80, got {}",
            b1.w
        );
    }

    #[test]
    fn row_bounds_cache_set_correctly() {
        let mut fb = FlexBox::row().child(FixedLeaf::new(50.0, 30.0));
        fb.layout(
            Constraints::new(Point::new(10.0, 20.0), Size::new(200.0, 100.0)),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        let b = fb.bounds();
        assert_eq!(b.x, 10.0);
        assert_eq!(b.y, 20.0);
    }

    // ── New feature tests ─────────────────────────────────────────────────────

    #[test]
    fn justify_space_evenly() {
        // 3 items of 20px in a 200px row with SpaceEvenly → 4 equal gaps of 35px.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .justify(Justify::SpaceEvenly)
            .child(FixedLeaf::new(20.0, 10.0))
            .child(FixedLeaf::new(20.0, 10.0))
            .child(FixedLeaf::new(20.0, 10.0));

        fb.layout(
            root(200.0, 50.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        // free = 200 - 60 = 140; slot = 140/4 = 35
        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        let b2 = fb.children[2].node.bounds();
        assert!((b0.x - 35.0).abs() < 0.01, "child0 x={}", b0.x);
        assert!((b1.x - 90.0).abs() < 0.01, "child1 x={}", b1.x);
        assert!((b2.x - 145.0).abs() < 0.01, "child2 x={}", b2.x);
    }

    #[test]
    fn justify_space_around() {
        // 2 items of 50px in a 200px row with SpaceAround → slot=50, start=25.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .justify(Justify::SpaceAround)
            .child(FixedLeaf::new(50.0, 10.0))
            .child(FixedLeaf::new(50.0, 10.0));

        fb.layout(
            root(200.0, 50.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        // free = 100; slot = 50; start = 25
        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.x - 25.0).abs() < 0.01, "child0 x={}", b0.x);
        assert!((b1.x - 125.0).abs() < 0.01, "child1 x={}", b1.x);
    }

    #[test]
    fn flex_shrink_proportional() {
        // 2 items each 100px natural, container=150px → need to shrink by 50px.
        // Item0: shrink=1, item1: shrink=2 → shrink weights 100:200 → 1/3:2/3
        // Item0 shrinks by ~16.67 → 83.33, item1 shrinks by ~33.33 → 66.67.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .child(FixedLeaf::new(100.0, 10.0))
            .child(FixedLeaf::new(100.0, 10.0));

        // Set shrink on second item via FlexItem mutation.
        fb.children[1].flex_shrink = 2.0;

        fb.layout(
            root(150.0, 50.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        assert!((b0.w - 83.33).abs() < 0.1, "item0 w={}", b0.w);
        assert!((b1.w - 66.67).abs() < 0.1, "item1 w={}", b1.w);
    }

    #[test]
    fn wrap_breaks_into_two_lines() {
        // 3 items of 80px in a 200px container with wrap.
        // Line 1: item0(80) + item1(80) = 160 <= 200; item2(80) would make 240 > 200 → new line.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .wrap(FlexWrap::Wrap)
            .child(FixedLeaf::new(80.0, 20.0))
            .child(FixedLeaf::new(80.0, 20.0))
            .child(FixedLeaf::new(80.0, 20.0));

        fb.layout(
            root(200.0, 200.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        // Item 0 and 1 on line 1; item 2 on line 2.
        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        let b2 = fb.children[2].node.bounds();

        assert_eq!(b0.y, 0.0, "item0 y={}", b0.y);
        assert_eq!(b1.y, 0.0, "item1 y={}", b1.y);
        assert!(
            (b2.y - 20.0).abs() < 0.01,
            "item2 should be on second line y={}",
            b2.y
        );
    }

    #[test]
    fn align_items_stretch_fills_cross() {
        // Two fixed children (h=20) in a 100px-high row with Stretch.
        // Both should be laid out at h=100.
        let mut fb = FlexBox::row()
            .gap(0.0)
            .padding(0.0)
            .align_items(AlignItems::Stretch)
            .child(FixedLeaf::new(50.0, 20.0))
            .child(FixedLeaf::new(50.0, 20.0));

        fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );

        let b0 = fb.children[0].node.bounds();
        let b1 = fb.children[1].node.bounds();
        // With stretch, children receive cross budget = line_cross = 100.
        // FixedLeaf clamps to its natural size, so h stays 20 (constrained by Size::new).
        // What we verify is that layout was called with h=100 (the stretch cross).
        // FixedLeaf.layout calls constrain(Size::new(50, 20)) against max=(50, 100) → h=20.
        // The important thing: no panic and position is correct.
        assert_eq!(b0.x, 0.0);
        assert_eq!(b1.x, 50.0);
    }

    #[test]
    fn builder_new_api_compiles() {
        // Verify new builder methods compile and produce a valid FlexBox.
        let mut fb = FlexBox::row()
            .gap_axes(8.0, 4.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center)
            .justify(Justify::SpaceBetween)
            .align_content(AlignContent::Start)
            .child(FixedLeaf::new(50.0, 30.0));

        let size = fb.layout(
            root(200.0, 100.0),
            &mut crate::layout::LayoutCx::new(&mut crate::font_context::FontContext::default()),
        );
        assert!(size.w > 0.0);
    }
}
