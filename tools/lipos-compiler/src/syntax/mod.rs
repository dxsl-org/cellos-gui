// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading `.lps` source: lexer, parser and the AST they produce.

pub(crate) mod ast;
mod lexer;
mod parse_expr;
mod parse_node;
mod parser;
mod rust_block;

pub(crate) use parser::parse;
