// SPDX-License-Identifier: MIT OR Apache-2.0
use super::{find, usable, Candidate};

fn font(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

#[test]
fn the_first_readable_candidate_wins_and_a_broken_semibold_is_dropped() {
    let broken = b"not a font".to_vec();
    let candidates: Vec<Candidate> = vec![
        (broken.clone(), None),
        (font(lipos_fonts::INTER_ITALIC), Some(broken)),
        (font(lipos_fonts::INTER_REGULAR), None),
    ];
    let faces = find(candidates, usable).expect("the second candidate reads");
    assert_eq!(faces.regular, lipos_fonts::INTER_ITALIC);
    assert!(faces.semibold.is_none(), "unreadable semibold is not used");
}

#[test]
fn nothing_readable_means_no_system_font() {
    let candidates: Vec<Candidate> = vec![(b"\0\x01\0\0junk".to_vec(), None)];
    assert!(find(candidates, usable).is_none());
    assert!(find(Vec::new(), usable).is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn the_gnome_font_name_gives_its_family() {
    use super::linux::family_of;
    assert_eq!(family_of("Cantarell 11"), "Cantarell");
    assert_eq!(family_of("Ubuntu Sans 10.5"), "Ubuntu Sans");
    assert_eq!(family_of("Noto Sans"), "Noto Sans");
}
