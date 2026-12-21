use super::*;
use crate::{lexer::tokenize, parser::parse};

fn check_src(src: &str) -> Result<TypedProgram, String> {
    let tokens = tokenize(src)?;
    let program = parse(tokens)?;
    check(&program)
}

#[test]
fn monomorphizes_generic_struct_impl_and_function() {
    let src = r#"
        struct Box<T> { value: T, }

        impl<T> Box<T> {
            fun new(value: T) Box<T> {
                return Box<T> { value: value };
            }

            fun get(in self) T {
                return self.value;
            }
        }

        fun identity<T>(x: T) T {
            return x;
        }

        fun main() {
            let a = Box<Int>.new(identity(42));
            let b = Box { value: true };
            println(a.get());
            println(b.get());
        }
    "#;
    let typed = check_src(src).unwrap();
    assert_eq!(typed.structs.len(), 2);
    assert!(typed.structs.iter().any(|s| s.c_name == "Box__Int"));
    assert!(typed.structs.iter().any(|s| s.c_name == "Box__Bool"));
}

#[test]
fn checks_enum_match_and_exhaustiveness() {
    let ok_src = r#"
        fun unwrap_or(opt: Option<Int>, fallback: Int) Int {
            match opt {
                case Option.Some(v) { return v; }
                case None { return fallback; }
            }
        }

        fun main() {
            let a = Some(10);
            let b: Option<Int> = None;
            println(unwrap_or(a, 0));
            println(unwrap_or(b, 99));
        }
    "#;
    assert!(check_src(ok_src).is_ok());

    let bad_src = r#"
        fun main() {
            let a = Some(10);
            match a {
                case Some(v) { println(v); }
            }
        }
    "#;
    let err = check_src(bad_src).unwrap_err();
    assert!(err.contains("non-exhaustive `match`"));
    assert!(err.contains("None"));
}

#[test]
fn allows_disjoint_struct_field_mut_borrows() {
    let src = r#"
        struct Profile { age: Int, score: Float, }
        struct Settings { level: Int, }
        struct User { profile: Profile, settings: Settings, }

        fun update_pair(mut age: Int, mut level: Int) {
            age += 1;
            level += 1;
        }

        fun main() {
            mut user = User {
                profile: Profile { age: 20, score: 9.5 },
                settings: Settings { level: 1 },
            };
            update_pair(mut user.profile.age, mut user.settings.level);
            println(user.profile.age);
        }
    "#;
    assert!(check_src(src).is_ok());
}

#[test]
fn rejects_overlapping_struct_field_aliasing() {
    let src = r#"
        struct Profile { age: Int, }
        struct User { profile: Profile, }

        fun inspect(mut u: User, p: Profile) {
            u.profile.age = p.age + 1;
        }

        fun main() {
            mut user = User { profile: Profile { age: 20 } };
            inspect(mut user, user.profile);
        }
    "#;
    let err = check_src(src).unwrap_err();
    assert!(err.contains("aliasing violation"));
}

#[test]
fn rejects_recursive_value_struct() {
    let src = r#"
        struct Node { value: Int, next: Node, }
        fun main() {
            let n: Option<Node> = None;
        }
    "#;
    let err = check_src(src).unwrap_err();
    assert!(err.contains("recursive type definition"));
}

#[test]
fn rejects_recursive_value_enum() {
    let src = r#"
        enum IntList { Cons(Int, IntList), Nil, }
        fun main() {
            let x = IntList.Nil;
        }
    "#;
    let err = check_src(src).unwrap_err();
    assert!(err.contains("recursive type definition"));
}

#[test]
fn rejects_missing_return_on_all_paths() {
    let err = check_src(
        "fun f(x: Int) Int { if x > 0 { return 1; } } fun main() { f(1); }",
    )
    .unwrap_err();
    assert!(err.contains("not all control paths return a value"));
}

#[test]
fn rejects_same_root_indexed_mut_aliasing_but_allows_disjoint_list_fields() {
    let bad = r#"
        fun swap_ints(mut a: Int, mut b: Int) {}
        fun main() {
            mut data = [1, 2, 3];
            swap_ints(mut data[0], mut data[1]);
        }
    "#;
    let err = check_src(bad).unwrap_err();
    assert!(err.contains("aliasing violation"));

    let ok = r#"
        struct Holder { a: List<Int>, b: List<Int>, }
        fun swap_ints(mut a: Int, mut b: Int) {}
        fun main() {
            mut h = Holder { a: [1, 2], b: [3, 4] };
            swap_ints(mut h.a[0], mut h.b[0]);
        }
    "#;
    assert!(check_src(ok).is_ok());
}

#[test]
fn rejects_escaping_callback_types_and_literals() {
    let let_cb = r#"
        fun main() {
            let f = fun(x) { println(x); };
        }
    "#;
    assert!(check_src(let_cb).is_err());

    let struct_cb = r#"
        struct Bad { cb: fun(Int), }
        fun main() {}
    "#;
    assert!(check_src(struct_cb).is_err());

    let list_cb = r#"
        fun main() {
            let xs = List<fun(Int)>.new();
        }
    "#;
    assert!(check_src(list_cb).is_err());

    let return_cb_ty = r#"
        fun bad() fun(Int) {}
        fun main() {}
    "#;
    assert!(check_src(return_cb_ty).is_err());

    let return_cb_param = r#"
        fun bad(cb: fun(Int)) Int {
            let x = cb;
            return 0;
        }
        fun main() {}
    "#;
    assert!(check_src(return_cb_param).is_err());
}

