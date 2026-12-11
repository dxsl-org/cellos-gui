// SPDX-License-Identifier: MIT OR Apache-2.0
//! Component members other than properties: callbacks and functions.

use super::ast::*;
use super::parser::{PResult, Parser};

impl Parser<'_> {
    /// `callback name(p: type, ..) [-> type];`
    pub(super) fn callback(&mut self) -> PResult<CallbackDecl> {
        self.bump();
        let name = self.name("a callback name")?;
        if self.at_punct(";") {
            return self.error(
                self.peek().span.clone(),
                format!(
                    "a callback lists its parameters: write `callback {}();`",
                    name.text
                ),
            );
        }
        let params = self.params("callback")?;
        let ret = self.ret()?;
        self.expect_punct(";")?;
        Ok(CallbackDecl { name, params, ret })
    }

    /// `[pub] fn name(params) -> type { expr }` or `[pub] fn name(params) { stmts }`.
    pub(super) fn function(&mut self, public: bool) -> PResult<Function> {
        self.bump();
        let name = self.name("a function name")?;
        let params = self.params("fn")?;
        let body = match self.ret()? {
            Some(ret) => {
                self.expect_punct("{")?;
                let expr = self.expr()?;
                if !self.at_punct("}") {
                    return self.unexpected(
                        "`}`: a function with a result type has one expression as its body",
                    );
                }
                self.bump();
                FnBody::Pure { ret, expr }
            }
            None => {
                self.expect_punct("{")?;
                let mut stmts = Vec::new();
                while !self.eat_punct("}") {
                    stmts.push(self.stmt()?);
                }
                FnBody::Action(stmts)
            }
        };
        Ok(Function {
            public,
            name,
            params,
            body,
        })
    }

    /// `(name: type, ..)`
    fn params(&mut self, what: &str) -> PResult<Vec<Param>> {
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.eat_punct(")") {
            let name = self.name("a parameter name")?;
            if !self.at_punct(":") {
                let t = &name.text;
                return self.error(
                    name.span.clone(),
                    format!(
                        "parameters have names: write `{what} f(value: {t})`, not `{what} f({t})`"
                    ),
                );
            }
            self.bump();
            let ty = self.type_name()?;
            params.push(Param { name, ty });
            if !self.at_punct(")") {
                self.expect_punct(",")?;
            }
        }
        Ok(params)
    }

    /// `-> type`, if present.
    fn ret(&mut self) -> PResult<Option<Name>> {
        if self.eat_punct("->") {
            return Ok(Some(self.type_name()?));
        }
        Ok(None)
    }

    /// `import { A, B } from "path.lipos";`
    pub(super) fn import(&mut self) -> PResult<Import> {
        self.bump();
        self.expect_punct("{")?;
        let mut names = Vec::new();
        while !self.eat_punct("}") {
            names.push(self.name("a name to import")?);
            if !self.at_punct("}") {
                self.expect_punct(",")?;
            }
        }
        if names.is_empty() {
            return self.unexpected("a name to import");
        }
        if !self.at_word("from") {
            return self.unexpected("`from`");
        }
        self.bump();
        if self.peek().kind != super::lexer::Tok::Str {
            return self.unexpected("a path in quotes (`\"rows.lipos\"`)");
        }
        let t = self.bump();
        let path = self.src[t.span.start + 1..t.span.end - 1].to_string();
        self.expect_punct(";")?;
        Ok(Import {
            names,
            path,
            path_span: t.span,
        })
    }

    /// `[extern] struct Name { f: type, .. }`, `[extern] enum Name { A, .. }` or
    /// `extern type Name;`
    pub(super) fn type_decl(&mut self) -> PResult<TypeDecl> {
        let external = self.at_word("extern");
        if external {
            self.bump();
        }
        let kind_word = self.text(self.peek());
        match kind_word {
            "struct" | "enum" => {}
            "type" if external => {
                self.bump();
                let name = self.name("a type name")?;
                self.expect_punct(";")?;
                return Ok(TypeDecl {
                    name,
                    external,
                    kind: TypeKind::Opaque,
                });
            }
            _ if external => return self.unexpected("`struct`, `enum` or `type`"),
            _ => return self.unexpected("`struct` or `enum`"),
        }
        let is_struct = kind_word == "struct";
        self.bump();
        let name = self.name("a type name")?;
        self.expect_punct("{")?;
        let kind = if is_struct {
            let mut fields = Vec::new();
            while !self.eat_punct("}") {
                let field = self.name("a field name")?;
                self.expect_punct(":")?;
                let ty = self.type_name()?;
                fields.push(Param { name: field, ty });
                if !self.at_punct("}") {
                    self.expect_punct(",")?;
                }
            }
            TypeKind::Struct(fields)
        } else {
            let mut variants = Vec::new();
            while !self.eat_punct("}") {
                variants.push(self.name("a variant name")?);
                if !self.at_punct("}") {
                    self.expect_punct(",")?;
                }
            }
            if variants.is_empty() {
                return self.error(name.span, "an enum needs at least one variant");
            }
            TypeKind::Enum(variants)
        };
        Ok(TypeDecl {
            name,
            external,
            kind,
        })
    }
}
