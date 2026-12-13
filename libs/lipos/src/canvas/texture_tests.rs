// SPDX-License-Identifier: MIT OR Apache-2.0
//! Textures, halvings and image fitting.

extern crate alloc;
use alloc::vec::Vec;

use super::mip::halve;
use super::{Bitmap, Canvas, FramebufferCanvas, MipCache, Texture};
use crate::layout::Rect;
use crate::testing::Harness;
use crate::widgets::{Fit, FlexBox, Image, Text};
use crate::IntoNode;

/// A deterministic noisy opaque `size`² bitmap.
fn noise(size: u32) -> Bitmap {
    let mut seed = 0x2545_f491_u32;
    let px = (0..size * size * 4)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            if i % 4 == 3 {
                255
            } else {
                (seed >> 24) as u8
            }
        })
        .collect();
    Bitmap::from_bgra(size, size, px).unwrap()
}

#[test]
fn texture_update_keeps_id_bumps_version() {
    let t = Texture::new(4, 2);
    let id = t.id();
    t.update(|px| px.fill(9));
    assert!(t.update_from(4, 2, &[7; 32]));
    assert_eq!((t.id(), t.version()), (id, 2));
    assert!(!t.update_from(4, 2, &[7; 31]), "wrong length refused");
    assert!(t.update_from(8, 1, &[1; 32]), "a new size");
    assert_eq!((t.id(), t.version(), t.size()), (id, 3, (8, 1)));
    let snap = t.snapshot();
    t.update(|px| px[0] = 200);
    assert_eq!(snap.pixels()[0], 1, "a snapshot keeps its pixels");
    assert_eq!(t.snapshot().pixels()[0], 200);
}

#[test]
fn texture_update_dirties_only_image_rect() {
    let t = Texture::new(20, 10);
    let root = FlexBox::column()
        .child(Text::new("Header").height(30.0))
        .child(Image::texture(t.clone()));
    let mut h = Harness::new(root, (100, 60));
    h.frame();
    h.take_damage();
    t.update(|px| px.fill(255));
    h.frame();
    let damage = h.take_damage().expect("repainted");
    // The image's 20 × 10 rectangle only, below the header.
    assert_eq!((damage.x, damage.w, damage.h), (0, 20, 10));
    assert!(damage.y >= 30, "{damage:?}");
}

#[test]
fn mip_downscale_4x_matches_box_filter() {
    let src = noise(64);
    let mut buf = alloc::vec![0u8; 16 * 16 * 4];
    let mut mips = MipCache::default();
    FramebufferCanvas::new(&mut buf, 64, 16, 16)
        .with_mips(&mut mips)
        .draw_bitmap(Rect::new(0.0, 0.0, 16.0, 16.0), &src);
    let p = src.pixels();
    let mut worst = 0;
    for y in 0..16 {
        for x in 0..16 {
            for ch in 0..3 {
                let sum: u32 = (0..16)
                    .map(|k| u32::from(p[((4 * y + k / 4) * 64 + 4 * x + k % 4) * 4 + ch]))
                    .sum();
                let box_mean = ((sum + 8) / 16) as u8;
                worst = worst.max(box_mean.abs_diff(buf[(y * 16 + x) * 4 + ch]));
            }
        }
    }
    assert!(worst <= 2, "off by {worst}");
    assert!(mips.bytes() > 0, "halvings cached");
}

#[test]
fn mip_cache_stays_within_budget_and_drops_old_versions() {
    let budget = 40 * 40 * 4;
    let mut mips = MipCache::with_budget(budget);
    let (a, b) = (noise(64), noise(64));
    mips.level(&a, 16, 16).unwrap();
    mips.level(&b, 16, 16).unwrap();
    assert!(mips.bytes() <= budget, "{} > {budget}", mips.bytes());
    let t = Texture::from_bitmap(noise(64));
    t.with(|bm| mips.level(bm, 30, 30)).unwrap();
    t.update(|px| px[0] = 1);
    t.with(|bm| mips.level(bm, 30, 30)).unwrap();
    assert_eq!(mips.bytes(), 32 * 32 * 4, "only the new version's halving");
    assert!(
        mips.level(&a, 40, 40).is_none(),
        "more than half its size: drawn directly"
    );
}

