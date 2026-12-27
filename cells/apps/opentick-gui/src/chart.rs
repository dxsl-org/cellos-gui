// SPDX-License-Identifier: MIT
// Ported from https://github.com/RitOnchain/opentick (MIT License, Copyright (c) 2026 RitOnchain).
//! Native Lipos Canvas chart engine: candlesticks, volume histogram, 8 indicators,
//! position/order/alert price tags, all 11 drawing tools, sub-pane oscillators, and crosshair.

use alloc::format;
use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{Color, Radii};
use opentick_core::geometry::{line_price_at, ChartDrawing, ChartTool};
use opentick_core::indicators::{
    atr, bollinger_bands, ema, macd, rsi, sma, stochastic, vwap, IndicatorPoint,
};
use opentick_core::json;
use opentick_core::series::find_bar_index;
use opentick_core::state::quote;
use opentick_core::types::{Candle, Side, Timeframe};

use crate::state::{ChartViewport, GuiStore, OscPaneBottom, OscPaneTop};
use crate::theme_pal as pal;

const AXIS_W: f32 = 76.0;

pub fn paint_chart_area(cx: &mut RenderCtx<'_>, area: Rect, store: &mut GuiStore) {
    cx.canvas.fill_rect(area, pal::BG_MAIN);
    if area.w <= AXIS_W + 40.0 || area.h <= 80.0 {
        return;
    }

    let (context_bars, shown) = store.current_bars();
    if shown.is_empty() {
        cx.draw_text_at_size(
            Point::new(area.x + 16.0, area.y + 16.0),
            "No market bars in range",
            pal::TEXT_MUTED,
            12.0,
        );
        return;
    }

    // Split chart vertically into main candlestick+volume pane and optional oscillator sub-panes.
    let n_osc = usize::from(store.osc_top != OscPaneTop::Off)
        + usize::from(store.osc_bottom != OscPaneBottom::Off);
    let time_axis_h = 20.0;
    let usable_h = (area.h - time_axis_h).max(60.0);
    let osc_h = match n_osc {
        0 => 0.0,
        1 => (usable_h * 0.24).clamp(64.0, 120.0),
        _ => (usable_h * 0.19).clamp(56.0, 105.0),
    };
    let main_h = (usable_h - osc_h * (n_osc as f32)).max(60.0);
    let plot_w = area.w - AXIS_W;

    let main_rect = Rect::new(area.x, area.y, plot_w, main_h);
    let price_axis_rect = Rect::new(area.x + plot_w, area.y, AXIS_W, main_h);

    // Compute price range across visible candles (+ Bollinger Bands if active).
    let mut min_p = f64::INFINITY;
    let mut max_p = f64::NEG_INFINITY;
    let mut max_vol = 1e-9_f64;
    for c in &shown {
        if c.low < min_p {
            min_p = c.low;
        }
        if c.high > max_p {
            max_p = c.high;
        }
        if c.volume > max_vol {
            max_vol = c.volume;
        }
    }
    let from_time = shown[0].time;
    let bb = if store.show_bb {
        Some(bollinger_bands(&context_bars, 20, 2.0))
    } else {
        None
    };
    if let Some(ref b) = bb {
        for pt in &b.upper {
            if pt.time >= from_time && pt.value > max_p {
                max_p = pt.value;
            }
        }
        for pt in &b.lower {
            if pt.time >= from_time && pt.value < min_p {
                min_p = pt.value;
            }
        }
    }
    let pad = ((max_p - min_p) * 0.08).max(min_p.abs() * 0.0005).max(1e-4);
    min_p -= pad;
    max_p += pad;

    let vp = ChartViewport {
        price_rect: Rect::new(
            main_rect.x,
            main_rect.y + 22.0,
            main_rect.w,
            (main_rect.h - 22.0).max(20.0),
        ),
        min_price: min_p,
        max_price: max_p,
        bar_count: shown.len(),
        first_time: from_time,
        tf_secs: store.active_tf.interval_secs(),
    };
    store.viewport = vp;

    // 1. Horizontal price gridlines + right price scale labels.
    cx.canvas.fill_rect(price_axis_rect, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(price_axis_rect.x, area.y),
        Point::new(price_axis_rect.x, area.y + usable_h),
        pal::BORDER,
    );
    for row in 0..=5 {
        let frac = row as f64 / 5.0;
        let price = max_p - frac * (max_p - min_p);
        let y = vp.price_to_y(price);
        cx.canvas.draw_line(
            Point::new(main_rect.x, y),
            Point::new(main_rect.x + main_rect.w, y),
            pal::GRID,
        );
        let lbl = format_price(price);
        cx.draw_text_at_size(
            Point::new(price_axis_rect.x + 6.0, y - 6.0),
            &lbl,
            pal::TEXT_MUTED,
            10.5,
        );
    }

    // Vertical time gridlines + bottom timestamps.
    let step_px = vp.price_rect.w / (shown.len() as f32);
    let stride = (shown.len() / 6).max(1);
    let time_y = area.y + usable_h;
    cx.canvas.fill_rect(
        Rect::new(area.x, time_y, area.w, time_axis_h),
        pal::BG_PANEL,
    );
    cx.canvas.draw_line(
        Point::new(area.x, time_y),
        Point::new(area.x + area.w, time_y),
        pal::BORDER,
    );
    for (i, c) in shown.iter().enumerate() {
        if i % stride == 0 {
            let x = vp.bar_index_to_x(i);
            cx.canvas
                .draw_line(Point::new(x, area.y), Point::new(x, time_y), pal::GRID);
            let ts = format_utc_short(c.time, store.active_tf);
            cx.draw_text_at_size(Point::new(x - 18.0, time_y + 4.0), &ts, pal::TEXT_DIM, 10.0);
        }
    }

    // 2. Volume histogram along bottom 20% of main pane + Candlesticks.
    cx.canvas.push_clip(main_rect, Radii::ZERO);
    let vol_max_h = vp.price_rect.h * 0.20;
    let vol_bottom = vp.price_rect.y + vp.price_rect.h;
    let body_w = (step_px * 0.68).clamp(1.5, 16.0);

    for (i, c) in shown.iter().enumerate() {
        let cx_x = vp.bar_index_to_x(i);
        let bull = c.close >= c.open;
        let col = if bull { pal::BULL } else { pal::BEAR };
        let v_fill = if bull { pal::BULL_FILL } else { pal::BEAR_FILL };

        let vh = ((c.volume / max_vol) as f32 * vol_max_h).clamp(1.0, vol_max_h);
        cx.canvas.fill_rect(
            Rect::new(cx_x - body_w * 0.5, vol_bottom - vh, body_w, vh),
            v_fill,
        );

        let y_hi = vp.price_to_y(c.high);
        let y_lo = vp.price_to_y(c.low);
        cx.canvas
            .draw_line(Point::new(cx_x, y_hi), Point::new(cx_x, y_lo), col);

        let y_open = vp.price_to_y(c.open);
        let y_close = vp.price_to_y(c.close);
        let top = y_open.min(y_close);
        let h = (y_open - y_close).abs().max(1.2);
        cx.canvas
            .fill_rect(Rect::new(cx_x - body_w * 0.5, top, body_w, h), col);
    }

    // 3. Overlay Indicators (Bollinger Bands, VWAP, SMA, EMA).
    if let Some(ref b) = bb {
        paint_indicator_line(cx, &b.upper, &shown, &vp, pal::IND_BB);
        paint_indicator_line(cx, &b.middle, &shown, &vp, pal::IND_BB.with_alpha(150));
        paint_indicator_line(cx, &b.lower, &shown, &vp, pal::IND_BB);
    }
    if store.show_vwap {
        let session = if matches!(store.active_tf, Timeframe::D1 | Timeframe::W1) {
            0
        } else {
            86_400
        };
        let pts = vwap(&context_bars, session);
        paint_indicator_line(cx, &pts, &shown, &vp, pal::IND_VWAP);
    }
    if store.show_sma {
        let pts = sma(&context_bars, 20);
        paint_indicator_line(cx, &pts, &shown, &vp, pal::IND_SMA);
    }
    if store.show_ema {
        let pts = ema(&context_bars, 50);
        paint_indicator_line(cx, &pts, &shown, &vp, pal::IND_EMA);
    }

    // 4. Open Positions (Entry, SL, TP), Pending Orders, and Alert lines on chart.
    let sym = store.active_symbol;
    for pos in &store.core.engine.positions {
        if pos.symbol_id != sym {
            continue;
        }
        let entry = json::micro(pos.entry_micro);
        let col = if pos.side == Side::Long {
            pal::BULL
        } else {
            pal::BEAR
        };
        draw_price_level(
            cx,
            &vp,
            entry,
            col,
            &format!(
                "{} {:.3} ({:+.2})",
                pos.side.label(),
                json::micro(pos.qty_micro),
                json::micro(pos.unrealized_pnl_micro)
            ),
        );
        if pos.sl_micro > 0 {
            draw_price_level(cx, &vp, json::micro(pos.sl_micro), pal::BEAR, "SL");
        }
        if pos.tp_micro > 0 {
            draw_price_level(cx, &vp, json::micro(pos.tp_micro), pal::BULL, "TP");
        }
    }
    for ord in &store.core.engine.orders {
        if ord.symbol_id != sym {
            continue;
        }
        let p = if ord.limit_price_micro > 0 {
            json::micro(ord.limit_price_micro)
        } else {
            json::micro(ord.stop_price_micro)
        };
        if p > 0.0 {
            draw_price_level(
                cx,
                &vp,
                p,
                pal::ACCENT_BLUE,
                &format!("{} {}", ord.side.label(), ord.kind.label()),
            );
        }
    }
    let last_time = shown.last().map_or(0, |c| c.time);
    for alert in &store.core.alerts {
        if alert.symbol_id == sym {
            if let Some(lp) = line_price_at(alert, last_time) {
                draw_price_level(
                    cx,
                    &vp,
                    lp,
                    pal::ALERT_GOLD,
                    &format!("ALERT: {}", alert.label),
                );
            }
        }
    }

    // 5. User drawings (stored in time & price so they stay anchored across timeframes!).
    for d in &store.drawings {
        if d.symbol_id == sym {
            paint_drawing(cx, d, &shown, &vp);
        }
    }
    if let (Some((t1, p1)), Some(hp)) = (store.pending_anchor, store.hover_pos) {
        if vp.price_rect.contains(hp) {
            let h_idx = vp.x_to_bar_index(hp.x).min(shown.len() - 1);
            let p2 = if store.magnet {
                opentick_core::geometry::snap_price_to_ohlc(shown[h_idx], vp.y_to_price(hp.y))
            } else {
                vp.y_to_price(hp.y)
            };
            let preview = ChartDrawing {
                id: 0,
                symbol_id: sym,
                tool: store.active_tool,
                t1,
                p1,
                t2: shown[h_idx].time,
                p2,
                stop_price: p1 * 0.995,
                text: alloc::string::String::new(),
            };
            paint_drawing(cx, &preview, &shown, &vp);
        }
    }
    cx.canvas.pop_clip();

    // 6. Bid / Ask / Last tags on right price axis.
    let m = &store.core.markets[store.active_market_idx()];
    let (bid, ask) = quote(m);
    paint_axis_tag(
        cx,
        price_axis_rect,
        vp.price_to_y(ask),
        &format_price(ask),
        pal::BEAR.with_alpha(190),
    );
    paint_axis_tag(
        cx,
        price_axis_rect,
        vp.price_to_y(bid),
        &format_price(bid),
        pal::BULL.with_alpha(190),
    );
    let last_col = if shown.last().is_none_or(|c| c.close >= c.open) {
        pal::BULL
    } else {
        pal::BEAR
    };
    paint_axis_tag(
        cx,
        price_axis_rect,
        vp.price_to_y(m.last_price),
        &format_price(m.last_price),
        last_col,
    );

    // 7. Sub-panes (RSI / Stochastic & MACD / ATR).
    let mut cur_y = area.y + main_h;
    if store.osc_top != OscPaneTop::Off {
        let pane = Rect::new(area.x, cur_y, plot_w, osc_h);
        let axis = Rect::new(area.x + plot_w, cur_y, AXIS_W, osc_h);
        paint_top_osc(cx, pane, axis, store.osc_top, &context_bars, &shown, &vp);
        cur_y += osc_h;
    }
    if store.osc_bottom != OscPaneBottom::Off {
        let pane = Rect::new(area.x, cur_y, plot_w, osc_h);
        let axis = Rect::new(area.x + plot_w, cur_y, AXIS_W, osc_h);
        paint_bottom_osc(cx, pane, axis, store.osc_bottom, &context_bars, &shown, &vp);
    }

    // 8. Crosshair + live OHLCV legend at top-left of main chart.
    let mut inspected = *shown.last().unwrap();
    if let Some(hp) = store.hover_pos {
        let chart_union = Rect::new(area.x, area.y, plot_w, usable_h);
        if chart_union.contains(hp) {
            let b_idx = vp.x_to_bar_index(hp.x).min(shown.len() - 1);
            inspected = shown[b_idx];
            let snap_x = vp.bar_index_to_x(b_idx);
            cx.canvas.draw_line(
                Point::new(snap_x, area.y),
                Point::new(snap_x, area.y + usable_h),
                pal::CROSSHAIR,
            );
            cx.canvas.draw_line(
                Point::new(area.x, hp.y),
                Point::new(area.x + plot_w, hp.y),
                pal::CROSSHAIR,
            );
            if vp.price_rect.contains(hp) {
                let hp_price = vp.y_to_price(hp.y);
                paint_axis_tag(
                    cx,
                    price_axis_rect,
                    hp.y,
                    &format_price(hp_price),
                    pal::BG_ACTIVE,
                );
            }
        }
    }

    let ohlc = format!(
        "{} · {}   O {}   H {}   L {}   C {}   Vol {:.1}",
        m.instrument.symbol,
        store.active_tf.label(),
        format_price(inspected.open),
        format_price(inspected.high),
        format_price(inspected.low),
        format_price(inspected.close),
        inspected.volume
    );
    let ohlc_col = if inspected.close >= inspected.open {
        pal::BULL
    } else {
        pal::BEAR
    };
    cx.canvas.fill_rect(
        Rect::new(
            main_rect.x + 6.0,
            main_rect.y + 3.0,
            (main_rect.w - 12.0).min(560.0),
            18.0,
        ),
        pal::BG_MAIN.with_alpha(210),
    );
    cx.draw_text_at_size(
        Point::new(main_rect.x + 10.0, main_rect.y + 5.0),
        &ohlc,
        ohlc_col,
        11.0,
    );
}

