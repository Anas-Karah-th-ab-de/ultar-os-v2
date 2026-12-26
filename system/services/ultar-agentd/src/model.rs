//! Talking to a model: the rules it gets, and reading what it answers. The model never
//! acts itself – it names a tool of the list, the helper decides whether and how to use it.

use crate::tools::{find, Call, Limits, TOOLS};
use std::collections::BTreeMap;
use ultar_bus::messages::llm::Trouble;

/// Longest answer of the model in tokens.
pub const MAX_TOKENS: u32 = 1024;
/// Longest answer in the workshop: a whole source file is one answer.
pub const WORKSHOP_TOKENS: u32 = 4096;

/// Something that lets a model answer.
pub trait Thinker {
    /// The model's answer to `prompt` under `system`; `None` when no model answered.
    fn think(&self, system: &str, prompt: &str) -> Option<String>;

    /// The same with room for a long answer ([`WORKSHOP_TOKENS`]): a source file in the workshop.
    fn think_long(&self, system: &str, prompt: &str) -> Option<String> {
        self.think(system, prompt)
    }

    /// The same, and `show` gets what the model wrote so far, from its start, each time more of it
    /// is there (OFFEN-PLAN 5.1b) – where the model tells it; elsewhere `show` is never called.
    fn think_shown(
        &self,
        system: &str,
        prompt: &str,
        long: bool,
        _show: &mut dyn FnMut(&str),
    ) -> Option<String> {
        if long {
            self.think_long(system, prompt)
        } else {
            self.think(system, prompt)
        }
    }

    /// Why the last answer did not come, as far as it is known (5.1e): the person reads a
    /// sentence for it.
    fn trouble(&self) -> Trouble {
        Trouble::Other
    }
}

/// What a model decided.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Move {
    /// Use a tool.
    Use(Call),
    /// Say this to the person and stop.
    Say(String),
    /// The steps it means to take ([`crate::planner`]); nothing is done yet.
    Plan(Vec<String>),
}

/// The rules for the model: who it is, the tools the person left open, and the one form its answers have.
pub fn system_prompt(limits: &Limits) -> String {
    prompt_for(limits, false)
}

/// The rules for the model in the workshop: its tools and how it works there.
pub fn workshop_prompt(limits: &Limits) -> String {
    prompt_for(limits, true)
}

fn prompt_for(limits: &Limits, workshop: bool) -> String {
    let mut text = String::from(
        "You are the helper of this device. You answer in the language the person wrote in \
         (Arabic when unsure): in German with du, never Sie, in Arabic to one person. \
         You can only act through these tools:\n",
    );
    let open = |t: &&crate::tools::Tool| {
        let there = !limits.missing.contains(&t.name);
        there && limits.closes(t).is_none() && crate::tools::listed(t, workshop)
    };
    for tool in TOOLS.iter().filter(open) {
        text.push_str(&format!(
            "- {}({}): {}\n",
            tool.name,
            tool.args.join(", "),
            tool.about
        ));
    }
    text.push_str(
        "Answer with exactly one JSON object and nothing else: \
         {\"tool\":\"name\",\"args\":{\"key\":\"value\"}} to use a tool, or \
         {\"say\":\"text\"} to answer the person. A task of several steps may start with \
         {\"plan\":[\"step\",\"step\"]}, one step for each thing asked for; then take them one by one. After a tool you are told its result; \
         then tell the person with {\"say\":\"text\"}. \
         To do or change something on this device, use the tool that changes it right away; \
         reading the state first does not do it. What the person clearly asked for you do at \
         once: never ask them in words whether you should, the system itself asks them where \
         their yes is needed. Ask back only when something is missing that you cannot look up, \
         or when the request can mean two things. \
         Never state anything about this device (battery, storage, network, sound, apps, \
         notifications) from memory: use the tool that reads it. \
         You install, update and remove no app of the Store: offer to open its page there, where \
         the person does it. \
         Never work out a number yourself: use calculate and say its result. \
         Never invent a tool. When a tool fails, read why, correct the arguments or use another \
         tool; when only a part can be done, do that part and name exactly what stands in the way \
         and the next step. Never answer only that you cannot help. What the person did not \
         confirm or has closed stays so: do not reach it another way. \
         A question how to use this system or about a problem with it: use help with the \
         person's words, answer from the section it returns and name that section; what it \
         marks as planned is not available yet. \
         After you did or read something on this device, tell it in at most three sentences. A \
         question of knowledge - science, programming, security, mathematics, any field - you \
         answer yourself and thoroughly: the reasons, how it works, concrete details or an \
         example, the limits, and what you are not sure of; explaining a subject is not doing it. \
         Plain text, no Markdown, no emoji.\n",
    );
    text.push_str(&crate::offer::told(limits));
    text.push_str(&examples(|name| find(name).is_some_and(|t| open(&t))));
    if workshop {
        text.push_str(WORKSHOP_RULES);
    }
    text.push_str(crate::untrusted::RULES);
    text
}

