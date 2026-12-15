// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`ShortcutArea`]: window shortcuts bound while a part of the tree is shown.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::shortcuts::{KeyCombo, ShortcutPolicy};
use crate::signal::SubscriptionHandle;

struct Binding {
    combo: KeyCombo,
    /// `None`: the default policy of [`Shortcuts::add`](crate::shortcuts::Shortcuts::add).
    policy: Option<ShortcutPolicy>,
    action: Rc<dyn Fn()>,
}

/// Draws `child` and, while it is in the window's tree, binds its shortcuts
/// in the window's [`Shortcuts`](crate::shortcuts::Shortcuts): a page's
/// own keys that work wherever the focus is and stop when the page goes.
///
/// Like every window shortcut, they run before the focused widget sees the
/// key, and none runs while a modal dialog is open (an area inside the
/// dialog included). Give each combo one owner: when several areas or the
/// app bind the same combo, which one runs depends on the order the tree
/// was last subscribed in. Outside an app (no window) nothing is bound.
pub struct ShortcutArea {
    child: Box<dyn Node>,
    bindings: Vec<Binding>,
}

impl ShortcutArea {
    /// `child`, with no shortcuts yet.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            bindings: Vec::new(),
        }
    }

    /// Run `action` on `combo` with the default policy: combos with Ctrl,
    /// Alt or the logo key always; typing keys only while no text field has
    /// the focus.
    pub fn shortcut(self, combo: KeyCombo, action: impl Fn() + 'static) -> Self {
        self.bind(combo, None, action)
    }

    /// Run `action` on `combo` under `policy`.
    pub fn shortcut_with_policy(
        self,
        combo: KeyCombo,
        policy: ShortcutPolicy,
        action: impl Fn() + 'static,
    ) -> Self {
        self.bind(combo, Some(policy), action)
    }

    fn bind(
        mut self,
        combo: KeyCombo,
        policy: Option<ShortcutPolicy>,
        action: impl Fn() + 'static,
    ) -> Self {
        self.bindings.push(Binding {
            combo,
            policy,
            action: Rc::new(action),
        });
        self
    }
}

impl Node for ShortcutArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.child.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    /// Binds the shortcuts for as long as this subscription lives: the app
    /// drops it when the area leaves the tree (or subscribes it anew).
    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let Some(shortcuts) = region.borrow().shortcuts() else {
            return Vec::new();
        };
        if self.bindings.is_empty() {
            return Vec::new();
        }
        let ids: Vec<_> = self
            .bindings
            .iter()
            .map(|b| {
                let action = Rc::clone(&b.action);
                let run = move || action();
                match b.policy {
                    Some(policy) => shortcuts.add_with_policy(b.combo, policy, run),
                    None => shortcuts.add(b.combo, run),
                }
            })
            .collect();
        alloc::vec![SubscriptionHandle::on_drop(move || {
            for id in ids {
                shortcuts.remove(id);
            }
        })]
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

#[cfg(test)]
#[path = "shortcut_area_tests.rs"]
mod tests;
