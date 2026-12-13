// SPDX-License-Identifier: MIT OR Apache-2.0
//! The OS's UI font, read from the user's machine at run time (nothing is
//! bundled): Segoe UI on Windows, SF on macOS, the desktop's interface font
//! on Linux. Inter stays as the fallback for characters it lacks, and for
//! the semibold face when the OS has no separate one; characters neither has
//! come from the fonts installed on the machine (`system_fallback`).

use std::sync::LazyLock;

use lipos::text::{FontId, Fonts};

/// A regular face and, when the OS has one, a semibold face.
struct Faces {
    regular: Vec<u8>,
    semibold: Option<Vec<u8>>,
}

/// Read once per process; the static owns the bytes every app borrows.
static FACES: LazyLock<Option<Faces>> = LazyLock::new(|| find(candidates(), usable));

/// The fonts a window's app draws with: the OS's UI font at
/// [`FontId::UI`] (and [`FontId::UI_SEMIBOLD`] when it has a semibold face),
/// the bundled faces at the other ids, Inter as the fallback, then the fonts
/// installed on the machine for anything else (emoji, CJK, symbols). The
/// bundled faces when the OS font cannot be found or read.
pub fn system_fonts() -> Fonts {
    crate::system_fallback::warm_up();
    let mut fonts = ui_fonts();
    fonts.set_fallback_source(Box::new(crate::system_fallback::SystemFallback));
    fonts
}

fn ui_fonts() -> Fonts {
    let Some(faces) = FACES.as_ref() else {
        return Fonts::new();
    };
    let semibold = faces
        .semibold
        .as_deref()
        .unwrap_or(lipos_fonts::INTER_SEMIBOLD);
    let Some(mut fonts) = Fonts::with_faces(&[
        (FontId::UI, &faces.regular),
        (FontId::UI_SEMIBOLD, semibold),
        (FontId::UI_ITALIC, lipos_fonts::INTER_ITALIC),
        (
            FontId::UI_SEMIBOLD_ITALIC,
            lipos_fonts::INTER_SEMIBOLD_ITALIC,
        ),
        (FontId::MONO, lipos_fonts::JETBRAINS_MONO_REGULAR),
        (FontId::MONO_BOLD, lipos_fonts::JETBRAINS_MONO_BOLD),
    ]) else {
        return Fonts::new();
    };
    if let Some(inter) = fonts.register_static("inter", lipos_fonts::INTER_REGULAR) {
        fonts.add_fallback(inter);
    }
    fonts
}

/// Whether Lipos can draw with `bytes`.
fn usable(bytes: &[u8]) -> bool {
    Fonts::new().register("probe", bytes).is_some()
}

/// A regular face and maybe a semibold one, as bytes read from disk.
type Candidate = (Vec<u8>, Option<Vec<u8>>);

/// The first candidate whose regular face is usable; its semibold face is
/// kept only if usable too.
fn find(candidates: Vec<Candidate>, usable: impl Fn(&[u8]) -> bool) -> Option<Faces> {
    let (regular, semibold) = candidates.into_iter().find(|(r, _)| usable(r))?;
    Some(Faces {
        semibold: semibold.filter(|s| usable(s)),
        regular,
    })
}

/// Read `regular` and, if present, `semibold` from the OS fonts directory.
#[cfg(any(windows, target_os = "macos"))]
fn files(dir: &std::path::Path, regular: &str, semibold: Option<&str>) -> Option<Candidate> {
    let regular = std::fs::read(dir.join(regular)).ok()?;
    Some((
        regular,
        semibold.and_then(|s| std::fs::read(dir.join(s)).ok()),
    ))
}

/// Windows 11's Segoe UI Variable, then Segoe UI; semibold from Segoe UI.
#[cfg(windows)]
fn candidates() -> Vec<Candidate> {
    let root = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let dir = std::path::Path::new(&root).join("Fonts");
    [
        ("SegUIVar.ttf", Some("seguisb.ttf")),
        ("segoeui.ttf", Some("seguisb.ttf")),
    ]
    .into_iter()
    .filter_map(|(r, s)| files(&dir, r, s))
    .collect()
}

/// San Francisco (one variable face: no separate semibold).
#[cfg(target_os = "macos")]
fn candidates() -> Vec<Candidate> {
    let dir = std::path::Path::new("/System/Library/Fonts");
    files(dir, "SFNS.ttf", None).into_iter().collect()
}

/// The family the desktop names as its interface font (GNOME's `font-name`
/// through the settings portal), found with fontconfig's directories.
#[cfg(target_os = "linux")]
fn candidates() -> Vec<Candidate> {
    let Some(family) = linux::interface_family() else {
        return Vec::new();
    };
    linux::faces(&family).into_iter().collect()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn candidates() -> Vec<Candidate> {
    Vec::new()
}

#[cfg(target_os = "linux")]
mod linux {
    use fontdb::{Database, Family, Query, Weight};

    use super::Candidate;

    /// "Cantarell 11" → "Cantarell".
    pub(super) fn family_of(font_name: &str) -> &str {
        match font_name.rsplit_once(' ') {
            Some((family, size)) if size.parse::<f32>().is_ok() => family,
            _ => font_name,
        }
    }

    pub(super) fn interface_family() -> Option<String> {
        let value = crate::portal::read_now(crate::portal::GNOME_INTERFACE, "font-name")?;
        let name = value.downcast_ref::<&str>().ok()?;
        Some(family_of(name).to_owned())
    }

    /// The family's regular face, and its semibold face if it is a
    /// separate file at weight 550 or more.
    pub(super) fn faces(family: &str) -> Option<Candidate> {
        let mut db = Database::new();
        db.load_system_fonts();
        let families = [Family::Name(family)];
        let at = |weight| {
            db.query(&Query {
                families: &families,
                weight,
                ..Query::default()
            })
        };
        let regular = at(Weight::NORMAL)?;
        // Only single-face files: Lipos reads the first face of a file.
        let bytes = |id| {
            let info = db.face(id)?;
            (info.index == 0).then_some(())?;
            db.with_face_data(id, |data, _| data.to_vec())
        };
        let semibold = at(Weight::SEMIBOLD)
            .filter(|id| *id != regular)
            .filter(|id| db.face(*id).is_some_and(|f| f.weight.0 >= 550))
            .and_then(bytes);
        Some((bytes(regular)?, semibold))
    }
}

#[cfg(test)]
#[path = "system_font_tests.rs"]
mod tests;
