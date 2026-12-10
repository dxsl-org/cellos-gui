//! Cargo build helper — compile `.lps` DSL files to Rust at build time.
//!
//! # Usage in `build.rs`
//!
//! ```rust,ignore
//! fn main() { lipos_build::compile("*.lps"); }
//! ```
//!
//! For each `.lps` file found, generates `{stem}.rs` in `$OUT_DIR` and emits a
//! `cargo:rerun-if-changed` directive so incremental builds are correct.
//!
//! # Supported glob patterns (P05)
//!
//! Only single-directory `*.lps` patterns:
//! - `"*.lps"` — all `.lps` files in the crate root
//! - `"src/*.lps"` — all `.lps` files in `src/`
//!
//! Recursive globs (`**/*.lps`) are not supported yet.

use lipos_compiler::codegen::CodeGen;
use std::path::{Path, PathBuf};

// ─── Public API ──────────────────────────────────────────────────────────────

/// Compile all `.lps` files matching `glob_pattern` (relative to `CARGO_MANIFEST_DIR`).
///
/// Writes `{component_name}.rs` into `$OUT_DIR`.
/// Emits `cargo:rerun-if-changed=<path>` for each found `.lps` file so incremental
/// builds trigger a recompile when `.lps` source changes.
///
/// # Panics
///
/// Panics — failing the build — if any `.lps` file fails to parse or emit code.
pub fn compile(glob_pattern: &str) {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR not set — lipos_build::compile must be called from build.rs");
    let out_dir = std::env::var("OUT_DIR")
        .expect("OUT_DIR not set — lipos_build::compile must be called from build.rs");

    let lps_files = find_vi_files(&manifest_dir, glob_pattern);

    if lps_files.is_empty() {
        println!("cargo:warning=lipos-build: no .lps files found for pattern '{glob_pattern}'");
        return;
    }

    let out_path = Path::new(&out_dir);
    for lps_path in &lps_files {
        // Tell Cargo to re-run build.rs when this .lps file changes.
        println!("cargo:rerun-if-changed={}", lps_path.display());
        compile_one(lps_path, out_path);
    }
}

// ─── Internal helpers ─────────────────────────────────────────────────────────

/// Find `.lps` files matching a simple `{dir_prefix}/*.lps` pattern.
///
/// Returns an empty Vec (without panicking) if the target directory doesn't exist.
fn find_vi_files(manifest_dir: &str, pattern: &str) -> Vec<PathBuf> {
    let base = Path::new(manifest_dir);

    // Split pattern into (directory_part, name_part) at the last '/'
    let (dir, name_glob) = if let Some(pos) = pattern.rfind('/') {
        (&pattern[..pos], &pattern[pos + 1..])
    } else {
        (".", pattern)
    };

    if name_glob != "*.lps" {
        println!(
            "cargo:warning=lipos-build: only '*.lps' wildcard supported, got '{name_glob}' — skipping"
        );
        return Vec::new();
    }

    let dir_path = base.join(dir);
    let Ok(entries) = std::fs::read_dir(&dir_path) else {
        return Vec::new();
    };

    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|ext| ext.to_str()) == Some("lps"))
        .collect();

    // Sort for deterministic emit order across platforms.
    files.sort();
    files
}

/// Parse one `.lps` file and write the generated Rust to `out_dir/{stem}.rs`.
fn compile_one(lps_path: &Path, out_dir: &Path) {
    let src = std::fs::read_to_string(lps_path)
        .unwrap_or_else(|e| panic!("lipos-build: cannot read {}: {}", lps_path.display(), e));

    let file = lipos_compiler::compile_str(&src)
        .unwrap_or_else(|e| panic!("lipos-build: parse error in {}: {}", lps_path.display(), e));

    let rust_src = CodeGen::new().generate(&file);

    let stem = lps_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("component");

    let out_file = out_dir.join(format!("{stem}.rs"));
    std::fs::write(&out_file, &rust_src)
        .unwrap_or_else(|e| panic!("lipos-build: cannot write {}: {}", out_file.display(), e));
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::find_vi_files;

    #[test]
    fn find_vi_files_missing_dir_returns_empty() {
        let result = find_vi_files("/nonexistent_path_xyz_123_abc", "*.lps");
        assert!(result.is_empty());
    }

    #[test]
    fn find_vi_files_unsupported_wildcard_returns_empty() {
        // Non-*.lps patterns are not supported and must return empty without panic.
        let result = find_vi_files(".", "**/*.lps");
        assert!(result.is_empty());
    }
}
