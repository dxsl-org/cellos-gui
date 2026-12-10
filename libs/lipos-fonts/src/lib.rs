// SPDX-License-Identifier: OFL-1.1
//! The fonts Lipos bundles, as static TrueType bytes: Inter 4.1 for the GUI and
//! JetBrains Mono 2.304 for terminals. Both are under the SIL Open Font License
//! 1.1 (`fonts/*/OFL.txt`), kept in this crate so the code crates keep theirs.
#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// Inter 4.1 Regular.
pub const INTER_REGULAR: &[u8] = include_bytes!("../fonts/inter/Inter-Regular.ttf");
/// Inter 4.1 SemiBold.
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../fonts/inter/Inter-SemiBold.ttf");
/// Inter 4.1 Italic.
pub const INTER_ITALIC: &[u8] = include_bytes!("../fonts/inter/Inter-Italic.ttf");
/// Inter 4.1 SemiBold Italic.
pub const INTER_SEMIBOLD_ITALIC: &[u8] = include_bytes!("../fonts/inter/Inter-SemiBoldItalic.ttf");
/// JetBrains Mono 2.304 Regular.
pub const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf");
/// JetBrains Mono 2.304 Bold.
pub const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf");
