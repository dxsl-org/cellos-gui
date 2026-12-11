// SPDX-License-Identifier: MIT OR Apache-2.0
//! `animate p { .. }` and `states { .. }` inside an element.

use super::ast::{Animation, State};
use super::lexer::Tok;
use super::parser::{PResult, Parser};

impl Parser<'_> {
    /// `animate prop { duration: e; easing: name; }`
    pub(super) fn animation(&mut self) -> PResult<Animation> {
        self.bump();
        let prop = self.name("the property to animate")?;
        self.expect_punct("{")?;
        let mut a = Animation {
            prop,
            duration: None,
            easing: None,
        };
        while !self.eat_punct("}") {
            if self.at_word("duration") && self.peek_at(1).kind == Tok::Punct(":") {
                self.bump();
                self.bump();
                a.duration = Some(self.expr()?);
            } else if self.at_word("easing") && self.peek_at(1).kind == Tok::Punct(":") {
                self.bump();
                self.bump();
                a.easing = Some(self.name("an easing: linear, ease_in, ease_out or ease_in_out")?);
            } else {
                return self.unexpected("`duration: ..;` or `easing: ..;`");
            }
            self.expect_punct(";")?;
        }
        Ok(a)
    }

    /// `states { name when cond { p: v; .. } .. }`
    pub(super) fn states(&mut self) -> PResult<Vec<State>> {
        self.bump();
        self.expect_punct("{")?;
        let mut out = Vec::new();
        while !self.eat_punct("}") {
            let name = self.name("a state name")?;
            if !self.at_word("when") {
                return self.unexpected("`when`");
            }
            self.bump();
            let when = self.header_expr()?;
            self.expect_punct("{")?;
            let mut bindings = Vec::new();
            while !self.eat_punct("}") {
                bindings.push(self.binding()?);
            }
            out.push(State {
                name,
                when,
                bindings,
            });
        }
        Ok(out)
    }
}

impl Parser<'_> {
    /// `a-b-c` at the cursor, joined with `_`, if it continues to a `:` (a
    /// kebab-case property name).
    pub(super) fn kebab_name(&self) -> Option<String> {
        let mut parts = vec![self.peek_word_at(0)?.to_string()];
        let mut at = 1;
        while self.peek_at(at).kind == Tok::Punct("-") && self.peek_at(at + 1).kind == Tok::Ident {
            parts.push(self.peek_word_at(at + 1)?.to_string());
            at += 2;
        }
        matches!(self.peek_at(at).kind, Tok::Punct(":" | "=>" | "(")).then(|| parts.join("_"))
    }
}

impl Parser<'_> {
    /// `if cond { stmts } [else if .. | else { stmts }]` in a handler.
    pub(super) fn if_stmt(&mut self) -> PResult<super::ast::Stmt> {
        self.bump();
        let cond = self.header_expr()?;
        let then = self.stmt_block()?;
        let otherwise = if self.at_word("else") {
            self.bump();
            if self.at_word("if") {
                vec![self.if_stmt()?]
            } else {
                self.stmt_block()?
            }
        } else {
            Vec::new()
        };
        Ok(super::ast::Stmt::If {
            cond,
            then,
            otherwise,
        })
    }

    fn stmt_block(&mut self) -> PResult<Vec<super::ast::Stmt>> {
        self.expect_punct("{")?;
        let mut out = Vec::new();
        while !self.eat_punct("}") {
            out.push(self.stmt()?);
        }
        Ok(out)
    }
}
