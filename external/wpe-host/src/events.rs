//! What the WebKit layer reports (`ultar_hal_wpe::Event`: plain numbers and texts) as what the
//! host acts on.

use crate::engine::Happened;
use ultar_hal_wpe::{kind, Event};
use ultar_web::engine::TabId;

/// What an event of the layer means; `None` for a kind this host does not know.
pub fn happened(e: Event) -> Option<Happened> {
    let tab = TabId(e.tab);
    Some(match e.kind {
        kind::SOCKET => Happened::Socket,
        kind::NAVIGATED => Happened::Navigated {
            tab,
            url: e.text,
            can_back: e.a != 0,
            can_forward: e.b != 0,
        },
        kind::TITLE => Happened::Title { tab, title: e.text },
        kind::PROGRESS => Happened::Progress {
            tab,
            loading: e.a != 0,
            progress: e.value as f32,
        },
        kind::SECURITY => Happened::Security {
            tab,
            secure: e.a != 0,
        },
        kind::FRAME => Happened::Frame { tab },
        kind::PERMISSION => Happened::Permission {
            tab,
            request: e.id,
            // a right this host has no number for is no right (the host refuses it)
            kind: u8::try_from(e.a).unwrap_or(0),
            host: e.text,
        },
        kind::DOWNLOAD_ASKED => Happened::DownloadAsked {
            id: e.id,
            url: e.text,
            name: e.text2,
        },
        kind::DOWNLOAD_PROGRESS => Happened::DownloadProgress {
            id: e.id,
            received: e.n0,
            total: e.n1,
        },
        kind::DOWNLOAD_FINISHED => Happened::DownloadFinished {
            id: e.id,
            ok: e.a != 0,
        },
        kind::NEW_TAB => Happened::NewTab {
            opener: tab,
            url: e.text,
        },
        kind::CRASHED => Happened::Crashed { tab },
        kind::TEXT_FIELD => Happened::TextField {
            tab,
            field: (e.a != 0).then(|| field_kind(e.b)),
        },
        _ => return None,
    })
}

/// The kind of a text field as the browser takes it; one this host has no code for is plain
/// text.
fn field_kind(kind: u32) -> u8 {
    u8::try_from(kind)
        .ok()
        .filter(|kind| *kind < ultar_web::engine::TEXT_FIELD_KINDS)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u32) -> Event {
        Event {
            kind,
            tab: 3,
            id: 9,
            ..Event::default()
        }
    }

    #[test]
    fn the_fields_of_an_event_are_read_by_its_kind() {
        let tab = TabId(3);
        let mut e = event(kind::NAVIGATED);
        (e.text, e.a, e.b) = ("https://ultar.example/".into(), 1, 0);
        let url = "https://ultar.example/".to_string();
        let navigated = Happened::Navigated {
            tab,
            url,
            can_back: true,
            can_forward: false,
        };
        assert_eq!(happened(e), Some(navigated));
        let mut e = event(kind::DOWNLOAD_ASKED);
        (e.text, e.text2) = ("https://ultar.example/f".into(), "f.pdf".into());
        let asked = Happened::DownloadAsked {
            id: 9,
            url: "https://ultar.example/f".into(),
            name: "f.pdf".into(),
        };
        assert_eq!(happened(e), Some(asked));
        let mut e = event(kind::DOWNLOAD_PROGRESS);
        (e.n0, e.n1) = (5, 50);
        let progress = Happened::DownloadProgress {
            id: 9,
            received: 5,
            total: 50,
        };
        assert_eq!(happened(e), Some(progress));
        assert_eq!(happened(event(kind::SOCKET)), Some(Happened::Socket));
        assert_eq!(happened(event(kind::FRAME)), Some(Happened::Frame { tab }));
        assert_eq!(
            happened(event(kind::CRASHED)),
            Some(Happened::Crashed { tab })
        );
    }

    #[test]
    fn a_text_field_of_the_page_has_a_kind_the_browser_knows() {
        let tab = TabId(3);
        let mut e = event(kind::TEXT_FIELD);
        (e.a, e.b) = (1, 8);
        let field = Some(8);
        assert_eq!(happened(e), Some(Happened::TextField { tab, field }));
        // a kind without a code is plain text; without the keyboard the kind does not count
        let mut e = event(kind::TEXT_FIELD);
        (e.a, e.b) = (1, 70_000);
        let field = Some(0);
        assert_eq!(happened(e), Some(Happened::TextField { tab, field }));
        let mut e = event(kind::TEXT_FIELD);
        (e.a, e.b) = (0, 8);
        let field = None;
        assert_eq!(happened(e), Some(Happened::TextField { tab, field }));
    }

    #[test]
    fn what_this_host_does_not_know_is_no_event_and_no_right() {
        assert_eq!(happened(event(0)), None);
        assert_eq!(happened(event(14)), None, "a kind of a newer layer");
        let mut e = event(kind::PERMISSION);
        (e.a, e.text) = (70_000, "ultar.example".into());
        let asked = Happened::Permission {
            tab: TabId(3),
            request: 9,
            kind: 0,
            host: "ultar.example".into(),
        };
        assert_eq!(happened(e), Some(asked), "kind 0 is refused by the host");
    }
}
