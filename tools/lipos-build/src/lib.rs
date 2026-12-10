// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compile `.lps` files from `build.rs`.
//!
//! ```no_run
//! // In build.rs's `main`:
//! lipos_build::compile("ui/*.lps");
//! ```
//!
//! `ui/counter.lps` becomes `$OUT_DIR/counter.rs`; the crate includes it with
//! `include!(concat!(env!("OUT_DIR"), "/counter.rs"));`.
//!
//! Each `dir/*.lps` file becomes `$OUT_DIR/<file stem>.rs`. Cargo re-runs the
//! build script when a matched file changes and when files are added to or
//! removed from `dir`.

#![deny(missing_docs)]

use lipos_compiler::{Diagnostic, Options};
use std::fmt;
use std::path::{Path, PathBuf};

/// Why compiling failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The pattern is not `dir/*.lps` (or `*.lps`).
    Pattern(String),
    /// Reading a `.lps` file or writing its output failed.
    Io(PathBuf, std::io::Error),
    /// `.lps` files with errors; each diagnostic names its file.
    Lps(Vec<Diagnostic>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Pattern(p) => write!(f, "lipos-build: pattern `{p}` is not `dir/*.lps`"),
            Error::Io(path, e) => write!(f, "lipos-build: {}: {e}", path.display()),
            Error::Lps(diags) => {
                for d in diags {
                    writeln!(f, "{d}\n")?;
                }
                write!(f, "lipos-build: {} error(s) in .lps files", diags.len())
            }
        }
    }
}

impl std::error::Error for Error {}

/// [`try_compile`], printing the errors and failing the build on any.
pub fn compile(pattern: &str) {
    if let Err(e) = try_compile(pattern) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Compile every `.lps` file matching `pattern` (`dir/*.lps`, relative to
/// `CARGO_MANIFEST_DIR`) into `$OUT_DIR`; returns the files written, sorted.
///
/// Must run inside a build script (it reads `CARGO_MANIFEST_DIR` and
/// `OUT_DIR`, and prints `cargo:rerun-if-changed` lines).
///
/// # Errors
/// A bad pattern, an I/O failure, or the diagnostics of every file that does
/// not compile (all files are tried).
pub fn try_compile(pattern: &str) -> Result<Vec<PathBuf>, Error> {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let out = std::env::var_os("OUT_DIR").map(PathBuf::from);
    let (Some(manifest), Some(out)) = (manifest, out) else {
        panic!("lipos_build::try_compile runs in a build script (CARGO_MANIFEST_DIR, OUT_DIR)");
    };
    let dir = manifest.join(source_dir(pattern)?);
    // The directory itself, so adding or removing a file re-runs the build.
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut written = Vec::new();
    let mut diags = Vec::new();
    for path in lps_files(&dir)? {
        println!("cargo:rerun-if-changed={}", path.display());
        let src = std::fs::read_to_string(&path).map_err(|e| Error::Io(path.clone(), e))?;
        let options = Options::file(path.display().to_string());
        match lipos_compiler::compile(&src, &options) {
            Ok(output) => {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                let target = out.join(format!("{stem}.rs"));
                std::fs::write(&target, output.rust).map_err(|e| Error::Io(target.clone(), e))?;
                written.push(target);
            }
            Err(errors) => diags.extend(errors),
        }
    }
    if diags.is_empty() {
        Ok(written)
    } else {
        Err(Error::Lps(diags))
    }
}

/// The directory part of `dir/*.lps` (`.` for `*.lps`).
fn source_dir(pattern: &str) -> Result<&str, Error> {
    let (dir, files) = pattern.rsplit_once('/').unwrap_or((".", pattern));
    if files != "*.lps" || dir.contains('*') {
        return Err(Error::Pattern(pattern.to_string()));
    }
    Ok(dir)
}

/// The `.lps` files directly in `dir`, sorted; none if it does not exist.
fn lps_files(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::Io(dir.to_path_buf(), e)),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "lps"))
        .collect();
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_name_one_directory_of_lps_files() {
        assert_eq!(source_dir("*.lps").unwrap(), ".");
        assert_eq!(source_dir("ui/*.lps").unwrap(), "ui");
        assert!(matches!(source_dir("**/*.lps"), Err(Error::Pattern(_))));
        assert!(matches!(source_dir("ui/*.vi"), Err(Error::Pattern(_))));
    }

    #[test]
    fn a_missing_directory_has_no_files() {
        assert!(lps_files(Path::new("/nonexistent-lipos-build-dir"))
            .unwrap()
            .is_empty());
    }
}
