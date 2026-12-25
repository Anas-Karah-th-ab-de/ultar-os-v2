//! What the dialog shows for a change of a document: words where every argument is understood,
//! the arguments themselves otherwise.

use super::*;

/// The catalogue as far as these tests need it: a key with its arguments.
fn say(text: &Text) -> String {
    let arg = |arg: &TextArg| match arg {
        TextArg::Verbatim(text) => text.clone(),
        TextArg::Number(number) => number.to_string(),
        TextArg::Key(key) => key.clone(),
    };
    let args: Vec<String> = text.args.iter().map(arg).collect();
    match text.key.as_str() {
        "agent.place.documents" => "Dokumente".into(),
        "agent.place.removable" => "Speicher".into(),
        "agent.change.empty" => "(leer)".into(),
        key if args.is_empty() => key.to_owned(),
        key => format!("{key}[{}]", args.join("|")),
    }
}

fn told(subject: &ActionSubject) -> String {
    say(&shown(subject, &say))
}

fn change(tool: &str, args: &str) -> ActionSubject {
    let place = "files://documents/Mein%20Ordner/liste.xlsx";
    ActionSubject::new(
        "office_change",
        &[("tool", tool), ("place", place), ("args", args)],
    )
}

const WAY: &str = "Dokumente › Mein Ordner › liste.xlsx";

#[test]
fn a_cell_is_shown_as_a_cell() {
    let set = |args: &str| told(&change("xlsx_set_cells", args));
    assert_eq!(
        set("{\"range\":\"D5\",\"sheet\":\"Daten\",\"values\":[[42]]}"),
        format!("agent.change.cells[{WAY}|Daten|D5 = 42]")
    );
    assert_eq!(
        set("{\"range\":\"A1:C5\",\"sheet\":\"Daten\",\"values\":\"=B1*2\"}"),
        format!("agent.change.cells[{WAY}|Daten|A1:C5 = =B1*2]")
    );
    let rows = "{\"range\":\"Z9\",\"sheet\":\"S\",\"values\":[[\"a\\nb\",null],[true,1.5]]}";
    assert_eq!(
        set(rows),
        format!("agent.change.cells[{WAY}|S|Z9 = a b, AA9 = (leer), Z10 = true, AA10 = 1.5]")
    );
    // many: the first ones, and how many more there are
    let many: Vec<Vec<u32>> = (0..10).map(|row| vec![row, row]).collect();
    let many = serde_json::json!({ "range": "B2", "sheet": "S", "values": many }).to_string();
    let many = set(&many);
    assert!(many.contains("B2 = 0, C2 = 0, B3 = 1") && many.contains("agent.change.more["));
    assert!(many.ends_with("C5 = 3|12]]"), "{many}");
}

#[test]
fn the_small_spreadsheet_shows_its_cells_the_same_way() {
    let write = |range: &str, values: &str| {
        let place = "files://removable/STICK/a.csv";
        let args = [("place", place), ("range", range), ("values", values)];
        told(&ActionSubject::new("sheet_write", &args))
    };
    let way = "Speicher › STICK › a.csv";
    assert_eq!(
        write("Sheet2!B2", "[[\"Tee\",3]]"),
        format!("agent.change.cells[{way}|Sheet2|B2 = Tee, C2 = 3]")
    );
    let here = |cells: &str| format!("agent.change.cells_here[{way}|{cells}]");
    assert_eq!(write("B2:C9", "42"), here("B2 = 42"), "one value, one cell");
    assert_eq!(write("A1", "a\tb\nc"), here("A1 = a, B1 = b, A2 = c"));
}

