//! How every surface shows an answer of the helper alike: the words of a model without the
//! signs of Markdown ([`parts`], [`plain_text`]), and how an earlier request went ([`verdict`]).
//!
//! A model is told to write plain text; it writes `**bold**`, `# headings`, lists and tables all
//! the same (Gerätelauf 24.12.2026). The signs are taken as what they mean where that is
//! certain – a heading stands out, an item gets its dot, the cells of a table stand side by
//! side – and what could be meant as it stands stays: `3 * 4`, `snake_case`, `**` in code.

use super::agent::{Step, StepOutcome};
use crate::message::{Text, TextArg};

/// A part of an answer that stands for itself: lines without an empty one between them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Block {
    /// Its lines.
    pub text: String,
    /// It stands out: a heading, or the head of a table.
    pub strong: bool,
}

/// The dot of a list's item.
const DOT: &str = "• ";
/// What stands between the cells of a table's row.
const CELLS: &str = " · ";
/// Spaces an item of a list in a list is moved in by.
const STEP: usize = 2;

/// What one line is.
enum Line {
    /// Words, as they are shown.
    Words(String),
    /// Words that stand out.
    Strong(String),
    /// Nothing to show: an empty line, a rule, the line under a table's head.
    Gap,
    /// The line under a table's head: the line before it is the head.
    Under,
}

/// `words` in its parts, in order.
pub fn blocks(words: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut open = false;
    let mut code = false;
    for line in words.lines() {
        let fence = line.trim_start().starts_with("```");
        if fence {
            code = !code;
            open = false;
            continue;
        }
        let line = if code {
            Line::Words(line.trim_end().to_owned())
        } else {
            read(line)
        };
        let (text, strong) = match line {
            Line::Words(text) => (text, false),
            Line::Strong(text) => (text, true),
            Line::Gap => {
                open = false;
                continue;
            }
            Line::Under => {
                head(&mut out);
                open = false;
                continue;
            }
        };
        match out.last_mut().filter(|last| open && last.strong == strong) {
            Some(last) => {
                last.text.push('\n');
                last.text.push_str(&text);
            }
            None => out.push(Block { text, strong }),
        }
        open = true;
    }
    for block in &mut out {
        block.text.truncate(block.text.trim_end().len());
    }
    out.retain(|block| !block.text.is_empty());
    out
}

/// The last line so far is the head of a table: it stands out, in a part of its own.
fn head(out: &mut Vec<Block>) {
    let Some(last) = out.last_mut().filter(|last| !last.strong) else {
        return;
    };
    match last.text.rsplit_once('\n') {
        Some((before, line)) => {
            let head = Block {
                text: line.to_owned(),
                strong: true,
            };
            last.text = before.to_owned();
            out.push(head);
        }
        None => last.strong = true,
    }
}

/// `words` as one text without signs: for speech, a notification, a line of a list.
pub fn plain(words: &str) -> String {
    let blocks = blocks(words);
    let lines: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
    lines.join("\n")
}

/// An answer with its words as [`plain`]; every other text stays as it is.
pub fn plain_text(said: &Text) -> Text {
    let mut said = said.clone();
    if words_of(&said).is_some() {
        if let Some(TextArg::Verbatim(words)) = said.args.first_mut() {
            *words = plain(words);
        }
    }
    said
}

/// The words of a model in an answer (`agent.says…`); `None`: it is a sentence of the helper.
pub fn words_of(said: &Text) -> Option<&str> {
    match said.args.first() {
        Some(TextArg::Verbatim(words)) if said.key.starts_with("agent.says") => Some(words),
        _ => None,
    }
}

/// What an answer says beside its words – the warning about a link, the sources: the same text
/// with the words left out. `None`: nothing.
fn beside(said: &Text) -> Option<Text> {
    words_of(said).filter(|_| said.args.len() > 1)?;
    let mut said = said.clone();
    said.args[0] = TextArg::Verbatim(String::new());
    Some(said)
}

/// An answer in the parts a surface shows one below the other: the words of a model in their
/// [`blocks`], then what stands beside them; a sentence of the helper is one part. `say` renders
/// a text in the person's language.
pub fn parts(said: &Text, say: &dyn Fn(&Text) -> String) -> Vec<Block> {
    let part = |text: String| Block {
        text,
        strong: false,
    };
    let Some(words) = words_of(said) else {
        return vec![part(say(said))];
    };
    let mut parts: Vec<Block> = blocks(words)
        .into_iter()
        .map(|block| {
            let words = Text::key("agent.says").with(TextArg::Verbatim(block.text));
            Block {
                text: say(&words),
                strong: block.strong,
            }
        })
        .collect();
    let beside = beside(said).map(|text| say(&text).trim().to_owned());
    parts.extend(beside.filter(|text| !text.is_empty()).map(part));
    parts
}

fn read(line: &str) -> Line {
    let text = line.trim();
    if text.is_empty() || rule(text) {
        return Line::Gap;
    }
    if let Some(row) = text.strip_prefix('|') {
        return table(row);
    }
    let hashes = text.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) {
        let heading = &text[hashes..];
        if heading.starts_with(' ') {
            let heading = heading.trim().trim_end_matches('#').trim_end();
            return Line::Strong(inline(heading));
        }
    }
    let quoted = text.strip_prefix("> ").unwrap_or(text);
    let item = ["- ", "* ", "+ "]
        .iter()
        .find_map(|sign| quoted.strip_prefix(sign));
    if let Some(item) = item {
        let deep = line.len() - line.trim_start().len();
        let deep = " ".repeat(deep.min(8) / STEP * STEP);
        return Line::Words(format!("{deep}{DOT}{}", inline(item.trim_start())));
    }
    let whole = quoted.strip_prefix("**").and_then(|w| w.strip_suffix("**"));
    if let Some(whole) = whole.filter(|w| !w.is_empty() && !w.contains("**")) {
        return Line::Strong(inline(whole));
    }
    Line::Words(inline(quoted))
}