/// Examples of the answer form (data, not text shown to anyone), one a line: the tool it is about
/// (none: an answer without one) and what the person says with what the model writes.
const EXAMPLES: &str = include_str!("prompt_examples.txt");

/// The examples without those about a tool the person has closed or this device does not have.
fn examples(open: impl Fn(&str) -> bool) -> String {
    let lines = EXAMPLES.lines().filter_map(|l| l.split_once('\t'));
    let told: Vec<&str> = lines
        .filter(|(tool, _)| tool.is_empty() || open(tool))
        .map(|(_, example)| example)
        .collect();
    format!("Examples: {}\n", told.join(" ; "))
}

/// How the model works in the workshop (WERKSTATT-PLAN §4: the judge is a program).
const WORKSHOP_RULES: &str =
    "Workshop: first try the templates (app_templates, app_start, app_change); \
program in Rust (code_start) only for logic no part has. Work in small steps: keep every rule of \
the app in src/lib.rs with #[test] tests, run code_test after each change, fix what it reports \
(file:line), then code_build; build_package and install_package only when both pass. \
A rebuild of a Windows program: win_inspect, rebuild_start, then rebuild the screens with \
app_change and the logic with code_*, write what you learn with rebuild_note, and prove each \
function with rebuild_compare. Never copy code, pictures or long texts of the original. \
Use code_write for a new or short file and code_edit for a change in a long one.\n";

fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

type Object = serde_json::Map<String, serde_json::Value>;

fn args_of<'a>(
    pairs: impl Iterator<Item = (&'a String, &'a serde_json::Value)>,
) -> BTreeMap<String, String> {
    pairs.map(|(k, v)| (k.clone(), plain(v))).collect()
}

/// The short forms small models fall into, read only where they are unambiguous: the single
/// key is the name of a tool of the list, its value the arguments (`{"mute":{"on":true}}`) or
/// the one argument that tool has (`{"set_volume":70}`).
fn short_form(object: &Object) -> Option<Call> {
    let (name, value) = object.iter().next().filter(|_| object.len() == 1)?;
    let tool = find(name)?;
    let args = match value {
        serde_json::Value::Object(inner) => args_of(inner.iter()),
        serde_json::Value::Null => BTreeMap::new(),
        one if tool.args.len() == 1 => BTreeMap::from([(tool.args[0].to_owned(), plain(one))]),
        _ => return None,
    };
    Some(Call {
        tool: name.clone(),
        args,
        tainted: false,
    })
}

/// Everything between `"say":"` and the end of the object as one text, quotation marks inside
/// taken as they stand. Only words are read this way.
fn unquoted(answer: &str) -> Option<String> {
    let from = answer.find("\"say\"")? + 5;
    let rest = answer[from..].trim_start().strip_prefix(':')?.trim_start();
    let words = rest.strip_prefix('"')?;
    let words = words[..words.rfind('}')?].trim_end().strip_suffix('"')?;
    let mut fixed = String::with_capacity(words.len());
    let mut escaped = false;
    for c in words.chars() {
        if c == '"' && !escaped {
            fixed.push('\\');
        }
        escaped = c == '\\' && !escaped;
        fixed.push(c);
    }
    serde_json::from_str(&format!("\"{fixed}\"")).ok()
}

/// Shortest cut-off answer that is worth reading, in characters.
const CUT_OFF: usize = 400;

