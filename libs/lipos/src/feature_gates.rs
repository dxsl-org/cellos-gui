// SPDX-License-Identifier: MIT OR Apache-2.0
//! What generated code uses that only exists with a Cargo feature: each
//! macro passes its input through when the feature is on, and names the
//! feature to turn on when it is off (instead of an unknown-name error).

/// `image_url("a.png")`: the decoded file.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "image-decode")]
macro_rules! __lipos_image_file {
    ($bytes:expr) => {
        $crate::__lipos::image_file($bytes)
    };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "image-decode"))]
macro_rules! __lipos_image_file {
    ($bytes:expr) => {
        compile_error!("`image_url(..)` on an `Image` needs the `image-decode` feature of lipos")
    };
}

/// `Svg { .. }`: the builder.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "svg")]
macro_rules! __lipos_svg {
    ($builder:path) => {
        $builder
    };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "svg"))]
macro_rules! __lipos_svg {
    ($builder:path) => {
        compile_error!("`Svg` needs the `svg` feature of lipos")
    };
}

/// `QrCode { .. }`: the builder.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "qr")]
macro_rules! __lipos_qr {
    ($builder:path) => {
        $builder
    };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "qr"))]
macro_rules! __lipos_qr {
    ($builder:path) => {
        compile_error!("`QrCode` needs the `qr` feature of lipos")
    };
}
