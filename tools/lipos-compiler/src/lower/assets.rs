// SPDX-License-Identifier: MIT OR Apache-2.0
//! `image_url("icons/save.svg")`: a file next to the `.lipos` file, built
//! into the program (`include_bytes!` of its absolute path).

use std::path::{Component, Path, PathBuf};

use super::emit::rust_str;
use super::widgets::Asset;
use super::Lower;
use crate::syntax::ast::{Expr, ExprKind, StrPart};

impl Lower<'_> {
    /// A file property: `image_url("..")`, or a Rust value as before.
    pub(super) fn asset(&mut self, e: &Expr, kind: Asset) -> Option<String> {
        let ExprKind::Call(name, args) = &e.kind else {
            return self.rust_value(e);
        };
        if name.text != "image_url" {
            return self.rust_value(e);
        }
        let file = match args.as_slice() {
            [Expr {
                kind: ExprKind::Str(parts),
                ..
            }] => match parts.as_slice() {
                [StrPart::Lit(s)] => s.clone(),
                [] => String::new(),
                _ => {
                    self.error(
                        e.span.clone(),
                        "`image_url` takes a file name without `\\{..}`",
                    );
                    return None;
                }
            },
            _ => {
                self.error(e.span.clone(), "`image_url` takes one file name in quotes");
                return None;
            }
        };
        let path = match self.asset_path(&file, kind) {
            Ok(path) => path,
            Err(message) => {
                self.error(e.span.clone(), message);
                return None;
            }
        };
        let bytes = format!("include_bytes!({})", rust_str(&path.to_string_lossy()));
        Some(match kind {
            Asset::Image => format!("::lipos::__lipos_image_file!({bytes})"),
            Asset::Bytes => bytes,
        })
    }

    fn asset_path(&self, file: &str, kind: Asset) -> Result<PathBuf, String> {
        let Some((root, folder)) = &self.assets else {
            return Err(
                "`image_url` reads files next to a .lipos file, so it works in files \
                        compiled by lipos-build, not in `lipos!`"
                    .into(),
            );
        };
        let ext = Path::new(file)
            .extension()
            .map(|x| x.to_string_lossy().to_ascii_lowercase());
        let wanted: &[&str] = match kind {
            Asset::Image => &["png", "jpg", "jpeg"],
            Asset::Bytes => &["svg"],
        };
        if !ext.as_deref().is_some_and(|x| wanted.contains(&x)) {
            return Err(format!(
                "`{file}`: this takes a {} file",
                wanted.join(" or ")
            ));
        }
        if file.starts_with('/') || file.contains('\\') || file.contains(':') {
            return Err(format!(
                "`{file}`: the path is relative to this file and uses `/`"
            ));
        }
        let mut target = folder.clone();
        for part in Path::new(file).components() {
            match part {
                Component::Normal(p) => target.push(p),
                Component::ParentDir => {
                    target.pop();
                }
                Component::CurDir => {}
                _ => return Err(format!("`{file}`: the path is relative to this file")),
            }
        }
        if !target.starts_with(root) {
            return Err(format!("`{file}` is outside the crate"));
        }
        if !target.is_file() {
            return Err(format!("no file `{file}` next to this one"));
        }
        Ok(target)
    }

    fn rust_value(&mut self, e: &Expr) -> Option<String> {
        self.rust_item(e, true)
    }
}
