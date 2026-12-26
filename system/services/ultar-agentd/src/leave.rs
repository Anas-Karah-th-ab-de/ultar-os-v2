//! A helper that asks in words whether it should do what the person just asked for has done
//! nothing, and would have them agree twice. "Add this sentence to the letter" was answered with
//! "I have found the file. Shall I add the sentence?" (G1, 26.12.2026): the descriptions of the
//! tools said that the person confirms a change first, and the model took that for its own task.
//! Where a yes is needed the system asks for it itself, in its dialog, with the exact content.

use crate::{help, manual};

/// What the model is told then, once: its second answer stands.
pub const DO_IT: &str = "The person already asked for exactly this. Do not ask them whether you \
should: do it now, with its tool where it takes one. Where their yes is needed the system asks \
them itself, in its own dialog. Ask back only for what is missing and you cannot look up, or when \
the request can mean two things.";

/// How such a question begins, how one begins that wants nothing but a yes, how a request that is
/// put as a question begins, what makes a question a choice, and what offers to tell more, in the
/// three languages of the system (data to recognise, never shown): one a line, behind `ask`,
/// `sure`, `polite`, `or` or `more`.
const WORDS: &str = include_str!("leave.txt");

/// Longest question looked at, in characters.
const LONG: usize = 300;

/// The phrases of [`WORDS`] of one `kind`, folded.
fn phrases(kind: &'static str) -> impl Iterator<Item = String> {
    let lines = WORDS.lines().filter_map(|l| l.split_once('\t'));
    lines
        .filter(move |(of, _)| *of == kind)
        .map(|(_, phrase)| manual::fold(phrase))
}

/// Whether `answer` only asks for leave to do what `request` already asks for. An offer of
/// something else is none ("Your storage is full. Shall I open the settings?"), nor is one to tell
/// more, a question for what is missing ("What name should I give it?") or for one of two ("this
/// one or that one?") – and who asks how something is done has not asked for it to be done.
pub fn asked_for(request: &str, answer: &str) -> bool {
    let wish = manual::fold(request);
    let polite = phrases("polite").any(|p| wish.trim_start().starts_with(&p));
    if help::is_question(request) && !polite {
        return false;
    }
    let wanted = manual::words(request);
    let answer = manual::fold(answer);
    // ("Are you sure that …?" asks for nothing but a yes, however it goes on)
    let sure = questions(&answer, "sure");
    let sure = sure.into_iter().any(|q| known(q, &wanted).0 > 0);
    sure || (questions(&answer, "ask").into_iter()).any(|q| about(q, &wanted))
}

/// What follows the phrases of `kind` that begin a question in `answer`, up to its mark.
fn questions<'a>(answer: &'a str, kind: &'static str) -> Vec<&'a str> {
    let mut found = Vec::new();
    for begins in phrases(kind) {
        for (at, _) in answer.match_indices(&begins) {
            // (the question starts with these words: not "what name should I give it")
            let before = answer[..at].trim_end().chars().next_back();
            let starts = before.is_none_or(|c| !c.is_alphanumeric());
            let rest = &answer[at + begins.len()..];
            let end = rest.find(['?', '؟']).filter(|end| starts && *end <= LONG);
            found.extend(end.map(|end| &rest[..end]));
        }
    }
    found
}

/// How many words of `question` are among those `wanted`, and how many it has.
fn known(question: &str, wanted: &[String]) -> (usize, usize) {
    let words = manual::words(question);
    let same = |w: &&String| wanted.iter().any(|x| manual::same_word(x, w));
    (words.iter().filter(same).count(), words.len())
}

/// Whether a question is about nothing but what was `wanted`: at least half of its words are, and
/// it neither leaves a choice nor offers more.
fn about(question: &str, wanted: &[String]) -> bool {
    let padded = format!(" {question} ");
    let has = |kind| phrases(kind).any(|word| padded.contains(&format!(" {word} ")));
    let (known, all) = known(question, wanted);
    let own = has("or") || has("more");
    !own && known > 0 && 2 * known >= all
}

#[cfg(test)]
#[path = "leave_tests.rs"]
mod tests;