#[test]
fn halving_weights_colour_by_alpha() {
    // A transparent pixel's colour must not bleed into the mean.
    let b = Bitmap::from_bgra(2, 1, Vec::from([255, 0, 0, 255, 0, 0, 255, 0])).unwrap();
    assert_eq!(halve(&b).pixels(), [255, 0, 0, 128]);
}

fn place(fit: Fit) -> Rect {
    fit.place(Rect::new(10.0, 10.0, 100.0, 50.0), (40.0, 40.0))
}

#[test]
fn image_fit_contain() {
    assert_eq!(place(Fit::Contain), Rect::new(35.0, 10.0, 50.0, 50.0));
}

#[test]
fn image_fit_cover() {
    assert_eq!(place(Fit::Cover), Rect::new(10.0, -15.0, 100.0, 100.0));
}

#[test]
fn image_fit_fill() {
    assert_eq!(place(Fit::Fill), Rect::new(10.0, 10.0, 100.0, 50.0));
}

#[test]
fn image_fit_none() {
    assert_eq!(place(Fit::None), Rect::new(40.0, 15.0, 40.0, 40.0));
}

#[test]
fn image_fit_cover_clips_to_its_rect() {
    // A 2×1 bitmap, red | blue, covering a 20×20 image: the red and blue
    // halves overhang left and right; nothing is drawn outside the image.
    let bm = Bitmap::from_bgra(2, 1, Vec::from([0, 0, 255, 255, 255, 0, 0, 255])).unwrap();
    let root = FlexBox::row()
        .gap(0.0)
        .child(Text::new("").width(20.0))
        .child(Image::new(bm).width(20.0).height(20.0).fit(Fit::Cover))
        .into_node();
    let mut h = Harness::new(root, (60, 20));
    let frame = h.frame();
    let at = |x: usize| &frame[(10 * 60 + x) * 4..][..4];
    assert_ne!(at(5), at(25), "nothing drawn left of the image");
    assert!(
        at(21)[2] > 200 && at(21)[0] < 60,
        "red on the left: {:?}",
        at(21)
    );
    assert!(
        at(38)[0] > 200 && at(38)[2] < 60,
        "blue on the right: {:?}",
        at(38)
    );
    assert_ne!(at(45), at(38), "nothing drawn right of the image");
}

#[test]
fn textures_from_one_bitmap_get_ids_of_their_own() {
    let shared = noise(64);
    let (a, b) = (
        Texture::from_bitmap(shared.clone()),
        Texture::from_bitmap(shared.clone()),
    );
    assert!(a.id() != b.id() && a.id() != shared.id());
    a.update(|px| px.fill(255));
    b.update(|px| px.fill(0));
    let mut mips = MipCache::default();
    let la = a.with(|bm| mips.level(bm, 8, 8)).unwrap();
    let lb = b.with(|bm| mips.level(bm, 8, 8)).unwrap();
    assert_ne!(
        la.pixels()[0],
        lb.pixels()[0],
        "each texture its own halvings"
    );
}

#[test]
fn an_image_does_not_keep_its_texture_alive() {
    let t = Texture::new(64, 64);
    let weak = t.downgrade();
    let mut h = Harness::new(Image::texture(t.clone()), (80, 80));
    h.frame();
    t.update(|px| px.fill(1));
    h.frame();
    drop((h, t));
    assert!(
        weak.size().is_none(),
        "the pixels outlived the image and every handle"
    );
}

#[test]
fn halvings_over_the_budget_are_not_kept() {
    let mut mips = MipCache::with_budget(100);
    assert!(mips.level(&noise(64), 8, 8).is_some());
    assert_eq!(mips.bytes(), 0);
}