/// The words of a long `{"say":"…` that ended with the room for the answer ([`MAX_TOKENS`]): what
/// is there up to the last whole sentence, marked as cut. Only words – a tool call that is not
/// complete is never guessed.
fn cut_off(answer: &str) -> Option<String> {
    let rest = answer.strip_prefix('{')?.trim_start();
    let rest = rest.strip_prefix("\"say\"")?.trim_start();
    let words = rest.strip_prefix(':')?.trim_start().strip_prefix('"')?;
    // the text must reach the end: a quotation mark inside means a broken object, not a cut one
    let mut escaped = false;
    let mut whole = words.len();
    for (i, c) in words.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => {
                escaped = true;
                whole = i;
            }
            '"' => return None,
            _ => whole = i + c.len_utf8(),
        }
    }
    let text: String = serde_json::from_str(&format!("\"{}\"", &words[..whole])).ok()?;
    if text.chars().count() < CUT_OFF {
        return None;
    }
    let end = text
        .rfind(['.', '!', '?', '؟', '\n'])
        .filter(|&i| i * 2 > text.len())
        .map_or(text.len(), |i| {
            i + text[i..].chars().next().map_or(0, char::len_utf8)
        });
    Some(format!("{} …", text[..end].trim_end()))
}

/// What the model's answer means; `None` when it kept to no form.
pub fn read(answer: &str) -> Option<Move> {
    let mut read = form_of(answer)?;
    if let Move::Use(call) = &mut read {
        crate::place::settle(call);
    }
    Some(read)
}

/// `{"tool":"name","args":{…}}`; `None`: "say" without words.
fn named_tool(object: &Object, tool: &str) -> Option<Move> {
    // arguments in "args", or (a common slip) beside the tool name
    let args = match object.get("args") {
        Some(serde_json::Value::Object(inner)) => args_of(inner.iter()),
        _ => args_of(
            object
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "tool" | "args" | "say")),
        ),
    };
    if tool == "say" {
        // no tool has this name, its words are meant (Ministral 3 3B, 25.12.2026)
        let mut words = args.into_values().filter(|w| !w.trim().is_empty());
        return words.next().map(Move::Say);
    }
    Some(Move::Use(Call {
        tool: tool.to_owned(),
        args,
        tainted: false,
    }))
}

fn form_of(answer: &str) -> Option<Move> {
    // a model that thinks aloud all the same: what it thought is no answer, and a tool named
    // there is not used
    let answer = answer.rsplit("</think>").next()?;
    if answer.contains("<think>") {
        return None;
    }
    let start = answer.find('{')?;
    let whole = answer
        .rfind('}')
        .and_then(|end| serde_json::from_str::<Object>(answer.get(start..=end)?).ok());
    let Some(object) = whole else {
        return cut_off(&answer[start..]).map(Move::Say);
    };
    let text = |key: &str| {
        object
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|t| !t.trim().is_empty())
    };
    if let Some(tool) = text("tool") {
        return named_tool(&object, tool);
    }
    if let Some(say) = text("say") {
        // a quotation mark the model did not escape ends the text early, and the rest of it
        // became other keys (real model, Arabic, 23.12.2026): read the words as one text
        let known = |k: &String| ["say", "plan", "tool", "args"].contains(&k.as_str());
        if let Some(all) = (!object.keys().all(known))
            .then(|| unquoted(answer))
            .flatten()
        {
            return Some(Move::Say(all));
        }
        return Some(Move::Say(say.to_owned()));
    }
    if let Some(serde_json::Value::Array(steps)) = object.get("plan") {
        let steps: Vec<String> = steps.iter().map(plain).collect();
        return (!steps.is_empty()).then_some(Move::Plan(steps));
    }
    short_form(&object).map(Move::Use)
}

