// SPDX-License-Identifier: MIT
// Ported from https://github.com/RitOnchain/opentick (MIT License, Copyright (c) 2026 RitOnchain).
//! Interactive application state, hit-test registry, drawing tool state, and order ticket draft
//! for the Native Lipos Desktop Trading Terminal.

use alloc::{format, string::String, vec::Vec};
use lipos::event::{KeyCode, MouseButton};
use lipos::layout::{Point, Rect};
use opentick_core::geometry::{
    snap_price_to_ohlc, AlertLine, ChartDrawing, ChartTool, DrawingKind,
};
use opentick_core::json;
use opentick_core::replay::ReplayState;
use opentick_core::series::tail;
use opentick_core::state::{bars_for, remember_replay_time, replay_cutoff, to_micro, AppState};
use opentick_core::types::{Candle, OrderKind, Side, Timeframe, PRICE_SCALE};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OscPaneTop {
    Rsi,
    Stochastic,
    Off,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OscPaneBottom {
    Macd,
    Atr,
    Off,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BlotterTab {
    Positions,
    Orders,
    History,
    Alerts,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReplayCmd {
    ToggleStartStop,
    PlayPause,
    Step,
    CycleSpeed,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum HitTarget {
    SelectSymbol(u32),
    SelectTimeframe(Timeframe),
    ToggleSma,
    ToggleEma,
    ToggleBb,
    ToggleVwap,
    CycleTopOsc,
    CycleBottomOsc,
    SelectTool(ChartTool),
    ToggleMagnet,
    ArmAlertFromDrawing,
    ClearDrawings,
    Replay(ReplayCmd),
    ZoomIn,
    ZoomOut,
    ResetView,
    SelectOrderKind(OrderKind),
    StepQty(i32),
    QuickMarginPct(u32),
    StepPriceOffset(i32),
    StepStopOffset(i32),
    StepSlTicks(i32),
    StepTpTicks(i32),
    SubmitOrder(Side),
    ResetAccount,
    SelectBlotter(BlotterTab),
    ClosePositionFull(u64),
    ClosePositionHalf(u64),
    CancelOrder(u64),
    DeleteAlert(u64),
}

/// Screen mapping of the main candlestick pane from the most recent frame, used for click/hover/drag.
#[derive(Copy, Clone, Debug, Default)]
pub struct ChartViewport {
    pub price_rect: Rect,
    pub min_price: f64,
    pub max_price: f64,
    pub bar_count: usize,
    pub first_time: u64,
    pub tf_secs: u64,
}

impl ChartViewport {
    pub fn y_to_price(&self, y: f32) -> f64 {
        if self.price_rect.h <= 1.0 {
            return self.min_price;
        }
        let ratio = ((y - self.price_rect.y) / self.price_rect.h).clamp(0.0, 1.0) as f64;
        self.max_price - ratio * (self.max_price - self.min_price)
    }

    pub fn price_to_y(&self, price: f64) -> f32 {
        let span = (self.max_price - self.min_price).max(1e-9);
        let ratio = ((self.max_price - price) / span) as f32;
        self.price_rect.y + ratio * self.price_rect.h
    }

    pub fn x_to_bar_index(&self, x: f32) -> usize {
        if self.bar_count == 0 || self.price_rect.w <= 1.0 {
            return 0;
        }
        let ratio = ((x - self.price_rect.x) / self.price_rect.w).clamp(0.0, 0.9999);
        ((ratio * self.bar_count as f32) as usize).min(self.bar_count - 1)
    }

    pub fn bar_index_to_x(&self, idx: usize) -> f32 {
        if self.bar_count == 0 {
            return self.price_rect.x;
        }
        let step = self.price_rect.w / (self.bar_count as f32);
        self.price_rect.x + (idx as f32 + 0.5) * step
    }
}

pub struct GuiStore {
    pub core: AppState,
    pub active_symbol: u32,
    pub active_tf: Timeframe,
    pub visible_bars: usize,
    pub pan_right_bars: usize,

    // Indicator visibility
    pub show_sma: bool,
    pub show_ema: bool,
    pub show_bb: bool,
    pub show_vwap: bool,
    pub osc_top: OscPaneTop,
    pub osc_bottom: OscPaneBottom,

    // Drawing tools & interaction
    pub active_tool: ChartTool,
    pub magnet: bool,
    pub drawings: Vec<ChartDrawing>,
    pub next_drawing_id: u64,
    pub pending_anchor: Option<(u64, f64)>,
    pub hover_pos: Option<Point>,
    pub drag_origin: Option<(f32, usize)>,

    // Order ticket draft (tick-aligned offsets so limit/stop/SL/TP always sit on valid instrument ticks)
    pub order_kind: OrderKind,
    pub qty_steps: i64,
    pub limit_offset_ticks: i64,
    pub stop_offset_ticks: i64,
    pub sl_ticks: i64,
    pub tp_ticks: i64,

    pub blotter_tab: BlotterTab,
    pub status_banner: String,
    pub last_event_seq: u64,

    // Populated each paint pass for exact hit-testing
    pub hits: Vec<(Rect, HitTarget)>,
    pub viewport: ChartViewport,
}

impl GuiStore {
    pub fn new(now_ms: u64, compact: bool) -> Self {
        let core = if compact {
            AppState::with_history(now_ms, 3 * 1_440, 180)
        } else {
            AppState::new(now_ms)
        };
        Self {
            core,
            active_symbol: 1,
            active_tf: Timeframe::M15,
            visible_bars: 96,
            pan_right_bars: 0,
            show_sma: true,
            show_ema: true,
            show_bb: false,
            show_vwap: true,
            osc_top: OscPaneTop::Rsi,
            osc_bottom: OscPaneBottom::Macd,
            active_tool: ChartTool::Crosshair,
            magnet: true,
            drawings: Vec::new(),
            next_drawing_id: 1,
            pending_anchor: None,
            hover_pos: None,
            drag_origin: None,
            order_kind: OrderKind::Market,
            qty_steps: 10, // 0.10 BTC / 1.0 ETH / 10 SOL / 1000 XRP scaled per symbol
            limit_offset_ticks: -20,
            stop_offset_ticks: 20,
            sl_ticks: 50,
            tp_ticks: 100,
            blotter_tab: BlotterTab::Positions,
            status_banner: String::from(
                "LIVE · CELLOS NATIVE LIPOS ENGINE ($100,000 PAPER ACCOUNT)",
            ),
            last_event_seq: 0,
            hits: Vec::with_capacity(96),
            viewport: ChartViewport::default(),
        }
    }

    pub fn unit_step_micro(&self) -> i64 {
        match self.active_symbol {
            1 => 10_000,      // 0.01 BTC per step (10 steps = 0.10 BTC)
            2 => 100_000,     // 0.10 ETH per step (10 steps = 1.00 ETH)
            3 => 1_000_000,   // 1.00 SOL per step (10 steps = 10.0 SOL)
            _ => 100_000_000, // 100 XRP per step (10 steps = 1000 XRP)
        }
    }

    pub fn draft_qty_micro(&self) -> i64 {
        self.qty_steps.max(1) * self.unit_step_micro()
    }

    pub fn active_market_idx(&self) -> usize {
        self.core.market_index(self.active_symbol).unwrap_or(0)
    }

    pub fn active_tick_micro(&self) -> i64 {
        self.core.markets[self.active_market_idx()]
            .instrument
            .tick_size_micro
            .max(1)
    }

    pub fn snapped_last_micro(&self) -> i64 {
        let m = &self.core.markets[self.active_market_idx()];
        let tick = m.instrument.tick_size_micro.max(1);
        (to_micro(m.last_price) / tick) * tick
    }

    /// Returns `(context_bars_for_indicators, shown_bars_in_viewport)`.
    pub fn current_bars(&self) -> (Vec<Candle>, Vec<Candle>) {
        let m = &self.core.markets[self.active_market_idx()];
        let cutoff = replay_cutoff(m);
        let all = bars_for(m, self.active_tf, cutoff);
        let end = all.len().saturating_sub(self.pan_right_bars);
        let slice = &all[..end];
        let context = tail(slice, self.visible_bars + 300);
        let shown = tail(slice, self.visible_bars);
        (context, shown)
    }

    pub fn tick(&mut self, now_ms: u64) {
        self.core.tick(now_ms);
        for ev in &self.core.events {
            if ev.seq > self.last_event_seq {
                self.last_event_seq = ev.seq;
                if ev.json.contains("\"type\":\"alert\"") {
                    self.status_banner = format!("ALERT FIRED: {}", ev.json);
                } else if ev.json.contains("\"type\":\"close\"") {
                    self.status_banner = String::from("AUTO-CLOSE TRIGGERED (SL/TP/LIQUIDATION)");
                } else if ev.json.contains("\"type\":\"rejected\"") {
                    self.status_banner =
                        String::from("PENDING ORDER REJECTED: INSUFFICIENT MARGIN");
                }
            }
        }
    }

    pub fn on_pointer_press(&mut self, pos: Point, button: MouseButton, now_ms: u64) -> bool {
        if button == MouseButton::Right {
            self.pending_anchor = None;
            self.active_tool = ChartTool::Crosshair;
            return true;
        }
        if button != MouseButton::Left {
            return false;
        }
        // Check UI control hit targets first (latest painted wins).
        for &(rect, target) in self.hits.iter().rev() {
            if rect.contains(pos) {
                self.apply_hit(target, now_ms);
                return true;
            }
        }
        // Inside main chart price area: either place drawing point or start pan drag.
        if self.viewport.price_rect.contains(pos) {
            if self.active_tool == ChartTool::Crosshair {
                self.drag_origin = Some((pos.x, self.pan_right_bars));
            } else {
                self.place_drawing_point(pos);
            }
            return true;
        }
        false
    }

    pub fn on_pointer_move(&mut self, pos: Point) -> bool {
        let prev = self.hover_pos;
        self.hover_pos = if pos.x >= 0.0 && pos.y >= 0.0 {
            Some(pos)
        } else {
            None
        };
        if let Some((start_x, start_pan)) = self.drag_origin {
            if self.viewport.price_rect.w > 10.0 && self.viewport.bar_count > 0 {
                let px_per_bar =
                    (self.viewport.price_rect.w / self.viewport.bar_count as f32).max(2.0);
                let delta_bars = ((pos.x - start_x) / px_per_bar) as isize;
                let next_pan = (start_pan as isize + delta_bars).clamp(0, 20_000) as usize;
                self.pan_right_bars = next_pan;
            }
            return true;
        }
        prev != self.hover_pos
    }

    pub fn on_pointer_release(&mut self) -> bool {
        self.drag_origin.take().is_some()
    }

    pub fn on_scroll(&mut self, pos: Point, delta_y: f32) -> bool {
        if !self.viewport.price_rect.contains(pos) {
            return false;
        }
        if delta_y > 0.0 {
            self.visible_bars = (self.visible_bars * 4 / 5).clamp(20, 320);
        } else if delta_y < 0.0 {
            self.visible_bars = (self.visible_bars * 5 / 4).clamp(20, 320);
        }
        true
    }

    pub fn on_key(&mut self, code: KeyCode, now_ms: u64) -> bool {
        match code {
            KeyCode::Char('1') => self.apply_hit(HitTarget::SelectSymbol(1), now_ms),
            KeyCode::Char('2') => self.apply_hit(HitTarget::SelectSymbol(2), now_ms),
            KeyCode::Char('3') => self.apply_hit(HitTarget::SelectSymbol(3), now_ms),
            KeyCode::Char('4') => self.apply_hit(HitTarget::SelectSymbol(4), now_ms),
            KeyCode::Char('+') | KeyCode::Char('=') => self.apply_hit(HitTarget::ZoomIn, now_ms),
            KeyCode::Char('-') => self.apply_hit(HitTarget::ZoomOut, now_ms),
            KeyCode::Char('b') => self.apply_hit(HitTarget::SubmitOrder(Side::Long), now_ms),
            KeyCode::Char('s') => self.apply_hit(HitTarget::SubmitOrder(Side::Short), now_ms),
            KeyCode::Space => self.apply_hit(HitTarget::Replay(ReplayCmd::PlayPause), now_ms),
            KeyCode::Escape => {
                self.pending_anchor = None;
                self.active_tool = ChartTool::Crosshair;
            }
            KeyCode::Left => {
                self.pan_right_bars = (self.pan_right_bars + 5).min(20_000);
            }
            KeyCode::Right => {
                self.pan_right_bars = self.pan_right_bars.saturating_sub(5);
            }
            _ => return false,
        }
        true
    }

    fn place_drawing_point(&mut self, pos: Point) {
        let (_, shown) = self.current_bars();
        if shown.is_empty() {
            return;
        }
        let idx = self.viewport.x_to_bar_index(pos.x).min(shown.len() - 1);
        let bar = shown[idx];
        let raw_price = self.viewport.y_to_price(pos.y);
        let price = if self.magnet {
            snap_price_to_ohlc(bar, raw_price)
        } else {
            raw_price
        };
        let time = bar.time;

        if !self.active_tool.needs_two_points() {
            let id = self.next_drawing_id;
            self.next_drawing_id += 1;
            self.drawings.push(ChartDrawing {
                id,
                symbol_id: self.active_symbol,
                tool: self.active_tool,
                t1: time,
                p1: price,
                t2: time,
                p2: price,
                stop_price: price,
                text: format!("Note #{id} @ {:.2}", price),
            });
            self.status_banner =
                format!("Placed {} @ {:.2}", self.active_tool.short_label(), price);
            return;
        }

        if let Some((t1, p1)) = self.pending_anchor.take() {
            let id = self.next_drawing_id;
            self.next_drawing_id += 1;
            let stop_price = match self.active_tool {
                ChartTool::LongPosition => {
                    let reward = (price - p1).abs().max(p1 * 0.005);
                    p1 - reward * 0.5
                }
                ChartTool::ShortPosition => {
                    let reward = (p1 - price).abs().max(p1 * 0.005);
                    p1 + reward * 0.5
                }
                _ => p1,
            };
            self.drawings.push(ChartDrawing {
                id,
                symbol_id: self.active_symbol,
                tool: self.active_tool,
                t1,
                p1,
                t2: time,
                p2: price,
                stop_price,
                text: String::new(),
            });
            self.status_banner = format!(
                "Completed {} ({:.2} -> {:.2})",
                self.active_tool.short_label(),
                p1,
                price
            );
        } else {
            self.pending_anchor = Some((time, price));
            self.status_banner = format!(
                "{}: anchor #1 set @ {:.2} — click second point",
                self.active_tool.short_label(),
                price
            );
        }
    }

    pub fn apply_hit(&mut self, target: HitTarget, now_ms: u64) {
        match target {
            HitTarget::SelectSymbol(sym) => {
                self.active_symbol = sym;
                self.pan_right_bars = 0;
                self.pending_anchor = None;
            }
            HitTarget::SelectTimeframe(tf) => {
                self.active_tf = tf;
                self.pan_right_bars = 0;
                self.pending_anchor = None;
            }
            HitTarget::ToggleSma => self.show_sma = !self.show_sma,
            HitTarget::ToggleEma => self.show_ema = !self.show_ema,
            HitTarget::ToggleBb => self.show_bb = !self.show_bb,
            HitTarget::ToggleVwap => self.show_vwap = !self.show_vwap,
            HitTarget::CycleTopOsc => {
                self.osc_top = match self.osc_top {
                    OscPaneTop::Rsi => OscPaneTop::Stochastic,
                    OscPaneTop::Stochastic => OscPaneTop::Off,
                    OscPaneTop::Off => OscPaneTop::Rsi,
                };
            }
            HitTarget::CycleBottomOsc => {
                self.osc_bottom = match self.osc_bottom {
                    OscPaneBottom::Macd => OscPaneBottom::Atr,
                    OscPaneBottom::Atr => OscPaneBottom::Off,
                    OscPaneBottom::Off => OscPaneBottom::Macd,
                };
            }
            HitTarget::SelectTool(tool) => {
                self.active_tool = tool;
                self.pending_anchor = None;
            }
            HitTarget::ToggleMagnet => self.magnet = !self.magnet,
            HitTarget::ArmAlertFromDrawing => {
                let sym = self.active_symbol;
                if let Some(d) = self
                    .drawings
                    .iter()
                    .rev()
                    .find(|d| {
                        d.symbol_id == sym
                            && matches!(
                                d.tool,
                                ChartTool::Horizontal
                                    | ChartTool::Trendline
                                    | ChartTool::Ray
                                    | ChartTool::Extended
                            )
                    })
                    .cloned()
                {
                    let id = self.core.next_alert_id;
                    self.core.next_alert_id += 1;
                    let line = match d.tool {
                        ChartTool::Horizontal => {
                            AlertLine::horizontal(id, sym, d.p1, format!("HLine #{id}"))
                        }
                        ChartTool::Trendline => AlertLine::trendline(
                            id,
                            sym,
                            d.t1,
                            d.p1,
                            d.t2,
                            d.p2,
                            DrawingKind::Trendline,
                            format!("Trend #{id}"),
                        ),
                        ChartTool::Ray => AlertLine::trendline(
                            id,
                            sym,
                            d.t1,
                            d.p1,
                            d.t2,
                            d.p2,
                            DrawingKind::Ray,
                            format!("Ray #{id}"),
                        ),
                        _ => AlertLine::trendline(
                            id,
                            sym,
                            d.t1,
                            d.p1,
                            d.t2,
                            d.p2,
                            DrawingKind::Extended,
                            format!("Ext #{id}"),
                        ),
                    };
                    if d.tool == ChartTool::Horizontal || d.t1 != d.t2 {
                        self.core.alerts.push(line);
                        self.blotter_tab = BlotterTab::Alerts;
                        self.status_banner = format!("Armed price alert #{id}");
                    }
                } else {
                    // Fallback: arm horizontal alert 0.2% above current price.
                    let tick = self.active_tick_micro();
                    let p_micro = ((self.snapped_last_micro() * 1002 / 1000) / tick) * tick;
                    let id = self.core.next_alert_id;
                    self.core.next_alert_id += 1;
                    let price = json::micro(p_micro);
                    self.core.alerts.push(AlertLine::horizontal(
                        id,
                        sym,
                        price,
                        format!("Level {:.2}", price),
                    ));
                    self.blotter_tab = BlotterTab::Alerts;
                    self.status_banner = format!("Armed horizontal alert #{id} @ {:.2}", price);
                }
            }
            HitTarget::ClearDrawings => {
                let sym = self.active_symbol;
                self.drawings.retain(|d| d.symbol_id != sym);
                self.pending_anchor = None;
            }
            HitTarget::Replay(cmd) => {
                let idx = self.active_market_idx();
                let tf = self.active_tf;
                let m = &mut self.core.markets[idx];
                match cmd {
                    ReplayCmd::ToggleStartStop => {
                        if m.replay.state == ReplayState::Off {
                            let len = bars_for(m, tf, None).len();
                            m.replay_tf = tf;
                            m.replay.len = len;
                            m.replay.start(len.saturating_sub(80));
                        } else {
                            let len = bars_for(m, m.replay_tf, None).len();
                            m.replay.len = len;
                            m.replay.stop();
                        }
                    }
                    ReplayCmd::PlayPause => match m.replay.state {
                        ReplayState::Off => {
                            let len = bars_for(m, tf, None).len();
                            m.replay_tf = tf;
                            m.replay.len = len;
                            m.replay.start(len.saturating_sub(80));
                            m.replay.play();
                        }
                        ReplayState::Paused => m.replay.play(),
                        ReplayState::Playing => m.replay.pause(),
                    },
                    ReplayCmd::Step => {
                        if m.replay.state == ReplayState::Playing {
                            m.replay.pause();
                        }
                        m.replay.step();
                    }
                    ReplayCmd::CycleSpeed => {
                        let next = match m.replay.speed {
                            1 => 2,
                            2 => 5,
                            5 => 10,
                            _ => 1,
                        };
                        m.replay.set_speed(next);
                    }
                }
                remember_replay_time(m);
            }
            HitTarget::ZoomIn => {
                self.visible_bars = (self.visible_bars * 4 / 5).clamp(20, 320);
            }
            HitTarget::ZoomOut => {
                self.visible_bars = (self.visible_bars * 5 / 4).clamp(20, 320);
            }
            HitTarget::ResetView => {
                self.visible_bars = 96;
                self.pan_right_bars = 0;
            }
            HitTarget::SelectOrderKind(k) => self.order_kind = k,
            HitTarget::StepQty(delta) => {
                self.qty_steps = (self.qty_steps + delta as i64).clamp(1, 10_000);
            }
            HitTarget::QuickMarginPct(pct) => {
                let free = self.core.engine.account_snapshot().free_margin_micro;
                let price = self.snapped_last_micro().max(1);
                // 10x leverage -> notional capacity = free * 10 * pct / 100 (leave 2% fee buffer)
                let target_notional = (free as i128) * 98 * (pct as i128) / 1_000;
                let qty_micro = (target_notional * (PRICE_SCALE as i128) / (price as i128)) as i64;
                let step = self.unit_step_micro().max(1);
                self.qty_steps = (qty_micro / step).clamp(1, 50_000);
            }
            HitTarget::StepPriceOffset(delta) => {
                self.limit_offset_ticks =
                    (self.limit_offset_ticks + delta as i64).clamp(-5_000, 5_000);
            }
            HitTarget::StepStopOffset(delta) => {
                self.stop_offset_ticks =
                    (self.stop_offset_ticks + delta as i64).clamp(-5_000, 5_000);
            }
            HitTarget::StepSlTicks(delta) => {
                self.sl_ticks = (self.sl_ticks + delta as i64).clamp(0, 10_000);
            }
            HitTarget::StepTpTicks(delta) => {
                self.tp_ticks = (self.tp_ticks + delta as i64).clamp(0, 10_000);
            }
            HitTarget::SubmitOrder(side) => self.submit_draft_order(side, now_ms),
            HitTarget::ResetAccount => {
                self.core.engine.reset();
                self.core.seen_rejected = self.core.engine.rejected_total;
                self.status_banner = String::from("Account reset to $100,000.00");
            }
            HitTarget::SelectBlotter(tab) => self.blotter_tab = tab,
            HitTarget::ClosePositionFull(id) => {
                if let Ok(c) = self.core.engine.close_position(id, 0, now_ms) {
                    self.status_banner = format!(
                        "Closed position #{id}: PnL ${:+.2}",
                        json::micro(c.realized_pnl_micro)
                    );
                }
            }
            HitTarget::ClosePositionHalf(id) => {
                if let Some(pos) = self.core.engine.positions.iter().find(|p| p.id == id) {
                    let half = (pos.qty_micro / 2).max(1);
                    if let Ok(c) = self.core.engine.close_position(id, half, now_ms) {
                        self.status_banner = format!(
                            "Partial close 50% #{id}: PnL ${:+.2}",
                            json::micro(c.realized_pnl_micro)
                        );
                    }
                }
            }
            HitTarget::CancelOrder(id) => {
                if self.core.engine.cancel_order(id).is_ok() {
                    self.status_banner = format!("Cancelled pending order #{id}");
                }
            }
            HitTarget::DeleteAlert(id) => {
                self.core.alerts.retain(|a| a.id != id);
                self.status_banner = format!("Removed alert #{id}");
            }
        }
    }

    fn submit_draft_order(&mut self, side: Side, now_ms: u64) {
        let sym = self.active_symbol;
        let tick = self.active_tick_micro();
        let last = self.snapped_last_micro();
        let qty = self.draft_qty_micro();

        let limit_price = match self.order_kind {
            OrderKind::Limit | OrderKind::StopLimit => {
                (last + self.limit_offset_ticks * tick).max(tick)
            }
            _ => 0,
        };
        let stop_price = match self.order_kind {
            OrderKind::Stop | OrderKind::StopLimit => {
                (last + self.stop_offset_ticks * tick).max(tick)
            }
            _ => 0,
        };
        let reference = match self.order_kind {
            OrderKind::Market => last,
            OrderKind::Limit | OrderKind::StopLimit => limit_price,
            OrderKind::Stop => stop_price,
        };
        let sl = if self.sl_ticks <= 0 {
            0
        } else {
            match side {
                Side::Long => (reference - self.sl_ticks * tick).max(tick),
                Side::Short => reference + self.sl_ticks * tick,
            }
        };
        let tp = if self.tp_ticks <= 0 {
            0
        } else {
            match side {
                Side::Long => reference + self.tp_ticks * tick,
                Side::Short => (reference - self.tp_ticks * tick).max(tick),
            }
        };

        match self.core.engine.place_order(
            sym,
            side,
            self.order_kind,
            qty,
            limit_price,
            stop_price,
            sl,
            tp,
            now_ms,
        ) {
            Ok(ord) => {
                self.status_banner = format!(
                    "{} {} #{}: {:.4} ({})",
                    side.label(),
                    self.order_kind.label(),
                    ord.id,
                    json::micro(ord.qty_micro),
                    ord.status.label()
                );
            }
            Err(e) => {
                self.status_banner = format!("ORDER REFUSED: {}", e.message());
            }
        }
    }
}
