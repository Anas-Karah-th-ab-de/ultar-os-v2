//! Talking to a model: the rules it gets, and reading what it answers. The model never
//! acts itself – it names a tool of the list, the helper decides whether and how to use it.

use crate::tools::{find, Call, Limits, TOOLS};
use std::collections::BTreeMap;
use ultar_bus::messages::llm::Trouble;

/// Longest answer of the model in tokens.
pub const MAX_TOKENS: u32 = 256;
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
         (Arabic when unsure). You can only act through these tools:\n",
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
         {\"say\":\"text\"} to answer the person. After a tool you are told its result; \
         then tell the person with {\"say\":\"text\"}. \
         To do or change something on this device, use the tool that changes it right away; \
         reading the state first does not do it. \
         Never state anything about this device (battery, storage, network, sound, apps, \
         notifications) from memory: use the tool that reads it. \
         Never work out a number yourself: use calculate and say its result. \
         Never invent a tool. If you cannot help, say so. \
         A question how to use this system or about a problem with it: use help with the \
         person's words, answer from the section it returns and name that section; what it \
         marks as planned is not available yet. \
         Keep what you say short: at most three sentences of plain text, no lists, no Markdown, \
         no emoji.\n",
    );
    text.push_str(&crate::offer::told(limits));
    text.push_str(EXAMPLES);
    if workshop {
        text.push_str(WORKSHOP_RULES);
    }
    text.push_str(crate::untrusted::RULES);
    text
}

/// Examples of the answer form, in English and Arabic (data, not text shown to anyone).
const EXAMPLES: &str = include_str!("prompt_examples.txt");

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

/// What the model's answer means; `None` when it kept to no form.
pub fn read(answer: &str) -> Option<Move> {
    // a model that thinks aloud all the same: what it thought is no answer, and a tool named
    // there is not used
    let answer = answer.rsplit("</think>").next()?;
    if answer.contains("<think>") {
        return None;
    }
    let start = answer.find('{')?;
    let end = answer.rfind('}')?;
    let object: Object = serde_json::from_str(answer.get(start..=end)?).ok()?;
    let text = |key: &str| {
        object
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|t| !t.trim().is_empty())
    };
    if let Some(tool) = text("tool") {
        // arguments in "args", or (a common slip) beside the tool name
        let args = match object.get("args") {
            Some(serde_json::Value::Object(inner)) => args_of(inner.iter()),
            _ => args_of(
                object
                    .iter()
                    .filter(|(k, _)| !matches!(k.as_str(), "tool" | "args" | "say")),
            ),
        };
        return Some(Move::Use(Call {
            tool: tool.to_owned(),
            args,
            tainted: false,
        }));
    }
    if let Some(say) = text("say") {
        return Some(Move::Say(say.to_owned()));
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
