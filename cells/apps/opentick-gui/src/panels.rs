// SPDX-License-Identifier: MIT
// Ported from https://github.com/RitOnchain/opentick (MIT License, Copyright (c) 2026 RitOnchain).
//! Full TradingView-style native Lipos panels: top bar, left 12-tool palette,
//! right Watchlist + 14-level L2 DOM + Paper Trading Ticket, and bottom Account Blotter.

use alloc::format;
use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use opentick_core::dom::OrderBook;
use opentick_core::geometry::ChartTool;
use opentick_core::json;
use opentick_core::replay::ReplayState;
use opentick_core::state::{change_24h, to_micro};
use opentick_core::types::{OrderKind, Side, Timeframe};

use crate::chart::{format_price, paint_chart_area};
use crate::state::{BlotterTab, GuiStore, HitTarget, OscPaneBottom, OscPaneTop, ReplayCmd};
use crate::theme_pal as pal;

const TOP_BAR_H: f32 = 38.0;
const SUB_BAR_H: f32 = 30.0;
const LEFT_TOOLS_W: f32 = 58.0;
const RIGHT_SIDE_W: f32 = 310.0;
const BOTTOM_BLOTTER_H: f32 = 166.0;

pub fn paint_terminal(cx: &mut RenderCtx<'_>, bounds: Rect, store: &mut GuiStore) {
    store.hits.clear();
    cx.canvas.fill_rect(bounds, pal::BG_MAIN);

    let top_rect = Rect::new(bounds.x, bounds.y, bounds.w, TOP_BAR_H);
    let sub_rect = Rect::new(bounds.x, bounds.y + TOP_BAR_H, bounds.w, SUB_BAR_H);
    paint_top_bar(cx, top_rect, store);
    paint_sub_bar(cx, sub_rect, store);

    let body_y = bounds.y + TOP_BAR_H + SUB_BAR_H;
    let body_h = (bounds.h - TOP_BAR_H - SUB_BAR_H).max(120.0);
    let right_w = if bounds.w >= 900.0 {
        RIGHT_SIDE_W
    } else {
        250.0
    };
    let main_w = (bounds.w - LEFT_TOOLS_W - right_w).max(200.0);
    let blotter_h = BOTTOM_BLOTTER_H.min(body_h * 0.32);
    let chart_h = (body_h - blotter_h).max(100.0);

    let tools_rect = Rect::new(bounds.x, body_y, LEFT_TOOLS_W, body_h);
    let chart_rect = Rect::new(bounds.x + LEFT_TOOLS_W, body_y, main_w, chart_h);
    let blotter_rect = Rect::new(bounds.x + LEFT_TOOLS_W, body_y + chart_h, main_w, blotter_h);
    let side_rect = Rect::new(bounds.x + LEFT_TOOLS_W + main_w, body_y, right_w, body_h);

    paint_left_tools(cx, tools_rect, store);
    paint_chart_area(cx, chart_rect, store);
    paint_bottom_blotter(cx, blotter_rect, store);
    paint_right_sidebar(cx, side_rect, store);
}

fn chip(
    cx: &mut RenderCtx<'_>,
    store: &mut GuiStore,
    rect: Rect,
    label: &str,
    active: bool,
    accent: Color,
    target: HitTarget,
) {
    let bg = if active {
        accent.with_alpha(55)
    } else {
        pal::BG_ELEVATED
    };
    let fg = if active { accent } else { pal::TEXT_MUTED };
    cx.canvas
        .fill_round_rect(rect, Radii::all(4.0), &Paint::Solid(bg));
    if active {
        cx.canvas
            .stroke_round_rect(rect, Radii::all(4.0), 1.0, &Paint::Solid(accent));
    }
    cx.draw_text_at_size(Point::new(rect.x + 6.0, rect.y + 5.0), label, fg, 10.5);
    store.hits.push((rect, target));
}

