// SPDX-License-Identifier: MIT OR Apache-2.0
//! Elements, bindings, handlers and their statements, `if` and `for`.

use super::ast::*;
use super::lexer::Tok;
use super::parser::{PResult, Parser};

impl Parser<'_> {
    pub(super) fn element(&mut self) -> PResult<Element> {
        let name = self.name("a widget name")?;
        let start = name.span.start;
        let id = if self.at_word("as") {
            self.bump();
            Some(self.name("an element name")?)
        } else {
            None
        };
        self.expect_punct("{")?;
        let mut el = Element {
            name,
            id,
            bindings: Vec::new(),
            handlers: Vec::new(),
            children: Vec::new(),
            animations: Vec::new(),
            states: Vec::new(),
            span: 0..0,
        };
        while !self.eat_punct("}") {
            if self.at_word("states") && self.peek_at(1).kind == Tok::Punct("[") {
                return self.error(
                    self.peek_at(1).span.clone(),
                    "states are written `states { name when cond { p: v; } }`",
                );
            }
            if self.peek().kind == Tok::Ident && self.peek_at(1).kind == Tok::Punct("-") {
                if let Some(joined) = self.kebab_name() {
                    return self.error(
                        self.peek().span.clone(),
                        format!("names use `_`, not `-`: write `{joined}`"),
                    );
                }
            }
            if self.at_word("animate") && self.peek_at(1).kind == Tok::Ident {
                el.animations.push(self.animation()?);
                continue;
            }
            if self.at_word("states") && self.peek_at(1).kind == Tok::Punct("{") {
                el.states.extend(self.states()?);
                continue;
            }
            let next = self.peek_at(1).kind;
            let is_word =
                self.peek().kind == Tok::Ident && !self.at_word("if") && !self.at_word("for");
            match next {
                Tok::Punct(":" | "@=") if is_word => el.bindings.push(self.binding()?),
                Tok::Punct("=>" | "(") if is_word => el.handlers.push(self.handler()?),
                Tok::Punct("<=>") if is_word => {
                    return self.error(
                        self.peek_at(1).span.clone(),
                        "share a property with `@=`, not `<=>`",
                    )
                }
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
    pub(super) fn binding(&mut self) -> PResult<Binding> {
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
    pub(super) fn stmt(&mut self) -> PResult<Stmt> {
        if self.at_word("if") {
            return self.if_stmt();
        }
        if self.peek().kind == Tok::Rust {
            let span = self.bump().span;
            self.eat_punct(";");
            return Ok(Stmt::Rust(span));
        }
        if self.at_word("return") {
            self.bump();
            let value = self.expr()?;
            self.expect_punct(";")?;
            return Ok(Stmt::Return(value));
        }
        let start = self.peek().span.start;
        if self.at_word("self") && self.peek_at(1).kind == Tok::Punct(".") {
            self.bump();
            self.bump();
        }
        if self.peek().kind != Tok::Ident {
            return self.unexpected(
                "a statement (`name = value;`, `name += value;`, `name -= value;`, a call \
                 `f(..);`, `return value;` or `rust { .. }`)",
            );
        }
        // A call is parsed as the expression it is; anything else is an assignment.
        let call = self.peek_at(1).kind == Tok::Punct("(")
            || (self.peek_at(1).kind == Tok::Punct(".") && self.peek_at(3).kind == Tok::Punct("("));
        if call {
            let expr = self.expr()?;
            self.expect_punct(";")?;
            return Ok(Stmt::Call(expr));
        }
        let mut path = vec![self.name("a property name")?];
        let index = if self.eat_punct("[") {
            let index = self.expr()?;
            self.expect_punct("]")?;
            Some(Box::new(index))
        } else {
            None
        };
        while self.eat_punct(".") {
            path.push(self.name("a member or field name")?);
        }
        let target = Target {
            path,
            index,
            span: start..self.toks_end(),
        };
        let op = match self.peek().kind {
            Tok::Punct("=") => AssignOp::Set,
            Tok::Punct("+=") => AssignOp::Add,
            Tok::Punct("-=") => AssignOp::Sub,
            Tok::Punct(op @ ("+" | "-")) if self.peek_at(1).kind == Tok::Punct(op) => {
                let what = target
                    .path
                    .iter()
                    .map(|n| n.text.as_str())
                    .collect::<Vec<_>>()
                    .join(".");
                return self.error(self.peek().span.clone(), format!("write `{what} {op}= 1;`"));
            }
            _ => return self.unexpected("`=`, `+=` or `-=`"),
        };
        self.bump();
        let value = self.expr()?;
        self.expect_punct(";")?;
        Ok(Stmt::Assign { target, op, value })
    }
    pub(super) fn if_node(&mut self) -> PResult<If> {
        let start = self.bump().span.start;
        let cond = self.header_expr()?;
        if self.at_punct(":") {
            return self.error(
                self.peek().span.clone(),
                "an `if` has a body: write `if cond { Element { .. } }`",
            );
        }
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
        let index = if self.eat_punct("[") {
            let index = self.name("an index name")?;
            self.expect_punct("]")?;
            Some(index)
        } else {
            None
        };
        if !self.at_word("in") {
            return self.unexpected("`in`");
        }
        self.bump();
        let iter = self.header_expr()?;
        if self.at_punct(":") {
            return self.error(
                self.peek().span.clone(),
                "a `for` has a body: write `for x in xs { Element { .. } }`",
            );
        }
        let body = self.block()?;
        let span = start..self.toks_end();
        Ok(For {
            var,
            index,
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
