// SPDX-License-Identifier: MIT
//! Institutional dark trading-terminal color palette for OpenTick Native Lipos GUI.

use lipos::render::Color;

pub const BG_MAIN: Color = Color::rgb(11, 14, 20);
pub const BG_PANEL: Color = Color::rgb(18, 22, 31);
pub const BG_ELEVATED: Color = Color::rgb(26, 31, 44);
pub const BG_ACTIVE: Color = Color::rgb(37, 46, 66);
pub const BORDER: Color = Color::rgb(36, 42, 56);
pub const GRID: Color = Color::rgb(24, 29, 40);

pub const TEXT_PRIMARY: Color = Color::rgb(230, 235, 245);
pub const TEXT_MUTED: Color = Color::rgb(132, 142, 156);
pub const TEXT_DIM: Color = Color::rgb(90, 99, 114);

pub const BULL: Color = Color::rgb(22, 199, 132);
pub const BULL_FILL: Color = Color::rgba(22, 199, 132, 56);
pub const BEAR: Color = Color::rgb(234, 57, 67);
pub const BEAR_FILL: Color = Color::rgba(234, 57, 67, 56);

pub const ACCENT_BLUE: Color = Color::rgb(59, 130, 246);
pub const IND_SMA: Color = Color::rgb(56, 189, 248);
pub const IND_EMA: Color = Color::rgb(245, 158, 11);
pub const IND_BB: Color = Color::rgb(168, 85, 247);
pub const IND_VWAP: Color = Color::rgb(6, 182, 212);
pub const IND_RSI: Color = Color::rgb(236, 72, 153);
pub const IND_ATR: Color = Color::rgb(250, 204, 21);
pub const ALERT_GOLD: Color = Color::rgb(251, 191, 36);
pub const CROSSHAIR: Color = Color::rgba(148, 163, 184, 150);
