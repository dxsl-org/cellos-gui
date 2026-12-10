// SPDX-License-Identifier: MIT OR Apache-2.0
//! Elements, bindings, handlers and their statements, `if` and `for`.

use super::ast::*;
use super::lexer::Tok;
use super::parser::{PResult, Parser};

impl Parser<'_> {
    pub(super) fn element(&mut self) -> PResult<Element> {
        let name = self.name("a widget name")?;
        let start = name.span.start;
        self.expect_punct("{")?;
        let mut el = Element {
            name,
            bindings: Vec::new(),
            handlers: Vec::new(),
            children: Vec::new(),
            span: 0..0,
        };
        while !self.eat_punct("}") {
            let next = self.peek_at(1).kind;
            let is_word =
                self.peek().kind == Tok::Ident && !self.at_word("if") && !self.at_word("for");
            match next {
                Tok::Punct(":" | "@=") if is_word => el.bindings.push(self.binding()?),
                Tok::Punct("=>" | "(") if is_word => el.handlers.push(self.handler()?),
                Tok::Punct("#=") if is_word => {
                    return self.error(
                        self.peek_at(1).span.clone(),
                        "`#=` was removed: a `:` binding already follows the properties it reads",
                    )
                }
                _ => el.children.push(self.node(
                    "a binding (`name: value;`), a handler (`name => { .. }`), an element, \
                     `if` or `for`",
                )?),
            }
        }
        el.span = start..self.toks_end();
        Ok(el)
    }
    fn binding(&mut self) -> PResult<Binding> {
        let name = self.name("a property name")?;
        let two_way = self.bump().kind == Tok::Punct("@=");
        let value = self.expr()?;
        self.expect_punct(";")?;
        Ok(Binding {
            name,
            two_way,
            value,
        })
    }
    fn handler(&mut self) -> PResult<Handler> {
        let name = self.name("a handler name")?;
        let params = if self.eat_punct("(") {
            let mut params = Vec::new();
            while !self.eat_punct(")") {
                params.push(self.name("a parameter name")?);
                if !self.at_punct(")") {
                    self.expect_punct(",")?;
                }
            }
            Some(params)
        } else {
            None
        };
        self.expect_punct("=>")?;
        self.expect_punct("{")?;
        let mut body = Vec::new();
        while !self.eat_punct("}") {
            body.push(self.stmt()?);
        }
        Ok(Handler { name, params, body })
    }
    fn stmt(&mut self) -> PResult<Stmt> {
        if self.peek().kind == Tok::Rust {
            let span = self.bump().span;
            self.eat_punct(";");
            return Ok(Stmt::Rust(span));
        }
        if self.at_word("self") && self.peek_at(1).kind == Tok::Punct(".") {
            self.bump();
            self.bump();
        }
        let target = match self.peek().kind {
            Tok::Ident => self.name("a property name")?,
            _ => {
                return self.unexpected(
                    "a statement (`name = value;`, `name += value;`, `name -= value;` or \
                     `rust { .. }`)",
                )
            }
        };
        let op = match self.peek().kind {
            Tok::Punct("=") => AssignOp::Set,
            Tok::Punct("+=") => AssignOp::Add,
            Tok::Punct("-=") => AssignOp::Sub,
            _ => return self.unexpected("`=`, `+=` or `-=`"),
        };
        self.bump();
        let value = self.expr()?;
        self.expect_punct(";")?;
        Ok(Stmt::Assign { target, op, value })
    }
    pub(super) fn if_node(&mut self) -> PResult<If> {
        let start = self.bump().span.start;
        let cond = self.expr()?;
        let then = self.block()?;
        let otherwise = if self.at_word("else") {
            self.bump();
            if self.at_word("if") {
                Some(vec![Node::If(self.if_node()?)])
            } else {
                Some(self.block()?)
            }
        } else {
            None
        };
        let span = start..self.toks_end();
        Ok(If {
            cond,
            then,
            otherwise,
            span,
        })
    }
    pub(super) fn for_node(&mut self) -> PResult<For> {
        let start = self.bump().span.start;
        let var = self.name("a loop variable")?;
        if !self.at_word("in") {
            return self.unexpected("`in`");
        }
        self.bump();
        let iter = self.expr()?;
        let body = self.block()?;
        let span = start..self.toks_end();
        Ok(For {
            var,
            iter,
            body,
            span,
        })
    }
    /// `{ node* }`
    fn block(&mut self) -> PResult<Vec<Node>> {
        self.expect_punct("{")?;
        let mut nodes = Vec::new();
        while !self.eat_punct("}") {
            nodes.push(self.node("an element, `if` or `for`")?);
        }
        Ok(nodes)
    }
}