fn paint_top_bar(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(r, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(r.x, r.y + r.h - 1.0),
        Point::new(r.x + r.w, r.y + r.h - 1.0),
        pal::BORDER,
    );

    cx.draw_text_at_size(
        Point::new(r.x + 10.0, r.y + 11.0),
        "OPENTICK · CELLOS",
        pal::BULL,
        13.0,
    );

    let m = &store.core.markets[store.active_market_idx()];
    let chg = change_24h(m);
    let chg_col = if chg >= 0.0 { pal::BULL } else { pal::BEAR };
    cx.draw_text_at_size(
        Point::new(r.x + 150.0, r.y + 11.0),
        &format!(
            "{}  ${}  ({:+.2}%)",
            m.instrument.symbol,
            format_price(m.last_price),
            chg
        ),
        chg_col,
        12.5,
    );

    // 8 Timeframe selector buttons
    let mut x = r.x + 370.0;
    for tf in Timeframe::ALL {
        let btn = Rect::new(x, r.y + 8.0, 34.0, 22.0);
        chip(
            cx,
            store,
            btn,
            tf.label(),
            store.active_tf == tf,
            pal::ACCENT_BLUE,
            HitTarget::SelectTimeframe(tf),
        );
        x += 37.0;
    }

    // Account Equity & Free Margin summary on top-right
    let snap = store.core.engine.account_snapshot();
    let eq_col = if snap.unrealized_pnl_micro >= 0 {
        pal::BULL
    } else {
        pal::BEAR
    };
    let summary = format!(
        "Eq ${:.2}  Free ${:.2}  uPnL ${:+.2}",
        json::micro(snap.equity_micro),
        json::micro(snap.free_margin_micro),
        json::micro(snap.unrealized_pnl_micro)
    );
    let sx = (r.x + r.w - 390.0).max(x + 8.0);
    cx.draw_text_at_size(Point::new(sx, r.y + 11.0), &summary, eq_col, 11.5);

    let reset_btn = Rect::new(r.x + r.w - 64.0, r.y + 8.0, 54.0, 22.0);
    chip(
        cx,
        store,
        reset_btn,
        "Reset",
        false,
        pal::BEAR,
        HitTarget::ResetAccount,
    );
}

fn paint_sub_bar(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(r, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(r.x, r.y + r.h - 1.0),
        Point::new(r.x + r.w, r.y + r.h - 1.0),
        pal::BORDER,
    );

    let mut x = r.x + 10.0;
    let y = r.y + 4.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 44.0, 21.0),
        "SMA",
        store.show_sma,
        pal::IND_SMA,
        HitTarget::ToggleSma,
    );
    x += 48.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 44.0, 21.0),
        "EMA",
        store.show_ema,
        pal::IND_EMA,
        HitTarget::ToggleEma,
    );
    x += 48.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 38.0, 21.0),
        "BB",
        store.show_bb,
        pal::IND_BB,
        HitTarget::ToggleBb,
    );
    x += 42.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 50.0, 21.0),
        "VWAP",
        store.show_vwap,
        pal::IND_VWAP,
        HitTarget::ToggleVwap,
    );
    x += 54.0;

    let top_lbl = match store.osc_top {
        OscPaneTop::Rsi => "P1:RSI",
        OscPaneTop::Stochastic => "P1:Stoch",
        OscPaneTop::Off => "P1:Off",
    };
    chip(
        cx,
        store,
        Rect::new(x, y, 64.0, 21.0),
        top_lbl,
        store.osc_top != OscPaneTop::Off,
        pal::IND_RSI,
        HitTarget::CycleTopOsc,
    );
    x += 68.0;

    let bot_lbl = match store.osc_bottom {
        OscPaneBottom::Macd => "P2:MACD",
        OscPaneBottom::Atr => "P2:ATR",
        OscPaneBottom::Off => "P2:Off",
    };
    chip(
        cx,
        store,
        Rect::new(x, y, 68.0, 21.0),
        bot_lbl,
        store.osc_bottom != OscPaneBottom::Off,
        pal::ACCENT_BLUE,
        HitTarget::CycleBottomOsc,
    );
    x += 78.0;

    // Bar Replay controls
    let m = &store.core.markets[store.active_market_idx()];
    let rep_on = m.replay.state != ReplayState::Off;
    let speed = m.replay.speed;
    let playing = m.replay.state == ReplayState::Playing;
    chip(
        cx,
        store,
        Rect::new(x, y, 56.0, 21.0),
        if rep_on { "StopRp" } else { "Replay" },
        rep_on,
        pal::ALERT_GOLD,
        HitTarget::Replay(ReplayCmd::ToggleStartStop),
    );
    x += 60.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 46.0, 21.0),
        if playing { "Pause" } else { "Play" },
        playing,
        pal::BULL,
        HitTarget::Replay(ReplayCmd::PlayPause),
    );
    x += 50.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 42.0, 21.0),
        "Step",
        false,
        pal::TEXT_PRIMARY,
        HitTarget::Replay(ReplayCmd::Step),
    );
    x += 46.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 38.0, 21.0),
        &format!("{speed}x"),
        speed > 1,
        pal::ALERT_GOLD,
        HitTarget::Replay(ReplayCmd::CycleSpeed),
    );
    x += 46.0;

    // Zoom controls
    chip(
        cx,
        store,
        Rect::new(x, y, 26.0, 21.0),
        "+",
        false,
        pal::TEXT_PRIMARY,
        HitTarget::ZoomIn,
    );
    x += 30.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 26.0, 21.0),
        "-",
        false,
        pal::TEXT_PRIMARY,
        HitTarget::ZoomOut,
    );
    x += 30.0;
    chip(
        cx,
        store,
        Rect::new(x, y, 38.0, 21.0),
        "Live",
        store.pan_right_bars == 0,
        pal::BULL,
        HitTarget::ResetView,
    );
    x += 46.0;

    // Live status / alert toast banner
    if x + 60.0 < r.x + r.w {
        cx.draw_text_at_size(
            Point::new(x, r.y + 8.0),
            &store.status_banner,
            pal::TEXT_MUTED,
            10.0,
        );
    }
}

