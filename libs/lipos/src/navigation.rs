// SPDX-License-Identifier: MIT OR Apache-2.0
//! Multi-screen navigation for Lipos apps.
//!
//! # Stack navigation
//! Use [`StackNavigator`] when screens form a linear history (push/pop),
//! as the whole window or inside a page; its [`Navigator`] moves it.
//!
//! ```
//! use lipos::navigation::{Router, StackNavigator};
//! use lipos::prelude::*;
//!
//! let mut router = Router::new("home");
//! router.register("home", |nav| {
//!     let nav = nav.clone();
//!     Button::new("Open")
//!         .on_clicked(move || {
//!             nav.push("detail");
//!         })
//!         .into_node()
//! });
//! router.register("detail", |nav| {
//!     let nav = nav.clone();
//!     let back = Button::new("Back").on_clicked(move || {
//!         nav.pop();
//!     });
//!     lipos::column![Text::new("Detail"), back].into_node()
//! });
//! let ui = StackNavigator::new(router);
//! ```
//!
//! Tabs are a widget: [`TabWidget`](crate::widgets::TabWidget).

mod navigator;
pub mod router;
pub mod stack_nav;

pub use navigator::Navigator;
pub use router::Router;
pub use stack_nav::{SlideDir, StackNavigator};
