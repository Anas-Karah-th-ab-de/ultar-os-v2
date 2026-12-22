//! The header of the C layer (`shim/uw.h`) and its Rust declarations (`src/ffi.rs`,
//! `src/event.rs`) are written by hand, twice. A drift between the two would be undefined
//! behaviour no compiler sees, so they are compared here: every function, every structure and
//! every event kind, name by name and type by type.

const HEADER: &str = include_str!("../shim/uw.h");
const RUST: &str = include_str!("ffi.rs");
const EVENTS: &str = include_str!("event.rs");

/// The Rust type that must stand for a C type.
fn rust_type(c: &str) -> String {
    let c = c
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" *", "*");
    let rust = match c.as_str() {
        "uint32_t" => "u32",
        "int32_t" => "i32",
        "uint64_t" => "u64",
        "double" => "f64",
        "size_t" => "usize",
        "const char*" => "*const c_char",
        "char*" => "*mut c_char",
        "char**" => "*mut *mut c_char",
        "const uint8_t*" => "*const u8",
        "const UwConfig*" => "*const UwConfig",
        "UwEvent*" => "*mut UwEvent",
        "UwFrame*" => "*mut UwFrame",
        other => panic!("a C type without a Rust counterpart: {other}"),
    };
    rust.to_string()
}

/// `text` without its `/* … */` comments.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find("*/").expect("a comment ends");
        rest = &rest[start + end + 2..];
    }
    out + rest
}

/// A C declaration `type name` as `name: rust type`.
fn c_declaration(declaration: &str) -> String {
    let declaration = declaration.trim();
    let name_at = declaration
        .rfind(|c: char| !c.is_alphanumeric() && c != '_')
        .expect("a type before the name");
    let (kind, name) = declaration.split_at(name_at + 1);
    format!("{name}: {}", rust_type(kind))
}

/// The functions of the header as Rust would declare them.
fn c_functions() -> Vec<String> {
    let header = without_comments(HEADER);
    let mut functions = Vec::new();
    for statement in header.split(';') {
        let statement = statement.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(at) = statement.find(" uw_") else {
            continue;
        };
        let (returns, rest) = statement.split_at(at);
        let returns = returns.rsplit(' ').next().unwrap_or_default();
        let (name, arguments) = rest.trim().split_once('(').expect("a function");
        let arguments = arguments.trim_end_matches(')');
        let arguments: Vec<String> = match arguments {
            "void" => Vec::new(),
            list => list.split(',').map(c_declaration).collect(),
        };
        let returns = match returns {
            "void" => String::new(),
            kind => format!(" -> {}", rust_type(kind)),
        };
        functions.push(format!("fn {name}({}){returns}", arguments.join(", ")));
    }
    functions
}

/// The functions `src/ffi.rs` declares, in one spelling.
fn rust_functions() -> Vec<String> {
    let block = RUST
        .split_once("extern \"C\" {")
        .expect("the declarations")
        .1;
    let block = block.split_once("\n}").expect("their end").0;
    let mut functions = Vec::new();
    for statement in block.split(';') {
        let lines = statement.lines().map(str::trim);
        let code: Vec<&str> = lines
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .collect();
        if code.is_empty() {
            continue;
        }
        let one = code
            .join(" ")
            .replace("( ", "(")
            .replace(", )", ")")
            .replace(",)", ")");
        functions.push(one);
    }
    functions
}

/// The fields of a C structure of the header as `name: rust type`.
fn c_fields(structure: &str) -> Vec<String> {
    let header = without_comments(HEADER);
    let end = header
        .find(&format!("}} {structure};"))
        .expect("the structure");
    let start = header[..end].rfind("typedef struct {").expect("its start");
    let body = &header[start + "typedef struct {".len()..end];
    let fields = body.split(';').map(str::trim).filter(|f| !f.is_empty());
    fields.map(c_declaration).collect()
}

/// The fields of the Rust structure of the same name.
fn rust_fields(structure: &str) -> Vec<String> {
    let start = RUST
        .find(&format!("struct {structure} {{"))
        .expect("the structure");
    let body = RUST[start..].split_once('{').expect("its fields").1;
    let body = body.split_once('}').expect("its end").0;
    let lines = body.lines().map(str::trim);
    let fields = lines.filter(|l| !l.starts_with("//") && !l.is_empty());
    fields
        .map(|l| l.trim_end_matches(',').to_string())
        .collect()
}

#[test]
fn the_c_layer_and_its_rust_declarations_agree() {
    let (c, rust) = (c_functions(), rust_functions());
    // 24 since uw_tab_zoom (the zoom of the browser menu, OFFEN-PLAN 9.16)
    assert_eq!(c.len(), 24, "every function of the header was read: {c:#?}");
    assert_eq!(c, rust);
    for structure in ["UwEvent", "UwConfig", "UwFrame"] {
        let fields = c_fields(structure);
        assert!(fields.len() >= 5, "{structure}: {fields:?}");
        assert_eq!(fields, rust_fields(structure), "{structure}");
        let layout = format!("#[repr(C)]\nstruct {structure} {{");
        assert!(RUST.contains(&layout), "{structure} has the layout of C");
    }
}

/// `NAME = number` of every `UW_EVENT_*` of the header.
fn c_kinds() -> Vec<(String, u32)> {
    let header = without_comments(HEADER);
    let body = header.split_once("enum {").expect("the kinds").1;
    let body = body.split_once('}').expect("their end").0;
    let mut kinds = Vec::new();
    for entry in body.split(',') {
        let (name, number) = entry.split_once('=').expect("a numbered kind");
        let name = name.trim().strip_prefix("UW_EVENT_").expect("a kind");
        kinds.push((name.to_string(), number.trim().parse().expect("a number")));
    }
    kinds
}

/// `NAME = number` of every constant of `event::kind`.
fn rust_kinds() -> Vec<(String, u32)> {
    let mut kinds = Vec::new();
    for line in EVENTS.lines() {
        let Some(constant) = line.trim().strip_prefix("pub const ") else {
            continue;
        };
        let (name, number) = constant.split_once(": u32 = ").expect("a u32 constant");
        let number = number.trim_end_matches(';').parse().expect("a number");
        kinds.push((name.to_string(), number));
    }
    kinds
}

#[test]
fn the_event_kinds_have_the_numbers_of_the_c_layer() {
    let c = c_kinds();
    assert_eq!(c.first(), Some(&("NONE".to_string(), 0)), "0 is no event");
    assert_eq!(c[1..], rust_kinds());
    assert_eq!(c.len(), 14);
}
