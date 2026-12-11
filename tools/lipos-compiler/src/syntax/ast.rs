// SPDX-License-Identifier: MIT OR Apache-2.0
//! The parsed `.lipos` file. Every node keeps the byte span it came from, so
//! later passes report errors at the source text and slice it verbatim.

use std::ops::Range;

pub(crate) type Span = Range<usize>;

#[derive(Debug, Clone)]
pub(crate) struct Name {
    pub text: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct File {
    pub imports: Vec<Import>,
    pub components: Vec<Component>,
    pub types: Vec<TypeDecl>,
}

/// `import { A, B } from "path.lipos";`
#[derive(Debug, Clone)]
pub(crate) struct Import {
    pub names: Vec<Name>,
    /// The path as written, and the span of its string literal.
    pub path: String,
    pub path_span: Span,
}

/// `[extern] struct`, `[extern] enum` or `extern type`.
#[derive(Debug, Clone)]
pub(crate) struct TypeDecl {
    pub name: Name,
    /// Defined in Rust; the compiler emits nothing for it.
    pub external: bool,
    pub kind: TypeKind,
}

#[derive(Debug, Clone)]
pub(crate) enum TypeKind {
    Struct(Vec<Param>),
    Enum(Vec<Name>),
    Opaque,
}

#[derive(Debug, Clone)]
pub(crate) struct Component {
    pub name: Name,
    pub properties: Vec<Property>,
    pub callbacks: Vec<CallbackDecl>,
    pub functions: Vec<Function>,
    pub body: Vec<Node>,
}

/// `callback name(p: type, ..) [-> type];`
#[derive(Debug, Clone)]
pub(crate) struct CallbackDecl {
    pub name: Name,
    pub params: Vec<Param>,
    pub ret: Option<Name>,
}

/// `name: type` in a callback or function declaration.
#[derive(Debug, Clone)]
pub(crate) struct Param {
    pub name: Name,
    pub ty: Name,
}

/// `[pub] fn name(params) -> type { expr }` (pure) or
/// `[pub] fn name(params) { stmts }` (action).
#[derive(Debug, Clone)]
pub(crate) struct Function {
    pub public: bool,
    pub name: Name,
    pub params: Vec<Param>,
    pub body: FnBody,
}

#[derive(Debug, Clone)]
pub(crate) enum FnBody {
    Pure { ret: Name, expr: Expr },
    Action(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub(crate) struct Property {
    pub public: bool,
    pub ty: Name,
    pub name: Name,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Element(Element),
    If(If),
    For(For),
    /// `slot;`: where a component places its user's children.
    Slot(Span),
}

impl Node {
    pub fn span(&self) -> Span {
        match self {
            Node::Element(e) => e.span.clone(),
            Node::If(i) => i.span.clone(),
            Node::For(f) => f.span.clone(),
            Node::Slot(span) => span.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub name: Name,
    /// `as id`
    pub id: Option<Name>,
    pub bindings: Vec<Binding>,
    pub handlers: Vec<Handler>,
    pub children: Vec<Node>,
    /// `animate p { .. }`
    pub animations: Vec<Animation>,
    /// `states { name when cond { p: v; } }`
    pub states: Vec<State>,
    pub span: Span,
}

/// `animate prop { duration: e; easing: name; }`
#[derive(Debug, Clone)]
pub(crate) struct Animation {
    pub prop: Name,
    pub duration: Option<Expr>,
    pub easing: Option<Name>,
}

/// `name when cond { bindings }` in a `states` block.
#[derive(Debug, Clone)]
pub(crate) struct State {
    pub name: Name,
    pub when: Expr,
    pub bindings: Vec<Binding>,
}

/// `name: value;` or, with `two_way`, `name @= value;`.
#[derive(Debug, Clone)]
pub(crate) struct Binding {
    pub name: Name,
    pub two_way: bool,
    pub value: Expr,
}

/// `name(params) => { body }`.
#[derive(Debug, Clone)]
pub(crate) struct Handler {
    pub name: Name,
    pub params: Option<Vec<Name>>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub(crate) enum Stmt {
    /// `target op value;`
    Assign {
        target: Target,
        op: AssignOp,
        value: Expr,
    },
    /// `f(args);` or `name.f(args);`: an expression of kind `Call`/`MethodCall`.
    Call(Expr),
    /// `return value;`
    Return(Expr),
    /// `rust { .. }`: the span of the Rust text.
    Rust(Span),
    /// `if cond { stmts } else { stmts }` (`else if` nests).
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
}

/// What an assignment writes: a property (`count`, `self.count`) or a member
/// of a named element (`input.text`).
#[derive(Debug, Clone)]
pub(crate) struct Target {
    /// `count`, `input.text`, `me.pos.x`: a name, then members or fields.
    pub path: Vec<Name>,
    /// `xs[i] = ..`, `xs[i].f = ..`: a row of the list `path[0]`, before the
    /// fields in `path[1..]`.
    pub index: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignOp {
    Set,
    Add,
    Sub,
}

#[derive(Debug, Clone)]
pub(crate) struct If {
    pub cond: Expr,
    pub then: Vec<Node>,
    /// `else { .. }`; `else if` is an `otherwise` holding one `If`.
    pub otherwise: Option<Vec<Node>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct For {
    pub var: Name,
    /// `for x[i] in ..`: the row position.
    pub index: Option<Name>,
    pub iter: Expr,
    pub body: Vec<Node>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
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
    /// `name.member`: a member of a named element.
    Member(Name, Name),
    /// `name.f(args)`: a function of a named component element.
    MethodCall(Name, Name, Vec<Expr>),
    /// `value.field`, after a first `name.member`.
    Field(Box<Expr>, Name),
    /// `list[index]`
    Index(Box<Expr>, Box<Expr>),
    /// `Type { field: value, .. }`
    StructLit(Name, Vec<(Name, Expr)>),
    Unary(UnaryOp, Box<Expr>),
    Binary(Box<Expr>, BinOp, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    /// `rust { .. }`: the span of the Rust text.
    Rust(Span),
}

#[derive(Debug, Clone)]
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