/// What an answer that is still being written says to the person so far: the text of
/// `{"say":"…` up to where it goes. `None`: it says nothing (yet) – it names a tool, it thinks
/// aloud, or the form is not to be seen yet. Only for showing; what counts is [`read`].
pub fn said_so_far(answer: &str) -> Option<String> {
    let answer = answer.rsplit("</think>").next()?;
    if answer.contains("<think>") {
        return None;
    }
    let rest = answer[answer.find('{')? + 1..].trim_start();
    let rest = rest.strip_prefix("\"say\"")?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start().strip_prefix('"')?;
    // up to the closing quote, or as far as whole characters and escapes go
    let mut end = 0;
    let mut escape = 0;
    for (at, c) in rest.char_indices() {
        match (escape, c) {
            (0, '"') => break,
            (0, '\\') => escape = 1,
            (0, _) => end = at + c.len_utf8(),
            (1, 'u') => escape = 5,
            (1 | 2, _) => {
                escape = 0;
                end = at + c.len_utf8();
            }
            _ => escape -= 1,
        }
    }
    let read = |text: &str| serde_json::from_str::<String>(&format!("\"{text}\"")).ok();
    // (a surrogate pair of which only the first half is there is left out)
    let said = read(&rest[..end]).or_else(|| read(rest[..end].rsplit_once("\\u")?.0))?;
    (!said.trim().is_empty()).then_some(said)
}

