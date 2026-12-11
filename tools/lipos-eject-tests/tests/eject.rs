// SPDX-License-Identifier: MIT OR Apache-2.0
//! `.lipos` output is plain Rust: lipos-compiler's snapshots compile here as
//! ejected code, and each fixture renders and behaves exactly like its
//! hand-written Rust twin (`twins`).

use lipos::prelude::widget::*;
use lipos::testing;

mod twins;

/// The first frame `root` draws on a 160 × 120 buffer.
fn frame(root: impl IntoNode) -> Vec<u8> {
    testing::render(root, (160, 120))
}

mod counter {
    include!("../../lipos-compiler/tests/snapshots/counter.rs");
}

mod project {
    /// The Rust type `rows.lipos` declares `extern`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Point {
        pub x: f32,
        pub y: f32,
    }

    include!("../../lipos-compiler/tests/snapshots/project_rows.rs");
    include!("../../lipos-compiler/tests/snapshots/project_app.rs");
}

mod components {
    include!("../../lipos-compiler/tests/snapshots/components.rs");
}

mod todo {
    include!("../../lipos-compiler/tests/snapshots/todo.rs");
}

mod visuals {
    include!("../../lipos-compiler/tests/snapshots/visuals.rs");
}

mod typography {
    include!("../../lipos-compiler/tests/snapshots/typography.rs");
}

mod input {
    include!("../../lipos-compiler/tests/snapshots/input.rs");
}

mod motion {
    include!("../../lipos-compiler/tests/snapshots/motion.rs");
}

mod tabs {
    include!("../../lipos-compiler/tests/snapshots/tabs.rs");
}

mod pointer {
    include!("../../lipos-compiler/tests/snapshots/pointer.rs");
}

mod controls {
    include!("../../lipos-compiler/tests/snapshots/controls.rs");
}

mod menus {
    include!("../../lipos-compiler/tests/snapshots/menus.rs");
}

mod layout {
    include!("../../lipos-compiler/tests/snapshots/layout.rs");
}

mod data {
    include!("../../lipos-compiler/tests/snapshots/data.rs");
}

mod pickers {
    include!("../../lipos-compiler/tests/snapshots/pickers.rs");
}

mod media {
    /// The icon `media.lipos` shows.
    pub(crate) fn tick_icon() -> &'static str {
        r#"<svg viewBox="0 0 24 24"><path d="M4 12l5 5L20 6" fill="none" stroke="black" stroke-width="2"/></svg>"#
    }

    include!("../../lipos-compiler/tests/snapshots/media.rs");
}

mod widgets {
    use lipos::prelude::widget::*;

    // The Rust functions `widgets.lipos` names.
    pub(crate) fn draw(_: &mut RenderCtx<'_>, _: Rect) {}
    pub(crate) fn on_input(_: &Event, _: Rect, _: &EventCx<'_>) -> bool {
        false
    }
    pub(crate) fn intro_spans() -> Vec<TextSpan> {
        vec![
            TextSpan::bold("Lipos"),
            TextSpan::plain(" builds UI three ways"),
        ]
    }
    pub(crate) fn rows() -> Vec<String> {
        vec![String::from("one"), String::from("two")]
    }
    pub(crate) fn heights() -> Signal<Vec<f32>> {
        Signal::new(vec![20.0, 30.0, 20.0])
    }
    pub(crate) fn pixels() -> Signal<Option<Bitmap>> {
        // 4 × 2 checks, scaled to 16 × 8.
        let bytes = (0..8).flat_map(|i| {
            if i % 3 == 0 {
                [40, 80, 200, 255]
            } else {
                [220, 220, 220, 255]
            }
        });
        Signal::new(Bitmap::from_bgra(4, 2, bytes.collect()))
    }

    include!("../../lipos-compiler/tests/snapshots/widgets.rs");
}

#[test]
fn ejected_properties_are_the_signals_the_widgets_show() {
    let before = frame(widgets::Widgets::new());
    let changed = widgets::Widgets::new();
    changed.name.set(String::from("changed"));
    changed.level.set(0.9);
    changed.enabled.set(false);
    changed.taps.set(3);
    assert_ne!(frame(changed), before);
}
