use super::*;

fn bad(file: &str, source: &str) -> Vec<String> {
    judge(file, source).into_iter().map(|f| f.what).collect()
}

#[test]
fn paths_stay_in_src_and_tests() {
    assert!(
        path_ok("src/lib.rs") && path_ok("tests/rechnen.rs") && path_ok("src/fenster/liste.rs")
    );
    for p in [
        "Cargo.toml",
        "src/../x.rs",
        "/src/a.rs",
        "src/A.rs",
        "src/a.txt",
        "build.rs",
        "src//a.rs",
        "src/a/b/c/d.rs",
        "payload/x.rs",
        "src/1a.rs",
    ] {
        assert!(!path_ok(p), "{p}");
    }
}

#[test]
fn comments_and_strings_are_not_words() {
    let w: Vec<String> = words(
        "let a = \"unsafe fs\"; // unsafe\n/* outer /* fs */ still */ b'x'; r#\"fs\"#; 'c'; x<'a>",
    )
    .into_iter()
    .map(|(_, w)| w)
    .collect();
    assert!(!w.iter().any(|w| w == "unsafe" || w == "fs"), "{w:?}");
    assert!(w.contains(&"a".to_owned()) && w.contains(&"x".to_owned()));
}

#[test]
fn the_logic_reaches_no_files_and_no_window() {
    assert!(bad("src/lib.rs", "pub fn f() -> u32 { 1 }").is_empty());
    for src in [
        "use std::fs;",
        "use std::{fs as f};",
        "fn f() { std::env::var(\"X\"); }",
        "fn f() { let _ = r#fs::read(\"x\"); }",
        "use ultar_ui::Ui;",
        "mod fenster;",
        "mod main;",
        "fn f() { std::process::exit(1) }",
        "macro_rules! m { ($a:ident) => { std::$a::read(\"x\") } } fn f() { m!(fs); }",
    ] {
        assert!(!bad("src/lib.rs", src).is_empty(), "{src}");
        assert!(!bad("tests/t.rs", src).is_empty(), "{src}");
    }
}

#[test]
fn the_window_keeps_files_but_nothing_else() {
    assert!(bad(
        "src/main.rs",
        "fn main() { std::fs::write(\"/data/x\", \"\").ok(); std::process::exit(0) }"
    )
    .is_empty());
    for src in [
        "fn f() { unsafe { } }",
        "extern \"C\" { fn x(); }",
        "#[no_mangle] pub fn f() {}",
        "#[path = \"/etc/passwd\"] mod x;",
        "#[cfg_attr(all(), path = \"x\")] mod x;",
        "const X: &str = include_str!(\"/data/key\");",
        "const X: &str = env!(\"HOME\");",
        "fn f() { std::process::Command::new(\"sh\"); }",
        "use std::net::TcpStream;",
        "use std::os::unix::fs::PermissionsExt;",
        "#![feature(asm)]",
        "fn f() { core::arch::asm!(\"nop\"); }",
    ] {
        assert!(!bad("src/main.rs", src).is_empty(), "{src}");
    }
}

#[test]
fn findings_name_file_and_line() {
    let f = judge("src/lib.rs", "fn a() {}\n\nuse std::fs;");
    assert_eq!(f.len(), 1);
    assert_eq!(
        f[0].to_string().split(':').take(2).collect::<Vec<_>>(),
        ["src/lib.rs", "3"]
    );
}

#[test]
fn the_templates_pass() {
    assert!(judge("src/lib.rs", crate::project::LIB_TEMPLATE).is_empty());
    let main = crate::project::MAIN_TEMPLATE;
    assert!(
        judge("src/main.rs", main).is_empty(),
        "{:?}",
        judge("src/main.rs", main)
    );
}
