// SPDX-License-Identifier: MIT OR Apache-2.0
//! Multi-screen navigation for Lipos apps.
//!
//! # Stack navigation
//! Use `StackNavigator` when screens form a linear history (push/pop).
//! Wrap it as the root widget of your `App`.
//!
//! Tabs are a widget: [`TabWidget`](crate::widgets::TabWidget).

pub mod router;
pub mod stack_nav;

pub use router::Router;
pub use stack_nav::{SlideDir, StackNavigator};
