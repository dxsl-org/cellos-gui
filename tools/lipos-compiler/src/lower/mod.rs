// SPDX-License-Identifier: MIT OR Apache-2.0
//! Checked `.lipos` AST → Rust builder code, in one pass: every name, type and
//! widget property is checked as it is emitted, and each problem becomes a
//! [`Diagnostic`] (the output is discarded when there is any).
//!
//! Each component becomes a module holding `pub struct Name`, a `Clone`
//! handle whose `pub` properties are `Signal` fields, with `new()` building
//! the tree and `IntoNode` handing it to a parent. Generated code names only
//! `::lipos::__lipos` items and checks `ABI_V1`.

mod assets;
mod assign;
mod brush;
mod calls;
mod component;
mod component_use;
mod element;
mod element_checks;
mod emit;
mod expr;
mod expr_ops;
mod focus;
mod functions;
mod grid;
mod handler;
mod iface;
mod lists;
mod menus;
mod methods;
mod motion;
mod names;
mod popups;
mod records;
mod repeat;
mod scope;
mod slot;
mod slots;
mod table;
mod tabs;
mod ty;
mod types;
mod widget_table;
mod widgets;

use std::collections::HashMap;

use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{File, Function, Name, Span};
use emit::indent;
use iface::Iface;
use ty::Ty;
use types::Types;

/// What the generated modules import; every generated name comes from here.
const IMPORTS: &str = "use super::*;\nuse ::lipos::__lipos::{\n    \
    easing, format, math, ui, vec, AlignContent, AlignItems, Animated, Box, Callback, Color, CursorIcon,\n    \
    Date, DateLabels, Time,\n    \
    FlexItem, FlexWrap, FocusHandle, FontWeight, HorizontalAlignment, IntoNode, Justify, KeyEvent, Length,\n    \
    ModelRc, Node, Paint, PopupHandle, Rc, Signal, String, TextOverflow, TextSpan, TextWrap, ToString,\n    \
    TreeSlot, Vec, VerticalAlignment,\n};\n\
    const _: () = ::lipos::__lipos::ABI_V1;\n";

/// Lint allowances for generated code: it is complete, not tidy.
const ALLOW: &str = "#[allow(non_snake_case, unused_imports, unused_variables, unused_mut, \
    unused_parens, unused_braces, dead_code, clippy::all)]";

/// How a `.lipos` value is held in its signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conv {
    /// As the value itself.
    Plain,
    /// An int held as `Option<usize>`: `-1` is `None` (`ListView.selected`).
    Index,
    /// An int held as `usize`, read only (`xs.length`).
    Count,
}

/// The row a `for` over a model binds: writing it writes the model.
#[derive(Clone)]
pub(crate) struct RowOf {
    /// The variable holding the model signal (`Signal<ModelRc<T>>`).
    pub model: String,
    /// The variable holding the row's position (`Signal<i32>`).
    pub index: String,
}

/// A signal in scope: a property (`count`) or a member of a named element
/// (`input.text`, held in the Rust variable `input_text`).
pub(crate) struct Prop {
    /// The `.lipos` name: `count`, or `input.text` for a member.
    pub name: String,
    /// The Rust variable holding the signal.
    pub var: String,
    pub ty: Ty,
    pub conv: Conv,
    /// For a row of a `for` over a model: where writes go.
    pub row: Option<RowOf>,
}

/// A `for` variable or handler parameter in scope.
pub(crate) struct Local {
    pub name: String,
    pub ty: Ty,
    /// Loop variables are cloned into closures; parameters are closure args.
    pub is_loop: bool,
}

/// What an element name refers to.
#[derive(Clone)]
pub(crate) enum Named {
    Widget(&'static widgets::Widget),
    /// Another component of the file, by name.
    Component(String),
    /// A `PopupWindow`: its name is its `PopupHandle`.
    Popup,
}

/// A function of the component being lowered.
pub(crate) struct Func<'a> {
    pub def: &'a Function,
    pub name: String,
    pub public: bool,
    pub params: Vec<(String, Ty)>,
    /// `Some` for a pure function, `None` for an action.
    pub ret: Option<Ty>,
    /// Signals a pure function reads (directly or through others), as Rust
    /// variables, once it is lowered.
    pub reads: Option<Vec<String>>,
    /// Lowered (or found broken), so it is emitted once.
    pub done: bool,
}

pub(crate) struct Lower<'a> {
    pub src: &'a str,
    /// Every component of the file, with its interface.
    pub ifaces: HashMap<String, Iface>,
    /// The types this file can see.
    pub types: Types,
    /// The component being lowered.
    pub current: String,
    /// It has a `slot;`: its tree is built around its user's children.
    pub slotted: bool,
    /// Element names `.focus()` is called on, and their handles once declared.
    pub focus_targets: Vec<String>,
    pub focus_vars: Vec<(String, String)>,
    /// Animations named so far, and the slot code they put in place of a
    /// binding (by the binding name's offset).
    pub anim_count: usize,
    pub slot_overrides: Vec<(usize, String)>,
    pub props: Vec<Prop>,
    pub locals: Vec<Local>,
    /// Element names in scope.
    pub named: Vec<(String, Named)>,
    /// Element names declared inside a `for` body or `if` branch.
    pub hidden: Vec<String>,
    pub callbacks: Vec<iface::CallbackSig>,
    pub funcs: Vec<Func<'a>>,
    /// Functions being lowered, innermost last (finds recursion).
    pub lowering: Vec<String>,
    /// Lowered pure functions (module items) and actions (`let` lines).
    pub pure_items: Vec<String>,
    pub action_lines: Vec<String>,
    pub diags: Vec<Diagnostic>,
    /// See [`Imported::assets`].
    pub assets: Option<(std::path::PathBuf, std::path::PathBuf)>,
}

