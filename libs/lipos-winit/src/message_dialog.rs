// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`MessageDialog`]: the system's message box (MessageBox on Windows, a
//! system alert (CFUserNotification) on macOS, zenity on Linux), shown off
//! the event loop like the file dialogs; the answer arrives through a
//! [`Sender`].
//!
//! ```no_run
//! # use lipos::prelude::*;
//! use lipos_winit::dialog::{MessageAnswer, MessageButtons, MessageDialog, MessageLevel};
//! # fn f(app: &mut App) {
//! let answered = app.channel(|a: MessageAnswer| println!("{a:?}"));
//! MessageDialog::new()
//!     .level(MessageLevel::Warning)
//!     .title("Delete the chat?")
//!     .message("It cannot be undone.")
//!     .buttons(MessageButtons::YesNo)
//!     .show(answered);
//! # }
//! ```

use lipos::Sender;
use rfd::{AsyncMessageDialog, MessageDialogResult};

/// The icon a message box shows, and on some systems its sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageLevel {
    /// Something the user should know.
    #[default]
    Info,
    /// Something that may go wrong.
    Warning,
    /// Something that went wrong.
    Error,
}

/// The buttons a message box offers: labelled in the system's language on
/// Windows, in English on macOS and Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageButtons {
    /// OK alone.
    #[default]
    Ok,
    /// OK and Cancel.
    OkCancel,
    /// Yes and No.
    YesNo,
    /// Yes, No and Cancel.
    YesNoCancel,
}

/// The button the user chose. Closing the box (Escape, its close button)
/// answers `Cancel` where it has a Cancel button, otherwise what the system
/// reports (`Ok`, or `No`); a box the system could not show (no zenity on
/// Linux) answers `Cancel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageAnswer {
    /// OK.
    Ok,
    /// Cancel, or the box was closed.
    Cancel,
    /// Yes.
    Yes,
    /// No.
    No,
}

/// A message box's options; [`show`](Self::show) shows it.
pub struct MessageDialog {
    inner: AsyncMessageDialog,
}

impl Default for MessageDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageDialog {
    /// An information box with an OK button and no text.
    pub fn new() -> Self {
        Self {
            inner: AsyncMessageDialog::new(),
        }
    }

    /// Its icon.
    pub fn level(mut self, level: MessageLevel) -> Self {
        self.inner = self.inner.set_level(match level {
            MessageLevel::Info => rfd::MessageLevel::Info,
            MessageLevel::Warning => rfd::MessageLevel::Warning,
            MessageLevel::Error => rfd::MessageLevel::Error,
        });
        self
    }

    /// Its title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.inner = self.inner.set_title(title);
        self
    }

    /// The text it shows.
    pub fn message(mut self, text: impl Into<String>) -> Self {
        self.inner = self.inner.set_description(text);
        self
    }

    /// Its buttons.
    pub fn buttons(mut self, buttons: MessageButtons) -> Self {
        self.inner = self.inner.set_buttons(match buttons {
            MessageButtons::Ok => rfd::MessageButtons::Ok,
            MessageButtons::OkCancel => rfd::MessageButtons::OkCancel,
            MessageButtons::YesNo => rfd::MessageButtons::YesNo,
            MessageButtons::YesNoCancel => rfd::MessageButtons::YesNoCancel,
        });
        self
    }

    /// Show it; the button chosen goes to `to`.
    pub fn show(self, to: Sender<MessageAnswer>) {
        let dialog = self.inner;
        crate::dialog::spawn(to, MessageAnswer::Cancel, move || {
            answer(pollster::block_on(dialog.show()))
        });
    }
}

/// The answer for what the system reported. Without custom labels no
/// backend reports `Custom`; were one to, it is not a choice the app made.
fn answer(result: MessageDialogResult) -> MessageAnswer {
    match result {
        MessageDialogResult::Ok => MessageAnswer::Ok,
        MessageDialogResult::Yes => MessageAnswer::Yes,
        MessageDialogResult::No => MessageAnswer::No,
        MessageDialogResult::Cancel | MessageDialogResult::Custom(_) => MessageAnswer::Cancel,
    }
}
