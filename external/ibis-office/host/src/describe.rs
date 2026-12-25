//! What the tools of the office program take, in its own words: the answer to
//! `office.describe`.
//!
//! The program names its tools with their arguments when it is asked (`tools/list`). That run
//! gets no folder at all ([`crate::run::list`]), so it reaches no document. The list is part of
//! the program, so the service asks once and keeps the answer.

use serde_json::{json, Value};
use ultar_bus::messages::office::{
    tool_name_ok, Described, Description, MAX_ABOUT, MAX_DESCRIBED, MAX_SCHEMA,
};

use crate::agent::{clean, refused, Failure};

/// Most pages of the list (the program of today answers with one).
pub const MAX_PAGES: usize = 16;
/// The handle of the opened document: the service passes it, a caller never sees it.
const HANDLE: &str = "document_id";
/// What a caller is told about an argument that names a file.
const PATH: &str = "The file as files://<area>/<path>, e.g. files://documents/report.docx.";

/// The request for the program's list, from the page `cursor` on.
pub fn request(id: u64, cursor: Option<&str>) -> String {
    let params = cursor.map_or_else(|| json!({}), |cursor| json!({ "cursor": cursor }));
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/list", "params": params }).to_string()
}

/// One page of the program's answer to request `id`: its tools, and where the next page starts.
pub fn page(line: &str, id: u64) -> Result<(Vec<Described>, Option<String>), Failure> {
    let message: Value = serde_json::from_str(line).map_err(|_| Failure::Program)?;
    if message.get("id").and_then(Value::as_u64) != Some(id) {
        return Err(Failure::Program);
    }
    if let Some(error) = message.get("error") {
        return Err(refused(error));
    }
    let result = message.get("result").ok_or(Failure::Program)?;
    let tools = result.get("tools").and_then(Value::as_array);
    let tools = tools.ok_or(Failure::Program)?;
    let next = result.get("nextCursor").and_then(Value::as_str);
    Ok((
        tools.iter().filter_map(described).collect(),
        next.map(str::to_owned),
    ))
}

/// One tool of the list; `None` when its name is none the contract knows. A tool that does not
/// say that it only reads counts as one that changes.
fn described(tool: &Value) -> Option<Described> {
    let name = tool
        .get("name")?
        .as_str()
        .filter(|name| tool_name_ok(name))?;
    let reads = tool
        .get("annotations")
        .and_then(|a| a.get("readOnlyHint"))
        .and_then(Value::as_bool);
    let about = tool.get("description").and_then(Value::as_str);
    let input = tool.get("inputSchema");
    let required = input.and_then(|s| s.get("required"));
    let required = required.and_then(Value::as_array);
    let schema = input.cloned().map(for_callers);
    let schema = schema.map(|s| s.to_string());
    Some(Described {
        name: name.to_owned(),
        changes: reads != Some(true),
        document: required.is_some_and(|names| names.iter().any(|n| n == HANDLE)),
        about: clean(about.unwrap_or_default(), MAX_ABOUT),
        schema: schema.filter(|s| s.len() <= MAX_SCHEMA).unwrap_or_default(),
    })
}

/// The arguments as a caller of the service sends them: no handle of a document (the service
/// opens the document itself), and a file as an address.
fn for_callers(mut schema: Value) -> Value {
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.remove(HANDLE);
        if let Some(path) = properties.get_mut("path").and_then(Value::as_object_mut) {
            path.insert("description".to_owned(), Value::String(PATH.to_owned()));
        }
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|name| name.as_str() != Some(HANDLE));
    }
    schema
}

/// The tools `names` asks for, in that order; what the program does not have is left out.
pub fn chosen(all: &[Described], names: &[String]) -> Description {
    let one = |name: &String| all.iter().find(|tool| tool.name == *name).cloned();
    Description {
        tools: names.iter().take(MAX_DESCRIBED).filter_map(one).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer of the program with these tools.
    fn answer(tools: Value) -> String {
        json!({ "jsonrpc": "2.0", "id": 1, "result": { "tools": tools } }).to_string()
    }

    #[test]
    fn a_tool_is_told_the_way_a_caller_uses_it() {
        let line = answer(json!([
            {
                "name": "xlsx_set_cells",
                "description": "Put values\nin a range.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "document_id": { "type": "string" },
                        "sheet": { "type": "string" },
                        "path": { "type": "string", "description": "An absolute path." }
                    },
                    "required": ["document_id", "sheet"],
                    "additionalProperties": false
                }
            },
            { "name": "docx_get_text", "annotations": { "readOnlyHint": true } },
            { "name": "shell_run", "description": "not one of the office program" }
        ]));
        let (tools, next) = page(&line, 1).unwrap();
        assert_eq!(next, None);
        assert_eq!(tools.len(), 2, "a name outside the contract is left out");
        let set = &tools[0];
        assert!(set.changes, "what does not say that it only reads, changes");
        assert!(set.document && !tools[1].document);
        assert_eq!(set.about, "Put values in a range.");
        let schema: Value = serde_json::from_str(&set.schema).unwrap();
        assert_eq!(schema["required"], json!(["sheet"]));
        assert!(schema["properties"].get("document_id").is_none());
        assert_eq!(schema["properties"]["path"]["description"], PATH);
        assert_eq!(schema["additionalProperties"], json!(false));
        assert!(!tools[1].changes && tools[1].schema.is_empty());
    }

    #[test]
    fn a_list_on_several_pages_and_a_broken_one() {
        let line = r#"{"id":4,"result":{"tools":[],"nextCursor":"two"}}"#;
        assert_eq!(page(line, 4).unwrap().1.as_deref(), Some("two"));
        let asked: Value = serde_json::from_str(&request(5, Some("two"))).unwrap();
        assert_eq!(
            (&asked["method"], &asked["params"]["cursor"]),
            (&json!("tools/list"), &json!("two"))
        );
        for bad in [
            "",
            "{}",
            r#"{"id":1,"result":{}}"#,
            r#"{"id":2,"result":{"tools":[]}}"#,
        ] {
            assert_eq!(page(bad, 1), Err(Failure::Program), "{bad}");
        }
        let no = r#"{"id":1,"error":{"code":-32601,"message":"no method"}}"#;
        assert_eq!(
            page(no, 1),
            Err(Failure::Tool("request_refused: no method".into()))
        );
    }

    #[test]
    fn what_is_too_large_is_left_out_and_only_known_tools_are_answered() {
        let line = answer(json!([
            { "name": "docx_a", "inputSchema": { "x": "y".repeat(MAX_SCHEMA) } },
            { "name": "docx_b", "description": "ص".repeat(MAX_ABOUT), "inputSchema": {} }
        ]));
        let (all, _) = page(&line, 1).unwrap();
        assert_eq!(all[0].schema, "");
        assert!(all[1].about.len() <= MAX_ABOUT && all[1].schema == "{}");
        let names = ["docx_b", "docx_none", "docx_a"].map(str::to_owned);
        let told: Vec<String> = chosen(&all, &names)
            .tools
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(told, ["docx_b", "docx_a"]);
        let many = vec!["docx_a".to_owned(); MAX_DESCRIBED + 1];
        assert_eq!(chosen(&all, &many).tools.len(), MAX_DESCRIBED);
    }
}
