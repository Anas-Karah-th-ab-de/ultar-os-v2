//! Whether the arguments of a tool of Ultar Office fit what the program says it takes
//! (`office.describe`): a small reader of JSON Schema with what its tools use – `type`,
//! `properties`, `required`, `additionalProperties`, `items`, `enum` and `oneOf`. What it does
//! not know it lets through: the program has the last word.
//!
//! A call that does not fit goes back to the model with what is wrong – before the person is
//! asked to confirm what cannot happen (Gerätelauf 24.12.2026: four questions, four failures).

use serde_json::Value;

/// Most mistakes told at once.
const MOST: usize = 6;
/// Arguments that help no small model: they are checked, but not told.
const QUIET: [&str; 2] = ["expected_revision", "author"];

/// What is wrong with `value` for `schema`, in words for the model; empty when it fits.
pub fn mistakes(schema: &Value, value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    look(schema, value, "", &mut found);
    found.truncate(MOST);
    found
}

/// `at` as the model knows it: the argument, or the whole.
fn name(at: &str) -> String {
    if at.is_empty() {
        "args".to_owned()
    } else {
        format!("\"{at}\"")
    }
}

fn look(schema: &Value, value: &Value, at: &str, found: &mut Vec<String>) {
    if let Some(forms) = schema.get("oneOf").and_then(Value::as_array) {
        if !forms.iter().any(|form| mistakes(form, value).is_empty()) {
            let forms: Vec<String> = forms.iter().map(form).collect();
            found.push(format!("{} must be {}", name(at), forms.join(" or ")));
        }
        return;
    }
    if let Some(words) = schema.get("enum").and_then(Value::as_array) {
        if !words.contains(value) {
            found.push(format!("{} must be {}", name(at), form(schema)));
        }
        return;
    }
    let types = types(schema);
    if !types.is_empty() && !types.iter().any(|t| is(t, value)) {
        found.push(format!("{} must be {}", name(at), form(schema)));
        return;
    }
    match value {
        Value::Object(given) => members(schema, given, at, found),
        Value::Array(items) => {
            let Some(each) = schema.get("items") else {
                return;
            };
            for (i, item) in items.iter().enumerate() {
                look(each, item, &format!("{at}[{i}]"), found);
            }
        }
        _ => {}
    }
}

/// The members of an object: the missing, the unknown, and each one that is there.
fn members(
    schema: &Value,
    given: &serde_json::Map<String, Value>,
    at: &str,
    found: &mut Vec<String>,
) {
    let below = |key: &str| match at {
        "" => key.to_owned(),
        at => format!("{at}.{key}"),
    };
    let required = required(schema);
    for key in &required {
        if !given.contains_key(*key) {
            found.push(format!("{} is missing", name(&below(key))));
        }
    }
    let known = schema.get("properties").and_then(Value::as_object);
    let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
    for (key, value) in given {
        match known.and_then(|k| k.get(key)) {
            // `null` for an argument that may be left out leaves it out, or takes a format away
            Some(_) if value.is_null() && !required.contains(&key.as_str()) => {}
            Some(schema) => look(schema, value, &below(key), found),
            None if closed => found.push(format!("there is no argument {}", name(&below(key)))),
            None => {}
        }
    }
}

fn required(schema: &Value) -> Vec<&str> {
    let list = schema.get("required").and_then(Value::as_array);
    list.map_or_else(Vec::new, |l| l.iter().filter_map(Value::as_str).collect())
}

/// The types a schema names (one, or a list).
fn types(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(one)) => vec![one],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn is(kind: &str, value: &Value) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        // (2.0 is a whole number in JSON Schema)
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        _ => true,
    }
}

/// What a schema wants, in few words.
fn form(schema: &Value) -> String {
    if let Some(words) = schema.get("enum").and_then(Value::as_array) {
        let words: Vec<String> = words.iter().map(Value::to_string).collect();
        return format!("one of {}", words.join(", "));
    }
    let types = types(schema);
    match (types.as_slice(), schema.get("items")) {
        ([], _) => "another value".to_owned(),
        (["array"], Some(items)) if !self::types(items).is_empty() => {
            format!("a list of {}", form(items))
        }
        (["array"], _) => "a list".to_owned(),
        (types, _) => types.join(", "),
    }
}

/// The arguments in one short line for the list of tools: `sheet, range, values`, an argument
/// that may be left out with a `?`.
pub fn signature(schema: &Value) -> String {
    let required = required(schema);
    let known = schema.get("properties").and_then(Value::as_object);
    let others = known.into_iter().flatten().map(|(key, _)| key.as_str());
    let others = others.filter(|key| !required.contains(key) && !QUIET.contains(key));
    let mut words: Vec<String> = required.iter().map(|key| (*key).to_owned()).collect();
    words.extend(others.map(|key| format!("{key}?")));
    words.join(", ")
}

