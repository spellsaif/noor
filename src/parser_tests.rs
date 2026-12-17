use super::*;
use crate::lexer::tokenize;

fn parse_str(src: &str) -> Program {
    let tokens = tokenize(src).expect("lexing failed");
    parse(tokens).expect("parsing failed")
}

#[test]
fn parses_function_with_in_and_mut_params() {
    let program = parse_str(
        "fun sum(in x: Int, mut y: Int) Int {\n    y += x;\n    return y;\n}",
    );
    assert_eq!(program.functions.len(), 1);
    let f = &program.functions[0];
    assert_eq!(f.name, "sum");
    assert_eq!(f.params.len(), 2);
    assert_eq!(f.params[0].mode, ParamMode::In);
    assert_eq!(f.params[1].mode, ParamMode::Mut);
    assert_eq!(f.return_type.as_ref().unwrap().as_named().unwrap().0, "Int");
    assert_eq!(f.body.statements.len(), 2);
}

#[test]
fn parses_generic_enum_match_and_impl() {
    let program = parse_str(
        r#"
        struct Box<T> { value: T, }

        enum Status {
            Active,
            Code(Int),
        }

        impl<T> Box<T> {
            fun new(value: T) Box<T> {
                return Box<T> { value: value };
            }
        }

        fun main() {
            let b = Box<Int>.new(42);
            let s = Status.Code(200);
            match s {
                case Status.Active { println(1); }
                case Status.Code(c) {
                    println(c);
                }
            }
        }
        "#,
    );
    assert_eq!(program.structs.len(), 1);
    assert_eq!(program.structs[0].generic_params.len(), 1);
    assert_eq!(program.enums.len(), 1);
    assert_eq!(program.enums[0].variants.len(), 2);
    assert_eq!(program.impls.len(), 1);
    assert_eq!(program.impls[0].generic_params.len(), 1);
    assert!(matches!(
        program.functions[0].body.statements[2],
        Stmt::Match { .. }
    ));
}

#[test]
fn disambiguates_less_than_from_generic_type_args() {
    let program = parse_str(
        "fun main() { let a = 1; let b = 2; if a < b { println(a); } }",
    );
    assert!(matches!(
        program.functions[0].body.statements[2],
        Stmt::If { .. }
    ));
}

#[test]
fn respects_operator_precedence_and_associativity() {
    let program = parse_str("fun main() { let x = 10 - 3 - 2 * 4; }");
    let Stmt::Let { value, .. } = &program.functions[0].body.statements[0] else {
        panic!("expected let");
    };
    assert!(matches!(
        value.kind,
        ExprKind::Binary {
            op: BinaryOp::Sub,
            ..
        }
    ));
}

#[test]
fn parses_scoped_callback_types_and_literals() {
    let program = parse_str(
        r#"
        fun apply(mut x: Int, cb: fun(mut Int)) {
            cb(mut x);
        }
        fun main() {
            mut v = 10;
            apply(mut v, fun(mut n) { n += 1; });
            mut xs = [1, 2];
            xs.with_pair_mut(0, 1, fun(mut a, mut b) { let t = a; a = b; b = t; });
        }
        "#,
    );
    assert_eq!(program.functions.len(), 2);
    assert!(matches!(
        program.functions[0].params[1].ty.as_ref().unwrap().kind,
        TypeRefKind::Callback { .. }
    ));
}

#[test]
fn reports_missing_semicolon() {
    let tokens = tokenize("fun main() { let x = 1 }").unwrap();
    let err = parse(tokens).unwrap_err();
    assert!(err.contains("expected ';'"));

    let mut_tokens = tokenize("fun main() { let mut x = 1; }").unwrap();
    let mut_err = parse(mut_tokens).unwrap_err();
    assert!(mut_err.contains("use `mut name = ...;` instead of `let mut`"));
}
