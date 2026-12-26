//! What a page asks (OFFEN-PLAN 2.10b) in the browser's own window over the test engine: a
//! page's `alert`/`confirm`/`prompt` and the question before leaving as the browser's dialog,
//! a `<select>` list, the files of a file field through the picker (copied into the engine's own
//! folder, several one after the other), and the page's context menu (with "Copy link address"
//! and "Save image as"). Clicked through the real window.

mod common;

use common::*;
use std::cell::RefCell;
use std::rc::Rc;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::page_ui::Shown;
use ultar_web::app::{FileAnswer, FileSource, SaveTarget};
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

/// The picker of a test: answers each question with the next of its files (`None`: cancelled),
/// and a question to save with a file whose bytes it keeps.
#[derive(Default)]
struct TestPicker {
    files: Vec<Option<(String, Vec<u8>)>>,
    asked: u32,
    answered: u32,
    saved: Rc<RefCell<Option<Vec<u8>>>>,
    /// The name suggested when the person was asked where to save.
    save_asked: Option<String>,
    /// Nothing can be written into the chosen file.
    full: bool,
}

struct Saved(Rc<RefCell<Option<Vec<u8>>>>, bool);

impl SaveTarget for Saved {
    fn save(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        if self.1 {
            return Err(std::io::ErrorKind::StorageFull.into());
        }
        *self.0.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
}

impl FileSource for TestPicker {
    fn ask(&mut self) -> bool {
        self.asked += 1;
        true
    }
    fn ask_save(&mut self, name: &str) -> bool {
        self.save_asked = Some(name.to_owned());
        true
    }
    fn take(&mut self) -> Option<FileAnswer> {
        if self.save_asked.take().is_some() {
            return Some(FileAnswer::SaveTo(Box::new(Saved(
                self.saved.clone(),
                self.full,
            ))));
        }
        if self.answered == self.asked {
            return None;
        }
        self.answered += 1;
        Some(match self.files.remove(0) {
            Some((name, bytes)) => FileAnswer::Opened(name, bytes),
            None => FileAnswer::Nothing,
        })
    }
}

fn one_file(name: &str, bytes: &[u8]) -> TestPicker {
    TestPicker {
        files: vec![Some((name.into(), bytes.to_vec()))],
        ..Default::default()
    }
}

#[test]
fn a_file_field_gets_the_picked_file_as_a_copy_in_the_engines_folder() {
    let (b, paths) = browser_with_profile("upload", Default::default());
    let mut b = b.with_files(Box::new(one_file("../../Bericht.pdf", b"%PDF-1.7")));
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
    // the window reads the system's clipboard first; what the page copied itself (or a clipboard
    // without text) is the engine's to paste
    let paste = Recorded::Edit(tab, EditCommand::Paste);
    assert!(b.take_paste() && !b.engine().recorded().contains(&paste));
    b.pasted(None).unwrap();
    assert!(b.engine().recorded().contains(&paste));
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

/// A window built anew takes the dialog with it. Before, the page got no answer for good, and no
/// page could ask again.
#[test]
fn a_question_outlives_the_window_it_was_asked_in() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    let said = |ok| PageAnswer::Dialog {
        ok,
        text: String::new(),
    };
    open(&mut b, "ultar.example");
    asked(&mut b, 12, dialog(DialogKind::Confirm, "?", ""));
    // another tab comes to the front: of a page nobody sees the answer is "no"
    shortcut(&mut b, 20, 2);
    assert!(b.page_question().is_none());
    assert_eq!(answers(&b), [(12, said(false))]);
    // the tab beside it goes: the page is still there, and so is its question
    open(&mut b, "zwei.example");
    asked(&mut b, 13, dialog(DialogKind::Confirm, "?", ""));
    b.close_tab(0).unwrap();
    let Some(Shown::Dialog { dialog, ok, .. }) = b.page_question().cloned() else {
        panic!("no question");
    };
    assert!(b.ui().is_dialog_open(dialog));
    click(&mut b, ok);
    assert_eq!(answers(&b), [(12, said(false)), (13, said(true))]);
}

/// Clicks a button of the shown "more files" question: `true` adds, `false` is done.
fn more(b: &mut ultar_web::app::Browser<ultar_web::engine::test_engine::TestEngine>, add: bool) {
    let Some(Shown::More { add: a, done, .. }) = b.page_question().cloned() else {
        panic!("no question for more files: {:?}", b.page_question());
    };
    b.handle_actions(&[Action {
        node: if add { a } else { done },
        kind: ActionKind::Activated,
    }])
    .unwrap();
    b.pump(None).unwrap();
}

#[test]
fn a_field_that_takes_several_files_gets_them_one_after_the_other() {
    let (b, paths) = browser_with_profile("uploads", Default::default());
    let picker = TestPicker {
        files: vec![
            Some(("a.txt".into(), b"1".to_vec())),
            Some(("a.txt".into(), b"2".to_vec())),
            None,
        ],
        ..Default::default()
    };
    let mut b = b.with_files(Box::new(picker));
    open(&mut b, "ultar.example");
    let several = PageAsk::Files {
        multiple: true,
        accept: Vec::new(),
    };
    asked(&mut b, 12, several.clone());
    b.pump(None).unwrap();
    more(&mut b, true);
    // the second file of the same name gets a name of its own
    more(&mut b, false);
    let dir = paths.profile.join("engine/uploads");
    let (first, second) = (dir.join("a.txt"), dir.join("2-a.txt"));
    let path = |p: &std::path::Path| p.to_string_lossy().into_owned();
    assert_eq!(
        answers(&b),
        [(12, PageAnswer::Files(vec![path(&first), path(&second)]))]
    );
    assert_eq!(std::fs::read(&second).unwrap(), b"2");
    // the next field: the copies of the last one are gone; a cancelled further file keeps
    // the ones chosen before
    let picker = TestPicker {
        files: vec![Some(("b.txt".into(), b"3".to_vec())), None],
        ..Default::default()
    };
    let mut b = b.with_files(Box::new(picker));
    asked(&mut b, 13, several);
    b.pump(None).unwrap();
    more(&mut b, true);
    assert!(!first.exists());
    assert_eq!(
        answers(&b)[1],
        (13, PageAnswer::Files(vec![path(&dir.join("b.txt"))]))
    );
}

#[test]
fn closing_the_question_for_more_files_hands_no_file() {
    let (b, _paths) = browser_with_profile("uploads-closed", Default::default());
    let mut b = b.with_files(Box::new(one_file("a.txt", b"1")));
    b.new_tab(false).unwrap();
    open(&mut b, "ultar.example");
    let several = PageAsk::Files {
        multiple: true,
        accept: Vec::new(),
    };
    asked(&mut b, 14, several);
    b.pump(None).unwrap();
    // (the tab beside it goes: the question stays)
    b.close_tab(0).unwrap();
    let Some(Shown::More { dialog, .. }) = b.page_question().cloned() else {
        panic!("no question for more files");
    };
    assert!(b.ui().is_dialog_open(dialog));
    b.handle_actions(&[Action {
        node: dialog,
        kind: ActionKind::Closed,
    }])
    .unwrap();
    assert_eq!(answers(&b), [(14, PageAnswer::Files(Vec::new()))]);
}

fn context_of(
    b: &mut ultar_web::app::Browser<ultar_web::engine::test_engine::TestEngine>,
    link: Option<&str>,
    image: Option<&str>,
    choose: u32,
) {
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine_mut().report(EngineEvent::PageContext(PageContext {
        tab,
        x: 20,
        y: 20,
        link: link.map(str::to_owned),
        image: image.map(str::to_owned),
        editable: false,
        selection: false,
    }));
    b.pump(None).unwrap();
    let page = b.chrome().page.unwrap();
    b.handle_actions(&[Action {
        node: page,
        kind: ActionKind::MenuChosen(3000 + choose),
    }])
    .unwrap();
}

#[test]
fn copy_link_address_puts_the_address_on_the_clipboard() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    assert_eq!(b.take_copy(), None);
    context_of(&mut b, Some("https://ultar.example/a?b=1"), None, 3);
    assert_eq!(
        b.take_copy().as_deref(),
        Some("https://ultar.example/a?b=1")
    );
    assert_eq!(b.take_copy(), None, "offered once");
    assert_eq!(b.state().tabs.len(), 1, "no tab opened");
}

