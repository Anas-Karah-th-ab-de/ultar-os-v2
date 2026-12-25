//! A form that is not sent because a field lacks something (OFFEN-PLAN 2.26): the window says it,
//! in the person's language. WebKit said it in the page, in English.

mod common;

use common::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::engine::page_ui::{FormFault, FormKind};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::{EngineEvent, TabId};

fn lacks(b: &mut Browser<TestEngine>, tab: TabId, kind: FormKind, detail: &str) {
    let detail = detail.to_owned();
    let fault = FormFault { kind, detail };
    let event = EngineEvent::FormFault { tab, fault };
    b.engine_mut().report(event);
    b.pump(None).unwrap();
}

fn front(b: &Browser<TestEngine>) -> TabId {
    b.state().tabs.active().unwrap().engine
}

fn shows(b: &mut Browser<TestEngine>, label: &Label) -> bool {
    let wanted = label.resolve(b.ui().translator()).into_owned();
    texts(b).iter().any(|t| t.contains(&wanted))
}

#[test]
fn the_window_says_what_a_field_lacks_in_every_language() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut b = browser(lang, ThemeKind::Dark);
        open(&mut b, "https://a.example/");
        let tab = front(&b);
        let mut before: Option<Label> = None;
        for kind in FormKind::ALL {
            let (key, detail) = match kind {
                FormKind::Empty => ("web.form.empty", ""),
                FormKind::Tick => ("web.form.tick", ""),
                FormKind::Choose => ("web.form.choose", ""),
                FormKind::List => ("web.form.list", ""),
                FormKind::File => ("web.form.file", ""),
                FormKind::Email => ("web.form.email", ""),
                FormKind::Address => ("web.form.address", ""),
                FormKind::Pattern => ("web.form.pattern.said", "AB-123"),
                FormKind::Short => ("web.form.short", "8"),
                FormKind::Long => ("web.form.long", "20"),
                FormKind::Low => ("web.form.low", "18"),
                FormKind::High => ("web.form.high", "2026-12-31"),
                FormKind::Number => ("web.form.number", ""),
                FormKind::Value => ("web.form.value", ""),
                FormKind::Page => ("web.form.page", "الاسم مطلوب"),
            };
            lacks(&mut b, tab, kind, detail);
            let says = match detail {
                "" => Label::key(key),
                detail => Label::key_with(key, &[("detail", detail)]),
            };
            assert!(shows(&mut b, &says), "{lang:?} {kind:?}");
            // one message at a time: the last one counts
            let gone = before.replace(says);
            assert!(gone.is_none_or(|gone| !shows(&mut b, &gone)), "{kind:?}");
            let name = format!("f1-formular-{}-{}", kind.code(), lang.code());
            nothing_cut(&mut b, &name);
        }
    }
}

#[test]
fn a_detail_is_words_of_the_page_on_one_line_and_never_missing() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "https://a.example/");
    let tab = front(&b);
    lacks(&mut b, tab, FormKind::Page, "Pick a\n\n  name {host}");
    let words = Label::key_with("web.form.page", &[("detail", "Pick a name {host}")]);
    assert!(shows(&mut b, &words));
    lacks(&mut b, tab, FormKind::Pattern, " ");
    assert!(says(&mut b, "web.form.pattern"));
    lacks(&mut b, tab, FormKind::Short, "");
    assert!(says(&mut b, "web.form.value"));
}

#[test]
fn only_the_page_in_front_speaks_up() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    open(&mut b, "https://a.example/");
    let behind = front(&b);
    b.new_tab(false).unwrap();
    lacks(&mut b, behind, FormKind::Empty, "");
    assert!(!says(&mut b, "web.form.empty"));
    let start = front(&b);
    lacks(&mut b, start, FormKind::Empty, "");
    assert!(
        !says(&mut b, "web.form.empty"),
        "the start page has no form"
    );
    b.select_tab(0).unwrap();
    lacks(&mut b, behind, FormKind::Empty, "");
    assert!(says(&mut b, "web.form.empty"));
}