fn paint_indicator_line(
    cx: &mut RenderCtx<'_>,
    pts: &[IndicatorPoint],
    shown: &[Candle],
    vp: &ChartViewport,
    color: Color,
) {
    if pts.is_empty() || shown.is_empty() {
        return;
    }
    let from = shown[0].time;
    let mut prev: Option<Point> = None;
    for pt in pts {
        if pt.time < from || !pt.value.is_finite() {
            continue;
        }
        if let Some(idx) = find_bar_index(shown, pt.time) {
            if shown[idx].time == pt.time {
                let p = Point::new(vp.bar_index_to_x(idx), vp.price_to_y(pt.value));
                if let Some(a) = prev {
                    cx.canvas.stroke_line(a, p, 1.4, color);
                }
                prev = Some(p);
            }
        }
    }
}

fn draw_price_level(
    cx: &mut RenderCtx<'_>,
    vp: &ChartViewport,
    price: f64,
    color: Color,
    tag: &str,
) {
    let y = vp.price_to_y(price);
    if y < vp.price_rect.y || y > vp.price_rect.y + vp.price_rect.h {
        return;
    }
    cx.canvas.draw_line(
        Point::new(vp.price_rect.x, y),
        Point::new(vp.price_rect.x + vp.price_rect.w, y),
        color.with_alpha(190),
    );
    let badge_w = (tag.len() as f32 * 6.2 + 10.0).min(220.0);
    let bx = vp.price_rect.x + vp.price_rect.w - badge_w - 6.0;
    cx.canvas
        .fill_rect(Rect::new(bx, y - 8.0, badge_w, 15.0), color.with_alpha(220));
    cx.draw_text_at_size(Point::new(bx + 4.0, y - 6.0), tag, pal::BG_MAIN, 10.0);
}

