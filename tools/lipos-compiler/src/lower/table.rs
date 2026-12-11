// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TableView { rows: people; TableColumn { title: "Name"; field: name; } }`:
//! `rows` names a list property of struct rows, and each column shows one
//! field of the row as text.

use super::ty::Ty;
use super::Lower;
use crate::syntax::ast::{Element, Expr, ExprKind, Name, Node};

const COLUMN_PROPS: &[&str] = &["title", "field", "width"];

impl Lower<'_> {
    /// The row struct of `rows: xs;`, a list property of structs; `report`
    /// says whether a wrong one is an error here (it is reported once).
    fn table_row(&mut self, value: &Expr, report: bool) -> Option<(String, String)> {
        let found = match &value.kind {
            ExprKind::Name(n) => self.list_prop(&Name {
                text: n.clone(),
                span: value.span.clone(),
            }),
            _ => None,
        };
        match found {
            Some((var, Ty::Struct(row))) => Some((var, row)),
            _ if !report => None,
            _ => {
                self.error(
                    value.span.clone(),
                    "`rows` names a list property of struct rows (`property <[Person]> people;`)",
                );
                None
            }
        }
    }

    /// `rows: xs;` as the builder's argument.
    pub(super) fn table_rows(&mut self, value: &Expr) -> Option<String> {
        self.table_row(value, true)
            .map(|(var, _)| format!("&{var}"))
    }

    /// The `.column(..)` calls of `table`.
    pub(super) fn table_columns(&mut self, table: &Element) -> Vec<String> {
        let row = table
            .bindings
            .iter()
            .find(|b| b.name.text == "rows")
            .and_then(|b| self.table_row(&b.value, false));
        let mut calls = Vec::new();
        for node in &table.children {
            let Node::Element(col) = node else {
                self.error(
                    node.span(),
                    "a `TableView` holds `TableColumn { .. }` elements",
                );
                continue;
            };
            if col.name.text != "TableColumn" || col.id.is_some() || !col.children.is_empty() {
                self.error(
                    col.name.span.clone(),
                    "a `TableView` holds `TableColumn { title: ..; field: ..; }` elements",
                );
                continue;
            }
            if let Some(code) = row.as_ref().and_then(|(_, ty)| self.table_column(col, ty)) {
                calls.push(code);
            }
        }
        calls
    }

    fn table_column(&mut self, col: &Element, row: &str) -> Option<String> {
        for b in &col.bindings {
            if !COLUMN_PROPS.contains(&b.name.text.as_str()) {
                self.error(
                    b.name.span.clone(),
                    format!("a `TableColumn` takes {}", COLUMN_PROPS.join(", ")),
                );
            }
        }
        let find = |name| col.bindings.iter().find(|b| b.name.text == name);
        let title = match find("title").map(|b| &b.value.kind) {
            Some(ExprKind::Str(_)) => self.fixed(&find("title")?.value, &Ty::Str)?,
            _ => {
                self.error(
                    col.name.span.clone(),
                    "a `TableColumn` needs a `title` string",
                );
                return None;
            }
        };
        let Some(field) = find("field") else {
            self.error(
                col.name.span.clone(),
                "a `TableColumn` needs `field: name;`",
            );
            return None;
        };
        let ExprKind::Name(name) = &field.value.kind else {
            self.error(field.value.span.clone(), "`field` names a field of the row");
            return None;
        };
        let fields = self
            .types
            .fields(&Ty::Struct(row.into()))
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        let text = match fields.iter().find(|(f, _)| f == name).map(|(_, t)| t) {
            Some(Ty::Str) => format!("r.{name}.clone()"),
            Some(t) if t.is_display() => format!("format!(\"{{}}\", r.{name})"),
            Some(t) => {
                let msg = format!("`{name}` is {t} and cannot be shown as text");
                self.error(field.value.span.clone(), msg);
                return None;
            }
            None => {
                let msg = format!("{row} has no field `{name}`");
                self.error(field.value.span.clone(), msg);
                return None;
            }
        };
        let mut code = format!(".column(ui::TableColumn::new({title}, |r: &{row}| {text})");
        if let Some(w) = find("width") {
            code.push_str(&format!(".width({})", self.fixed(&w.value, &Ty::Float)?));
        }
        code.push(')');
        Some(code)
    }
}