#[test]
fn one_text_for_another_and_a_text_put_in() {
    let replace = "{\"find\":\"10\",\"replace\":\"12\",\"match_case\":false}";
    for tool in [
        "docx_replace_text",
        "pptx_replace_text",
        "xlsx_replace_text",
    ] {
        assert_eq!(
            told(&change(tool, replace)),
            format!("agent.action.doc_replace[{WAY}|10|12]")
        );
    }
    let first = "{\"find\":\"10\",\"replace\":\"12\",\"all\":false}";
    let first = told(&change("docx_replace_text", first));
    assert!(first.starts_with("agent.change.replace_first["), "{first}");
    let insert = "{\"at\":{\"paragraph\":2,\"offset\":0},\"text\":\"Neu\"}";
    assert_eq!(
        told(&change("docx_insert_text", insert)),
        format!("agent.change.insert[{WAY}|3|Neu]")
    );
    let paragraph = "{\"paragraph\":0,\"position\":\"after\",\"text\":\"Neu\"}";
    assert_eq!(
        told(&change("docx_insert_paragraph", paragraph)),
        format!("agent.change.insert[{WAY}|1|Neu]")
    );
}

/// Nothing is left out unseen: an argument the words would not name shows them all as they are.
#[test]
fn what_is_not_understood_is_shown_as_it_is() {
    for (tool, args) in [
        (
            "xlsx_set_cells",
            "{\"range\":\"D5\",\"sheet\":\"S\",\"values\":1,\"hidden\":true}",
        ),
        (
            "xlsx_set_cells",
            "{\"range\":\"D:D\",\"sheet\":\"S\",\"values\":1}",
        ),
        ("xlsx_set_cells", "{\"range\":\"D5\",\"values\":1}"),
        (
            "xlsx_set_cells",
            "{\"range\":\"D5\",\"sheet\":\"S\",\"values\":[]}",
        ),
        (
            "xlsx_replace_text",
            "{\"find\":\"a\",\"replace\":\"b\",\"sheet\":\"S\"}",
        ),
        (
            "docx_insert_paragraph",
            "{\"paragraph\":1,\"text\":\"a\",\"style\":\"Title\"}",
        ),
        (
            "docx_insert_text",
            "{\"at\":{\"paragraph\":1,\"x\":2},\"text\":\"a\"}",
        ),
        ("xlsx_delete_rows", "{\"sheet\":\"S\",\"at\":1}"),
        ("docx_replace_text", "no json"),
    ] {
        let expected = format!("agent.action.office_change[{tool}|{WAY}|{args}]");
        assert_eq!(told(&change(tool, args)), expected);
    }
}

#[test]
fn a_way_that_could_mislead_stays_an_address_and_long_words_are_cut() {
    let open = |place: &str| {
        told(&ActionSubject::new(
            "file_open",
            &[("place", place), ("page", "")],
        ))
    };
    assert_eq!(
        open("files://documents/a%20b.pdf"),
        "agent.action.file_open[Dokumente › a b.pdf|]"
    );
    for odd in [
        "files://documents/a%E2%80%AEfdp.exe",
        "files://documents/a%0Ab.pdf",
        "files://documents/a%FF.pdf",
        "files://elsewhere/a.pdf",
        "/etc/passwd",
    ] {
        assert_eq!(open(odd), format!("agent.action.file_open[{odd}|]"));
    }
    let text = "ص".repeat(MOST + 100);
    let long = told(&ActionSubject::new(
        "doc_insert",
        &[("place", "x"), ("text", &text)],
    ));
    assert!(long.ends_with(&format!("|{}]]", MOST + 100)), "{long}");
    assert!(long.contains("agent.change.cut[") && !long.contains(&text));
}

/// The question of another service keeps its own words.
#[test]
fn only_the_words_change_never_the_subject() {
    let subject = change(
        "xlsx_set_cells",
        "{\"range\":\"D5\",\"sheet\":\"S\",\"values\":1}",
    );
    let digest = subject.digest();
    let ask = Authenticate {
        app_id: "a".into(),
        app_name: "a".into(),
        action: Text::key("launcher.confirm.install"),
        subject: Some(subject.clone()),
    };
    assert_eq!(asked(&ask, &say), shown(&subject, &say));
    assert_eq!(subject.digest(), digest);
    let own = Authenticate {
        subject: None,
        ..ask
    };
    assert_eq!(asked(&own, &say).key, "launcher.confirm.install");
}
