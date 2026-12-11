// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a component struct offers besides its `pub` fields: `on_<callback>`,
//! `pub fn` methods and, with a `slot;`, `with_children`/`set_children`.

use super::component::param_ty;
use super::emit::block;
use super::iface::CallbackSig;
use super::ty::Ty;
use super::Lower;

impl Lower<'_> {
    /// Methods (and the fields they use) for `pub fn`s.
    pub(super) fn public_fns(
        &mut self,
        fields: &mut Vec<String>,
        init: &mut Vec<String>,
        methods: &mut Vec<String>,
    ) {
        for i in 0..self.funcs.len() {
            let f = &self.funcs[i];
            if !f.public {
                continue;
            }
            let params: Vec<String> = f
                .params
                .iter()
                .map(|(n, t)| format!("{n}: {}", param_ty(t)))
                .collect();
            let signature = format!(
                "/// Generated from `pub fn {}`.\npub fn {}(&self{})",
                f.name,
                f.name,
                prefixed(&params)
            );
            let mut args: Vec<String> = f.params.iter().map(|(n, _)| n.clone()).collect();
            let (name, ret) = (f.name.clone(), f.ret.clone());
            match ret {
                Some(ret) => {
                    for var in f.reads.clone().unwrap_or_default() {
                        args.push(format!("&self.{var}.get()"));
                        // `pub` properties are fields already; other signals become private ones.
                        if !init.contains(&var) {
                            fields.push(format!("{var}: Signal<{}>", self.var_ty(&var)));
                            init.push(var.clone());
                        }
                    }
                    methods.push(format!(
                        "{signature} -> {} {{\n    {name}({})\n}}",
                        ret.rust(),
                        args.join(", ")
                    ));
                }
                None => {
                    let ty = action_ty(&self.funcs[i].params);
                    fields.push(format!("{name}: {ty}"));
                    init.push(name.clone());
                    let owned: Vec<String> = self.funcs[i]
                        .params
                        .iter()
                        .map(|(n, t)| match t {
                            Ty::Str => format!("String::from({n})"),
                            Ty::Struct(_) | Ty::Opaque(_) => format!("{n}.clone()"),
                            _ => n.clone(),
                        })
                        .collect();
                    methods.push(format!(
                        "{signature} {{\n    (self.{name})({})\n}}",
                        owned.join(", ")
                    ));
                }
            }
        }
    }
}

/// `, a, b` for a parameter list after `&self`.
fn prefixed(items: &[String]) -> String {
    items.iter().map(|i| format!(", {i}")).collect()
}

/// `Callback<(String, i32), bool>`
pub(crate) fn callback_ty(sig: &CallbackSig) -> String {
    let args = arg_tuple(&sig.params);
    match &sig.ret {
        Some(ret) => format!("Callback<{args}, {}>", ret.rust()),
        None => format!("Callback<{args}>"),
    }
}

/// `(String, i32)`, `(String,)` or `()`.
fn arg_tuple(params: &[(String, Ty)]) -> String {
    let tys: Vec<String> = params.iter().map(|(_, t)| t.rust()).collect();
    match tys.as_slice() {
        [one] => format!("({one},)"),
        _ => format!("({})", tys.join(", ")),
    }
}

/// `Rc<dyn Fn(String, i32)>`: an action function's closure.
pub(crate) fn action_ty(params: &[(String, Ty)]) -> String {
    let tys: Vec<String> = params.iter().map(|(_, t)| t.rust()).collect();
    format!("Rc<dyn Fn({})>", tys.join(", "))
}

/// `pub fn on_name(&self, f: impl Fn(A, B) -> R + 'static)`
pub(super) fn on_method(sig: &CallbackSig) -> String {
    let tys: Vec<String> = sig.params.iter().map(|(_, t)| t.rust()).collect();
    let ret = sig
        .ret
        .as_ref()
        .map_or(String::new(), |r| format!(" -> {}", r.rust()));
    let names: Vec<String> = (0..sig.params.len()).map(|i| format!("a{i}")).collect();
    let pattern = match names.as_slice() {
        [one] => format!("({one},)"),
        _ => format!("({})", names.join(", ")),
    };
    let body = block(&[format!(
        "self.{}.set(move |{pattern}| f({}));",
        sig.name,
        names.join(", ")
    )]);
    format!(
        "/// What runs when the component raises `{name}`; replaces the handler set before.\n\
         pub fn on_{name}(&self, f: impl Fn({}){ret} + 'static) {body}",
        tys.join(", "),
        name = sig.name,
    )
}

/// The methods of a component with a `slot;`.
pub(super) const SLOT_METHODS: &str =
    "/// Builds the component around `children`, placed where its `.lipos` says `slot;`.
pub fn with_children(children: impl IntoIterator<Item = Box<dyn Node>>) -> Self {
    let this = Self::new();
    this.set_children(children);
    this
}

/// The children placed at `slot;`, replacing those given before; they are
/// used when the component is placed.
pub fn set_children(&self, children: impl IntoIterator<Item = Box<dyn Node>>) {
    self.__lipos_root.set_children(children);
}";