fn paint_left_tools(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(r, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(r.x + r.w - 1.0, r.y),
        Point::new(r.x + r.w - 1.0, r.y + r.h),
        pal::BORDER,
    );

    let mut y = r.y + 6.0;
    for tool in ChartTool::ALL {
        let btn = Rect::new(r.x + 4.0, y, r.w - 8.0, 22.0);
        chip(
            cx,
            store,
            btn,
            tool.short_label(),
            store.active_tool == tool,
            pal::ACCENT_BLUE,
            HitTarget::SelectTool(tool),
        );
        y += 25.0;
    }
    y += 6.0;
    chip(
        cx,
        store,
        Rect::new(r.x + 4.0, y, r.w - 8.0, 22.0),
        "Mag",
        store.magnet,
        pal::BULL,
        HitTarget::ToggleMagnet,
    );
    y += 26.0;
    chip(
        cx,
        store,
        Rect::new(r.x + 4.0, y, r.w - 8.0, 22.0),
        "+Alert",
        false,
        pal::ALERT_GOLD,
        HitTarget::ArmAlertFromDrawing,
    );
    y += 26.0;
    chip(
        cx,
        store,
        Rect::new(r.x + 4.0, y, r.w - 8.0, 22.0),
        "Clear",
        false,
        pal::BEAR,
        HitTarget::ClearDrawings,
    );
}

