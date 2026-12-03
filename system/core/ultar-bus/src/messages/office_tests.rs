//! Tests of the office contract (`office.rs`).

use super::*;
use crate::message::{decode, encode};

#[test]
fn office_messages_round_trip() {
    let read = Read {
        tool: "docx_get_text".into(),
        args: "{}".into(),
        place: "files://documents/a.docx".into(),
    };
    assert_eq!(decode::<Read>(&encode(&read).unwrap()).unwrap(), read);
    let change = Change {
        tool: "docx_replace_text".into(),
        args: "{\"find\":\"a\",\"replace\":\"b\"}".into(),
        place: "files://documents/a.docx".into(),
    };
    assert_eq!(decode::<Change>(&encode(&change).unwrap()).unwrap(), change);
    let reply = Reply {
        result: "{\"text\":\"a\"}".into(),
        error: String::new(),
    };
    assert_eq!(decode::<Reply>(&encode(&reply).unwrap()).unwrap(), reply);
    let tools = Tools { kind: Kind::Xlsx };
    assert_eq!(decode::<Tools>(&encode(&tools).unwrap()).unwrap(), tools);
    let list = tool_list(Kind::App);
    assert_eq!(decode::<ToolList>(&encode(&list).unwrap()).unwrap(), list);
    assert_eq!(
        (Read::SERVICE, Read::METHOD, Change::METHOD, Tools::METHOD),
        ("office", "read", "change", "tools")
    );
}

#[test]
fn office_tool_names_are_narrow() {
    for good in [
        "docx_get_text",
        "xlsx_list_sheets",
        "pptx_get_slide",
        "app_get_version",
        "docx_a1",
    ] {
        assert!(tool_name_ok(good), "{good}");
    }
    let long = format!("docx_{}", "a".repeat(MAX_TOOL_NAME));
    for bad in [
        "",
        "docx_",
        "app_",
        "get_text",
        "odt_get_text",
        "Docx_get_text",
        "docx_Get",
        "docx-get-text",
        "docx_get text",
        "docx_get_text;rm",
        "--http",
        "docx_../x",
        "docx_\u{645}",
        long.as_str(),
    ] {
        assert!(!tool_name_ok(bad), "{bad}");
    }
    assert!(tool_name_ok(&format!(
        "docx_{}",
        "a".repeat(MAX_TOOL_NAME - 5)
    )));
}

#[test]
fn office_arguments_are_one_json_object_of_bounded_size() {
    for good in [
        "{}",
        " { } ",
        "{\"a\":1}",
        "{\"a\":[1,2.5,-3e+2,true,false,null,\"x\"],\"b\":{\"c\":\"\\u0645\\n\"}}",
        "{\"find\":\"مرحبا\",\"replace\":\"أهلا\"}",
    ] {
        assert!(args_ok(good), "{good}");
    }
    for bad in [
        "",
        "[]",
        "\"x\"",
        "1",
        "null",
        "{",
        "{}{}",
        "{} x",
        "{a:1}",
        "{\"a\"}",
        "{\"a\":}",
        "{\"a\":1,}",
        "{\"a\":01}",
        "{\"a\":1.}",
        "{\"a\":\"\\x\"}",
        "{\"a\":\"\\u12\"}",
        "{\"a\":\"line\nbreak\"}",
        "{\"a\":tru}",
        "{\"a\":'b'}",
    ] {
        assert!(!args_ok(bad), "{bad}");
    }
    // size and depth
    let filler = "x".repeat(MAX_ARGS);
    assert!(!args_ok(&format!("{{\"a\":\"{filler}\"}}")));
    let fits = "x".repeat(MAX_ARGS - 8);
    assert!(args_ok(&format!("{{\"a\":\"{fits}\"}}")));
    let deep = |n: usize| format!("{{\"a\":{}1{}}}", "[".repeat(n), "]".repeat(n));
    assert!(args_ok(&deep(MAX_DEPTH - 1)));
    assert!(!args_ok(&deep(MAX_DEPTH)));
}

#[test]
fn office_places_are_file_addresses_or_empty() {
    assert!(place_ok(""));
    assert!(place_ok("files://documents/a.docx"));
    assert!(place_ok(
        "files://documents/%D9%85%D8%B3%D8%AA%D9%86%D8%AF.docx"
    ));
    assert!(place_ok("files://home/letters/2026/a.b..docx"));
    for bad in [
        "/areas/documents/a.docx",
        "file:///etc/passwd",
        "files://documents/a\n.docx",
        "--http",
        "files://",
        "files://documents",
        "files://documents/",
        "files://documents/../../etc/passwd",
        "files://documents/./a.docx",
        "files://documents/%2e%2e/x.docx",
        "files://documents/a%2Fb.docx",
        "files://documents/a%00.docx",
        "files://documents/a%",
        "files://documents/a%zz",
    ] {
        assert!(!place_ok(bad), "{bad}");
    }
    let long = format!("files://documents/{}", "a".repeat(MAX_PLACE));
    assert!(!place_ok(&long));
}

#[test]
fn office_selection_is_valid_and_split_into_reading_and_changing() {
    let mut all = Vec::new();
    for kind in Kind::ALL {
        assert_eq!(Kind::of(kind.id()), Some(kind));
        let (reads, changes) = selection(kind);
        let list = tool_list(kind);
        assert_eq!(list.tools.len(), reads.len() + changes.len());
        let prefix = format!("{}_", kind.id());
        for (i, tool) in list.tools.iter().enumerate() {
            assert!(tool_name_ok(&tool.name), "{}", tool.name);
            assert!(tool.name.starts_with(&prefix), "{}", tool.name);
            assert_eq!(tool.changes, i >= reads.len(), "{}", tool.name);
            assert_eq!(tool.summary_key, format!("{SUMMARY_PREFIX}{}", tool.name));
            all.push(tool.name.clone());
        }
        if kind != Kind::App {
            assert!((8..=12).contains(&reads.len()), "{kind:?} reads");
            assert!((8..=12).contains(&changes.len()), "{kind:?} changes");
        }
    }
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), count, "no tool twice");
    assert_eq!(Kind::of("pdf"), None);
    const { assert!(CALL_TIMEOUT_MS > TIME_LIMIT_MS) };
}
