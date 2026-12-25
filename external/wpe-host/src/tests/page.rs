//! What a page asks (OFFEN-PLAN 2.10b) through the host, against the browser's own engine end:
//! the question reaches the browser, its answer reaches WebKit (the stand-in), a question of a
//! tab the browser closed is answered "no" by the host, editing commands go to known tabs only.

use super::Bench;
use crate::engine::Happened;
use ultar_web::engine::certificate::BadCertificate;
use ultar_web::engine::page_ui::{
    DialogKind, EditCommand, FormFault, FormKind, PageAnswer, PageAsk, PageContext, PageOption,
};
use ultar_web::engine::{EngineEvent, RequestId, TabId, WebEngine};

fn dialog(tab: TabId, request: u32) -> EngineEvent {
    EngineEvent::PageAsk {
        tab,
        request: RequestId(request),
        ask: PageAsk::Dialog {
            kind: DialogKind::Confirm,
            message: "Delete it?".into(),
            default: String::new(),
        },
    }
}

#[test]
fn a_page_question_goes_to_the_browser_and_its_answer_to_webkit() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    assert!(b.happens(Happened::Page(dialog(tab, 4))).is_empty());
    assert_eq!(b.seen(), [dialog(tab, 4)]);
    let ok = PageAnswer::Dialog {
        ok: true,
        text: String::new(),
    };
    b.browser.answer_page(RequestId(4), ok.clone()).unwrap();
    assert_eq!(b.turn(), [format!("page 4 {ok:?}")]);
    // a list of a <select>
    let ask = PageAsk::Choose {
        options: vec![
            PageOption {
                label: "Apple".into(),
                enabled: true,
                selected: true,
                group: false,
            },
            PageOption {
                label: "Pear".into(),
                enabled: true,
                selected: false,
                group: false,
            },
        ],
        x: 10.0,
        y: 20.0,
    };
    let list = EngineEvent::PageAsk {
        tab,
        request: RequestId(5),
        ask,
    };
    assert!(b.happens(Happened::Page(list.clone())).is_empty());
    assert_eq!(b.seen(), [list]);
    b.browser
        .answer_page(RequestId(5), PageAnswer::Choose(Some(1)))
        .unwrap();
    assert_eq!(b.turn(), ["page 5 Choose(Some(1))"]);
    // a file field: the browser hands a path
    let files = PageAnswer::Files(vec!["/data/profile/engine/uploads/a.pdf".into()]);
    b.browser.answer_page(RequestId(6), files.clone()).unwrap();
    assert_eq!(b.turn(), [format!("page 6 {files:?}")]);
    // the context menu and an editing command
    let c = EngineEvent::PageContext(PageContext {
        tab,
        x: 5,
        y: 6,
        link: Some("https://ultar.example/".into()),
        image: None,
        editable: false,
        selection: true,
    });
    assert!(b.happens(Happened::Page(c.clone())).is_empty());
    assert_eq!(b.seen(), [c]);
    b.browser.edit(tab, EditCommand::Copy).unwrap();
    assert_eq!(b.turn(), ["edit 1 Copy"]);
}

/// OFFEN-PLAN 2.10b: a text of another program reaches the field as a whole, with its lines; a
/// tab the host does not know gets none.
#[test]
fn a_pasted_text_goes_to_webkit_as_a_whole() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    assert!(b.browser.insert_text(tab, "Zeile 1\nسطر").unwrap());
    assert_eq!(b.turn(), ["insert 1 \"Zeile 1\\nسطر\""]);
    b.send_raw(&ultar_web::ipc::Command::Insert(TabId(9), "x".into()));
    assert!(b.turn().is_empty());
    // the host of a release before (no greeting of this version) is not sent what it cannot read:
    // the browser types the text instead
    let (_old, browser_end) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut browser = ultar_web::engine::remote::RemoteEngine::with_socket(browser_end.into());
    let tab = browser.create_tab(false).unwrap();
    assert!(!browser.insert_text(tab, "x").unwrap());
}

#[test]
fn a_question_of_a_closed_tab_is_answered_no_by_the_host() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    b.browser.close_tab(tab).unwrap();
    b.turn();
    let no = PageAnswer::Dialog {
        ok: false,
        text: String::new(),
    };
    assert_eq!(
        b.happens(Happened::Page(dialog(tab, 7))),
        [format!("page 7 {no:?}")]
    );
    let files = EngineEvent::PageAsk {
        tab: TabId(9),
        request: RequestId(8),
        ask: PageAsk::Files {
            multiple: false,
            accept: Vec::new(),
        },
    };
    assert_eq!(b.happens(Happened::Page(files)), ["page 8 Files([])"]);
    assert!(b.seen().is_empty(), "nothing reached the browser");
    // an editing command for a tab the host does not know is dropped
    b.send_raw(&ultar_web::ipc::Command::Edit(TabId(9), EditCommand::Paste));
    assert!(b.turn().is_empty());
}

#[test]
fn a_picture_is_downloaded_for_a_known_tab_only() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let url = "https://ultar.example/bild.png";
    assert!(b.browser.download(tab, url).unwrap());
    assert_eq!(b.turn(), [format!("download 1 {url}")]);
    b.send_raw(&ultar_web::ipc::Command::Download(TabId(9), url.into()));
    assert!(b.turn().is_empty(), "a tab the host does not know");
}

#[test]
fn what_a_page_copied_goes_to_the_browser() {
    let mut b = Bench::new(None);
    b.shown_tab();
    let copied = EngineEvent::Copied {
        text: "kopiert".into(),
    };
    assert!(b.happens(Happened::Page(copied.clone())).is_empty());
    assert_eq!(b.seen(), [copied]);
}

/// OFFEN-PLAN 2.25 and 2.26: the browser's window speaks in place of WebKit.
#[test]
fn a_certificate_that_is_not_taken_and_a_form_that_is_not_sent_go_to_the_browser() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let of = |tab| {
        let certificate = BadCertificate {
            faults: 0b1000,
            from: 1,
            until: 2,
        };
        let refused = EngineEvent::BadCertificate {
            tab,
            url: "https://ultar.example/".into(),
            certificate,
        };
        let fault = FormFault {
            kind: FormKind::Short,
            detail: "8".into(),
        };
        [refused, EngineEvent::FormFault { tab, fault }]
    };
    for event in of(tab) {
        assert!(b.happens(Happened::Page(event.clone())).is_empty());
        assert_eq!(b.seen(), [event]);
    }
    // of a tab the browser closed meanwhile: nothing
    for event in of(TabId(99)) {
        assert!(b.happens(Happened::Page(event)).is_empty());
        assert!(b.seen().is_empty());
    }
}