fn paint_right_sidebar(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(r, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(r.x, r.y),
        Point::new(r.x, r.y + r.h),
        pal::BORDER,
    );

    // 1. Watchlist (4 instruments)
    let mut y = r.y + 6.0;
    cx.draw_text_at_size(Point::new(r.x + 10.0, y), "WATCHLIST", pal::TEXT_DIM, 10.0);
    y += 15.0;
    let count = store.core.markets.len();
    for idx in 0..count {
        let sym_id = store.core.markets[idx].instrument.id;
        let sym_name = store.core.markets[idx].instrument.symbol.clone();
        let last = store.core.markets[idx].last_price;
        let chg = change_24h(&store.core.markets[idx]);
        let row_r = Rect::new(r.x + 6.0, y, r.w - 12.0, 22.0);
        if store.active_symbol == sym_id {
            cx.canvas.fill_rect(row_r, pal::BG_ACTIVE);
        }
        cx.draw_text_at_size(
            Point::new(row_r.x + 6.0, y + 4.0),
            &sym_name,
            pal::TEXT_PRIMARY,
            11.0,
        );
        let p_col = if chg >= 0.0 { pal::BULL } else { pal::BEAR };
        cx.draw_text_at_size(
            Point::new(row_r.x + 92.0, y + 4.0),
            &format!("{}  {:+.2}%", format_price(last), chg),
            p_col,
            10.5,
        );
        store.hits.push((row_r, HitTarget::SelectSymbol(sym_id)));
        y += 23.0;
    }

    // 2. Depth of Market (14-level L2 ladder: 7 visible asks + spread/imbalance + 7 visible bids on compact height, or full 14+14 if tall)
    y += 4.0;
    cx.canvas
        .draw_line(Point::new(r.x, y), Point::new(r.x + r.w, y), pal::BORDER);
    y += 6.0;
    let m = &store.core.markets[store.active_market_idx()];
    let book = OrderBook::synthetic_from_mid(
        m.instrument.id,
        to_micro(m.last_price),
        m.instrument.tick_size_micro,
        14,
    );
    let imb = book.imbalance() * 100.0;
    let spread = book.spread_micro().map_or(0.0, json::micro);
    cx.draw_text_at_size(
        Point::new(r.x + 10.0, y),
        &format!(
            "DOM (14L) · Sprd {} · Imb {:+.1}%",
            format_price(spread),
            imb
        ),
        pal::TEXT_DIM,
        10.0,
    );
    y += 15.0;

    let ticket_h = 228.0;
    let avail_dom_h = (r.y + r.h - ticket_h - y - 8.0).max(90.0);
    let rows_each = (((avail_dom_h / 13.0) as usize) / 2).clamp(4, 14);
    let max_cum = book
        .asks
        .get(rows_each.saturating_sub(1))
        .map_or(1, |l| l.cumulative_micro)
        .max(
            book.bids
                .get(rows_each.saturating_sub(1))
                .map_or(1, |l| l.cumulative_micro),
        ) as f32;

    for i in (0..rows_each).rev() {
        let a = book.asks[i];
        let bar_w = (a.cumulative_micro as f32 / max_cum) * (r.w - 16.0);
        cx.canvas.fill_rect(
            Rect::new(r.x + r.w - 8.0 - bar_w, y, bar_w, 12.0),
            pal::BEAR_FILL,
        );
        cx.draw_text_at_size(
            Point::new(r.x + 10.0, y),
            &format!(
                "{:<11} {:>7.2} {:>8.2}",
                format_price(json::micro(a.price_micro)),
                json::micro(a.size_micro),
                json::micro(a.cumulative_micro)
            ),
            pal::BEAR,
            9.5,
        );
        y += 13.0;
    }
    y += 2.0;
    for b in book.bids.iter().take(rows_each) {
        let bar_w = (b.cumulative_micro as f32 / max_cum) * (r.w - 16.0);
        cx.canvas.fill_rect(
            Rect::new(r.x + r.w - 8.0 - bar_w, y, bar_w, 12.0),
            pal::BULL_FILL,
        );
        cx.draw_text_at_size(
            Point::new(r.x + 10.0, y),
            &format!(
                "{:<11} {:>7.2} {:>8.2}",
                format_price(json::micro(b.price_micro)),
                json::micro(b.size_micro),
                json::micro(b.cumulative_micro)
            ),
            pal::BULL,
            9.5,
        );
        y += 13.0;
    }

    // 3. Paper Trading Order Ticket anchored at bottom of right sidebar
    let ty = (r.y + r.h - ticket_h).max(y + 4.0);
    paint_order_ticket(cx, Rect::new(r.x, ty, r.w, r.y + r.h - ty), store);
}

