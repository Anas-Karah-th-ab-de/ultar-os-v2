//! What a tab shows for an answer: the page read from it, a player for a sound or video
//! file, plain text as it is, or the page that says why nothing came.

use super::html::{self, Block, Document, Kind};
use super::{fetch, Done, ReaderEngine};
use ultar_i18n::Arg;

impl ReaderEngine {
    /// The page that came (or the page that says why none came): address, text, secure?
    pub(super) fn document(&self, done: Done) -> (String, Document, bool) {
        match done.result {
            Ok(f) => {
                let secure = f.url.starts_with("https://");
                let doc = if fetch::is_media(&f.mime) {
                    let kind = if f.mime.starts_with("video/") {
                        html::MediaKind::Video
                    } else {
                        html::MediaKind::Audio
                    };
                    Document {
                        title: String::new(),
                        blocks: vec![Block::media(kind, &f.url, "")],
                    }
                } else if f.mime == "text/plain" {
                    Document {
                        title: String::new(),
                        blocks: vec![Block {
                            kind: Kind::Pre,
                            text: f.text,
                            links: Vec::new(),
                        }],
                    }
                } else {
                    html::read(&f.text, &f.url)
                };
                (f.url, doc, secure)
            }
            Err(e) => {
                let doc = self.error_page(&done.url, &e);
                (done.url, doc, false)
            }
        }
    }

    fn error_page(&self, url: &str, e: &fetch::FetchError) -> Document {
        let reason = match e {
            fetch::FetchError::Unreachable(why) => self
                .tr
                .t_args("web.reader.unreachable", &[("reason", Arg::Str(why))]),
            fetch::FetchError::Status(code) => self
                .tr
                .t_args("web.reader.status", &[("code", Arg::Int(i64::from(*code)))]),
            fetch::FetchError::NotText(mime) => self
                .tr
                .t_args("web.reader.not_text", &[("type", Arg::Str(mime))]),
            fetch::FetchError::TooLarge => self.tr.t("web.reader.too_large").into_owned(),
            fetch::FetchError::Blocked(_) => self.tr.t("web.reader.blocked").into_owned(),
        };
        let para = |text: String| Block {
            kind: Kind::Para,
            text,
            links: Vec::new(),
        };
        Document {
            title: self.tr.t("web.reader.failed").into_owned(),
            blocks: vec![
                Block {
                    kind: Kind::Heading(2),
                    text: self.tr.t("web.reader.failed").into_owned(),
                    links: Vec::new(),
                },
                para(url.to_owned()),
                para(reason),
            ],
        }
    }
}
