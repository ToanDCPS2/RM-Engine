//! The parsed shape of a script.

use crate::error::Span;

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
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
    pub fn text(self) -> &'static str {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub enum StrPart {
    Text(String),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    None,
    Str(Vec<StrPart>),
    /// A name: a variable, function, type or global.
    Name(String),
    /// `self`.
    SelfValue,
    /// `super` (only before `.name`), in a class's methods.
    Super,
    /// `Type::item` (an enum variant, an associated function).
    Path(String, String, Span),
    List(Vec<Expr>),
    /// `#{ key: value, ... }`; bare-word keys are strings.
    Map(Vec<(Expr, Expr)>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Range { start: Box<Expr>, end: Box<Expr>, inclusive: bool },
    Call(Box<Expr>, Vec<Expr>),
    MethodCall(Box<Expr>, String, Span, Vec<Expr>),
    Field(Box<Expr>, String, Span),
    Index(Box<Expr>, Box<Expr>),
    /// `Name { field: value, .. }`; the name may be `Self`.
    StructLit(String, Span, Vec<(String, Span, Expr)>),
    Closure(Box<FnDecl>),
    Block(Block),
    If(Box<Expr>, Block, Option<Box<Expr>>),
    While(Box<Expr>, Block),
    Loop(Block),
    For(Pattern, Box<Expr>, Block),
    Match(Box<Expr>, Vec<MatchArm>),
    Assign(AssignOp, Box<Expr>, Box<Expr>),
    Break(Option<Box<Expr>>),
    Continue,
    Return(Option<Box<Expr>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// The final expression without a `;`: the block's value.
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { pattern: Pattern, ty: Option<TypeName>, value: Expr, span: Span },
    Expr(Expr),
    Item(Item),
}

#[derive(Debug, Clone)]
pub struct TypeName {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub mutable: bool,
    pub ty: Option<TypeName>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfKind {
    /// A plain or associated function (no `self`).
    None,
    /// `self` / `&self`: may read fields.
    Shared,
    /// `mut self` / `&mut self`: may also set them.
    Mutable,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub self_kind: SelfKind,
    pub ret: Option<TypeName>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub span: Span,
    pub fields: Vec<(String, Option<TypeName>, Span)>,
}

#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub name: String,
    pub span: Span,
    /// Each variant and how many values it carries.
    pub variants: Vec<(String, usize, Span)>,
}

#[derive(Debug, Clone)]
pub struct ImplDecl {
    pub ty: String,
    pub span: Span,
    pub fns: Vec<FnDecl>,
}

/// `use a::b::Name;` (or `as Other`): a name the engine provides.
#[derive(Debug, Clone)]
pub struct UseDecl {
    /// The name it's known by in this script.
    pub name: String,
    /// The full path, joined with `.` (`funkin.play.PlayState`).
    pub path: String,
    pub span: Span,
}

/// A field of a class: `let mut name = value;`, `static let mut name = value;`,
/// or a property `let mut name { get, set } = value;` (reads call `get_name`,
/// writes call `set_name`).
#[derive(Debug, Clone)]
pub struct ClassField {
    pub name: String,
    pub is_static: bool,
    pub get: bool,
    pub set: bool,
    pub init: Option<Expr>,
    pub span: Span,
}

/// `class Name: Base { fields and methods }`: a class that extends an engine
/// class (or another script's class). Methods taking `&mut self` / `&self` are
/// instance methods; the rest are static.
#[derive(Debug, Clone)]
pub struct ClassDecl {
    pub name: String,
    pub base: Option<String>,
    pub fields: Vec<ClassField>,
    pub methods: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Item {
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Impl(ImplDecl),
    Use(UseDecl),
    Class(ClassDecl),
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Pattern {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum PatKind {
    /// `_`
    Wild,
    /// A name that takes the value (`mut x` lets it change).
    Bind(String, bool),
    /// A literal to compare with.
    Lit(Box<Expr>),
    /// `a..b` / `a..=b` of numbers.
    Range(Box<Expr>, Box<Expr>, bool),
    /// `Type::Variant` or `Type::Variant(p, q)`.
    Variant(String, String, Vec<Pattern>),
    /// `(a, b)`: the items of a list (or a map entry in a `for`).
    Tuple(Vec<Pattern>),
    /// `p | q`
    Or(Vec<Pattern>),
}

#[derive(Debug, Clone)]
pub struct Module {
    pub stmts: Vec<Stmt>,
}
