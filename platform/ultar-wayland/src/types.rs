//! Which types of data travel between the app and other apps, on the clipboard and with a drag.
//!
//! Apps name the same thing differently: plain text has four names on Linux and one at the
//! compositor. The compositor carries at most [`MAX_MIMES`] types of an offer, so the ones other
//! apps read come first. What has no `/` in its name is a target of the old X11 world (`TARGETS`,
//! `TIMESTAMP`, `SAVE_TARGETS`) and means nothing outside the app.

use ultar_surface::proto::{CLIP_TEXT_MIME, MAX_MIME, MAX_MIMES};

/// The names of plain text (the first is the compositor's).
pub const TEXT: [&str; 4] = [CLIP_TEXT_MIME, "text/plain", "UTF8_STRING", "STRING"];

/// What other apps read most, before anything else an app offers.
const KNOWN: [&str; 7] = [
    "text/uri-list",
    "text/html",
    "image/png",
    "image/jpeg",
    "image/svg+xml",
    "text/rtf",
    "application/rtf",
];

/// Whether an app means plain text with `mime`.
pub fn is_text(mime: &str) -> bool {
    TEXT.contains(&mime)
}

/// The compositor's name for a type of an app.
pub fn native(mime: &str) -> &str {
    if is_text(mime) {
        CLIP_TEXT_MIME
    } else {
        mime
    }
}

/// What others are offered of an app's `types`: text under one name, then what others read
/// most, then the rest in the app's order.
pub fn for_others(types: &[String]) -> Vec<String> {
    let text = types.iter().any(|t| is_text(t)).then_some(CLIP_TEXT_MIME);
    let known = KNOWN.into_iter().filter(|k| types.iter().any(|t| t == k));
    let passes = |t: &&str| t.contains('/') && t.len() <= MAX_MIME && !is_text(t);
    let rest = types.iter().map(String::as_str).filter(passes);
    let mut out: Vec<String> = Vec::new();
    for t in text.into_iter().chain(known).chain(rest) {
        if out.len() < MAX_MIMES && !out.iter().any(|o| o == t) {
            out.push(t.to_owned());
        }
    }
    out
}

/// What the app is offered for the compositor's `mimes`: text under every name it may ask for.
pub fn for_app(mimes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for m in mimes {
        if m == CLIP_TEXT_MIME {
            out.extend(TEXT.map(str::to_owned));
        } else {
            out.push(m.clone());
        }
    }
    out
}

/// The name under which an app that offers `types` gives the compositor's `mime`.
pub fn of_app(types: &[String], mime: &str) -> Option<String> {
    let has = |name: &str| types.iter().find(|t| *t == name).cloned();
    if mime == CLIP_TEXT_MIME {
        TEXT.into_iter().find_map(has)
    } else {
        has(mime)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(types: &[&str]) -> Vec<String> {
        types.iter().map(|t| (*t).to_owned()).collect()
    }

    #[test]
    fn text_has_one_name_outside_and_four_inside() {
        let app = list(&["TARGETS", "STRING", "UTF8_STRING", "text/html"]);
        assert_eq!(for_others(&app), list(&[CLIP_TEXT_MIME, "text/html"]));
        let mimes = list(&[CLIP_TEXT_MIME, "image/png"]);
        let offered = for_app(&mimes);
        assert_eq!(offered.len(), 5);
        assert!(TEXT.iter().all(|t| offered.contains(&(*t).to_owned())));
        assert_eq!(of_app(&app, CLIP_TEXT_MIME).as_deref(), Some("UTF8_STRING"));
        assert_eq!(of_app(&app, "text/html").as_deref(), Some("text/html"));
        assert_eq!(of_app(&app, "image/png"), None);
        assert_eq!((native("STRING"), native("a/b")), (CLIP_TEXT_MIME, "a/b"));
    }

    #[test]
    fn what_others_read_survives_a_long_list() {
        // an office suite offers its own formats first and pictures last
        let mut app: Vec<String> = (0..20).map(|n| format!("application/x-own-{n}")).collect();
        app.extend(list(&["image/png", "text/plain", "text/html"]));
        let out = for_others(&app);
        assert_eq!(out.len(), MAX_MIMES);
        assert_eq!(out[..3], list(&[CLIP_TEXT_MIME, "text/html", "image/png"]));
        assert_eq!(out[3], "application/x-own-0");
        let long = "x/".to_owned() + &"y".repeat(MAX_MIME);
        assert!(for_others(&[long]).is_empty());
        assert!(for_others(&list(&["TIMESTAMP"])).is_empty());
    }
}