/// `---`, `***` or `___`: a rule across the page.
fn rule(text: &str) -> bool {
    let sign = text.chars().next();
    text.chars().filter(|c| !c.is_whitespace()).count() >= 3
        && matches!(sign, Some('-' | '*' | '_'))
        && text.chars().all(|c| c.is_whitespace() || Some(c) == sign)
}

/// A row of a table, after its first `|`.
fn table(row: &str) -> Line {
    let cells = || row.trim_end_matches('|').split('|').map(str::trim);
    let under = |cell: &str| cell.contains('-') && cell.chars().all(|c| matches!(c, '-' | ':'));
    if cells().all(under) {
        return Line::Under;
    }
    let cells: Vec<String> = cells().filter(|c| !c.is_empty()).map(inline).collect();
    Line::Words(cells.join(CELLS))
}

/// One line without the signs inside it: `**bold**`, `*words*`, `` `code` ``, `[text](address)`.
fn inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let parts: Vec<&str> = text.split('`').collect();
    for (n, part) in parts.iter().enumerate() {
        // what stands between two backticks stays as it is; a single one is no sign
        let code = n % 2 == 1;
        let single = code && n + 1 == parts.len();
        if single {
            out.push('`');
        }
        if code && !single {
            out.push_str(part);
        } else {
            out.push_str(&unlinked(&unmarked(part)));
        }
    }
    out
}

/// Whether a sign at `at` begins (`true`) or ends (`false`) words that stand out: a border of a
/// word is on its other side. `None`: neither, it is meant as it stands.
fn begins(text: &str, at: usize, sign: &str) -> Option<bool> {
    let word = |c: char| c.is_alphanumeric();
    let before = text[..at].chars().next_back();
    let after = text[at + sign.len()..].chars().next();
    let inside = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
    match (before, after) {
        (before, after) if !before.is_some_and(word) && inside(after) => Some(true),
        (before, after) if inside(before) && !after.is_some_and(word) => Some(false),
        _ => None,
    }
}

/// `text` without `**` and `__` around words, and without pairs of `*` and `_` around them.
fn unmarked(text: &str) -> String {
    let mut out = text.to_owned();
    // (the answer may still be written: what begins need not have its end yet)
    let mut from = 0;
    while let Some(at) = out[from..].find("**").map(|i| from + i) {
        if begins(&out, at, "**").is_some() {
            out.replace_range(at..at + 2, "");
            from = at;
        } else {
            from = at + 2;
        }
    }
    for sign in ["*", "_"] {
        let mut from = 0;
        while let Some(at) = out[from..].find(sign).map(|i| from + i) {
            from = at + 1;
            // (`__init__`: a sign beside its like is none of a pair)
            if begins(&out, at, sign) != Some(true) || out[..at].ends_with(sign) {
                continue;
            }
            let Some(end) = out[from..].find(sign).map(|i| from + i) else {
                break;
            };
            // (`2 ** 3`: nothing stands between them)
            let ends = end > from && begins(&out, end, sign) == Some(false);
            if ends && !out[end + 1..].starts_with(sign) {
                out.replace_range(end..=end, "");
                out.replace_range(at..=at, "");
                from = end - 1;
            }
        }
    }
    out
}

/// `[text](address)` as `text (address)`; a link that is its own text only once.
fn unlinked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let link = rest[start + 1..]
            .split_once("](")
            .and_then(|(words, after)| {
                let (address, after) = after.split_once(')')?;
                let plain = !words.contains(['[', ']']) && !address.contains(char::is_whitespace);
                (plain && !address.is_empty()).then_some((words, address, after))
            });
        let Some((words, address, after)) = link else {
            out.push_str(&rest[..=start]);
            rest = &rest[start + 1..];
            continue;
        };
        out.push_str(&rest[..start]);
        if words.is_empty() || words == address {
            out.push_str(address);
        } else {
            out.push_str(&format!("{words} ({address})"));
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// How a request went, for the list of the earlier ones: its answer counts, not a step on the
/// way – a way that failed and was found by another is no failure (Gerätelauf 24.12.2026). The
/// helper's own sentences say it themselves; for the words of a model it is the last step.
/// `None`: it only answered, or the person stopped it.
pub fn verdict(said: Option<&Text>, steps: &[Step]) -> Option<StepOutcome> {
    let key = said.map_or("", |text| text.key.as_str());
    match key {
        "agent.done" => Some(StepOutcome::Done),
        "agent.not_confirmed" => Some(StepOutcome::NotConfirmed),
        "agent.not_allowed" | "agent.act_off" => Some(StepOutcome::NotAllowed),
        "agent.stopped" => None,
        "agent.failed" | "agent.tried" | "agent.too_many_steps" | "agent.audit_down" => {
            Some(StepOutcome::Failed)
        }
        key if key.starts_with("agent.model") || key.ends_with(".unavailable") => {
            Some(StepOutcome::Failed)
        }
        _ => steps.last().map(|step| step.outcome),
    }
}

#[cfg(test)]
#[path = "agent_words_tests.rs"]
mod tests;
