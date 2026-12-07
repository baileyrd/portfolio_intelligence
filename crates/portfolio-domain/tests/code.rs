//! #1719 slice 2: the std-only Rust scanner (definitions and references).
use portfolio_domain::code::*;

const SRC: &str = r##"
//! doc comment mentioning fn fake_doc() and Ghost::call()
use crate::util::{helper as h, Widget};
use std::collections::BTreeMap;

/* block /* nested */ comment: fn hidden_in_comment() */
pub const LIMIT: usize = 3;
static mut COUNTER: u32 = 0;
macro_rules! shout { ($x:expr) => { fn not_a_def() {} }; }

#[derive(Debug)]
pub struct Widget<'a> { name: &'a str, inner: Inner }
pub enum Kind { A, B(Widget<'static>) }
pub trait Draw { fn draw(&self) -> Widget<'_>; }

impl<'a> Widget<'a> {
    pub fn new(name: &'a str) -> Self {
        let s = "fn in_string() { Widget::new(1) }";
        let r = r#"fn in_raw() "# ;
        let c = '}';
        let lt: &'static str = "x";
        helper(1);
        Self::build(name)
    }
    fn build(name: &'a str) -> Self { h(2); shout!(1); Widget { name, inner: Inner::default() } }
}
impl Draw for Widget<'_> {
    fn draw(&self) -> Widget<'_> { self.build_more(); Kind::A; todo!() }
}
mod inner_mod {
    pub fn deep() { super::top(); }
}
fn top() { let v = Vec::new(); v.push(1); BTreeMap::new(); }
fn generic<T: Draw>(t: T) -> impl Fn(i32) -> i32 { move |x| x }
fn array(a: [u8; 4]) -> usize { a.len() }
const fn konst() -> u8 { 1 }
"##;

fn scan_src() -> FileScan {
    scan("crates/demo-core/src/widgets/mod.rs", SRC).unwrap()
}
fn names(s: &FileScan, kind: DefKind) -> Vec<String> {
    s.defs
        .iter()
        .filter(|d| d.kind == kind)
        .map(|d| {
            let mut p = d.scope.clone();
            p.push(d.name.clone());
            p.join("::")
        })
        .collect()
}
fn refs(s: &FileScan, owner: &str) -> Vec<(String, RefKind)> {
    s.refs
        .iter()
        .filter(|r| r.owner.map(|o| s.defs[o].name.as_str()) == Some(owner))
        .map(|r| (r.segments.join("::"), r.kind))
        .collect()
}

#[test]
fn files_map_to_crate_and_module_paths() {
    let cases = [
        (
            "crates/portfolio-app/src/depgraph.rs",
            "portfolio_app",
            vec!["depgraph"],
        ),
        ("crates/portfolio-app/src/lib.rs", "portfolio_app", vec![]),
        ("crates/x/src/a/mod.rs", "x", vec!["a"]),
        ("crates/x/src/a/b.rs", "x", vec!["a", "b"]),
        ("crates/x/src/bin/tool.rs", "tool", vec![]),
        ("crates/x/tests/it.rs", "tests", vec!["it"]),
        ("src/main.rs", "crate", vec![]),
    ];
    for (file, krate, module) in cases {
        let (c, m) = module_path(file);
        assert_eq!(
            (c.as_str(), m.iter().map(String::as_str).collect::<Vec<_>>()),
            (krate, module),
            "{file}"
        );
    }
}

#[test]
fn definitions_are_found_with_their_scopes_and_text_in_comments_or_strings_is_ignored() {
    let s = scan_src();
    assert_eq!(
        (s.crate_name.as_str(), s.module.as_slice()),
        ("demo_core", ["widgets".to_string()].as_slice())
    );
    assert_eq!(
        names(&s, DefKind::Fn),
        ["inner_mod::deep", "top", "generic", "array", "konst"]
    );
    assert_eq!(
        names(&s, DefKind::Method),
        ["Draw::draw", "Widget::new", "Widget::build", "Widget::draw"]
    );
    assert_eq!(names(&s, DefKind::Struct), ["Widget"]);
    assert_eq!(names(&s, DefKind::Enum), ["Kind"]);
    assert_eq!(names(&s, DefKind::Trait), ["Draw"]);
    assert_eq!(names(&s, DefKind::Const), ["LIMIT"]);
    assert_eq!(names(&s, DefKind::Static), ["COUNTER"]);
    assert_eq!(names(&s, DefKind::Macro), ["shout"]);
    assert_eq!(names(&s, DefKind::Module), ["inner_mod"]);
    assert_eq!(names(&s, DefKind::Impl), ["Widget", "Draw for Widget"]);
    let all: Vec<_> = s.defs.iter().map(|d| d.name.as_str()).collect();
    for ghost in [
        "fake_doc",
        "hidden_in_comment",
        "in_string",
        "in_raw",
        "not_a_def",
    ] {
        assert!(!all.contains(&ghost), "{ghost}");
    }
}

#[test]
fn calls_methods_macros_and_paths_are_referenced_from_their_enclosing_definition() {
    let s = scan_src();
    let new = refs(&s, "new");
    assert!(new.contains(&("helper".into(), RefKind::Call)));
    assert!(new.contains(&("Self::build".into(), RefKind::Call)));
    assert!(
        !new.iter()
            .any(|(n, _)| n == "Widget::new" || n == "Ghost::call"),
        "string text is not code"
    );
    let build = refs(&s, "build");
    assert!(build.contains(&("h".into(), RefKind::Call)));
    assert!(build.contains(&("shout".into(), RefKind::Macro)));
    assert!(build.contains(&("Widget".into(), RefKind::Use)));
    assert!(build.contains(&("Inner::default".into(), RefKind::Call)));
    let draw: Vec<_> = refs(&s, "draw");
    assert!(draw.contains(&("build_more".into(), RefKind::Method)));
    assert!(draw.contains(&("Kind".into(), RefKind::Use)));
    assert!(refs(&s, "deep").contains(&("super::top".into(), RefKind::Call)));
    let top = refs(&s, "top");
    assert!(
        top.contains(&("Vec::new".into(), RefKind::Call))
            && top.contains(&("push".into(), RefKind::Method))
    );
}

#[test]
fn variables_fields_lifetimes_and_attributes_make_no_references() {
    let s = scan_src();
    let all: Vec<_> = s.refs.iter().map(|r| r.segments.join("::")).collect();
    for noise in [
        "name", "inner", "s", "r", "c", "lt", "v", "a", "static", "Debug", "derive",
    ] {
        assert!(!all.iter().any(|a| a == noise), "{noise}");
    }
}

#[test]
fn use_declarations_record_aliases_and_self_type_is_known_inside_impls() {
    let s = scan_src();
    assert_eq!(s.uses["h"], ["crate", "util", "helper"]);
    assert_eq!(s.uses["Widget"], ["crate", "util", "Widget"]);
    assert_eq!(s.uses["BTreeMap"], ["std", "collections", "BTreeMap"]);
    let r = s
        .refs
        .iter()
        .find(|r| r.segments == ["Self", "build"])
        .unwrap();
    assert_eq!(r.self_type.as_deref(), Some("Widget"));
}

#[test]
fn unterminated_text_fails_the_file_with_a_line() {
    let e = scan("src/a.rs", "fn a() {}\nfn b() { let s = \"open;\n}\n").unwrap_err();
    assert_eq!(e.what, "unterminated string");
    let e = scan("src/a.rs", "fn a() {}\n/* never closed").unwrap_err();
    assert_eq!((e.line, e.what), (2, "unterminated block comment"));
}

#[test]
fn hostile_text_never_panics_or_hangs() {
    for text in [
        "",
        "fn",
        "impl",
        "use",
        "use a::{",
        "impl<",
        "fn f(",
        "struct",
        "#[",
        "'",
        "r#\"",
        "b\"",
        "'\\",
        "::<",
        "fn a<T>(x: T) where T: Fn() -> {}",
    ] {
        let _ = scan("src/x.rs", text);
    }
    let deep = "(".repeat(5000) + &")".repeat(5000);
    assert!(scan("src/x.rs", &deep).is_ok());
}

#[test]
fn an_alias_imported_to_two_paths_is_marked_conflicting() {
    let s = scan(
        "src/lib.rs",
        "mod a { use crate::left::go as run; }\nmod b { use crate::right::go as run; }\nuse crate::x::once;\n",
    )
    .unwrap();
    assert!(s.conflicting_uses.contains("run"));
    assert!(!s.conflicting_uses.contains("once"));
}

#[test]
fn absurdly_nested_use_groups_are_a_scan_error_not_a_stack_overflow() {
    let n = 100_000;
    let hostile = format!("use {}a{};\n", "{".repeat(n), "}".repeat(n));
    let e = scan("src/lib.rs", &hostile).unwrap_err();
    assert_eq!(e.what, "use groups nested too deeply");
    let ok = format!("use {}a{};\nfn f() {{}}\n", "{".repeat(10), "}".repeat(10));
    assert!(scan("src/lib.rs", &ok).is_ok());
}

#[test]
fn const_before_function_modifiers_is_a_function_not_a_constant() {
    let s = scan(
        "src/lib.rs",
        "struct S;\nimpl S { const unsafe fn go() {} fn next(&self) {} }\nfn target() {}\n",
    )
    .unwrap();
    let kinds: Vec<_> = s.defs.iter().map(|d| (d.name.as_str(), d.kind)).collect();
    assert!(kinds.contains(&("go", DefKind::Method)), "{kinds:?}");
    assert!(kinds.contains(&("next", DefKind::Method)), "{kinds:?}");
    assert!(kinds.contains(&("target", DefKind::Fn)), "{kinds:?}");
    assert!(!kinds.iter().any(|(n, _)| *n == "unsafe"));
}

#[test]
fn a_grouped_self_import_with_an_alias_names_the_module_not_self() {
    let s = scan("src/lib.rs", "use crate::util::{self as u, other};\n").unwrap();
    assert_eq!(s.uses["u"], ["crate", "util"]);
    assert_eq!(s.uses["other"], ["crate", "util", "other"]);
}

#[test]
fn raw_identifiers_that_look_like_keywords_are_still_names() {
    let s = scan(
        "src/lib.rs",
        "fn r#match() {}\nfn caller() { r#match(); }\n",
    )
    .unwrap();
    assert!(s.defs.iter().any(|d| d.name == "r#match"));
    assert!(s.refs.iter().any(|r| r.segments == ["r#match"]));
    let plain = scan("src/lib.rs", "fn r#go() {}\nfn c() { go(); }\n").unwrap();
    assert!(plain.defs.iter().any(|d| d.name == "go"));
}

#[test]
fn a_const_initializer_owns_calls_after_its_first_braced_block() {
    let s = scan(
        "src/lib.rs",
        "const fn first() -> usize { 1 }\nconst fn second() -> usize { 2 }\nconst X: usize = { first() } + second();\nfn after() {}\n",
    )
    .unwrap();
    let x = s.defs.iter().position(|d| d.name == "X").unwrap();
    let second = s.refs.iter().find(|r| r.segments == ["second"]).unwrap();
    assert_eq!(second.owner, Some(x));
    assert!(s
        .defs
        .iter()
        .any(|d| d.name == "after" && d.scope.is_empty()));
}

#[test]
fn an_escaped_apostrophe_char_literal_does_not_leak_braces() {
    let s = scan(
        "src/lib.rs",
        "fn target() {}\nfn caller() { let c = ['\\'', '}']; let d = '\\n'; let e = '\\u{41}'; target(); }\n",
    )
    .unwrap();
    let caller = s.defs.iter().position(|d| d.name == "caller").unwrap();
    let call = s.refs.iter().find(|r| r.segments == ["target"]).unwrap();
    assert_eq!(call.owner, Some(caller));
}

#[test]
fn a_braced_const_argument_in_a_turbofish_does_not_hide_the_call() {
    let s = scan(
        "src/lib.rs",
        "struct S;\nimpl S { fn run<const N: usize>(&self) {} }\nfn caller(s: S) { s.run::<{ 1 + 1 }>(); }\n",
    )
    .unwrap();
    assert!(s
        .refs
        .iter()
        .any(|r| r.segments == ["run"] && r.kind == RefKind::Method));
}

#[test]
fn unsupported_generic_arguments_are_reported_and_ordinary_ones_are_not() {
    let hard =
        "fn a() { take::<{ size() }>(); }\nfn b() { s.run::<[u8; 4]>(); }\nimpl S<{ 1 }> {}\nimpl S<u8, { 1 }> {}\n";
    assert_eq!(scan("src/lib.rs", hard).unwrap().unsupported, [1, 2, 3, 4]);
    let fine = "fn a() { let v = Vec::<u8>::new(); take::<Vec<(u8, u8)>>(); if x < y { z(); } }\n";
    assert!(scan("src/lib.rs", fine).unwrap().unsupported.is_empty());
}
