// SPDX-License-Identifier: MIT OR Apache-2.0
//! The parsed `.lps` file. Every node keeps the byte span it came from, so
//! later passes report errors at the source text and slice it verbatim.

use std::ops::Range;

pub(crate) type Span = Range<usize>;

#[derive(Debug, Clone)]
pub(crate) struct Name {
    pub text: String,
    pub span: Span,
}

#[derive(Debug)]
pub(crate) struct File {
    pub components: Vec<Component>,
}

#[derive(Debug)]
pub(crate) struct Component {
    pub name: Name,
    pub properties: Vec<Property>,
    pub body: Vec<Node>,
}

#[derive(Debug)]
pub(crate) struct Property {
    pub public: bool,
    pub ty: Name,
    pub name: Name,
    pub default: Option<Expr>,
}

#[derive(Debug)]
pub(crate) enum Node {
    Element(Element),
    If(If),
    For(For),
}

impl Node {
    pub fn span(&self) -> Span {
        match self {
            Node::Element(e) => e.span.clone(),
            Node::If(i) => i.span.clone(),
            Node::For(f) => f.span.clone(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Element {
    pub name: Name,
    pub bindings: Vec<Binding>,
    pub handlers: Vec<Handler>,
    pub children: Vec<Node>,
    pub span: Span,
}

/// `name: value;` or, with `two_way`, `name @= value;`.
#[derive(Debug)]
pub(crate) struct Binding {
    pub name: Name,
    pub two_way: bool,
    pub value: Expr,
}

/// `name(params) => { body }`.
#[derive(Debug)]
pub(crate) struct Handler {
    pub name: Name,
    pub params: Option<Vec<Name>>,
    pub body: Vec<Stmt>,
}

#[derive(Debug)]
pub(crate) enum Stmt {
    /// `target op value;`
    Assign {
        target: Name,
        op: AssignOp,
        value: Expr,
    },
    /// `rust { .. }`: the span of the Rust text.
    Rust(Span),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignOp {
    Set,
    Add,
    Sub,
}

#[derive(Debug)]
pub(crate) struct If {
    pub cond: Expr,
    pub then: Vec<Node>,
    /// `else { .. }`; `else if` is an `otherwise` holding one `If`.
    pub otherwise: Option<Vec<Node>>,
    pub span: Span,
}

#[derive(Debug)]
pub(crate) struct For {
    pub var: Name,
    pub iter: Expr,
    pub body: Vec<Node>,
    pub span: Span,
}

#[derive(Debug)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug)]
pub(crate) enum ExprKind {
    Int(i64),
    Float(f64),
    /// A length in pixels (`16px`).
    Px(f64),
    /// `#rgb[a]` / `#rrggbb[aa]` as `[r, g, b, a]`.
    Color([u8; 4]),
    Str(Vec<StrPart>),
    Bool(bool),
    /// A bare name: a local, a property, an enum keyword or a Rust function,
    /// depending on where it appears.
    Name(String),
    /// `self.name`
    SelfProp(String),
    /// `a::b::c`, a Rust item.
    Path(Vec<String>),
    Call(Name, Vec<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(Box<Expr>, BinOp, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    /// `rust { .. }`: the span of the Rust text.
    Rust(Span),
}

#[derive(Debug)]
pub(crate) enum StrPart {
    Lit(String),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn rust(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}
