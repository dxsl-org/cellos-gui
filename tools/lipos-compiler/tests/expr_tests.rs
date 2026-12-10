//! Expression compilation and binding-operator lexing.

/// compile_expr unit tests — typed AST nodes → Rust source strings.
#[cfg(test)]
mod compile_expr_tests {
    use lipos_compiler::ast::{BinOpKind, Expr, InterpPart, Literal, RawExpr, UnaryOp};
    use lipos_compiler::eval::{compile_expr, ExprCtx};
    use lipos_compiler::token::Span;

    fn build_fn() -> ExprCtx {
        ExprCtx::BuildFn
    }
    fn reactive() -> ExprCtx {
        ExprCtx::Reactive
    }

    #[test]
    fn bool_literal_true() {
        let e = Expr::Literal(Literal::Bool(true));
        assert_eq!(compile_expr(&e, build_fn()), "true");
    }

    #[test]
    fn bool_literal_false() {
        let e = Expr::Literal(Literal::Bool(false));
        assert_eq!(compile_expr(&e, build_fn()), "false");
    }

    #[test]
    fn int_literal() {
        let e = Expr::Literal(Literal::Int(42));
        assert_eq!(compile_expr(&e, build_fn()), "42");
    }

    #[test]
    fn float_literal() {
        let e = Expr::Literal(Literal::Float(3.14));
        assert_eq!(compile_expr(&e, build_fn()), "3.14_f32");
    }

    #[test]
    fn str_literal() {
        let e = Expr::Literal(Literal::Str("hello".to_string()));
        assert_eq!(compile_expr(&e, build_fn()), "\"hello\"");
    }

    #[test]
    fn self_prop_build_fn_context() {
        // In new() context: SelfProp("speed") → "*speed.get()"
        let e = Expr::SelfProp("speed".to_string());
        assert_eq!(compile_expr(&e, build_fn()), "*speed.get()");
    }

    #[test]
    fn self_prop_reactive_context() {
        // In reactive (map) context: SelfProp("speed") → "speed"
        let e = Expr::SelfProp("speed".to_string());
        assert_eq!(compile_expr(&e, reactive()), "speed");
    }

    #[test]
    fn binop_add() {
        let e = Expr::BinOp(
            Box::new(Expr::Literal(Literal::Int(1))),
            BinOpKind::Add,
            Box::new(Expr::Literal(Literal::Int(2))),
        );
        assert_eq!(compile_expr(&e, build_fn()), "(1 + 2)");
    }

    #[test]
    fn binop_selfprop_plus_int() {
        let e = Expr::BinOp(
            Box::new(Expr::SelfProp("count".to_string())),
            BinOpKind::Add,
            Box::new(Expr::Literal(Literal::Int(1))),
        );
        // In new() context, SelfProp dereferences.
        assert_eq!(compile_expr(&e, build_fn()), "(*count.get() + 1)");
    }

    #[test]
    fn interpolated_single_var() {
        let e = Expr::Interpolated(vec![
            InterpPart::Lit("Count: ".to_string()),
            InterpPart::Expr(Box::new(Expr::Ident("count".to_string()))),
        ]);
        let out = compile_expr(&e, build_fn());
        assert!(
            out.contains("alloc::format!"),
            "should use alloc::format!: {}",
            out
        );
        assert!(
            out.contains("Count: {}"),
            "format string should contain 'Count: {{}}': {}",
            out
        );
        assert!(
            out.contains("count"),
            "format args should include 'count': {}",
            out
        );
    }

    #[test]
    fn raw_expr_passthrough() {
        let e = Expr::Raw(RawExpr {
            text: "*foo.get()".to_string(),
            span: Span::default(),
        });
        assert_eq!(compile_expr(&e, build_fn()), "*foo.get()");
    }

    #[test]
    fn unary_not() {
        let e = Expr::Unary(UnaryOp::Not, Box::new(Expr::Literal(Literal::Bool(true))));
        assert_eq!(compile_expr(&e, build_fn()), "(!true)");
    }
}

/// Lexer correctly tokenises @= as TwoWayBind.
#[test]
fn lexer_two_way_bind_token() {
    use lipos_compiler::lexer::tokenize;
    use lipos_compiler::token::TokenKind;
    let tokens = tokenize("text @= foo").expect("lex failed");
    let kinds: Vec<&TokenKind> = tokens.iter().map(|t| &t.kind).collect();
    assert!(
        kinds.contains(&&TokenKind::TwoWayBind),
        "Expected TwoWayBind token for '@=': {:?}",
        kinds
    );
}

/// Lexer correctly tokenises #= as ComputedBind (not as a color literal).
#[test]
fn lexer_computed_bind_token() {
    use lipos_compiler::lexer::tokenize;
    use lipos_compiler::token::TokenKind;
    let tokens = tokenize("text #= foo").expect("lex failed");
    let kinds: Vec<&TokenKind> = tokens.iter().map(|t| &t.kind).collect();
    assert!(
        kinds.contains(&&TokenKind::ComputedBind),
        "Expected ComputedBind token for '#=': {:?}",
        kinds
    );
    // Must NOT be parsed as a ColorLit.
    assert!(
        !kinds.contains(&&TokenKind::ColorLit),
        "ColorLit must not be emitted for '#=': {:?}",
        kinds
    );
}

/// Color literals like #fff still lex as ColorLit (not ComputedBind).
#[test]
fn lexer_color_lit_still_works() {
    use lipos_compiler::lexer::tokenize;
    use lipos_compiler::token::TokenKind;
    let tokens = tokenize("#fff").expect("lex failed");
    let kinds: Vec<&TokenKind> = tokens.iter().map(|t| &t.kind).collect();
    assert!(
        kinds.contains(&&TokenKind::ColorLit),
        "Expected ColorLit for '#fff': {:?}",
        kinds
    );
}
