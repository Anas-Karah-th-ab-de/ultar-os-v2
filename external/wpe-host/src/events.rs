//! What the WebKit layer reports (`ultar_hal_wpe::Event`: plain numbers and texts) as what the
//! host acts on.

use crate::engine::Happened;
use ultar_hal_wpe::{kind, Event};
use ultar_web::engine::certificate::BadCertificate;
use ultar_web::engine::page_ui::{
    cut, DialogKind, FormFault, FormKind, PageAsk, PageContext, PageOption, MAX_DIALOG_TEXT,
    MAX_FORM_TEXT, MAX_OPTIONS, MAX_OPTION_LABEL,
};
use ultar_web::engine::{EngineEvent, Filter, RequestId, TabId};
use ultar_web::ipc::MAX_STRING;

/// What an event of the layer means; `None` for a kind this host does not know.
pub fn happened(e: Event) -> Option<Happened> {
    let tab = TabId(e.tab);
    Some(match e.kind {
        kind::SOCKET => Happened::Socket,
        kind::FILTER => Happened::Filter(filter(e.a)),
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
        kind::DIALOG | kind::OPTIONS | kind::FILES | kind::CONTEXT => Happened::Page(page(e)?),
        kind::COPIED => Happened::Page(EngineEvent::Copied {
            text: cut(&e.text, ultar_web::engine::page_ui::MAX_COPIED),
        }),
        kind::CERTIFICATE | kind::FORM => Happened::Page(refused(e)),
        _ => return None,
    })
}

/// A page that was not loaded because of its certificate, or a form that was not sent.
fn refused(e: Event) -> EngineEvent {
    let tab = TabId(e.tab);
    let code = u8::try_from(e.a).ok();
    if e.kind == kind::FORM {
        // (what this host has no code for does not fit all the same)
        let kind = code.and_then(FormKind::from_code);
        let fault = FormFault {
            kind: kind.unwrap_or(FormKind::Value),
            detail: cut(&e.text, MAX_FORM_TEXT),
        };
        return EngineEvent::FormFault { tab, fault };
    }
    let moment = |seconds: u64| i64::try_from(seconds).unwrap_or(0);
    EngineEvent::BadCertificate {
        tab,
        url: cut(&e.text, MAX_STRING),
        certificate: BadCertificate {
            faults: code.unwrap_or(0),
            from: moment(e.n0),
            until: moment(e.n1),
        },
    }
}

/// The state of the content filter as the layer numbers it; one this host does not know promises
/// nothing.
pub fn filter(state: u32) -> Filter {
    let code = u8::try_from(state).ok();
    code.and_then(Filter::from_code).unwrap_or_default()
}

