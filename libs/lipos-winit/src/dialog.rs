// SPDX-License-Identifier: MIT OR Apache-2.0
//! Native file dialogs and message boxes that never block the event loop:
//! each runs on a thread of its own and sends its answer through a
//! [`Sender`] from [`App::channel`](lipos::App::channel) (`None`/empty when
//! a file dialog is cancelled; see [`MessageDialog`] for message boxes).
//!
//! ```no_run
//! # use lipos::prelude::*;
//! # fn f(app: &mut App) {
//! let picked = app.channel(|path: Option<String>| println!("{path:?}"));
//! lipos_winit::dialog::FileDialog::new()
//!     .title("Attach a file")
//!     .filter("Images", &["png", "jpg", "webp"])
//!     .open_file(picked);
//! # }
//! ```

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use lipos::Sender;
use rfd::{AsyncFileDialog, FileHandle};

pub use crate::message_dialog::{MessageAnswer, MessageButtons, MessageDialog, MessageLevel};

/// A file dialog's options; one of the `open_*`/`pick_*`/`save_*` calls
/// shows it.
pub struct FileDialog {
    inner: AsyncFileDialog,
}

impl Default for FileDialog {
    fn default() -> Self {
        Self::new()
    }
}

/// Run `show` on a thread of its own and send what it returns, or
/// `fallback` if it panicked (a system dialog that refused its options):
/// the app always gets an answer.
pub(crate) fn spawn<T: Send + 'static>(
    to: Sender<T>,
    fallback: T,
    show: impl FnOnce() -> T + Send + 'static,
) {
    std::thread::spawn(move || {
        let answer = catch_unwind(AssertUnwindSafe(show)).unwrap_or(fallback);
        to.send(answer);
    });
}

/// A file handle's path as a string (lossy for non-Unicode names).
fn path(handle: FileHandle) -> String {
    PathBuf::from(handle.path()).to_string_lossy().into_owned()
}

impl FileDialog {
    /// A dialog with the system's defaults.
    pub fn new() -> Self {
        Self {
            inner: AsyncFileDialog::new(),
        }
    }

    /// The dialog's title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.inner = self.inner.set_title(title);
        self
    }

    /// Offer files ending in `extensions` (without the dot) as `name`.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.inner = self.inner.add_filter(name, extensions);
        self
    }

    /// The folder it starts in.
    pub fn directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.inner = self.inner.set_directory(dir.into());
        self
    }

    /// The name a save dialog proposes.
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.inner = self.inner.set_file_name(name);
        self
    }

    /// Ask for one file to open.
    pub fn open_file(self, to: Sender<Option<String>>) {
        let dialog = self.inner;
        spawn(to, None, move || {
            pollster::block_on(dialog.pick_file()).map(path)
        });
    }

    /// Ask for files to open (empty when cancelled).
    pub fn open_files(self, to: Sender<Vec<String>>) {
        let dialog = self.inner;
        spawn(to, Vec::new(), move || {
            let picked = pollster::block_on(dialog.pick_files()).unwrap_or_default();
            picked.into_iter().map(path).collect()
        });
    }

    /// Ask for a folder.
    pub fn pick_folder(self, to: Sender<Option<String>>) {
        let dialog = self.inner;
        spawn(to, None, move || {
            pollster::block_on(dialog.pick_folder()).map(path)
        });
    }

    /// Ask where to save.
    pub fn save_file(self, to: Sender<Option<String>>) {
        let dialog = self.inner;
        spawn(to, None, move || {
            pollster::block_on(dialog.save_file()).map(path)
        });
    }
}
