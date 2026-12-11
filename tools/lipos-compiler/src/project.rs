// SPDX-License-Identifier: MIT OR Apache-2.0
//! Several `.lipos` files compiled together: the given files and every file
//! they import, each checked against what its imports declare.
//!
//! Generated files find imported items through the scope that includes them,
//! so all files of one project go into one Rust module and share one
//! namespace; a name declared in two files is an error.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::lower::{self, Exports, Imported};
use crate::syntax::{self, ast::File};

/// One compiled `.lipos` file.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Compiled {
    /// The `.lipos` file.
    pub path: PathBuf,
    /// Its path relative to the project root, with `/` separators.
    pub relative: String,
    /// The Rust it compiles to.
    pub rust: String,
}

struct Unit {
    path: PathBuf,
    relative: String,
    src: String,
    file: Option<File>,
    /// The resolved file of each import, in order (`None`: not resolved).
    deps: Vec<Option<usize>>,
}

/// Compile `files` and every `.lipos` file they import, transitively. Import
/// paths are relative to the importing file and must stay inside `root`.
///
/// # Errors
/// Every problem in every file: syntax, imports (missing files, paths outside
/// `root`, cycles, unknown names), and each file's own errors.
pub fn compile_files(root: &Path, files: &[PathBuf]) -> Result<Vec<Compiled>, Vec<Diagnostic>> {
    let mut units: Vec<Unit> = Vec::new();
    let mut diags = Vec::new();
    let mut queue: Vec<PathBuf> = files.to_vec();
    while let Some(path) = queue.pop() {
        if units.iter().any(|u| u.path == path) {
            continue;
        }
        let relative = relative(root, &path);
        let src = match std::fs::read_to_string(&path) {
            Ok(src) => src,
            Err(e) => {
                diags.push(file_error(
                    &relative,
                    format!("cannot read {relative}: {e}"),
                ));
                continue;
            }
        };
        let file = match syntax::parse(&src) {
            Ok(file) => Some(file),
            Err(mut d) => {
                d.file = Some(relative.clone());
                diags.push(d);
                None
            }
        };
        if let Some(file) = &file {
            for import in &file.imports {
                match resolve(root, &path, &import.path) {
                    Ok(target) => queue.push(target),
                    Err(message) => {
                        diags.push(at(&src, &relative, import.path_span.clone(), message))
                    }
                }
            }
        }
        units.push(Unit {
            path,
            relative,
            src,
            file,
            deps: Vec::new(),
        });
    }
    for i in 0..units.len() {
        let deps = match &units[i].file {
            Some(file) => file
                .imports
                .iter()
                .map(|im| {
                    let target = resolve(root, &units[i].path, &im.path).ok()?;
                    units.iter().position(|u| u.path == target)
                })
                .collect(),
            None => Vec::new(),
        };
        units[i].deps = deps;
    }
    let order = topological(&units, &mut diags);
    let mut exports: HashMap<usize, Exports> = HashMap::new();
    let mut declared: HashMap<String, String> = HashMap::new();
    let mut out = Vec::new();
    for i in order {
        let unit = &units[i];
        let Some(file) = &unit.file else { continue };
        for name in lower::declared_names(file) {
            match declared.get(&name.text) {
                Some(other) => diags.push(at(
                    &unit.src,
                    &unit.relative,
                    name.span.clone(),
                    format!(
                        "`{}` is also declared in {other}; files compiled together share one \
                         namespace",
                        name.text
                    ),
                )),
                None => {
                    declared.insert(name.text.clone(), unit.relative.clone());
                }
            }
        }
        let mut imported = Imported::default();
        let folder = unit.path.parent().unwrap_or(root).to_path_buf();
        imported.assets = Some((root.to_path_buf(), folder));
        for (import, dep) in file.imports.iter().zip(&unit.deps) {
            let Some(dep_exports) = dep.and_then(|d| exports.get(&d)) else {
                continue;
            };
            imported.types.defs.extend(dep_exports.types.clone());
            for name in &import.names {
                if !dep_exports.names.contains(&name.text) {
                    diags.push(at(
                        &unit.src,
                        &unit.relative,
                        name.span.clone(),
                        format!("`{}` is not declared in {}", name.text, import.path),
                    ));
                } else if let Some(iface) = dep_exports.ifaces.get(&name.text) {
                    imported.ifaces.insert(name.text.clone(), iface.clone());
                } else {
                    imported.types.visible.insert(name.text.clone());
                }
            }
        }
        let (result, own) = lower::generate(&unit.src, file, imported);
        exports.insert(i, own);
        match result {
            Ok(rust) => out.push(Compiled {
                path: unit.path.clone(),
                relative: unit.relative.clone(),
                rust,
            }),
            Err(errors) => diags.extend(errors.into_iter().map(|mut d| {
                d.file = Some(unit.relative.clone());
                d
            })),
        }
    }
    if diags.is_empty() {
        out.sort_by(|a, b| a.relative.cmp(&b.relative));
        Ok(out)
    } else {
        Err(diags)
    }
}