fn paint_axis_tag(cx: &mut RenderCtx<'_>, axis: Rect, y: f32, label: &str, bg: Color) {
    let clamped_y = y.clamp(axis.y + 8.0, axis.y + axis.h - 10.0);
    cx.canvas.fill_rect(
        Rect::new(axis.x + 2.0, clamped_y - 8.0, axis.w - 4.0, 16.0),
        bg,
    );
    cx.draw_text_at_size(
        Point::new(axis.x + 6.0, clamped_y - 6.0),
        label,
        pal::TEXT_PRIMARY,
        10.5,
    );
}

fn time_to_x(t: u64, shown: &[Candle], vp: &ChartViewport) -> f32 {
    match find_bar_index(shown, t) {
        Some(i) => vp.bar_index_to_x(i),
        None => vp.price_rect.x,
    }
}

fn paint_drawing(cx: &mut RenderCtx<'_>, d: &ChartDrawing, shown: &[Candle], vp: &ChartViewport) {
    let x1 = time_to_x(d.t1, shown, vp);
    let y1 = vp.price_to_y(d.p1);
    let x2 = time_to_x(d.t2, shown, vp);
    let y2 = vp.price_to_y(d.p2);

    match d.tool {
        ChartTool::Horizontal => {
            cx.canvas.stroke_line(
                Point::new(vp.price_rect.x, y1),
                Point::new(vp.price_rect.x + vp.price_rect.w, y1),
                1.5,
                pal::ALERT_GOLD,
            );
        }
        ChartTool::Vertical => {
            cx.canvas.stroke_line(
                Point::new(x1, vp.price_rect.y),
                Point::new(x1, vp.price_rect.y + vp.price_rect.h),
                1.5,
                pal::ACCENT_BLUE,
            );
        }
        ChartTool::Trendline => {
            cx.canvas.stroke_line(
                Point::new(x1, y1),
                Point::new(x2, y2),
                1.8,
                pal::ACCENT_BLUE,
            );
        }
        ChartTool::Ray | ChartTool::Extended => {
            let dx = x2 - x1;
            let dy = y2 - y1;
            if dx.abs() < 0.5 {
                cx.canvas
                    .stroke_line(Point::new(x1, y1), Point::new(x2, y2), 1.6, pal::IND_SMA);
            } else {
                let slope = dy / dx;
                let left_x = if d.tool == ChartTool::Extended || dx < 0.0 {
                    vp.price_rect.x
                } else {
                    x1
                };
                let right_x = if d.tool == ChartTool::Extended || dx > 0.0 {
                    vp.price_rect.x + vp.price_rect.w
                } else {
                    x1
                };
                let ly = y1 + slope * (left_x - x1);
                let ry = y1 + slope * (right_x - x1);
                cx.canvas.stroke_line(
                    Point::new(left_x, ly),
                    Point::new(right_x, ry),
                    1.6,
                    pal::IND_SMA,
                );
            }
        }
        ChartTool::Rectangle | ChartTool::Measure => {
            let rx = x1.min(x2);
            let ry = y1.min(y2);
            let rw = (x2 - x1).abs().max(2.0);
            let rh = (y2 - y1).abs().max(2.0);
            cx.canvas
                .fill_rect(Rect::new(rx, ry, rw, rh), pal::ACCENT_BLUE.with_alpha(38));
            cx.canvas.draw_line(
                Point::new(rx, ry),
                Point::new(rx + rw, ry),
                pal::ACCENT_BLUE,
            );
            cx.canvas.draw_line(
                Point::new(rx, ry + rh),
                Point::new(rx + rw, ry + rh),
                pal::ACCENT_BLUE,
            );
            if d.tool == ChartTool::Measure && d.p1 > 0.0 {
                let pct = (d.p2 - d.p1) / d.p1 * 100.0;
                let lbl = format!("{:+.2} ({:+.2}%)", d.p2 - d.p1, pct);
                cx.draw_text_at_size(
                    Point::new(rx + 4.0, ry + 4.0),
                    &lbl,
                    pal::TEXT_PRIMARY,
                    10.5,
                );
            }
        }
        ChartTool::FibRetracement => {
            let rx = x1.min(x2);
            let rw = (x2 - x1).abs().max(40.0);
            for &(lvl, col) in &[
                (0.0, pal::TEXT_MUTED),
                (0.236, pal::BEAR),
                (0.382, pal::IND_EMA),
                (0.5, pal::BULL),
                (0.618, pal::IND_VWAP),
                (0.786, pal::IND_BB),
                (1.0, pal::TEXT_MUTED),
            ] {
                let p = d.p1 + (d.p2 - d.p1) * lvl;
                let y = vp.price_to_y(p);
                cx.canvas.draw_line(
                    Point::new(rx, y),
                    Point::new(rx + rw, y),
                    col.with_alpha(200),
                );
                let tag = format!("{:.3} ({})", lvl, format_price(p));
                cx.draw_text_at_size(Point::new(rx + 4.0, y - 11.0), &tag, col, 9.5);
            }
        }
        ChartTool::LongPosition | ChartTool::ShortPosition => {
            let rx = x1.min(x2);
            let rw = (x2 - x1).abs().max(48.0);
            let y_stop = vp.price_to_y(d.stop_price);
            let tp_top = y1.min(y2);
            let tp_h = (y2 - y1).abs().max(2.0);
            let sl_top = y1.min(y_stop);
            let sl_h = (y_stop - y1).abs().max(2.0);
            cx.canvas
                .fill_rect(Rect::new(rx, tp_top, rw, tp_h), pal::BULL_FILL);
            cx.canvas
                .fill_rect(Rect::new(rx, sl_top, rw, sl_h), pal::BEAR_FILL);
            cx.canvas.draw_line(
                Point::new(rx, y1),
                Point::new(rx + rw, y1),
                pal::TEXT_PRIMARY,
            );
            let risk = (d.p1 - d.stop_price).abs().max(1e-9);
            let rr = (d.p2 - d.p1).abs() / risk;
            cx.draw_text_at_size(
                Point::new(rx + 4.0, tp_top + 3.0),
                &format!("R:R {:.2}", rr),
                pal::TEXT_PRIMARY,
                10.0,
            );
        }
        ChartTool::TextNote => {
            cx.canvas.fill_rect(
                Rect::new(x1, y1 - 16.0, 120.0, 16.0),
                pal::BG_ACTIVE.with_alpha(230),
            );
            cx.draw_text_at_size(
                Point::new(x1 + 4.0, y1 - 14.0),
                &d.text,
                pal::ALERT_GOLD,
                10.0,
            );
        }
        ChartTool::Crosshair => {}
    }
}