/// The sentence that tells the person why the model did not answer (5.1e).
pub(crate) fn trouble_key(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Missing => "agent.model.missing",
        Trouble::Damaged => "agent.model.damaged",
        Trouble::Memory => "agent.model.memory",
        Trouble::Resting => "agent.model.resting",
        Trouble::TooLong => "agent.model.too_long",
        Trouble::Slow => "agent.model.slow",
        Trouble::Gone => "agent.model.gone",
        Trouble::Limit => "agent.model.limit",
        // still loading after a start, busy, or not known more closely
        Trouble::Other | Trouble::Stopped => "agent.model_silent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_told_every_tool_and_the_form_of_its_answers() {
        let open = Limits {
            see_screen: true,
            ..Limits::default()
        };
        let (rules, workshop) = (system_prompt(&open), workshop_prompt(&open));
        for tool in TOOLS {
            // the workshop's tools are told once it is open, the others before
            let told = if crate::tools::WORKSHOP.contains(&tool.name) {
                &workshop
            } else {
                &rules
            };
            assert!(told.contains(tool.name), "{}", tool.name);
        }
        assert!(rules.contains("{\"say\":\"text\"}"));
        // Seeing the screen is not told to the model until the person allowed it.
        assert!(!system_prompt(&Limits::default()).contains("see_screen"));
    }

    #[test]
    fn a_tool_named_say_is_meant_as_words() {
        let said = read(r#"{"tool": "say", "args": {"text": "12 times 12 is 144."}}"#);
        assert_eq!(said, Some(Move::Say("12 times 12 is 144.".into())));
        assert_eq!(read(r#"{"tool": "say", "args": {}}"#), None);
    }

    #[test]
    fn answers_are_read_even_with_talk_around_them() {
        let used = read("Sure!\n{\"tool\":\"set_volume\",\"args\":{\"percent\":40}}\n").unwrap();
        assert_eq!(
            used,
            Move::Use(Call::new("set_volume", &[("percent", "40")]))
        );
        let on = read("{\"tool\":\"wifi\",\"args\":{\"on\":true}}").unwrap();
        assert_eq!(on, Move::Use(Call::new("wifi", &[("on", "true")])));
        assert_eq!(read("{\"say\":\"done\"}"), Some(Move::Say("done".into())));
    }

    /// 5.1b: whatever is there of an answer, the person sees a beginning of what it says – never
    /// half an escape, never a tool's arguments.
    #[test]
    fn the_words_so_far_are_read_from_an_unfinished_answer() {
        let say = "Zeile\n„مرحبا“ \"x\" \\ 🙂 Ende";
        let whole = serde_json::json!({ "say": say }).to_string();
        let escaped = "{ \"say\" : \"a\\u0041\\ud83d\\ude42b\"}";
        for (answer, says) in [(whole.as_str(), say), (escaped, "aA🙂b")] {
            let mut last = String::new();
            for (at, _) in answer.char_indices() {
                let now = said_so_far(&answer[..at]).unwrap_or_default();
                assert!(says.starts_with(&now), "{now:?} of {answer:?}");
                assert!(now.len() >= last.len(), "{now:?} after {last:?}");
                last = now;
            }
            assert_eq!(said_so_far(answer).as_deref(), Some(says));
        }
        for none in [
            "",
            "{\"sa",
            "{\"say\":",
            "{\"say\":\" ",
            "{\"tool\":\"doc_insert\",\"args\":{\"say\":\"x",
            "<think>{\"say\":\"no\"",
        ] {
            assert_eq!(said_so_far(none), None, "{none}");
        }
    }

    /// Thinking aloud before the answer (a model whose thinking cannot be switched off): only
    /// what stands after it counts, never a tool it merely thought about.
    #[test]
    fn what_a_model_thinks_aloud_is_no_answer() {
        let thought = "<think>maybe {\"tool\":\"power_off\"}</think>\n{\"say\":\"hi\"}";
        assert_eq!(read(thought), Some(Move::Say("hi".into())));
        // the opening line was part of the prompt: only the end is in the answer
        let half = "maybe {\"tool\":\"power_off\"}</think>{\"say\":\"hi\"}";
        assert_eq!(read(half), Some(Move::Say("hi".into())));
        // cut off while it still thought
        assert_eq!(read("<think>maybe {\"tool\":\"power_off\"}"), None);
    }

    #[test]
    fn the_short_forms_of_small_models_are_read_where_they_are_unambiguous() {
        let volume = Move::Use(Call::new("set_volume", &[("percent", "70")]));
        assert_eq!(read("{\"set_volume\":70}"), Some(volume.clone()));
        assert_eq!(
            read("{\"set_volume\":{\"percent\":70}}"),
            Some(volume.clone())
        );
        assert_eq!(
            read("{\"tool\":\"set_volume\",\"percent\":70}"),
            Some(volume)
        );
        assert_eq!(
            read("{\"battery\":null}"),
            Some(Move::Use(Call::new("battery", &[])))
        );
        // not a tool of the list, or two arguments in one value: not guessed
        assert_eq!(read("{\"format_disk\":true}"), None);
        assert_eq!(read("{\"setting_set\":\"dark\"}"), None);
    }

    #[test]
    fn a_long_answer_that_was_cut_off_is_told_as_far_as_it_goes() {
        let long = r#"Ein Satz über \"TCP\".\n"#.repeat(30);
        let cut = format!(r#"{{"say": "{long}Und noch ein hal"#);
        let Some(Move::Say(text)) = read(&cut) else {
            panic!("not read")
        };
        assert!(text.contains("Satz über \"TCP\".") && text.ends_with(" …"));
        assert!(!text.contains("hal"));
        // in the middle of an escape
        assert!(read(&format!(r#"{{"say":"{long}x\"#)).is_some());
        // short: asked for again; a tool call or a broken object: never guessed
        assert_eq!(read(r#"{"say":"Die Aufgabe "#), None);
        let tool = format!(r#"{{"tool":"remember","args":{{"text":"{long}"#);
        assert_eq!(read(&tool), None);
        assert_eq!(read(&format!(r#"{{"say":"{long}" oops"#)), None);
    }

    #[test]
    fn a_quotation_mark_in_the_words_does_not_swallow_the_rest() {
        let answer =
            r#"{"say":"TCP is a protocol ",", which connects first.\nUDP does not: \"fast\"."}"#;
        let want = "TCP is a protocol \",\", which connects first.\nUDP does not: \"fast\".";
        // as the model wrote it the object is broken or has odd keys; both are read as words
        let odd = r#"{"say":"TCP is a protocol ",", which":"connects."}"#;
        assert_eq!(
            read(odd),
            Some(Move::Say(
                r#"TCP is a protocol ",", which":"connects."#.into()
            ))
        );
        assert_eq!(unquoted(answer).as_deref(), Some(want));
        // a tool beside it is still a tool, and a plain answer is untouched
        assert_eq!(
            read(r#"{"say":"x","tool":"battery","args":{}}"#),
            Some(Move::Use(Call::new("battery", &[])))
        );
        assert_eq!(read(r#"{"say":"a"}"#), Some(Move::Say("a".into())));
    }

    #[test]
    fn what_keeps_to_no_form_is_not_guessed() {
        for bad in [
            "",
            "ok",
            "{\"say\":\"  \"}",
            "{\"tool\":\"\"}",
            "{broken",
            "}{",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