/// The files in an order where each comes after those it imports; a cycle is
/// reported at the import that closes it.
fn topological(units: &[Unit], diags: &mut Vec<Diagnostic>) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn visit(
        i: usize,
        units: &[Unit],
        marks: &mut [Mark],
        stack: &mut Vec<usize>,
        order: &mut Vec<usize>,
        diags: &mut Vec<Diagnostic>,
    ) {
        marks[i] = Mark::Open;
        stack.push(i);
        let imports = units[i].file.as_ref().map_or(&[][..], |f| &f.imports[..]);
        for (import, dep) in imports.iter().zip(&units[i].deps) {
            let Some(d) = *dep else { continue };
            match marks[d] {
                Mark::Open => {
                    let from = stack.iter().position(|&s| s == d).unwrap_or(0);
                    let mut cycle: Vec<&str> = stack[from..]
                        .iter()
                        .map(|&s| units[s].relative.as_str())
                        .collect();
                    cycle.push(&units[d].relative);
                    diags.push(at(
                        &units[i].src,
                        &units[i].relative,
                        import.path_span.clone(),
                        format!("import cycle: {}", cycle.join(" → ")),
                    ));
                }
                Mark::New => visit(d, units, marks, stack, order, diags),
                Mark::Done => {}
            }
        }
        stack.pop();
        marks[i] = Mark::Done;
        order.push(i);
    }
    let mut marks = vec![Mark::New; units.len()];
    let mut order = Vec::new();
    for i in 0..units.len() {
        if marks[i] == Mark::New {
            visit(i, units, &mut marks, &mut Vec::new(), &mut order, diags);
        }
    }
    order
}

/// The file `path` (as written in an import of `from`) names, kept inside `root`.
fn resolve(root: &Path, from: &Path, path: &str) -> Result<PathBuf, String> {
    if !path.ends_with(".lipos") {
        return Err(format!("`{path}` is not a .lipos file"));
    }
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(format!(
            "`{path}`: an import path is relative to this file and uses `/`"
        ));
    }
    let mut target = from.parent().unwrap_or(root).to_path_buf();
    for part in Path::new(path).components() {
        match part {
            Component::Normal(p) => target.push(p),
            Component::ParentDir => {
                if !target.pop() {
                    return Err(format!("`{path}` leaves the crate"));
                }
            }
            Component::CurDir => {}
            _ => return Err(format!("`{path}`: an import path is relative to this file")),
        }
    }
    if !target.starts_with(root) {
        return Err(format!("`{path}` is outside the crate"));
    }
    if !target.is_file() {
        return Err(format!("no file `{path}` next to this one"));
    }
    Ok(target)
}

fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn at(src: &str, file: &str, span: std::ops::Range<usize>, message: String) -> Diagnostic {
    let mut d = Diagnostic::new(src, span, message);
    d.file = Some(file.to_string());
    d
}

fn file_error(file: &str, message: String) -> Diagnostic {
    at("", file, 0..0, message)
}