impl<'a> Lower<'a> {
    pub fn error(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::new(self.src, span, message));
    }

    /// The signal a `.lipos` name (`count`, `input.text`) refers to.
    pub fn prop(&self, name: &str) -> Option<&Prop> {
        self.props.iter().rev().find(|p| p.name == name)
    }

    pub fn local(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|l| l.name == name)
    }

    pub fn named(&self, name: &str) -> Option<&Named> {
        self.named
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, k)| k)
    }

    pub fn callback(&self, name: &str) -> Option<&iface::CallbackSig> {
        self.callbacks.iter().find(|c| c.name == name)
    }

    pub fn func(&self, name: &str) -> Option<usize> {
        self.funcs.iter().position(|f| f.name == name)
    }

    /// Whether `name` already names something a new name would clash with.
    pub fn taken(&self, name: &str) -> bool {
        self.prop(name).is_some()
            || self.props.iter().any(|p| p.var == name)
            || self.local(name).is_some()
            || self.named(name).is_some()
            || self.callback(name).is_some()
            || self.func(name).is_some()
    }

    /// Bring a loop variable or parameter into scope, unless it would hide
    /// another name.
    pub fn push_local(&mut self, name: &Name, ty: Ty, is_loop: bool) {
        if self.taken(&name.text) {
            self.error(
                name.span.clone(),
                format!("`{}` is already a name here", name.text),
            );
        }
        names::check_rust_name(self, name);
        self.locals.push(Local {
            name: name.text.clone(),
            ty,
            is_loop,
        });
    }
}

/// What a file gets from the files it imports.
#[derive(Default)]
pub(crate) struct Imported {
    /// Every type definition reachable through the imports; `visible` holds
    /// the imported type names.
    pub types: Types,
    /// The imported components.
    pub ifaces: HashMap<String, Iface>,
    /// The crate root and this file's folder, where `image_url("..")` files
    /// are found; `None` for source without a file (`lipos!`, `compile`).
    pub assets: Option<(std::path::PathBuf, std::path::PathBuf)>,
}

/// What a file offers the files importing it.
#[derive(Default)]
pub(crate) struct Exports {
    pub types: HashMap<String, types::TypeDef>,
    pub ifaces: HashMap<String, Iface>,
    /// Components and types declared in the file.
    pub names: Vec<String>,
}

/// Rust source for `file`, or every problem found in it; and what the file
/// exports (also when it has errors, so importers are checked too).
/// The components and types `file` declares.
pub(crate) fn declared_names(file: &File) -> Vec<&Name> {
    types::file_names(file)
}

pub(crate) fn generate<'a>(
    src: &'a str,
    file: &'a File,
    imported: Imported,
) -> (Result<String, Vec<Diagnostic>>, Exports) {
    let imported_names: Vec<String> = imported
        .types
        .visible
        .iter()
        .chain(imported.ifaces.keys())
        .cloned()
        .collect();
    let mut types = imported.types;
    let type_errors = types::declare(file, &mut types);
    let own = iface::collect(file, &types);
    let mut ifaces = imported.ifaces;
    ifaces.extend(own.iter().map(|(k, v)| (k.clone(), v.clone())));
    let mut lower = Lower {
        src,
        ifaces,
        types,
        current: String::new(),
        slotted: false,
        focus_targets: Vec::new(),
        focus_vars: Vec::new(),
        anim_count: 0,
        slot_overrides: Vec::new(),
        props: Vec::new(),
        locals: Vec::new(),
        named: Vec::new(),
        hidden: Vec::new(),
        callbacks: Vec::new(),
        funcs: Vec::new(),
        lowering: Vec::new(),
        pure_items: Vec::new(),
        action_lines: Vec::new(),
        diags: Vec::new(),
        assets: imported.assets,
    };
    for (span, message) in type_errors {
        lower.error(span, message);
    }
    for name in types::file_names(file) {
        if imported_names.contains(&name.text) {
            lower.error(
                name.span.clone(),
                format!("`{}` is imported; give this one another name", name.text),
            );
        }
    }
    for t in &file.types {
        names::check_type(&mut lower, t);
    }
    let mut out = String::from(
        "// Generated by lipos-compiler from a .lipos file. Change the .lipos source, or eject\n\
         // this file into the crate and stop compiling the .lipos.\n",
    );
    out.push_str(&types::emit(file, &lower.types, ALLOW));
    for (i, comp) in file.components.iter().enumerate() {
        names::check_component(&mut lower, comp, &file.components[..i]);
        let body = lower.component(comp);
        let module = format!("__lipos_{}", comp.name.text);
        out.push_str(&format!(
            "\n{ALLOW}\nmod {module} {{\n{}\n}}\npub use {module}::{};\n",
            indent(&format!("{IMPORTS}\n{body}")),
            comp.name.text
        ));
    }
    let exports = Exports {
        types: lower.types.defs.clone(),
        ifaces: own,
        names: types::file_names(file)
            .iter()
            .map(|n| n.text.clone())
            .collect(),
    };
    let result = if lower.diags.is_empty() {
        Ok(out)
    } else {
        Err(lower.diags)
    };
    (result, exports)
}
