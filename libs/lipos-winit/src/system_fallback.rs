// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fonts on the user's machine for characters the app's fonts lack: emoji,
//! Chinese, Japanese, Korean, symbols. Each kind of character has a list of
//! families the OSes ship (Segoe UI Emoji, Microsoft YaHei, Apple Color Emoji,
//! PingFang, Noto CJK …); the first installed one that draws the character is
//! used. The system font list is read once per process, on a background
//! thread started with the first window, and each font file is read once and
//! kept for every window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, Once};

use fontdb::{Database, Family, Query, Source, ID};
use lipos::text::{font_covers, FallbackSource, FontData};

/// Font files larger than this are not read (PingFang.ttc is ~80 MB).
const MAX_FILE: u64 = 192 * 1024 * 1024;

/// The [`FallbackSource`] [`system_fonts`](crate::system_fonts) installs.
pub(crate) struct SystemFallback;

static DB: LazyLock<Database> = LazyLock::new(|| {
    let mut db = Database::new();
    db.load_system_fonts();
    db
});

/// A file's bytes, or `None` if it could not be read.
type Files = HashMap<PathBuf, Option<&'static [u8]>>;

/// Files read so far: one leaked copy per file, shared by its faces and by
/// every window (a process-lifetime cache of the few fallback fonts used).
static FILES: LazyLock<Mutex<Files>> = LazyLock::new(Mutex::default);

/// Start reading the system font list off the UI thread, so the first
/// missing character does not wait for it.
pub(crate) fn warm_up() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| LazyLock::force(&DB));
    });
}

impl FallbackSource for SystemFallback {
    fn font_for(&self, c: char) -> Option<FontData> {
        let kind = families(c);
        kind.iter()
            .chain(families_for_anything())
            .filter_map(|name| face_data(name))
            .find(|&data| font_covers(data, c))
    }
}

/// The installed face of family `name` (its regular style), read.
fn face_data(name: &str) -> Option<FontData> {
    let families = [Family::Name(name)];
    let id: ID = DB.query(&Query {
        families: &families,
        ..Query::default()
    })?;
    let face = DB.face(id)?;
    let bytes = match &face.source {
        Source::File(path) => read(path)?,
        // Binary sources are only added by apps, not by load_system_fonts.
        _ => return None,
    };
    Some(FontData {
        bytes,
        index: face.index,
    })
}

fn read(path: &PathBuf) -> Option<&'static [u8]> {
    let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    *files.entry(path.clone()).or_insert_with(|| {
        let small = std::fs::metadata(path).ok()?.len() <= MAX_FILE;
        let bytes = small.then(|| std::fs::read(path).ok())??;
        Some(Box::leak(bytes.into_boxed_slice()))
    })
}

/// Families likely to draw `c`, by the kind of character it is.
fn families(c: char) -> &'static [&'static str] {
    match u32::from(c) {
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D => &[
            "Segoe UI Emoji",
            "Apple Color Emoji",
            "Noto Color Emoji",
            "Twemoji Mozilla",
        ],
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => &[
            "Malgun Gothic",
            "Apple SD Gothic Neo",
            "Noto Sans CJK KR",
            "Noto Sans KR",
            "NanumGothic",
        ],
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF65..=0xFF9F => &[
            "Yu Gothic UI",
            "Meiryo",
            "Hiragino Sans",
            "Hiragino Kaku Gothic ProN",
            "Noto Sans CJK JP",
            "Noto Sans JP",
        ],
        0x2E80..=0x303F
        | 0x3400..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFFEF
        | 0x20000..=0x3FFFF => &[
            "Microsoft YaHei UI",
            "Microsoft YaHei",
            "PingFang SC",
            "Noto Sans CJK SC",
            "Noto Sans SC",
            "Source Han Sans SC",
            "WenQuanYi Micro Hei",
            "Microsoft JhengHei UI",
            "Yu Gothic UI",
            "Hiragino Sans",
        ],
        _ => &[],
    }
}

/// Wide-coverage families tried after the kind's own.
fn families_for_anything() -> &'static [&'static str] {
    &[
        "Segoe UI",
        "Segoe UI Symbol",
        "Segoe UI Historic",
        "Nirmala UI",
        "Ebrima",
        "Leelawadee UI",
        "Arial Unicode MS",
        "Apple Symbols",
        "Noto Sans",
        "Noto Sans Symbols",
        "Noto Sans Symbols 2",
        "DejaVu Sans",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_fallback_resolves_cjk_and_emoji_when_installed() {
        for c in ['中', 'あ', '한', '🔥'] {
            match SystemFallback.font_for(c) {
                Some(data) => assert!(font_covers(data, c)),
                None => eprintln!("no installed font draws {c:?}; skipped"),
            }
        }
    }

    #[test]
    fn a_file_is_read_once_and_shared() {
        let Some(a) = face_data("DejaVu Sans").or_else(|| face_data("Segoe UI")) else {
            eprintln!("no DejaVu Sans or Segoe UI; skipped");
            return;
        };
        let b = face_data("DejaVu Sans")
            .or_else(|| face_data("Segoe UI"))
            .unwrap();
        assert!(std::ptr::eq(a.bytes, b.bytes));
    }
}
