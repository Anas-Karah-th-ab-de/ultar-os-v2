//! Where an answer comes from (OFFEN-PLAN 5.3c). A passage of a document or a page of the
//! internet reaches the model with a number; the answer then ends with the sources its words
//! name, or – when they name none – with everything that was looked at. The list is made from
//! the addresses the services told, never from the model's words: a model can invent a number,
//! not a source.

use crate::tools::Call;
use ultar_bus::messages::doc_actions;

/// Most sources listed, and longest name of one (characters).
const MOST: usize = 6;
const NAME: usize = 80;

/// The sources of one request.
#[derive(Default, Debug)]
pub struct Sources {
    /// Numbered from 1 in this order.
    list: Vec<String>,
}

/// `%XX` in the last part of `address`, as the person knows the name.
pub(crate) fn file_name(address: &str) -> String {
    let name = address.rsplit('/').next().unwrap_or(address);
    let mut out = Vec::with_capacity(name.len());
    let mut bytes = name.bytes();
    while let Some(b) = bytes.next() {
        let mut ahead = bytes.clone();
        let digit = |b: Option<u8>| char::from(b?).to_digit(16);
        match (b, digit(ahead.next()), digit(ahead.next())) {
            (b'%', Some(high), Some(low)) => {
                out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                bytes = ahead;
            }
            _ => out.push(b),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A source as the person reads it: `lease.pdf · 3`, `example.org – Title`.
fn shown(address: &str, place: &str) -> String {
    let name = match address.strip_prefix("https://") {
        Some(rest) => format!("{} – {place}", rest.split('/').next().unwrap_or(rest)),
        None if place.is_empty() => file_name(address),
        None => format!("{} · {place}", file_name(address)),
    };
    let name = name.replace(|c: char| c.is_control(), " ");
    name.chars().take(NAME).collect()
}

impl Sources {
    fn number(&mut self, source: String) -> usize {
        let known = self.list.iter().position(|s| *s == source);
        known.unwrap_or_else(|| {
            self.list.push(source);
            self.list.len() - 1
        }) + 1
    }

    /// Notes the sources of a done step; what the model is told, with this request's numbers.
    pub fn take(&mut self, call: &Call, told: String) -> String {
        match call.tool.as_str() {
            "find_documents" | "web_lookup" => {
                let mut out = String::with_capacity(told.len());
                for line in told.split_inclusive('\n') {
                    match doc_actions::sources(line).first() {
                        Some((_, address, place)) => {
                            let n = self.number(shown(address, place));
                            out.push_str(&format!("[{n}] {address} · {place}\n"));
                        }
                        None => out.push_str(line),
                    }
                }
                out
            }
            "file_read" | "file_search" | "office_read" => {
                let part = match call.tool.as_str() {
                    "file_read" => call.arg("part").trim(),
                    _ => "",
                };
                let n = self.number(shown(call.arg("place"), part));
                format!("(source [{n}])\n{told}")
            }
            _ => told,
        }
    }

    /// The catalogue key of the heading and the list for an answer of these `words`; `None`:
    /// nothing was looked at.
    pub fn named_in(&self, words: &str) -> Option<(&'static str, String)> {
        let numbered = |(n, s): (usize, &String)| format!("[{}] {s}", n + 1);
        let all = || self.list.iter().enumerate();
        let named: Vec<String> = all()
            .filter(|(n, _)| words.contains(&format!("[{}]", n + 1)))
            .take(MOST)
            .map(numbered)
            .collect();
        if !named.is_empty() {
            return Some(("agent.sources", named.join("; ")));
        }
        let looked: Vec<String> = all().take(MOST).map(numbered).collect();
        (!looked.is_empty()).then(|| ("agent.looked", looked.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUND: &str = "2 passages:\n[1] files://documents/Vertr%C3%A4ge/miete.pdf · 3\n    \
                         rent 640\n[2] files://documents/b.txt · ¶2\n    [1] files://x/y · 1\n";

    #[test]
    fn an_answer_names_only_sources_that_were_told() {
        let mut s = Sources::default();
        assert_eq!(s.named_in("hello [1]"), None);
        let told = s.take(&Call::new("find_documents", &[]), FOUND.to_owned());
        assert_eq!(told, FOUND, "the first search keeps its numbers");
        let web = "[1] https://example.org/a?b · Gold\n    text\n".to_owned();
        let told = s.take(&Call::new("web_lookup", &[]), web);
        assert!(
            told.starts_with("[3] https://example.org/a?b · Gold\n"),
            "{told}"
        );
        // the same passage again keeps its number
        let again = s.take(&Call::new("find_documents", &[]), FOUND.to_owned());
        assert_eq!(again, FOUND);
        let (key, list) = s
            .named_in("640 euros [1], gold is dear [3], and [9].")
            .unwrap();
        assert_eq!(key, "agent.sources");
        assert_eq!(list, "[1] miete.pdf · 3; [3] example.org – Gold");
        let (key, list) = s.named_in("I do not know.").unwrap();
        assert_eq!(key, "agent.looked");
        assert!(list.contains("b.txt · ¶2"), "{list}");
    }

    #[test]
    fn a_document_read_whole_is_a_source_and_other_tools_are_none() {
        let mut s = Sources::default();
        let read = [("place", "files://documents/a%20b.pdf"), ("part", "2")];
        let told = s.take(&Call::new("file_read", &read), "text".to_owned());
        assert_eq!(told, "(source [1])\ntext");
        assert_eq!(s.named_in("x").unwrap().1, "[1] a b.pdf · 2");
        let battery = s.take(
            &Call::new("battery", &[]),
            "[2] https://a.b/ · x".to_owned(),
        );
        assert_eq!(battery, "[2] https://a.b/ · x");
        assert_eq!(s.list.len(), 1);
    }
}
