// SPDX-License-Identifier: MIT OR Apache-2.0
//! `media.lipos` written by hand with the Rust API: a tinted SVG icon and a
//! QR code of a property.

use lipos::prelude::widget::*;

use super::{assert_twins, sweep};
use crate::media;

pub(crate) fn app(link: &Signal<String>, tint: &Signal<Color>) -> impl IntoNode {
    let icon = Svg::new(media::tick_icon())
        .colorize(tint)
        .width(24.0)
        .height(24.0);
    let qr = QrCode::new(link)
        .cell_size(2.0)
        .error_correction(QrErrorCorrection::High);
    lipos::row![icon, qr].gap(8.0)
}

#[test]
fn media_matches_its_rust_twin() {
    let ejected = media::Media::new();
    let (link, tint) = (ejected.link.clone(), ejected.tint.clone());
    let (t_link, t_tint) = (
        Signal::new(String::from("https://example.com/lipos")),
        Signal::new(Color::rgb(0x22, 0xaa, 0x66)),
    );
    let twin = app(&t_link, &t_tint);
    let e_state = move || (link.value(), tint.value());
    let t_state = || (t_link.value(), t_tint.value());
    assert_twins(
        (200, 120),
        (ejected.into_node(), e_state),
        (twin.into_node(), t_state),
        &sweep(200.0, 120.0),
    );
}
