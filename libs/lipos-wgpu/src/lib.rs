// SPDX-License-Identifier: MIT OR Apache-2.0
//! GPU [`Canvas`](lipos::render::Canvas) and [`Renderer`](lipos::render::Renderer)
//! backend for Lipos built on `wgpu`.
//!
//! `lipos-wgpu` is `std`-only and forbids `unsafe` code; window surface
//! creation stays in `lipos-winit`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod atlas;
mod batch;
mod bitmaps;
mod canvas;
mod clip;
pub mod device;
mod headless;
mod instance;
mod mesh;
mod paint;
mod paths;
mod renderer;
mod stack;
pub mod viewport;

pub use device::{check_software, Gpu, SHARED};
pub use renderer::GpuRenderer;
pub use viewport::{CustomPassCtx, GpuViewport};
pub use wgpu;