/// The whole description for the model, without what would only confuse it.
pub fn told(schema: &Value) -> String {
    let mut schema = schema.clone();
    if let Some(known) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for quiet in QUIET {
            known.remove(quiet);
        }
    }
    schema.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `xlsx_set_cells` as ibisOffice 0.8.10 describes it (without the document's handle).
    fn set_cells() -> Value {
        json!({
            "type": "object",
            "properties": {
                "sheet": { "type": "string", "description": "The sheet's name." },
                "range": { "type": "string" },
                "values": { "oneOf": [
                    { "type": "array", "items": { "type": "array" } },
                    { "type": ["string", "number", "boolean", "null"] }
                ]},
                "expected_revision": { "type": "string" }
            },
            "required": ["sheet", "range", "values"],
            "additionalProperties": false
        })
    }

    #[test]
    fn the_four_tries_of_the_device_are_told_apart() {
        let told = |args: Value| mistakes(&set_cells(), &args).join("; ");
        assert_eq!(
            told(json!({ "cells": [{ "col": 4, "row": 5, "value": 42 }] })),
            "\"sheet\" is missing; \"range\" is missing; \"values\" is missing; \
             there is no argument \"cells\""
        );
        assert_eq!(
            told(json!({ "range": "D5", "values": [[42]] })),
            "\"sheet\" is missing"
        );
        assert_eq!(
            told(json!({ "range": "D5", "sheet": "Sheet1", "value": 42 })),
            "\"values\" is missing; there is no argument \"value\""
        );
        // the last one has the right form (the sheet has another name, which is asked elsewhere)
        let right = json!({ "range": "D5", "sheet": "Sheet1", "values": [[42]] });
        assert_eq!(told(right), "");
        for values in [
            json!(42),
            json!("=A1+1"),
            json!(null),
            json!([[1, "a"], [null, true]]),
        ] {
            assert_eq!(
                told(json!({ "sheet": "S", "range": "A1", "values": values })),
                ""
            );
        }
        assert_eq!(
            told(json!({ "sheet": "S", "range": "A1", "values": [1, 2] })),
            "\"values\" must be a list of a list or string, number, boolean, null"
        );
    }

    #[test]
    fn types_words_and_nested_arguments() {
        let schema = json!({
            "type": "object",
            "properties": {
                "at": { "type": "object",
                    "properties": {
                        "paragraph": { "type": "integer" }, "offset": { "type": "integer" }
                    },
                    "required": ["paragraph", "offset"], "additionalProperties": false },
                "position": { "type": "string", "enum": ["before", "after"] },
                "bold": { "type": "boolean" },
                "rows": { "type": "array", "items": { "type": "integer" } }
            },
            "required": ["at"],
            "additionalProperties": false
        });
        let told = |args: Value| mistakes(&schema, &args).join("; ");
        assert_eq!(
            told(json!({ "at": { "paragraph": 2.0, "offset": 0 }, "bold": null })),
            ""
        );
        assert_eq!(
            told(json!({ "at": { "paragraph": "2" } })),
            "\"at.offset\" is missing; \"at.paragraph\" must be integer"
        );
        assert_eq!(
            told(
                json!({ "at": { "paragraph": 1, "offset": 1 }, "position": "under",
                "rows": [1, "x"] })
            ),
            "\"position\" must be one of \"before\", \"after\"; \"rows[1]\" must be integer"
        );
        assert_eq!(told(json!([])), "args must be object");
        // `null` stands for an argument left out, never for one that is needed
        assert_eq!(told(json!({ "at": null })), "\"at\" must be object");
    }

    #[test]
    fn what_the_checker_does_not_know_is_let_through() {
        for schema in [
            json!({}),
            json!(true),
            json!({ "allOf": [] }),
            json!({ "type": "date" }),
        ] {
            assert!(mistakes(&schema, &json!({ "a": 1 })).is_empty(), "{schema}");
        }
        let open = json!({ "type": "object", "properties": {} });
        assert!(mistakes(&open, &json!({ "a": 1 })).is_empty());
        let many: serde_json::Map<String, Value> =
            (0..20).map(|i| (format!("a{i}"), json!(1))).collect();
        assert_eq!(mistakes(&set_cells(), &Value::Object(many)).len(), MOST);
    }

    #[test]
    fn the_model_reads_the_arguments_in_a_line_or_whole() {
        assert_eq!(signature(&set_cells()), "sheet, range, values");
        let find = json!({ "properties": { "query": {}, "limit": {}, "author": {} },
            "required": ["query"] });
        assert_eq!(signature(&find), "query, limit?");
        assert_eq!(signature(&json!({})), "");
        let whole = told(&set_cells());
        assert!(whole.contains("The sheet's name.") && !whole.contains("expected_revision"));
    }
}
