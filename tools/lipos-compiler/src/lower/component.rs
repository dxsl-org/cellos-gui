// SPDX-License-Identifier: MIT OR Apache-2.0
//! One component → its struct, `new()`, methods and private functions.
//!
//! `new()` declares, in order: properties, callbacks, the signals of named
//! elements (and handles of named components), action functions, the values
//! named elements are bound to, then the tree. Pure functions become module
//! items taking the signals they read as trailing `&T` parameters.

use super::emit::{block, indent, list};
use super::handler::capturing;
use super::iface::{self, CallbackSig};
use super::methods::{callback_ty, on_method, SLOT_METHODS};
use super::names;
use super::ty::Ty;
use super::{Conv, Func, Lower};
use crate::syntax::ast::{Component, FnBody, Property};

/// The Rust type of a parameter of a function or method: text is borrowed.
pub(crate) fn param_ty(ty: &Ty) -> String {
    match ty {
        Ty::Str => "&str".into(),
        Ty::Struct(n) | Ty::Opaque(n) => format!("&{n}"),
        other => other.rust(),
    }
}

impl<'a> Lower<'a> {
    pub(super) fn component(&mut self, comp: &'a Component) -> String {
        self.props.clear();
        self.locals.clear();
        self.named.clear();
        self.callbacks.clear();
        self.funcs.clear();
        self.lowering.clear();
        self.pure_items.clear();
        self.action_lines.clear();
        self.current = comp.name.text.clone();
        self.hidden = super::scope::hidden_names(&comp.body);
        self.slotted = super::slots::has_slot(&comp.body);
        self.focus_targets = super::focus::focus_targets(comp);
        self.focus_vars.clear();
        for (span, message) in super::slots::slot_errors(&comp.body) {
            self.error(span, message);
        }
        let name = comp.name.text.clone();

        let mut fields = Vec::new();
        let mut init = Vec::new();
        let mut body = Vec::new();
        for prop in &comp.properties {
            let Some((ty, value)) = self.property(prop) else {
                continue;
            };
            let rust_ty = ty.rust();
            if prop.public {
                fields.push(format!("pub {}: Signal<{rust_ty}>", prop.name.text));
                init.push(prop.name.text.clone());
            }
            body.push(format!(
                "let {}: Signal<{rust_ty}> = Signal::new({value});",
                prop.name.text
            ));
            let is_list = matches!(ty, Ty::Model(_));
            self.props.push(super::Prop {
                name: prop.name.text.clone(),
                var: prop.name.text.clone(),
                ty,
                conv: Conv::Plain,
                row: None,
            });
            if is_list {
                // `xs.length` follows the rows of whatever model `xs` holds.
                let name = &prop.name.text;
                body.push(format!(
                    "let {name}_length: Signal<usize> = ModelRc::length_of(&{name});"
                ));
                self.props.push(super::Prop {
                    name: format!("{name}.length"),
                    var: format!("{name}_length"),
                    ty: Ty::Int,
                    conv: Conv::Count,
                    row: None,
                });
            }
        }
        let mut methods = Vec::new();
        for cb in &comp.callbacks {
            names::check_member_name(self, &cb.name);
            let ret = match &cb.ret {
                None => Some(None),
                Some(r) => self.decl_ty(r).map(Some),
            };
            let (Some(params), Some(ret)) = (self.decl_params(&cb.params), ret) else {
                continue;
            };
            let sig = CallbackSig {
                name: cb.name.text.clone(),
                params,
                ret,
            };
            let ty = callback_ty(&sig);
            body.push(format!("let {}: {ty} = Callback::new();", sig.name));
            fields.push(format!("{}: {ty}", sig.name));
            init.push(sig.name.clone());
            methods.push(on_method(&sig));
            self.callbacks.push(sig);
        }
        for f in &comp.functions {
            names::check_member_name(self, &f.name);
            if matches!(
                f.name.text.as_str(),
                "min" | "max" | "abs" | "clamp" | "round" | "floor" | "ceil" | "linear_gradient"
            ) {
                self.error(
                    f.name.span.clone(),
                    format!(
                        "`{}` is a built-in function; choose another name",
                        f.name.text
                    ),
                );
            }
            let ret = match &f.body {
                FnBody::Pure { ret, .. } => match self.decl_ty(ret) {
                    Some(ty) => Some(ty),
                    None => continue,
                },
                FnBody::Action(_) => None,
            };
            let Some(params) = self.decl_params(&f.params) else {
                continue;
            };
            self.funcs.push(Func {
                def: f,
                done: false,
                name: f.name.text.clone(),
                public: f.public,
                params,
                ret,
                reads: None,
            });
        }

        let (declared, bound) = self.root_scope(&comp.body);
        body.extend(declared);
        for i in 0..self.funcs.len() {
            self.function(i);
        }
        body.append(&mut self.action_lines);
        body.extend(bound);

        let tree = if comp.body.is_empty() {
            self.error(
                comp.name.span.clone(),
                format!("component `{name}` has no elements"),
            );
            "ui::column![]".to_string()
        } else {
            self.single(&comp.body)
        };
        self.public_fns(&mut fields, &mut init, &mut methods);
        if self.slotted {
            // The tree is built when the component is placed, around the
            // children its user gave; the builder holds its own handles.
            let build = format!(
                "move |__lipos_slot: Vec<Box<dyn Node>>| {}",
                block(&[format!("{tree}.into_node()")])
            );
            let held = capturing(&self.root_handles(), build);
            body.push(format!("let __lipos_root = TreeSlot::deferred({held});"));
            init.push("__lipos_root".into());
            methods.push(SLOT_METHODS.into());
        } else {
            body.push(format!("let __lipos_root = {tree};"));
            init.push("__lipos_root: TreeSlot::new(__lipos_root)".into());
        }
        body.push(list("Self {", &init, "}"));
        fields.push("__lipos_root: TreeSlot".into());

        let methods: String = methods
            .iter()
            .map(|m| format!("\n\n{}", indent(m)))
            .collect();
        let items: String = self.pure_items.iter().map(|i| format!("\n\n{i}")).collect();
        format!(
            "/// Generated from `component {name}`.\n#[derive(Clone)]\n{struct_}\n\n\
             impl {name} {{\n    /// Builds the widget tree; the `pub` fields are its properties.\n    \
             pub fn new() -> Self {{\n{body}\n    }}{methods}\n}}\n\n\
             impl Default for {name} {{\n    fn default() -> Self {{\n        Self::new()\n    }}\n}}\n\n\
             impl IntoNode for {name} {{\n    fn into_node(self) -> Box<dyn Node> {{\n        \
             self.__lipos_root.into_node()\n    }}\n}}{items}",
            struct_ = list(&format!("pub struct {name} {{"), &fields, "}"),
            body = indent(&indent(&body.join("\n"))),
        )
    }

