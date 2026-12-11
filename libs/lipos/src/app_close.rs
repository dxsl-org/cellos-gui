// SPDX-License-Identifier: MIT OR Apache-2.0
//! Closing the app from UI code.

use super::App;
use crate::close::CloseHandle;

impl App {
    /// A handle UI code calls to close the app's window (a "Close" button).
    pub fn close_handle(&self) -> CloseHandle {
        self.close.clone()
    }

    /// Whether UI code asked to close since the last call; runners check it
    /// after each tick and close the window when it is `true`.
    pub fn take_close_request(&mut self) -> bool {
        self.close.take()
    }
}