#[test]
fn checks_callback_captures_aliasing_and_field_disjointness() {
    let bad_with_pair = r#"
        fun main() {
            mut xs = [1, 2, 3];
            xs.with_pair_mut(0, 1, fun(mut a, mut b) {
                xs.push(4);
            });
        }
    "#;
    let err1 = check_src(bad_with_pair).unwrap_err();
    assert!(err1.contains("aliasing violation"));

    let bad_sibling_mut = r#"
        fun apply(mut x: Int, cb: fun(mut Int)) { cb(mut x); }
        fun main() {
            mut v = 5;
            apply(mut v, fun(mut a) {
                v += 1;
                a += 1;
            });
        }
    "#;
    let err2 = check_src(bad_sibling_mut).unwrap_err();
    assert!(err2.contains("aliasing violation"));

    let bad_two_cbs = r#"
        fun both(a: fun(), b: fun()) { a(); b(); }
        fun main() {
            mut v = 0;
            both(fun() { v += 1; }, fun() { println(v); });
        }
    "#;
    let err3 = check_src(bad_two_cbs).unwrap_err();
    assert!(err3.contains("aliasing violation"));

    let ok_disjoint_fields = r#"
        struct Pair { x: Int, y: Int, }
        fun apply(mut a: Int, cb: fun(mut Int)) { cb(mut a); }
        fun main() {
            mut p = Pair { x: 10, y: 20 };
            apply(mut p.x, fun(mut a) {
                a += p.y;
            });
        }
    "#;
    assert!(check_src(ok_disjoint_fields).is_ok());
}

#[test]
fn tarjan_scc_warns_only_on_strong_shared_cycles() {
    let cyclic_src = r#"
        struct NodeA {
            val: Int,
            b: Option<Shared<NodeB>>,
        }
        struct NodeB {
            a: Shared<NodeA>,
        }
        fun main() {
            let a = Shared.new(NodeA { val: 1, b: None });
            let b = Shared.new(NodeB { a: a.clone() });
            println(b.strong_count());
        }
    "#;
    let typed_cyclic = check_src(cyclic_src).expect("valid types despite cycle warning");
    assert_eq!(typed_cyclic.warnings.len(), 1);
    assert!(typed_cyclic.warnings[0].contains("potential strong reference cycle"));
    assert!(typed_cyclic.warnings[0].contains("NodeA"));
    assert!(typed_cyclic.warnings[0].contains("Shared<NodeB>"));

    let acyclic_weak_src = r#"
        struct Parent {
            name: String,
        }
        struct Child {
            id: Int,
            parent: Weak<Parent>,
            sibling: Option<Weak<Child>>,
        }
        fun main() {
            let p = Shared.new(Parent { name: "root".clone() });
            let pw = p.downgrade();
            let c = Shared.new(Child { id: 7, parent: move pw, sibling: None });
            println(c.strong_count());
        }
    "#;
    let typed_acyclic = check_src(acyclic_weak_src).expect("weak breaks cycle cleanly");
    assert!(
        typed_acyclic.warnings.is_empty(),
        "unexpected cycle warnings: {:?}",
        typed_acyclic.warnings
    );
}

#[test]
fn check_all_collects_errors_across_multiple_functions_and_suggests_typos() {
    let src = r#"
        fun helper_a(total: Int) Int {
            return totl;
        }
        fun helper_b() Int {
            return "wrong";
        }
        fun main() {
            let x = 1;
        }
    "#;
    let tokens = crate::lexer::tokenize(src).expect("lex");
    let prog = crate::parser::parse(tokens).expect("parse");
    let errs = check_all(&prog).expect_err("should collect multiple errors");
    assert_eq!(errs.len(), 2, "expected 2 errors, got: {errs:?}");
    assert!(
        errs[0].contains("undefined variable 'totl'") && errs[0].contains("did you mean 'total'?"),
        "unexpected first error: {}",
        errs[0]
    );
    assert!(
        errs[1].contains("return type mismatch") || errs[1].contains("expected Int"),
        "unexpected second error: {}",
        errs[1]
    );
}

#[test]
fn check_all_with_tests_validates_test_blocks_and_allows_test_only_files() {
    let ok_src = r#"
        fun add(a: Int, b: Int) Int {
            return a + b;
        }
        test "test-only file without main" {
            assert_eq(add(2, 3), 5);
        }
    "#;
    let ok_prog = crate::parser::parse(crate::lexer::tokenize(ok_src).expect("lex")).expect("parse");
    check_all_with_tests(&ok_prog).expect("test-only file should pass check_all_with_tests");

    let bad_src = r#"
        fun main() {
            let x = 1;
        }
        test "catches type error inside test block" {
            let n: Int = "oops";
        }
    "#;
    let bad_prog = crate::parser::parse(crate::lexer::tokenize(bad_src).expect("lex")).expect("parse");
    let errs = check_all_with_tests(&bad_prog).expect_err("should catch type error in test block");
    assert_eq!(errs.len(), 1, "expected 1 error, got: {errs:?}");
    assert!(
        errs[0].contains("expected Int") || errs[0].contains("type mismatch"),
        "unexpected error: {}",
        errs[0]
    );
}
