// SPDX-License-Identifier: MIT OR Apache-2.0
//! Why a window could not run.

use std::fmt;

/// An error that ended [`run`](crate::run) or [`run_app`](crate::run_app).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The event loop could not start or failed while running.
    EventLoop(String),
    /// The window could not be created.
    Window(String),
    /// The softbuffer surface could not be created.
    Surface(String),
    /// A frame could not be presented.
    Present(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::EventLoop(e) => write!(f, "event loop: {e}"),
            Error::Window(e) => write!(f, "create window: {e}"),
            Error::Surface(e) => write!(f, "softbuffer: {e}"),
            Error::Present(e) => write!(f, "present: {e}"),
        }
    }
}

impl std::error::Error for Error {}