fn paint_top_osc(
    cx: &mut RenderCtx<'_>,
    pane: Rect,
    axis: Rect,
    kind: OscPaneTop,
    context: &[Candle],
    shown: &[Candle],
    vp: &ChartViewport,
) {
    cx.canvas.fill_rect(pane, pal::BG_MAIN);
    cx.canvas.fill_rect(axis, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(pane.x, pane.y),
        Point::new(axis.x + axis.w, pane.y),
        pal::BORDER,
    );
    let osc_vp = ChartViewport {
        price_rect: Rect::new(pane.x, pane.y + 14.0, pane.w, (pane.h - 18.0).max(16.0)),
        min_price: 0.0,
        max_price: 100.0,
        ..*vp
    };
    for lvl in [30.0, 50.0, 70.0] {
        let y = osc_vp.price_to_y(lvl);
        cx.canvas.draw_line(
            Point::new(pane.x, y),
            Point::new(pane.x + pane.w, y),
            pal::GRID,
        );
        cx.draw_text_at_size(
            Point::new(axis.x + 6.0, y - 5.0),
            &format!("{lvl:.0}"),
            pal::TEXT_DIM,
            9.5,
        );
    }
    cx.canvas.push_clip(pane, Radii::ZERO);
    match kind {
        OscPaneTop::Rsi => {
            let pts = rsi(context, 14);
            paint_indicator_line(cx, &pts, shown, &osc_vp, pal::IND_RSI);
            let last_v = pts.last().map_or(50.0, |p| p.value);
            cx.draw_text_at_size(
                Point::new(pane.x + 8.0, pane.y + 2.0),
                &format!("RSI(14)  {last_v:.2}"),
                pal::IND_RSI,
                10.0,
            );
        }
        OscPaneTop::Stochastic => {
            let st = stochastic(context, 14, 3);
            paint_indicator_line(cx, &st.k, shown, &osc_vp, pal::IND_SMA);
            paint_indicator_line(cx, &st.d, shown, &osc_vp, pal::IND_EMA);
            let kv = st.k.last().map_or(50.0, |p| p.value);
            let dv = st.d.last().map_or(50.0, |p| p.value);
            cx.draw_text_at_size(
                Point::new(pane.x + 8.0, pane.y + 2.0),
                &format!("Stoch(14,3)  %K {kv:.1}  %D {dv:.1}"),
                pal::IND_SMA,
                10.0,
            );
        }
        OscPaneTop::Off => {}
    }
    cx.canvas.pop_clip();
}