#[test]
fn save_image_as_writes_the_picture_into_the_file_the_person_named() {
    let (b, paths) = browser_with_profile("save-image", Default::default());
    let picker = TestPicker::default();
    let saved = picker.saved.clone();
    let mut b = b.with_files(Box::new(picker));
    open(&mut b, "ultar.example");
    let tab = b.state().tabs.active().unwrap().engine;
    let url = "https://ultar.example/pics/Bild.png?w=2";
    context_of(&mut b, None, Some(url), 4);
    b.pump(None).unwrap();
    // the engine downloads the picture once the person named the file
    assert!(b
        .engine()
        .recorded()
        .contains(&Recorded::Download(tab, url.into())));
    let id = ultar_web::engine::DownloadId(5);
    b.engine_mut().report(EngineEvent::DownloadStarted {
        download: id,
        url: url.into(),
        name: "Bild.png".into(),
    });
    b.pump(None).unwrap();
    let copy = paths.downloads.join("Bild.png");
    std::fs::write(&copy, b"\x89PNG").unwrap();
    b.engine_mut().report(EngineEvent::DownloadFinished {
        download: id,
        ok: true,
    });
    b.pump(None).unwrap();
    assert_eq!(saved.borrow().as_deref(), Some(&b"\x89PNG"[..]));
    assert!(!copy.exists(), "no copy left in the downloads folder");
    assert!(b.state().downloads.list().is_empty());
}

