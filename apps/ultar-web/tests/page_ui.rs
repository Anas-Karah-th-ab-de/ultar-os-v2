//! What a page asks (OFFEN-PLAN 2.10b) in the browser's own window over the test engine: a
//! page's `alert`/`confirm`/`prompt` and the question before leaving as the browser's dialog,
//! a `<select>` list, the file of a file field through the picker (copied into the engine's own
//! folder), and the page's context menu. Clicked through the real window.

mod common;

use common::*;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::page_ui::Shown;
use ultar_web::app::FileSource;
use ultar_web::engine::page_ui::{
    DialogKind, EditCommand, PageAnswer, PageAsk, PageContext, PageOption,
};
use ultar_web::engine::test_engine::Recorded;
use ultar_web::engine::{EngineEvent, RequestId};

fn asked(
    b: &mut ultar_web::app::Browser<ultar_web::engine::test_engine::TestEngine>,
    request: u32,
    ask: PageAsk,
) {
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine_mut().report(EngineEvent::PageAsk {
        tab,
        request: RequestId(request),
        ask,
    });
    b.pump(None).unwrap();
}

fn answers(
    b: &ultar_web::app::Browser<ultar_web::engine::test_engine::TestEngine>,
) -> Vec<(u32, PageAnswer)> {
    b.engine()
        .recorded()
        .iter()
        .filter_map(|r| match r {
            Recorded::PageAnswer(id, a) => Some((id.0, a.clone())),
            _ => None,
        })
        .collect()
}

fn dialog(kind: DialogKind, message: &str, default: &str) -> PageAsk {
    PageAsk::Dialog {
        kind,
        message: message.into(),
        default: default.into(),
    }
}

#[test]
fn a_pages_dialogs_are_the_browsers_own_and_answered() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    // confirm: OK
    asked(
        &mut b,
        1,
        dialog(DialogKind::Confirm, "Delete the note?", ""),
    );
    let Some(Shown::Dialog { ok, cancel, .. }) = b.page_question().cloned() else {
        panic!("no dialog");
    };
    assert!(cancel.is_some());
    click(&mut b, ok);
    // a second question waits for the first one: alert, then prompt
    asked(&mut b, 2, dialog(DialogKind::Alert, "Saved.", ""));
    asked(&mut b, 3, dialog(DialogKind::Prompt, "Your name?", "Anas"));
    let Some(Shown::Dialog { ok, cancel, .. }) = b.page_question().cloned() else {
        panic!("no alert");
    };
    assert!(cancel.is_none(), "an alert has only OK");
    click(&mut b, ok);
    let Some(Shown::Dialog { ok, field, .. }) = b.page_question().cloned() else {
        panic!("no prompt");
    };
    let field = field.expect("the prompt's field");
    assert_eq!(
        b.ui().text(field).unwrap(),
        "Anas",
        "the page's preset text"
    );
    b.ui_mut().set_text(field, "Mohamad").unwrap();
    click(&mut b, ok);
    // before leaving: Stay
    asked(
        &mut b,
        4,
        dialog(DialogKind::BeforeUnload, "Unsaved input", ""),
    );
    let Some(Shown::Dialog { cancel, .. }) = b.page_question().cloned() else {
        panic!("no question before leaving");
    };
    click(&mut b, cancel.unwrap());
    assert!(b.page_question().is_none());
    let yes = |text: &str| PageAnswer::Dialog {
        ok: true,
        text: text.into(),
    };
    let no = PageAnswer::Dialog {
        ok: false,
        text: String::new(),
    };
    assert_eq!(
        answers(&b),
        [(1, yes("")), (2, yes("")), (3, yes("Mohamad")), (4, no)]
    );
}

