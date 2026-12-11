// SPDX-License-Identifier: MIT OR Apache-2.0
//! Functions: pure functions (module items taking the signals they
//! read as trailing `&T` parameters), action functions (`Rc<dyn Fn>` locals of
//! `new()`). Calls are in `calls.rs`.

use super::component::param_ty;
use super::emit::block;
use super::expr::Mode;
use super::handler::{capturing, closure_params, tail};
use super::methods::action_ty;
use super::ty::Ty;
use super::widgets::Args;
use super::Lower;
use crate::syntax::ast::{FnBody, Name};

impl Lower<'_> {
    /// Lowers function `i` once, after the ones it uses.
    pub(super) fn function(&mut self, i: usize) {
        if self.funcs[i].ret.is_some() {
            self.ensure_pure(i);
        } else {
            self.ensure_action(i);
        }
    }

    /// Starts lowering function `i`; `false` if it is done or part of a cycle.
    fn enter(&mut self, i: usize, at: &Name) -> bool {
        let name = self.funcs[i].name.clone();
        if let Some(pos) = self.lowering.iter().position(|n| *n == name) {
            let mut cycle = self.lowering[pos..].to_vec();
            cycle.push(name.clone());
            self.error(
                at.span.clone(),
                format!("functions cannot call themselves: {}", cycle.join(" → ")),
            );
            self.funcs[i].done = true;
            return false;
        }
        if self.funcs[i].done {
            return false;
        }
        self.lowering.push(name);
        true
    }

    /// Pushes function `i`'s parameters as the only locals; returns the
    /// locals to restore.
    fn params_in_scope(&mut self, i: usize) -> Vec<super::Local> {
        let saved = std::mem::take(&mut self.locals);
        for p in &self.funcs[i].def.params {
            if let Some((_, ty)) = self.funcs[i].params.iter().find(|(n, _)| *n == p.name.text) {
                let ty = ty.clone();
                self.push_local(&p.name, ty, false);
            }
        }
        saved
    }

    /// The signals pure function `i` reads, lowering it first if needed.
    pub(super) fn ensure_pure(&mut self, i: usize) -> Vec<String> {
        let def = self.funcs[i].def;
        if self.enter(i, &def.name) {
            let FnBody::Pure { expr, .. } = &def.body else {
                unreachable!("pure functions have an expression body")
            };
            let saved = self.params_in_scope(i);
            let ret = self.funcs[i].ret.clone().unwrap_or(Ty::Unit);
            let body = self.expr(expr, Mode::Reactive).and_then(|l| {
                let code = self.coerce(&l, &ret, &expr.span)?;
                let code = if ret == Ty::Str && !l.owned {
                    format!("String::from({code})")
                } else {
                    code
                };
                Some((code, l.props))
            });
            self.locals = saved;
            self.lowering.pop();
            let f = &mut self.funcs[i];
            f.done = true;
            if let Some((code, reads)) = body {
                let mut params: Vec<String> = f
                    .params
                    .iter()
                    .map(|(n, t)| format!("{n}: {}", param_ty(t)))
                    .collect();
                f.reads = Some(reads.clone());
                let name = f.name.clone();
                for var in &reads {
                    params.push(format!("{var}: &{}", self.var_ty(var)));
                }
                self.pure_items.push(format!(
                    "fn {name}({}) -> {} {}",
                    params.join(", "),
                    ret.rust(),
                    block(&[code])
                ));
            }
        }
        self.funcs[i].reads.clone().unwrap_or_default()
    }

    /// Lowers action function `i` into `let name: Rc<dyn Fn(..)> = ..;`.
    pub(super) fn ensure_action(&mut self, i: usize) {
        let def = self.funcs[i].def;
        if !self.enter(i, &def.name) {
            return;
        }
        let FnBody::Action(stmts) = &def.body else {
            unreachable!("actions have a statement body")
        };
        let saved = self.params_in_scope(i);
        let mut captures = Vec::new();
        let lines = self.body(stmts, None, &def.name.span, &mut captures);
        self.locals = saved;
        self.lowering.pop();
        self.funcs[i].done = true;
        let f = &self.funcs[i];
        let names: Vec<String> = f.params.iter().map(|(n, _)| n.clone()).collect();
        let tys: Vec<Ty> = f.params.iter().map(|(_, t)| t.clone()).collect();
        let (pattern, prelude) = closure_params(Args::Owned, &tys, &names);
        let typed: Vec<String> = pattern
            .split(", ")
            .filter(|p| !p.is_empty())
            .zip(&tys)
            .map(|(p, t)| format!("{p}: {}", t.rust()))
            .collect();
        let closure = format!("move |{}| {}", typed.join(", "), tail(prelude, lines));
        let line = format!(
            "let {}: {} = Rc::new({});",
            f.name,
            action_ty(&f.params),
            capturing(&captures, closure)
        );
        self.action_lines.push(line);
    }
}
