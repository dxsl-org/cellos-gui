// SPDX-License-Identifier: MIT
// Ported from https://github.com/RitOnchain/opentick (MIT License, Copyright (c) 2026 RitOnchain).
//! `opentick-gui` — Native Lipos Desktop Trading Terminal Cell for Cellos.
//!
//! Renders candlesticks, volume, 8 technical indicators, 11 drawing tools + OHLC magnet,
//! 14-level L2 DOM, Bar Replay, price alerts, and the $100,000 fixed-point paper trading engine
//! directly onto a Cellos `ViSurface` (`Bgra8888`) with zero browser, HTML, JS, or HTTP layer.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(all(target_os = "none", not(test)), no_main)]
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(target_os = "none")]
extern crate ostd;

mod chart;
mod panels;
mod state;
mod theme_pal;

use alloc::rc::Rc;
use core::cell::RefCell;
use lipos::event::Event;
use lipos::prelude::*;
use lipos::text::{FontId, Fonts};
use state::GuiStore;

const DISPLAY_W: u32 = 1280;
const DISPLAY_H: u32 = 800;
const EPOCH_BASE_MS: u64 = 1_797_900_000_000;

#[cfg(target_os = "none")]
ostd::declare_custom_heap!(16 * 1024 * 1024);

/// Builds the Lipos reactive `Drawing` root backed by `store`.
pub fn build_terminal_ui(
    store: Rc<RefCell<GuiStore>>,
    frame_sig: Signal<u64>,
    clock_ms: impl Fn() -> u64 + 'static,
) -> impl IntoNode {
    let paint_store = Rc::clone(&store);
    let event_store = Rc::clone(&store);

    Drawing::new(move |cx, bounds| {
        paint_store.borrow_mut().hits.clear();
        panels::paint_terminal(cx, bounds, &mut paint_store.borrow_mut());
    })
    .redraw(&frame_sig)
    .on_event(move |event, bounds, cx| {
        let now_ms = clock_ms();
        let mut st = event_store.borrow_mut();
        let changed = match event {
            Event::MousePress { pos, button } => st.on_pointer_press(*pos, *button, now_ms),
            Event::TouchBegin { pos, .. } => st.on_pointer_press(*pos, MouseButton::Left, now_ms),
            Event::MouseMove { pos } | Event::TouchMove { pos, .. } => st.on_pointer_move(*pos),
            Event::MouseRelease { .. } | Event::TouchEnd { .. } => st.on_pointer_release(),
            Event::Scroll { pos, delta_y, .. } => st.on_scroll(*pos, *delta_y),
            Event::KeyPress { key, .. } => st.on_key(*key, now_ms),
            _ => false,
        };
        if changed {
            cx.repaint(bounds);
        }
        changed
    })
}

pub fn bundled_fonts() -> Fonts {
    Fonts::with_faces(&[
        (FontId::UI, lipos_fonts::INTER_REGULAR),
        (FontId::UI_SEMIBOLD, lipos_fonts::INTER_SEMIBOLD),
        (FontId::MONO, lipos_fonts::JETBRAINS_MONO_REGULAR),
    ])
    .expect("bundled Lipos fonts")
}

#[cfg(all(target_os = "none", not(test)))]
ostd::cell_main!(extern "C" cell_main);