fn paint_bottom_osc(
    cx: &mut RenderCtx<'_>,
    pane: Rect,
    axis: Rect,
    kind: OscPaneBottom,
    context: &[Candle],
    shown: &[Candle],
    vp: &ChartViewport,
) {
    cx.canvas.fill_rect(pane, pal::BG_MAIN);
    cx.canvas.fill_rect(axis, pal::BG_PANEL);
    cx.canvas.draw_line(
        Point::new(pane.x, pane.y),
        Point::new(axis.x + axis.w, pane.y),
        pal::BORDER,
    );
    cx.canvas.push_clip(pane, Radii::ZERO);
    let from = shown[0].time;
    match kind {
        OscPaneBottom::Macd => {
            let m = macd(context, 12, 26, 9);
            let mut max_abs = 1e-6_f64;
            for pt in m
                .macd
                .iter()
                .chain(m.signal.iter())
                .chain(m.histogram.iter())
            {
                if pt.time >= from && pt.value.abs() > max_abs {
                    max_abs = pt.value.abs();
                }
            }
            max_abs *= 1.15;
            let osc_vp = ChartViewport {
                price_rect: Rect::new(pane.x, pane.y + 14.0, pane.w, (pane.h - 18.0).max(16.0)),
                min_price: -max_abs,
                max_price: max_abs,
                ..*vp
            };
            let zero_y = osc_vp.price_to_y(0.0);
            cx.canvas.draw_line(
                Point::new(pane.x, zero_y),
                Point::new(pane.x + pane.w, zero_y),
                pal::GRID,
            );
            let bw = ((pane.w / shown.len() as f32) * 0.55).clamp(1.2, 10.0);
            for pt in &m.histogram {
                if pt.time >= from {
                    if let Some(idx) = find_bar_index(shown, pt.time) {
                        if shown[idx].time == pt.time {
                            let x = osc_vp.bar_index_to_x(idx);
                            let y = osc_vp.price_to_y(pt.value);
                            let col = if pt.value >= 0.0 {
                                pal::BULL.with_alpha(150)
                            } else {
                                pal::BEAR.with_alpha(150)
                            };
                            cx.canvas.fill_rect(
                                Rect::new(
                                    x - bw * 0.5,
                                    y.min(zero_y),
                                    bw,
                                    (y - zero_y).abs().max(1.0),
                                ),
                                col,
                            );
                        }
                    }
                }
            }
            paint_indicator_line(cx, &m.macd, shown, &osc_vp, pal::ACCENT_BLUE);
            paint_indicator_line(cx, &m.signal, shown, &osc_vp, pal::IND_EMA);
            let mv = m.macd.last().map_or(0.0, |p| p.value);
            let sv = m.signal.last().map_or(0.0, |p| p.value);
            cx.draw_text_at_size(
                Point::new(pane.x + 8.0, pane.y + 2.0),
                &format!("MACD(12,26,9)  {mv:+.2} / {sv:+.2}"),
                pal::ACCENT_BLUE,
                10.0,
            );
        }
        OscPaneBottom::Atr => {
            let pts = atr(context, 14);
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for pt in &pts {
                if pt.time >= from {
                    if pt.value < lo {
                        lo = pt.value;
                    }
                    if pt.value > hi {
                        hi = pt.value;
                    }
                }
            }
            if !lo.is_finite() || hi <= lo {
                lo = 0.0;
                hi = 1.0;
            }
            let osc_vp = ChartViewport {
                price_rect: Rect::new(pane.x, pane.y + 14.0, pane.w, (pane.h - 18.0).max(16.0)),
                min_price: lo * 0.95,
                max_price: hi * 1.05,
                ..*vp
            };
            paint_indicator_line(cx, &pts, shown, &osc_vp, pal::IND_ATR);
            let av = pts.last().map_or(0.0, |p| p.value);
            cx.draw_text_at_size(
                Point::new(pane.x + 8.0, pane.y + 2.0),
                &format!("ATR(14)  {av:.4}"),
                pal::IND_ATR,
                10.0,
            );
        }
        OscPaneBottom::Off => {}
    }
    cx.canvas.pop_clip();
}

pub fn format_price(p: f64) -> alloc::string::String {
    if p.abs() >= 1000.0 {
        format!("{p:.2}")
    } else if p.abs() >= 10.0 {
        format!("{p:.3}")
    } else {
        format!("{p:.4}")
    }
}

fn format_utc_short(sec: u64, tf: Timeframe) -> alloc::string::String {
    let day_of_epoch = sec / 86_400;
    let sod = sec % 86_400;
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    if matches!(tf, Timeframe::D1 | Timeframe::W1) {
        let m = ((day_of_epoch / 30) % 12) + 1;
        let d = (day_of_epoch % 30) + 1;
        format!("{m:02}/{d:02}")
    } else {
        format!("{hh:02}:{mm:02}")
    }
}