#[test]
fn save_link_as_writes_the_file_where_the_person_said() {
    let (b, paths) = browser_with_profile("save-link", Default::default());
    let picker = TestPicker::default();
    let saved = picker.saved.clone();
    let mut b = b.with_files(Box::new(picker));
    open(&mut b, "ultar.example");
    let url = "https://ultar.example/files/Bericht.pdf";
    context_of(&mut b, Some(url), None, 5);
    b.pump(None).unwrap();
    let copy = paths.downloads.join("Bericht.pdf");
    std::fs::write(&copy, b"%PDF").unwrap();
    let id = ultar_web::engine::DownloadId(6);
    b.engine_mut().report(EngineEvent::DownloadStarted {
        download: id,
        url: url.into(),
        name: "Bericht.pdf".into(),
    });
    let done = |ok| EngineEvent::DownloadFinished { download: id, ok };
    b.engine_mut().report(done(true));
    b.pump(None).unwrap();
    assert_eq!(saved.borrow().as_deref(), Some(&b"%PDF"[..]));
    assert!(!copy.exists() && b.state().downloads.list().is_empty());
}

#[test]
fn a_link_that_could_not_be_written_there_stays_in_the_downloads() {
    let (b, paths) = browser_with_profile("save-link-kept", Default::default());
    let picker = TestPicker {
        full: true,
        ..TestPicker::default()
    };
    let mut b = b.with_files(Box::new(picker));
    open(&mut b, "ultar.example");
    let url = "https://ultar.example/files/gross.iso";
    context_of(&mut b, Some(url), None, 5);
    b.pump(None).unwrap();
    let copy = paths.downloads.join("gross.iso");
    std::fs::write(&copy, b"data").unwrap();
    let id = ultar_web::engine::DownloadId(7);
    b.engine_mut().report(EngineEvent::DownloadStarted {
        download: id,
        url: url.into(),
        name: "gross.iso".into(),
    });
    let done = EngineEvent::DownloadFinished {
        download: id,
        ok: true,
    };
    b.engine_mut().report(done);
    b.pump(None).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), b"data", "nothing is lost");
    assert_eq!(b.state().downloads.list().len(), 1);
}

#[test]
fn what_a_page_copied_goes_to_the_clipboard() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ultar.example");
    b.engine_mut().report(EngineEvent::Copied {
        text: "aus der Seite".into(),
    });
    b.pump(None).unwrap();
    assert_eq!(b.take_copy().as_deref(), Some("aus der Seite"));
    // an empty copy changes nothing
    b.engine_mut().report(EngineEvent::Copied {
        text: String::new(),
    });
    b.pump(None).unwrap();
    assert_eq!(b.take_copy(), None);
}
