// SPDX-License-Identifier: MIT OR Apache-2.0
//! What each component of a file offers the components using it: its `pub`
//! properties, its callbacks and its `pub fn`s. Collected before any component
//! is lowered, so a component may use one declared after it.

use std::collections::HashMap;

use super::ty::Ty;
use super::types::Types;
use crate::syntax::ast::{File, FnBody, Param};

#[derive(Clone)]
pub(crate) struct CallbackSig {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    /// `None`: the callback returns nothing.
    pub ret: Option<Ty>,
}

#[derive(Clone)]
pub(crate) struct FnSig {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    /// `Some` for a pure function, `None` for an action.
    pub ret: Option<Ty>,
}

#[derive(Clone, Default)]
pub(crate) struct Iface {
    pub props: Vec<(String, Ty)>,
    /// It has a `slot;` for its user's children.
    pub slotted: bool,
    pub callbacks: Vec<CallbackSig>,
    pub fns: Vec<FnSig>,
}

/// The interfaces of every component in `file`. Declarations with unknown
/// types are left out; the component's own lowering reports them.
pub(crate) fn collect(file: &File, types: &Types) -> HashMap<String, Iface> {
    let mut ifaces = HashMap::new();
    for comp in &file.components {
        let mut iface = Iface {
            slotted: super::slots::has_slot(&comp.body),
            ..Iface::default()
        };
        for p in comp.properties.iter().filter(|p| p.public) {
            if let Some(ty) = types.resolve(&p.ty.text) {
                iface.props.push((p.name.text.clone(), ty));
            }
        }
        for c in &comp.callbacks {
            let ret = match &c.ret {
                None => None,
                Some(r) => match types.resolve(&r.text) {
                    Some(ty) => Some(ty),
                    None => continue,
                },
            };
            if let Some(params) = params(&c.params, types) {
                iface.callbacks.push(CallbackSig {
                    name: c.name.text.clone(),
                    params,
                    ret,
                });
            }
        }
        for f in comp.functions.iter().filter(|f| f.public) {
            let ret = match &f.body {
                FnBody::Pure { ret, .. } => match types.resolve(&ret.text) {
                    Some(ty) => Some(ty),
                    None => continue,
                },
                FnBody::Action(_) => None,
            };
            if let Some(params) = params(&f.params, types) {
                iface.fns.push(FnSig {
                    name: f.name.text.clone(),
                    params,
                    ret,
                });
            }
        }
        ifaces.entry(comp.name.text.clone()).or_insert(iface);
    }
    ifaces
}

/// Typed parameters, or `None` when a type is unknown.
pub(crate) fn params(params: &[Param], types: &Types) -> Option<Vec<(String, Ty)>> {
    params
        .iter()
        .map(|p| {
            types
                .resolve(&p.ty.text)
                .map(|ty| (p.name.text.clone(), ty))
        })
        .collect()
}
