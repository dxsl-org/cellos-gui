// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tokens → [`File`]. Recursive descent; the first syntax error stops the
//! parse (later errors would mostly be its echoes).

use super::ast::*;
use super::lexer::{describe, lex, Tok, Token};
use crate::diagnostic::Diagnostic;

pub(crate) type PResult<T> = Result<T, Diagnostic>;

/// Words with no meaning yet; using one is an error, so giving them one later
/// breaks nothing.
const RESERVED: &[&str] = &[
    "import",
    "export",
    "callback",
    "animate",
    "states",
    "transitions",
    "global",
    "struct",
    "enum",
    "return",
    "let",
    "fn",
    "match",
    "while",
    "loop",
];

pub(crate) fn parse(src: &str) -> PResult<File> {
    let mut p = Parser::new(src, lex(src, 0..src.len())?);
    let mut components = Vec::new();
    while !p.at_eof() {
        components.push(p.component()?);
    }
    Ok(File { components })
}

pub(crate) struct Parser<'a> {
    pub src: &'a str,
    toks: Vec<Token>,
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(src: &'a str, toks: Vec<Token>) -> Self {
        Self { src, toks, pos: 0 }
    }

    pub fn peek(&self) -> &Token {
        &self.toks[self.pos]
    }

    pub fn peek_at(&self, ahead: usize) -> &Token {
        &self.toks[(self.pos + ahead).min(self.toks.len() - 1)]
    }

    pub fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if t.kind != Tok::Eof {
            self.pos += 1;
        }
        t
    }

    /// Where the last consumed token ends.
    pub fn toks_end(&self) -> usize {
        self.toks[self.pos.saturating_sub(1)].span.end
    }

    pub fn at_eof(&self) -> bool {
        self.peek().kind == Tok::Eof
    }

    pub fn text(&self, t: &Token) -> &'a str {
        &self.src[t.span.clone()]
    }

    /// Whether the next token is the identifier or keyword `word`.
    pub fn at_word(&self, word: &str) -> bool {
        self.peek().kind == Tok::Ident && self.text(self.peek()) == word
    }

    pub fn at_punct(&self, p: &str) -> bool {
        matches!(self.peek().kind, Tok::Punct(q) if q == p)
    }

    pub fn eat_punct(&mut self, p: &str) -> bool {
        let at = self.at_punct(p);
        if at {
            self.bump();
        }
        at
    }

    pub fn error<T>(&self, span: Span, message: impl Into<String>) -> PResult<T> {
        Err(Diagnostic::new(self.src, span, message))
    }

    /// An error at the next token: "expected `what`, found …".
    pub fn unexpected<T>(&self, what: &str) -> PResult<T> {
        let t = self.peek();
        self.error(
            t.span.clone(),
            format!("expected {what}, found {}", describe(self.src, t)),
        )
    }

    pub fn expect_punct(&mut self, p: &str) -> PResult<Token> {
        if self.at_punct(p) {
            Ok(self.bump())
        } else if p == ";" && self.pos > 0 {
            // Point just past the previous token, where the `;` belongs.
            let end = self.toks_end();
            let found = describe(self.src, self.peek());
            self.error(end..end, format!("expected `;`, found {found}"))
        } else {
            self.unexpected(&format!("`{p}`"))
        }
    }

    /// A name that is not a keyword or reserved word.
    pub fn name(&mut self, what: &str) -> PResult<Name> {
        if self.peek().kind != Tok::Ident {
            return self.unexpected(what);
        }
        let t = self.bump();
        let text = self.text(&t).to_string();
        if RESERVED.contains(&text.as_str()) {
            return self.error(t.span, format!("`{text}` is a reserved word"));
        }
        Ok(Name { text, span: t.span })
    }

    fn component(&mut self) -> PResult<Component> {
        if !self.at_word("component") {
            return self.unexpected("`component`");
        }
        self.bump();
        let name = self.name("a component name")?;
        self.expect_punct("{")?;
        let mut properties = Vec::new();
        let mut body = Vec::new();
        while !self.eat_punct("}") {
            if self.at_word("pub") || self.at_word("property") {
                properties.push(self.property()?);
            } else if let Some(word) = ["in", "out", "private"].iter().find(|w| self.at_word(w)) {
                return self.error(
                    self.peek().span.clone(),
                    format!(
                        "`{word}` is not a property visibility: write `pub property` for a \
                         field the app can read and write, `property` for a private one"
                    ),
                );
            } else {
                body.push(self.node("a property, an element, `if` or `for`")?);
            }
        }
        Ok(Component {
            name,
            properties,
            body,
        })
    }

    fn property(&mut self) -> PResult<Property> {
        let public = self.at_word("pub");
        if public {
            self.bump();
        }
        if !self.at_word("property") {
            return self.unexpected("`property`");
        }
        self.bump();
        self.expect_punct("<")?;
        let ty = self.name("a type")?;
        self.expect_punct(">")?;
        let name = self.name("a property name")?;
        let default = if self.eat_punct(":") {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect_punct(";")?;
        Ok(Property {
            public,
            ty,
            name,
            default,
        })
    }

    /// An element, `if` or `for`.
    pub fn node(&mut self, what: &str) -> PResult<Node> {
        let word = self.text(self.peek());
        if self.peek().kind == Tok::Ident && RESERVED.contains(&word) {
            return self.error(
                self.peek().span.clone(),
                format!("`{word}` is a reserved word"),
            );
        }
        if self.at_word("if") {
            return Ok(Node::If(self.if_node()?));
        }
        if self.at_word("for") {
            return Ok(Node::For(self.for_node()?));
        }
        if self.peek().kind == Tok::Ident && self.peek_at(1).kind == Tok::Punct("{") {
            return Ok(Node::Element(self.element()?));
        }
        self.unexpected(what)
    }
}
