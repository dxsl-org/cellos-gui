// SPDX-License-Identifier: MIT OR Apache-2.0
//! Expressions: a closed grammar (see the `.lps` spec). Anything else is an
//! error here, not Rust pasted into the output; Rust goes in `rust { .. }`.

use super::ast::*;
use super::lexer::{interpolation_end, lex, Tok};
use super::parser::{PResult, Parser};

impl Parser<'_> {
    /// `or ("?" expr ":" expr)?`
    pub fn expr(&mut self) -> PResult<Expr> {
        let cond = self.binary(0)?;
        if !self.eat_punct("?") {
            return Ok(cond);
        }
        let then = self.expr()?;
        self.expect_punct(":")?;
        let otherwise = self.expr()?;
        let span = cond.span.start..otherwise.span.end;
        Ok(Expr {
            kind: ExprKind::Ternary(Box::new(cond), Box::new(then), Box::new(otherwise)),
            span,
        })
    }

    /// Binary operators by precedence level; comparisons do not chain.
    fn binary(&mut self, level: usize) -> PResult<Expr> {
        const LEVELS: &[&[(&str, BinOp)]] = &[
            &[("||", BinOp::Or)],
            &[("&&", BinOp::And)],
            &[
                ("==", BinOp::Eq),
                ("!=", BinOp::Ne),
                ("<=", BinOp::Le),
                (">=", BinOp::Ge),
                ("<", BinOp::Lt),
                (">", BinOp::Gt),
            ],
            &[("+", BinOp::Add), ("-", BinOp::Sub)],
            &[("*", BinOp::Mul), ("/", BinOp::Div), ("%", BinOp::Rem)],
        ];
        let Some(ops) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut lhs = self.binary(level + 1)?;
        while let Some(&(_, op)) = ops.iter().find(|(p, _)| self.at_punct(p)) {
            let op_span = self.bump().span;
            let rhs = self.binary(level + 1)?;
            let span = lhs.span.start..rhs.span.end;
            lhs = Expr {
                kind: ExprKind::Binary(Box::new(lhs), op, Box::new(rhs)),
                span,
            };
            if level == 2 && LEVELS[2].iter().any(|(p, _)| self.at_punct(p)) {
                return self.error(op_span, "comparisons do not chain; combine them with `&&`");
            }
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek().kind {
            Tok::Punct("!") => UnaryOp::Not,
            Tok::Punct("-") => UnaryOp::Neg,
            _ => return self.primary(),
        };
        let start = self.bump().span.start;
        let inner = self.unary()?;
        let span = start..inner.span.end;
        Ok(Expr {
            kind: ExprKind::Unary(op, Box::new(inner)),
            span,
        })
    }

    fn primary(&mut self) -> PResult<Expr> {
        let t = self.peek().clone();
        let text = self.text(&t);
        let kind = match t.kind {
            Tok::Int => {
                self.bump();
                match text.parse() {
                    Ok(n) => ExprKind::Int(n),
                    Err(_) => return self.error(t.span, "this integer is too large"),
                }
            }
            Tok::Float => {
                self.bump();
                ExprKind::Float(text.parse().unwrap_or_default())
            }
            Tok::Dimension => {
                self.bump();
                let unit_at = text.find(|c: char| !c.is_ascii_digit() && c != '.');
                let (number, unit) = text.split_at(unit_at.unwrap_or(text.len()));
                match unit {
                    "px" => ExprKind::Px(number.parse().unwrap_or_default()),
                    "%" => {
                        return self.error(
                            t.span,
                            "percentages are not supported; give a length in px, or `fill`",
                        )
                    }
                    _ => {
                        return self.error(
                            t.span,
                            format!("unit `{unit}` is not supported; lengths are in px"),
                        )
                    }
                }
            }
            Tok::Color => {
                self.bump();
                ExprKind::Color(self.color(&t.span)?)
            }
            Tok::Str => {
                self.bump();
                ExprKind::Str(self.string(&t.span)?)
            }
            Tok::Rust => {
                self.bump();
                ExprKind::Rust(t.span.clone())
            }
            Tok::Punct("(") => {
                self.bump();
                let inner = self.expr()?;
                self.expect_punct(")")?;
                return Ok(inner);
            }
            Tok::Punct("[") => return self.list(),
            Tok::Ident => return self.word(),
            _ => return self.unexpected("an expression"),
        };
        Ok(Expr { kind, span: t.span })
    }

    /// `true`, `false`, `self.name`, `name`, `name(args)` or `a::b`.
    fn word(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        let kind = match self.text(self.peek()) {
            "true" | "false" => {
                let t = self.bump();
                ExprKind::Bool(self.text(&t) == "true")
            }
            "self" => {
                self.bump();
                self.expect_punct(".")?;
                ExprKind::SelfProp(self.name("a property name")?.text)
            }
            "if" | "for" | "else" | "component" | "property" | "pub" => {
                return self.unexpected("an expression")
            }
            _ => {
                let name = self.name("an expression")?;
                if self.at_punct("::") {
                    let mut path = vec![name.text];
                    while self.eat_punct("::") {
                        path.push(self.name("a path segment")?.text);
                    }
                    ExprKind::Path(path)
                } else if self.eat_punct("(") {
                    let args = self.items(")")?;
                    ExprKind::Call(name, args)
                } else {
                    ExprKind::Name(name.text)
                }
            }
        };
        let span = start..self.toks_end();
        Ok(Expr { kind, span })
    }

    fn list(&mut self) -> PResult<Expr> {
        let start = self.bump().span.start;
        let items = self.items("]")?;
        Ok(Expr {
            kind: ExprKind::List(items),
            span: start..self.toks_end(),
        })
    }

    /// Comma-separated expressions up to `close` (consumed); a trailing comma
    /// is allowed.
    fn items(&mut self, close: &str) -> PResult<Vec<Expr>> {
        let mut items = Vec::new();
        while !self.eat_punct(close) {
            items.push(self.expr()?);
            if !self.at_punct(close) {
                self.expect_punct(",")?;
            }
        }
        Ok(items)
    }

    fn color(&self, span: &Span) -> PResult<[u8; 4]> {
        let hex = &self.src[span.start + 1..span.end];
        let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let digits: Option<Vec<u8>> = hex.bytes().map(digit).collect();
        let channels: Option<Vec<u8>> = match (digits, hex.len()) {
            (Some(d), 3 | 4) => Some(d.iter().map(|v| v * 17).collect()),
            (Some(d), 6 | 8) => Some(d.chunks(2).map(|p| p[0] * 16 + p[1]).collect()),
            _ => None,
        };
        match channels {
            Some(c) => Ok([c[0], c[1], c[2], c.get(3).copied().unwrap_or(255)]),
            None => self.error(
                span.clone(),
                "a colour is `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` in hex digits",
            ),
        }
    }

    /// The parts of the string literal at `span` (quotes included).
    fn string(&self, span: &Span) -> PResult<Vec<StrPart>> {
        let (start, end) = (span.start + 1, span.end - 1);
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut i = start;
        while i < end {
            let c = self.src[i..].chars().next().unwrap_or_default();
            if c != '\\' {
                lit.push(c);
                i += c.len_utf8();
                continue;
            }
            let escaped = self.src[i + 1..].chars().next().unwrap_or_default();
            match escaped {
                '"' | '\\' => lit.push(escaped),
                'n' => lit.push('\n'),
                't' => lit.push('\t'),
                '{' => {
                    let close = interpolation_end(self.src, i + 2, end)?;
                    if !lit.is_empty() {
                        parts.push(StrPart::Lit(std::mem::take(&mut lit)));
                    }
                    parts.push(StrPart::Expr(self.sub_expr(i + 2..close - 1)?));
                    i = close;
                    continue;
                }
                other => {
                    return self.error(
                        i..i + 1 + other.len_utf8(),
                        format!(
                            "unknown escape `\\{other}`; strings take `\\\"`, `\\\\`, `\\n`, \
                             `\\t` and `\\{{expr}}`"
                        ),
                    )
                }
            }
            i += 1 + escaped.len_utf8();
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(StrPart::Lit(lit));
        }
        Ok(parts)
    }

    /// The expression filling `src[range]` exactly.
    fn sub_expr(&self, range: Span) -> PResult<Expr> {
        let mut inner = Parser::new(self.src, lex(self.src, range.clone())?);
        if inner.at_eof() {
            return self.error(range.start - 2..range.end + 1, "`\\{}` holds no expression");
        }
        let expr = inner.expr()?;
        if !inner.at_eof() {
            return inner.unexpected("`}` closing the interpolation");
        }
        Ok(expr)
    }
}