fn paint_order_ticket(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.draw_line(
        Point::new(r.x, r.y),
        Point::new(r.x + r.w, r.y),
        pal::BORDER,
    );
    let mut y = r.y + 6.0;
    cx.draw_text_at_size(
        Point::new(r.x + 10.0, y),
        "ORDER TICKET (10x MARGIN · 0.04% FEE)",
        pal::TEXT_DIM,
        10.0,
    );
    y += 16.0;

    let kinds = [
        (OrderKind::Market, "MKT"),
        (OrderKind::Limit, "LMT"),
        (OrderKind::Stop, "STP"),
        (OrderKind::StopLimit, "S-LMT"),
    ];
    let kw = (r.w - 24.0) / 4.0;
    for (i, (k, lbl)) in kinds.into_iter().enumerate() {
        chip(
            cx,
            store,
            Rect::new(r.x + 8.0 + (i as f32) * (kw + 2.0), y, kw, 21.0),
            lbl,
            store.order_kind == k,
            pal::ACCENT_BLUE,
            HitTarget::SelectOrderKind(k),
        );
    }
    y += 26.0;

    // Quantity row + % quick margin buttons
    let qty = json::micro(store.draft_qty_micro());
    cx.draw_text_at_size(
        Point::new(r.x + 10.0, y + 4.0),
        &format!("Qty: {qty:.3}"),
        pal::TEXT_PRIMARY,
        11.0,
    );
    let bx = r.x + 115.0;
    chip(
        cx,
        store,
        Rect::new(bx, y, 24.0, 20.0),
        "-",
        false,
        pal::TEXT_PRIMARY,
        HitTarget::StepQty(-1),
    );
    chip(
        cx,
        store,
        Rect::new(bx + 27.0, y, 24.0, 20.0),
        "+",
        false,
        pal::TEXT_PRIMARY,
        HitTarget::StepQty(1),
    );
    chip(
        cx,
        store,
        Rect::new(bx + 56.0, y, 36.0, 20.0),
        "10%",
        false,
        pal::ACCENT_BLUE,
        HitTarget::QuickMarginPct(10),
    );
    chip(
        cx,
        store,
        Rect::new(bx + 95.0, y, 36.0, 20.0),
        "25%",
        false,
        pal::ACCENT_BLUE,
        HitTarget::QuickMarginPct(25),
    );
    chip(
        cx,
        store,
        Rect::new(bx + 134.0, y, 36.0, 20.0),
        "50%",
        false,
        pal::ACCENT_BLUE,
        HitTarget::QuickMarginPct(50),
    );
    y += 25.0;

    // Limit / Stop offset rows (tick-snapped)
    let tick = store.active_tick_micro();
    let last = store.snapped_last_micro();
    if matches!(store.order_kind, OrderKind::Limit | OrderKind::StopLimit) {
        let lp = json::micro((last + store.limit_offset_ticks * tick).max(tick));
        cx.draw_text_at_size(
            Point::new(r.x + 10.0, y + 3.0),
            &format!("Limit: {}", format_price(lp)),
            pal::TEXT_PRIMARY,
            10.5,
        );
        chip(
            cx,
            store,
            Rect::new(r.x + 160.0, y, 32.0, 19.0),
            "-10t",
            false,
            pal::TEXT_MUTED,
            HitTarget::StepPriceOffset(-10),
        );
        chip(
            cx,
            store,
            Rect::new(r.x + 195.0, y, 32.0, 19.0),
            "+10t",
            false,
            pal::TEXT_MUTED,
            HitTarget::StepPriceOffset(10),
        );
        y += 22.0;
    }
    if matches!(store.order_kind, OrderKind::Stop | OrderKind::StopLimit) {
        let sp = json::micro((last + store.stop_offset_ticks * tick).max(tick));
        cx.draw_text_at_size(
            Point::new(r.x + 10.0, y + 3.0),
            &format!("Stop:  {}", format_price(sp)),
            pal::TEXT_PRIMARY,
            10.5,
        );
        chip(
            cx,
            store,
            Rect::new(r.x + 160.0, y, 32.0, 19.0),
            "-10t",
            false,
            pal::TEXT_MUTED,
            HitTarget::StepStopOffset(-10),
        );
        chip(
            cx,
            store,
            Rect::new(r.x + 195.0, y, 32.0, 19.0),
            "+10t",
            false,
            pal::TEXT_MUTED,
            HitTarget::StepStopOffset(10),
        );
        y += 22.0;
    }

    // Protective SL / TP tick distances
    cx.draw_text_at_size(
        Point::new(r.x + 10.0, y + 3.0),
        &format!("SL: {}t", store.sl_ticks),
        pal::BEAR,
        10.5,
    );
    chip(
        cx,
        store,
        Rect::new(r.x + 74.0, y, 24.0, 19.0),
        "-",
        false,
        pal::BEAR,
        HitTarget::StepSlTicks(-25),
    );
    chip(
        cx,
        store,
        Rect::new(r.x + 100.0, y, 24.0, 19.0),
        "+",
        false,
        pal::BEAR,
        HitTarget::StepSlTicks(25),
    );

    cx.draw_text_at_size(
        Point::new(r.x + 138.0, y + 3.0),
        &format!("TP: {}t", store.tp_ticks),
        pal::BULL,
        10.5,
    );
    chip(
        cx,
        store,
        Rect::new(r.x + 204.0, y, 24.0, 19.0),
        "-",
        false,
        pal::BULL,
        HitTarget::StepTpTicks(-25),
    );
    chip(
        cx,
        store,
        Rect::new(r.x + 230.0, y, 24.0, 19.0),
        "+",
        false,
        pal::BULL,
        HitTarget::StepTpTicks(25),
    );
    y += 26.0;

    // BUY / LONG & SELL / SHORT execution buttons
    let half_w = (r.w - 22.0) * 0.5;
    let buy_r = Rect::new(r.x + 8.0, y, half_w, 32.0);
    let sell_r = Rect::new(r.x + 14.0 + half_w, y, half_w, 32.0);
    cx.canvas
        .fill_round_rect(buy_r, Radii::all(5.0), &Paint::Solid(pal::BULL));
    cx.draw_text_at_size(
        Point::new(buy_r.x + 18.0, buy_r.y + 9.0),
        "BUY / LONG",
        pal::BG_MAIN,
        12.0,
    );
    store.hits.push((buy_r, HitTarget::SubmitOrder(Side::Long)));

    cx.canvas
        .fill_round_rect(sell_r, Radii::all(5.0), &Paint::Solid(pal::BEAR));
    cx.draw_text_at_size(
        Point::new(sell_r.x + 16.0, sell_r.y + 9.0),
        "SELL / SHORT",
        pal::TEXT_PRIMARY,
        12.0,
    );
    store
        .hits
        .push((sell_r, HitTarget::SubmitOrder(Side::Short)));
}