    /// The Rust type of the value the signal in variable `var` holds.
    pub(super) fn var_ty(&self, var: &str) -> String {
        match self.props.iter().find(|p| p.var == var) {
            Some(p) if p.conv == Conv::Index => "Option<usize>".into(),
            Some(p) if p.conv == Conv::Count => "usize".into(),
            Some(p) => p.ty.rust(),
            None => "_".into(),
        }
    }

    /// The type a declaration names, or an error.
    fn decl_ty(&mut self, name: &crate::syntax::ast::Name) -> Option<Ty> {
        let ty = self.types.resolve(&name.text);
        if ty.is_none() {
            self.error(name.span.clone(), super::types::unknown_type(&name.text));
        }
        ty
    }

    fn decl_params(&mut self, params: &[crate::syntax::ast::Param]) -> Option<Vec<(String, Ty)>> {
        let mut ok = true;
        for (i, p) in params.iter().enumerate() {
            names::check_rust_name(self, &p.name);
            if params[..i].iter().any(|q| q.name.text == p.name.text) {
                self.error(
                    p.name.span.clone(),
                    format!("parameter `{}` is declared twice", p.name.text),
                );
            }
            ok &= self.decl_ty(&p.ty).is_some();
        }
        if ok {
            iface::params(params, &self.types)
        } else {
            None
        }
    }

    /// The type and initial value of a property declaration.
    fn property(&mut self, prop: &Property) -> Option<(Ty, String)> {
        names::check_property(self, prop);
        let Some(ty) = self.types.resolve(&prop.ty.text) else {
            self.error(
                prop.ty.span.clone(),
                super::types::unknown_type(&prop.ty.text),
            );
            return None;
        };
        let value = match &prop.default {
            None => ty.zero().to_string(),
            Some(default) => {
                let fixed = self.fixed(default, &ty)?;
                if ty == Ty::Str {
                    format!("String::from({fixed})")
                } else {
                    fixed
                }
            }
        };
        Some((ty, value))
    }
}