#[test]
fn a_select_list_offers_only_what_can_be_chosen() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    let option = |label: &str, enabled: bool, group: bool| PageOption {
        label: label.into(),
        enabled,
        selected: false,
        group,
    };
    let ask = PageAsk::Choose {
        options: vec![
            option("Fruit", false, true),
            option("Apple", true, false),
            option("Pear", false, false),
            option("Plum", true, false),
        ],
        x: 10.0,
        y: 10.0,
    };
    asked(&mut b, 7, ask);
    let Some(Shown::Choose { options, dialog }) = b.page_question().cloned() else {
        panic!("no list");
    };
    // the heading and the disabled option cannot be chosen
    assert_eq!(options.iter().map(|(_, i)| *i).collect::<Vec<_>>(), [1, 3]);
    click(&mut b, options[1].0);
    // closed without a choice (Esc): none
    asked(
        &mut b,
        8,
        PageAsk::Choose {
            options: vec![option("A", true, false)],
            x: 0.0,
            y: 0.0,
        },
    );
    let Some(Shown::Choose { dialog: d2, .. }) = b.page_question().cloned() else {
        panic!("no second list");
    };
    assert_ne!(d2, dialog);
    b.handle_actions(&[Action {
        node: d2,
        kind: ActionKind::Closed,
    }])
    .unwrap();
    assert_eq!(
        answers(&b),
        [
            (7, PageAnswer::Choose(Some(3))),
            (8, PageAnswer::Choose(None))
        ]
    );
}

/// The picker of a test: answers with one file.
struct OneFile(Option<(String, Vec<u8>)>, bool);

impl FileSource for OneFile {
    fn ask(&mut self) -> bool {
        self.1 = true;
        true
    }
    fn take(&mut self) -> Option<Option<(String, Vec<u8>)>> {
        self.1.then(|| self.0.take())
    }
}

#[test]
fn a_file_field_gets_the_picked_file_as_a_copy_in_the_engines_folder() {
    let (b, paths) = browser_with_profile("upload", Default::default());
    let mut b = b.with_files(Box::new(OneFile(
        Some(("../../Bericht.pdf".into(), b"%PDF-1.7".to_vec())),
        false,
    )));
    open(&mut b, "ultar.example");
    asked(
        &mut b,
        9,
        PageAsk::Files {
            multiple: false,
            accept: vec![".pdf".into()],
        },
    );
    b.pump(None).unwrap();
    let copy = paths.profile.join("engine/uploads/Bericht.pdf");
    assert_eq!(
        answers(&b),
        [(
            9,
            PageAnswer::Files(vec![copy.to_string_lossy().into_owned()])
        )]
    );
    assert_eq!(std::fs::read(&copy).unwrap(), b"%PDF-1.7");
    // without a picker: cancelled at once
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    asked(
        &mut b,
        10,
        PageAsk::Files {
            multiple: true,
            accept: Vec::new(),
        },
    );
    assert_eq!(answers(&b), [(10, PageAnswer::Files(Vec::new()))]);
}

#[test]
fn the_context_menu_opens_links_and_edits_the_page() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    let tab = b.state().tabs.active().unwrap().engine;
    let context = |link: Option<&str>, editable: bool| {
        EngineEvent::PageContext(PageContext {
            tab,
            x: 20,
            y: 20,
            link: link.map(str::to_owned),
            image: None,
            editable,
            selection: false,
        })
    };
    b.engine_mut()
        .report(context(Some("https://ultar.example/next"), false));
    b.pump(None).unwrap();
    let page = b.chrome().page.unwrap();
    assert_eq!(b.ui().menu_owner(), Some(page), "the browser's own menu");
    // "Open link in new tab"
    b.handle_actions(&[Action {
        node: page,
        kind: ActionKind::MenuChosen(3001),
    }])
    .unwrap();
    assert_eq!(b.state().tabs.len(), 2);
    assert_eq!(
        b.state().tabs.active().unwrap().url,
        "https://ultar.example/next"
    );
    // in a text field: Paste
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine_mut().report(EngineEvent::PageContext(PageContext {
        tab,
        x: 5,
        y: 5,
        link: None,
        image: None,
        editable: true,
        selection: false,
    }));
    b.pump(None).unwrap();
    b.handle_actions(&[Action {
        node: b.chrome().page.unwrap(),
        kind: ActionKind::MenuChosen(3012),
    }])
    .unwrap();
    assert!(b
        .engine()
        .recorded()
        .contains(&Recorded::Edit(tab, EditCommand::Paste)));
}

#[test]
fn a_question_of_a_closed_tab_is_answered_no() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    asked(&mut b, 11, dialog(DialogKind::Confirm, "?", ""));
    b.new_tab(false).unwrap();
    b.close_tab(0).unwrap();
    assert!(b.page_question().is_none());
    let no = PageAnswer::Dialog {
        ok: false,
        text: String::new(),
    };
    assert_eq!(answers(&b), [(11, no)]);
}
