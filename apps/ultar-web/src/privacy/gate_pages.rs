//! What the gate says when it refuses a page: a short page in the person's language instead of
//! an empty answer (OFFEN-PLAN 2.10b). An address typed or clicked in the browser's own window
//! is refused before it is loaded (`Browser::load`); a link of a page, or a site that sends the
//! browser on to the home network, ends here – and WebKit shows the body of any answer. Until
//! 25.12.2026 it had none: a white page without a word.

use super::Refusal;
use ultar_i18n::{Direction, Translator};

/// The pages of the gate (empty: it answers with the status alone).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    local: String,
    unreachable: String,
}

impl Pages {
    /// The pages in the language of `tr`.
    pub fn new(tr: &Translator) -> Pages {
        Pages {
            local: page(tr, "web.refused.local"),
            unreachable: page(tr, "web.refused.unreachable"),
        }
    }

    /// The pages of a gate that leads to one address in the home network ([`super::home`]).
    pub fn of_home(tr: &Translator) -> Pages {
        Pages {
            local: page(tr, "web.refused.outside"),
            ..Pages::new(tr)
        }
    }

    /// What is said for `refusal`.
    pub(super) fn of(&self, refusal: &Refusal) -> &str {
        match refusal {
            Refusal::Forbidden => &self.local,
            Refusal::Unreachable => &self.unreachable,
            Refusal::BadRequest | Refusal::TooLarge => "",
        }
    }
}

/// A page that says that nothing was opened, and why (the texts are the catalog's own: no
/// address of a site stands in it).
fn page(tr: &Translator, why: &str) -> String {
    let lang = tr.lang();
    let dir = match lang.direction() {
        Direction::Rtl => "rtl",
        Direction::Ltr => "ltr",
    };
    let (title, why) = (tr.t("web.reader.failed"), tr.t(why));
    format!(
        "<!doctype html><html lang=\"{}\" dir=\"{dir}\"><head><meta charset=\"utf-8\">\
         <title>{title}</title><style>:root{{color-scheme:light dark}}\
         body{{max-width:36em;margin:15vh auto;padding:0 1.5em;font:1.1em/1.5 sans-serif}}\
         </style></head><body><h1>{title}</h1><p>{why}</p></body></html>",
        lang.code()
    )
}