fn paint_bottom_blotter(cx: &mut RenderCtx<'_>, r: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(r, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(r.x, r.y),
        Point::new(r.x + r.w, r.y),
        pal::BORDER,
    );

    let n_pos = store.core.engine.positions.len();
    let n_ord = store.core.engine.orders.len();
    let n_cls = store.core.engine.closed.len();
    let n_alt = store.core.alerts.len();

    let mut tx = r.x + 8.0;
    let ty = r.y + 5.0;
    chip(
        cx,
        store,
        Rect::new(tx, ty, 102.0, 21.0),
        &format!("Positions ({n_pos})"),
        store.blotter_tab == BlotterTab::Positions,
        pal::ACCENT_BLUE,
        HitTarget::SelectBlotter(BlotterTab::Positions),
    );
    tx += 106.0;
    chip(
        cx,
        store,
        Rect::new(tx, ty, 92.0, 21.0),
        &format!("Orders ({n_ord})"),
        store.blotter_tab == BlotterTab::Orders,
        pal::ACCENT_BLUE,
        HitTarget::SelectBlotter(BlotterTab::Orders),
    );
    tx += 96.0;
    chip(
        cx,
        store,
        Rect::new(tx, ty, 94.0, 21.0),
        &format!("History ({n_cls})"),
        store.blotter_tab == BlotterTab::History,
        pal::ACCENT_BLUE,
        HitTarget::SelectBlotter(BlotterTab::History),
    );
    tx += 98.0;
    chip(
        cx,
        store,
        Rect::new(tx, ty, 88.0, 21.0),
        &format!("Alerts ({n_alt})"),
        store.blotter_tab == BlotterTab::Alerts,
        pal::ALERT_GOLD,
        HitTarget::SelectBlotter(BlotterTab::Alerts),
    );

    let mut y = r.y + 32.0;
    match store.blotter_tab {
        BlotterTab::Positions => {
            let positions = store.core.engine.positions.clone();
            if positions.is_empty() {
                cx.draw_text_at_size(
                    Point::new(r.x + 12.0, y + 6.0),
                    "No open positions — use Order Ticket or press [B] / [S]",
                    pal::TEXT_DIM,
                    11.0,
                );
            }
            for pos in positions.iter().take(5) {
                let col = if pos.unrealized_pnl_micro >= 0 {
                    pal::BULL
                } else {
                    pal::BEAR
                };
                let line = format!(
                    "#{}  SYM:{}  {:<5}  Qty {:.4}  Entry {}  Mark {}  Margin ${:.2}  uPnL ${:+.2}",
                    pos.id,
                    pos.symbol_id,
                    pos.side.label(),
                    json::micro(pos.qty_micro),
                    format_price(json::micro(pos.entry_micro)),
                    format_price(json::micro(pos.current_micro)),
                    json::micro(pos.margin_micro),
                    json::micro(pos.unrealized_pnl_micro)
                );
                cx.draw_text_at_size(Point::new(r.x + 10.0, y + 3.0), &line, col, 10.5);
                let bx = (r.x + r.w - 118.0).max(r.x + 420.0);
                chip(
                    cx,
                    store,
                    Rect::new(bx, y, 48.0, 19.0),
                    "50%",
                    false,
                    pal::IND_EMA,
                    HitTarget::ClosePositionHalf(pos.id),
                );
                chip(
                    cx,
                    store,
                    Rect::new(bx + 52.0, y, 54.0, 19.0),
                    "Close",
                    false,
                    pal::BEAR,
                    HitTarget::ClosePositionFull(pos.id),
                );
                y += 23.0;
            }
        }
        BlotterTab::Orders => {
            let orders = store.core.engine.orders.clone();
            if orders.is_empty() {
                cx.draw_text_at_size(
                    Point::new(r.x + 12.0, y + 6.0),
                    "No pending orders",
                    pal::TEXT_DIM,
                    11.0,
                );
            }
            for ord in orders.iter().take(5) {
                let trig = if ord.triggered { " [TRIGGERED]" } else { "" };
                let line = format!(
                    "#{}  SYM:{}  {} {}{}  Qty {:.4}  Lmt {}  Stp {}  Reserved ${:.2}",
                    ord.id,
                    ord.symbol_id,
                    ord.side.label(),
                    ord.kind.label(),
                    trig,
                    json::micro(ord.qty_micro),
                    format_price(json::micro(ord.limit_price_micro)),
                    format_price(json::micro(ord.stop_price_micro)),
                    json::micro(ord.reserved_margin_micro)
                );
                cx.draw_text_at_size(
                    Point::new(r.x + 10.0, y + 3.0),
                    &line,
                    pal::TEXT_PRIMARY,
                    10.5,
                );
                let bx = (r.x + r.w - 68.0).max(r.x + 420.0);
                chip(
                    cx,
                    store,
                    Rect::new(bx, y, 58.0, 19.0),
                    "Cancel",
                    false,
                    pal::BEAR,
                    HitTarget::CancelOrder(ord.id),
                );
                y += 23.0;
            }
        }
        BlotterTab::History => {
            for c in store.core.engine.closed.iter().rev().take(5) {
                let col = if c.realized_pnl_micro >= 0 {
                    pal::BULL
                } else {
                    pal::BEAR
                };
                let part = if c.partial { " (PARTIAL)" } else { "" };
                let line = format!(
                    "#{}  SYM:{}  {}  Qty {:.4}  {} -> {}  PnL ${:+.2}  Fee ${:.2}  [{}{}]",
                    c.id,
                    c.symbol_id,
                    c.side.label(),
                    json::micro(c.qty_micro),
                    format_price(json::micro(c.entry_micro)),
                    format_price(json::micro(c.exit_micro)),
                    json::micro(c.realized_pnl_micro),
                    json::micro(c.fee_micro),
                    c.reason.label(),
                    part
                );
                cx.draw_text_at_size(Point::new(r.x + 10.0, y + 3.0), &line, col, 10.5);
                y += 22.0;
            }
        }
        BlotterTab::Alerts => {
            let alerts = store.core.alerts.clone();
            if alerts.is_empty() {
                cx.draw_text_at_size(
                    Point::new(r.x + 12.0, y + 6.0),
                    "No active price alerts — draw a line or click [+Alert] on left toolbar",
                    pal::TEXT_DIM,
                    11.0,
                );
            }
            for a in alerts.iter().take(5) {
                let line = format!(
                    "#{}  SYM:{}  {}  P1 {:.4} -> P2 {:.4}  \"{}\"",
                    a.id,
                    a.symbol_id,
                    a.kind.label(),
                    a.price1,
                    a.price2,
                    a.label
                );
                cx.draw_text_at_size(
                    Point::new(r.x + 10.0, y + 3.0),
                    &line,
                    pal::ALERT_GOLD,
                    10.5,
                );
                let bx = (r.x + r.w - 68.0).max(r.x + 420.0);
                chip(
                    cx,
                    store,
                    Rect::new(bx, y, 58.0, 19.0),
                    "Delete",
                    false,
                    pal::BEAR,
                    HitTarget::DeleteAlert(a.id),
                );
                y += 23.0;
            }
        }
    }
}
