//! Text content of quick-xml events. Since quick-xml 0.38 the reader hands entity and character
//! references (`&amp;`, `&#228;`) out as their own `Event::GeneralRef`, no longer inside
//! `Event::Text`; both together give the text of an element.

use quick_xml::events::{BytesRef, BytesText};

/// The text of a text event (the encoding decoded, line ends as XML 1.0 wants them).
pub(crate) fn text(t: &BytesText) -> String {
    t.xml10_content()
        .map(|c| c.into_owned())
        .unwrap_or_default()
}

/// The character a reference stands for: a character reference or one of the five entities XML
/// predefines. An unknown entity (a DTD of the document is not read) gives no text.
pub(crate) fn reference(r: &BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    r.decode()
        .ok()
        .and_then(|name| quick_xml::escape::resolve_predefined_entity(&name))
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    #[test]
    fn references_between_text_give_the_whole_text() {
        let mut r = Reader::from_str("<t>a &amp; b &#228;&#x00FC; &lt;c&gt; &unknown;</t>");
        let mut s = String::new();
        loop {
            match r.read_event().unwrap() {
                Event::Text(t) => s.push_str(&super::text(&t)),
                Event::GeneralRef(g) => s.push_str(&super::reference(&g)),
                Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(s, "a & b äü <c> ");
    }
}
