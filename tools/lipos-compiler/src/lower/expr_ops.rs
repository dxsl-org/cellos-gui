// SPDX-License-Identifier: MIT OR Apache-2.0
//! Operators, conditionals, lists and the built-in functions of `.lipos`
//! expressions (see `expr.rs` for names, strings and the modes).

use super::expr::{Lowered, Mode};
use super::ty::Ty;
use super::Lower;
use crate::syntax::ast::{BinOp, Expr, Name, Span, UnaryOp};

impl Lower<'_> {
    pub(super) fn unary(
        &mut self,
        e: &Expr,
        op: UnaryOp,
        inner: &Expr,
        mode: Mode,
    ) -> Option<Lowered> {
        let l = self.expr(inner, mode)?;
        let (sym, ok) = match op {
            UnaryOp::Not => ("!", l.ty == Ty::Bool),
            UnaryOp::Neg => ("-", l.ty.is_numeric()),
        };
        if !ok {
            self.error(
                e.span.clone(),
                format!("`{sym}` does not apply to {}", l.ty),
            );
            return None;
        }
        let mut out = Lowered::compound(format!("{sym}{}", l.operand()), l.ty.clone(), &[&l]);
        out.int_literal = l.int_literal;
        out.atomic = true;
        Some(out)
    }
    /// Both operands as one numeric type: float if either is.
    fn unify_numbers(
        &mut self,
        a: &Lowered,
        b: &Lowered,
        span: &Span,
    ) -> Option<(String, String, Ty)> {
        if a.ty == Ty::Int && b.ty == Ty::Int {
            return Some((a.operand(), b.operand(), Ty::Int));
        }
        let wrap = |s: String, l: &Lowered| {
            if l.atomic || l.ty == Ty::Int {
                s
            } else {
                format!("({s})")
            }
        };
        let x = self.coerce(a, &Ty::Float, span)?;
        let y = self.coerce(b, &Ty::Float, span)?;
        Some((wrap(x, a), wrap(y, b), Ty::Float))
    }
    pub(super) fn binary(
        &mut self,
        e: &Expr,
        a: &Expr,
        op: BinOp,
        b: &Expr,
        mode: Mode,
    ) -> Option<Lowered> {
        let (x, y) = (self.expr(a, mode)?, self.expr(b, mode)?);
        let mismatch = |lower: &mut Self, what: &str| {
            lower.error(
                e.span.clone(),
                format!("`{}` {what}, not {} and {}", op.rust(), x.ty, y.ty),
            );
            None
        };
        let (code, ty) = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                if !(x.ty.is_numeric() && y.ty.is_numeric()) {
                    let hint = if x.ty == Ty::Str || y.ty == Ty::Str {
                        "takes numbers (join text with `\"\\{a}\\{b}\"`)"
                    } else {
                        "takes numbers"
                    };
                    return mismatch(self, hint);
                }
                let (l, r, ty) = self.unify_numbers(&x, &y, &e.span)?;
                (format!("{l} {} {r}", op.rust()), ty)
            }
            BinOp::And | BinOp::Or => {
                if x.ty != Ty::Bool || y.ty != Ty::Bool {
                    return mismatch(self, "takes bools");
                }
                (
                    format!("{} {} {}", x.operand(), op.rust(), y.operand()),
                    Ty::Bool,
                )
            }
            _ => {
                let ordered = !matches!(op, BinOp::Eq | BinOp::Ne);
                if x.ty.is_numeric() && y.ty.is_numeric() {
                    let (l, r, _) = self.unify_numbers(&x, &y, &e.span)?;
                    (format!("{l} {} {r}", op.rust()), Ty::Bool)
                } else if x.ty == y.ty
                    && !ordered
                    && matches!(
                        x.ty,
                        Ty::Str | Ty::Bool | Ty::Color | Ty::Struct(_) | Ty::Enum(_)
                    )
                {
                    (
                        format!("{} {} {}", x.operand(), op.rust(), y.operand()),
                        Ty::Bool,
                    )
                } else {
                    return mismatch(
                        self,
                        if ordered {
                            "compares numbers"
                        } else {
                            "compares equal types"
                        },
                    );
                }
            }
        };
        Some(Lowered::compound(code, ty, &[&x, &y]))
    }
    pub(super) fn ternary(&mut self, c: &Expr, a: &Expr, b: &Expr, mode: Mode) -> Option<Lowered> {
        let cond = self.expr(c, mode)?;
        let (x, y) = (self.expr(a, mode)?, self.expr(b, mode)?);
        if cond.ty != Ty::Bool {
            self.error(
                c.span.clone(),
                format!("a condition is a bool, not {}", cond.ty),
            );
            return None;
        }
        let (l, r, ty) = if x.ty.is_numeric() && y.ty.is_numeric() {
            let ty = if x.ty == Ty::Int && y.ty == Ty::Int {
                Ty::Int
            } else {
                Ty::Float
            };
            (
                self.coerce(&x, &ty, &a.span)?,
                self.coerce(&y, &ty, &b.span)?,
                ty,
            )
        } else if x.ty == Ty::Str && y.ty == Ty::Str {
            // `&str` and `String` branches meet as `String`.
            (
                format!("String::from({})", x.code),
                format!("String::from({})", y.code),
                Ty::Str,
            )
        } else if x.ty == y.ty {
            (x.code.clone(), y.code.clone(), x.ty.clone())
        } else {
            self.error(
                a.span.start..b.span.end,
                format!("both branches need one type, not {} and {}", x.ty, y.ty),
            );
            return None;
        };
        let code = format!("if {} {{ {l} }} else {{ {r} }}", cond.code);
        let mut out = Lowered::compound(code, ty, &[&cond, &x, &y]);
        out.owned = out.ty == Ty::Str;
        Some(out)
    }
    pub(super) fn list(&mut self, items: &[Expr], mode: Mode) -> Option<Lowered> {
        let lowered: Vec<Lowered> = items
            .iter()
            .map(|i| self.expr(i, mode))
            .collect::<Option<_>>()?;
        let item_ty = if lowered.iter().all(|l| l.ty.is_numeric()) && !lowered.is_empty() {
            if lowered.iter().all(|l| l.ty == Ty::Int) {
                Ty::Int
            } else {
                Ty::Float
            }
        } else {
            let first = lowered.first().map_or(Ty::Str, |l| l.ty.clone());
            if let Some(bad) = lowered.iter().zip(items).find(|(l, _)| l.ty != first) {
                self.error(
                    bad.1.span.clone(),
                    format!("list items need one type: {first} and {}", bad.0.ty),
                );
                return None;
            }
            first
        };
        let codes: Vec<String> = lowered
            .iter()
            .zip(items)
            .map(|(l, i)| self.coerce(l, &item_ty, &i.span))
            .collect::<Option<_>>()?;
        let refs: Vec<&Lowered> = lowered.iter().collect();
        let mut out = Lowered::compound(
            format!("[{}]", codes.join(", ")),
            Ty::List(Box::new(item_ty)),
            &refs,
        );
        out.atomic = true;
        Some(out)
    }
    pub(super) fn call(
        &mut self,
        e: &Expr,
        name: &Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        let arity = match name.text.as_str() {
            "linear_gradient" => return self.linear_gradient(e, args, mode),
            "round" | "floor" | "ceil" => return self.int_of(e, name, args, mode),
            "min" | "max" => 2,
            "abs" => 1,
            "clamp" => 3,
            _ => return self.user_call(e, name, args, mode),
        };
        if args.len() != arity {
            self.error(
                e.span.clone(),
                format!("`{}` takes {arity} argument(s)", name.text),
            );
            return None;
        }
        let lowered: Vec<Lowered> = args
            .iter()
            .map(|a| self.expr(a, mode))
            .collect::<Option<_>>()?;
        if let Some((l, a)) = lowered.iter().zip(args).find(|(l, _)| !l.ty.is_numeric()) {
            self.error(
                a.span.clone(),
                format!("`{}` takes numbers, not {}", name.text, l.ty),
            );
            return None;
        }
        let ty = if lowered.iter().all(|l| l.ty == Ty::Int) {
            Ty::Int
        } else {
            Ty::Float
        };
        let codes: Vec<String> = lowered
            .iter()
            .zip(args)
            .map(|(l, a)| self.coerce(l, &ty, &a.span))
            .collect::<Option<_>>()?;
        let rust_ty = ty.rust();
        let code = match (name.text.as_str(), &ty) {
            // `f32::abs` is not in `core` on older toolchains.
            ("abs", Ty::Float) => format!("f32::max({0}, -({0}))", codes[0]),
            (f, _) => format!("{rust_ty}::{f}({})", codes.join(", ")),
        };
        let refs: Vec<&Lowered> = lowered.iter().collect();
        let mut out = Lowered::compound(code, ty, &refs);
        out.atomic = true;
        Some(out)
    }
}