/// What a page asks (OFFEN-PLAN 2.10b) as the browser's event; `None` for a dialog kind this
/// host does not know (the layer gives such a dialog no answer: WebKit closes it as cancelled).
fn page(e: Event) -> Option<EngineEvent> {
    let (tab, request) = (TabId(e.tab), RequestId(e.id));
    let lines = |text: &str| -> Vec<String> {
        text.split('\n')
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let ask = match e.kind {
        kind::DIALOG => PageAsk::Dialog {
            kind: DialogKind::from_code(u8::try_from(e.a).ok()?)?,
            message: cut(&e.text, MAX_DIALOG_TEXT),
            default: cut(&e.text2, MAX_DIALOG_TEXT),
        },
        kind::OPTIONS => PageAsk::Choose {
            options: e.text.split('\n').take(MAX_OPTIONS).map(option).collect(),
            x: e.n0.min(u64::from(u32::MAX)) as f32,
            y: e.n1.min(u64::from(u32::MAX)) as f32,
        },
        kind::FILES => PageAsk::Files {
            multiple: e.a != 0,
            accept: lines(&e.text),
        },
        _ => {
            let some = |s: String| (!s.is_empty()).then(|| cut(&s, MAX_STRING));
            return Some(EngineEvent::PageContext(PageContext {
                tab,
                x: u32::try_from(e.n0).unwrap_or(u32::MAX),
                y: u32::try_from(e.n1).unwrap_or(u32::MAX),
                editable: e.a & 1 != 0,
                selection: e.a & 2 != 0,
                link: some(e.text),
                image: some(e.text2),
            }));
        }
    };
    Some(EngineEvent::PageAsk { tab, request, ask })
}

/// One option line of the layer: a digit of flags and the label.
fn option(line: &str) -> PageOption {
    let mut chars = line.chars();
    let flags = chars.next().and_then(|c| c.to_digit(8)).unwrap_or(0);
    PageOption {
        label: cut(chars.as_str(), MAX_OPTION_LABEL),
        enabled: flags & 1 != 0,
        selected: flags & 2 != 0,
        group: flags & 4 != 0,
    }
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
    fn a_state_of_the_filter_this_host_does_not_know_promises_nothing() {
        for (a, state) in [
            (0, Filter::Missing),
            (1, Filter::Preparing),
            (2, Filter::Active),
            (3, Filter::Missing),
            (258, Filter::Missing),
        ] {
            let mut e = event(kind::FILTER);
            e.a = a;
            assert_eq!(happened(e), Some(Happened::Filter(state)), "{a}");
        }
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
        assert_eq!(happened(event(22)), None, "a kind of a newer layer");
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

    /// OFFEN-PLAN 2.10b: the page's dialogs, `<select>` lists, file fields and context menu are
    /// read from the layer's plain fields; a dialog kind without a code is no question.
    #[test]
    fn what_a_page_asks_is_read_by_its_kind() {
        let tab = TabId(3);
        let request = RequestId(9);
        let mut e = event(kind::DIALOG);
        (e.a, e.text, e.text2) = (2, "Your name?".into(), "Anas".into());
        let ask = PageAsk::Dialog {
            kind: DialogKind::Prompt,
            message: "Your name?".into(),
            default: "Anas".into(),
        };
        let want = EngineEvent::PageAsk { tab, request, ask };
        assert_eq!(happened(e), Some(Happened::Page(want)));
        let mut e = event(kind::DIALOG);
        e.a = 9;
        assert_eq!(happened(e), None, "a dialog without a code");
        let mut e = event(kind::OPTIONS);
        (e.n0, e.n1, e.text) = (40, 80, "4Fruit\n3Apple\n1Pear\n0Plum".into());
        let Some(Happened::Page(EngineEvent::PageAsk {
            ask: PageAsk::Choose { options, x, y },
            ..
        })) = happened(e)
        else {
            panic!("no list");
        };
        assert_eq!((x, y), (40.0, 80.0));
        let flags: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.enabled, o.selected, o.group))
            .collect();
        assert_eq!(
            flags,
            [
                ("Fruit", false, false, true),
                ("Apple", true, true, false),
                ("Pear", true, false, false),
                ("Plum", false, false, false)
            ]
        );
    }

    #[test]
    fn a_file_field_and_the_context_menu_are_read_by_their_kind() {
        let tab = TabId(3);
        let request = RequestId(9);
        let mut e = event(kind::FILES);
        (e.a, e.text) = (1, "image/png\nimage/jpeg".into());
        let ask = PageAsk::Files {
            multiple: true,
            accept: vec!["image/png".into(), "image/jpeg".into()],
        };
        assert_eq!(
            happened(e),
            Some(Happened::Page(EngineEvent::PageAsk { tab, request, ask }))
        );
        let mut e = event(kind::CONTEXT);
        (e.a, e.n0, e.n1, e.text) = (1, 10, 20, "https://ultar.example/a".into());
        let c = PageContext {
            tab,
            x: 10,
            y: 20,
            link: Some("https://ultar.example/a".into()),
            image: None,
            editable: true,
            selection: false,
        };
        assert_eq!(
            happened(e),
            Some(Happened::Page(EngineEvent::PageContext(c)))
        );
    }

    #[test]
    fn a_certificate_and_a_form_are_read_by_their_kind() {
        let tab = TabId(3);
        let mut e = event(kind::CERTIFICATE);
        (e.a, e.n0, e.n1, e.text) = (9, 1_600_000_000, 1_700_000_000, "https://a.example/".into());
        let mut expired = EngineEvent::BadCertificate {
            tab,
            url: "https://a.example/".into(),
            certificate: BadCertificate {
                faults: 9,
                from: 1_600_000_000,
                until: 1_700_000_000,
            },
        };
        let told = happened(e.clone());
        assert_eq!(told, Some(Happened::Page(expired.clone())));
        // what no calendar holds, and a flag nobody knows yet, are left out
        (e.a, e.n1) = (256, u64::MAX);
        if let EngineEvent::BadCertificate { certificate, .. } = &mut expired {
            (certificate.faults, certificate.until) = (0, 0);
        }
        assert_eq!(happened(e), Some(Happened::Page(expired)));

        let form = |a: u32, text: &str| {
            let mut e = event(kind::FORM);
            (e.a, e.text) = (a, text.into());
            match happened(e) {
                Some(Happened::Page(EngineEvent::FormFault { fault, .. })) => fault,
                other => panic!("{other:?}"),
            }
        };
        let short = form(9, "8");
        assert_eq!((short.kind, short.detail.as_str()), (FormKind::Short, "8"));
        assert_eq!(form(1, "").kind, FormKind::Empty);
        assert_eq!(form(99, "").kind, FormKind::Value);
        assert!(form(15, &"ع".repeat(2000)).detail.len() <= MAX_FORM_TEXT);
    }

    #[test]
    fn what_a_page_copied_is_read_and_bounded() {
        use ultar_web::engine::page_ui::MAX_COPIED;
        let mut e = event(kind::COPIED);
        e.text = "ก".repeat(MAX_COPIED);
        let Some(Happened::Page(EngineEvent::Copied { text })) = happened(e) else {
            panic!("no copied text");
        };
        assert!(text.len() <= MAX_COPIED && text.chars().all(|c| c == 'ก'));
    }
}