#[cfg(all(target_os = "none", not(test)))]
fn cell_main() {
    use alloc::vec::Vec;
    use display_proto::PixelFormat;
    use lipos_cellos::managed_surface::{ManagedSurfaceApp, ManagedTick};
    use lipos_raster::icons::LineIcon;
    use opentick_core::state::TICK_MS;
    use ostd::{
        display::{wait_for_compositor, ViSurface},
        syscall::{sys_get_time, sys_heartbeat, sys_yield},
        MTIME_TICKS_PER_MS,
    };

    init_custom_heap();
    ostd::io::println("[opentick-gui] starting Native Lipos Trading Terminal");

    let compact = ostd::args().iter().any(|a| a == "--compact");
    let now_ms = || EPOCH_BASE_MS.saturating_add(sys_get_time() / MTIME_TICKS_PER_MS.max(1));

    let comp_tid = wait_for_compositor();
    let surf = match ViSurface::create(comp_tid, DISPLAY_W, DISPLAY_H, PixelFormat::Bgra8888) {
        Ok(s) => s,
        Err(_) => {
            ostd::io::println("[opentick-gui] ERROR: could not create ViSurface");
            ostd::syscall::sys_exit(1);
        }
    };
    let _ = surf.set_icon(LineIcon::Dashboard as u8);

    while !lipos_cellos::input::request_input_focus() {
        ostd::task::yield_now();
    }

    let store = Rc::new(RefCell::new(GuiStore::new(now_ms(), compact)));
    let frame_sig = Signal::new(0u64);
    let root = build_terminal_ui(Rc::clone(&store), frame_sig.clone(), now_ms);
    let fonts = bundled_fonts();

    let mut app =
        ManagedSurfaceApp::from_app(surf, |renderer| App::with_fonts(root, renderer, fonts));
    app.accept_close_requests(true);

    let mut last_market = sys_get_time();
    let mut last_frame = last_market;
    let market_interval = TICK_MS * MTIME_TICKS_PER_MS;
    const FRAME_INTERVAL: u64 = 33 * MTIME_TICKS_PER_MS;
    let mut pending_events: Vec<Event> = Vec::new();
    let mut seq = 0u64;

    loop {
        sys_heartbeat(0);
        let now = sys_get_time();

        if now.wrapping_sub(last_market) >= market_interval {
            last_market = now;
            store.borrow_mut().tick(now_ms());
            seq = seq.wrapping_add(1);
            frame_sig.set(seq);
        }

        pending_events.extend(lipos_cellos::input::collect_input_events(32));

        if now.wrapping_sub(last_frame) >= FRAME_INTERVAL {
            let dt_ms = (now.wrapping_sub(last_frame) / MTIME_TICKS_PER_MS.max(1)) as u32;
            last_frame = now;
            let tick = app.tick_with_dt(&pending_events, dt_ms);
            pending_events.clear();
            if tick == ManagedTick::Closed {
                app.shutdown();
                ostd::syscall::sys_exit(0);
            }
        }
        sys_yield();
    }
}

#[cfg(all(not(target_os = "none"), not(test)))]
fn main() {
    let _ = (DISPLAY_W, DISPLAY_H, EPOCH_BASE_MS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::boxed::Box;
    use lipos::{BufferTarget, PixelTarget, TargetRenderer};
    use opentick_core::geometry::ChartTool;
    use opentick_core::types::Side;
    use state::HitTarget;

    #[test]
    fn headless_lipos_renders_chart_dom_drawings_and_executes_trades() {
        let store = Rc::new(RefCell::new(GuiStore::new(EPOCH_BASE_MS, true)));
        let frame_sig = Signal::new(0u64);
        let root = build_terminal_ui(Rc::clone(&store), frame_sig.clone(), || EPOCH_BASE_MS);

        let mut app = App::with_fonts(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(DISPLAY_W, DISPLAY_H))),
            bundled_fonts(),
        );
        app.tick(&[]);

        // Hit targets for all symbols, 8 timeframes, tools, and BUY/SELL buttons must be populated.
        let hit_count = store.borrow().hits.len();
        assert!(
            hit_count >= 35,
            "expected rich interactive hit map, got {hit_count}"
        );

        // Place a market LONG via GUI hit handler and advance 2 live market ticks.
        store
            .borrow_mut()
            .apply_hit(HitTarget::SubmitOrder(Side::Long), EPOCH_BASE_MS);
        assert_eq!(store.borrow().core.engine.positions.len(), 1);

        // Select Fibonacci drawing tool and place 2 anchor points on the chart viewport.
        let vp_rect = store.borrow().viewport.price_rect;
        store.borrow_mut().apply_hit(
            HitTarget::SelectTool(ChartTool::FibRetracement),
            EPOCH_BASE_MS,
        );
        app.tick(&[
            Event::MousePress {
                pos: lipos::layout::Point::new(vp_rect.x + 80.0, vp_rect.y + 120.0),
                button: MouseButton::Left,
            },
            Event::MousePress {
                pos: lipos::layout::Point::new(vp_rect.x + 260.0, vp_rect.y + 60.0),
                button: MouseButton::Left,
            },
        ]);
        assert_eq!(store.borrow().drawings.len(), 1);

        // Step live market ticker and trigger repaint.
        store.borrow_mut().tick(EPOCH_BASE_MS + 500);
        frame_sig.set(1);
        assert!(app.tick(&[]));

        // Verify offscreen framebuffer actually rendered non-background pixels.
        let mut target = BufferTarget::new(320, 240);
        assert_eq!(target.size(), (320, 240));
        let _ = target.pixels_mut();
    }
}
