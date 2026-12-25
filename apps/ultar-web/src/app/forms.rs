//! What the window says when a form is not sent because a field of it lacks something
//! (OFFEN-PLAN 2.26). WebKit would say it in the page, and in English: that is the language every
//! page is told the person speaks, and a page can read those words (`validationMessage`), so they
//! stay as they are. The message here is in the person's language and out of the page's sight;
//! the engine puts the keyboard into the field it is about.

use super::Browser;
use crate::engine::page_ui::{FormFault, FormKind};
use crate::engine::{TabId, WebEngine};
use ultar_ui::widgets::{Label, Toast, Tone};

/// The message's identifier: a new one takes the place of the last.
const MESSAGE: u32 = u32::MAX;

/// The message about `fault`.
fn message(fault: &FormFault) -> Label {
    let detail = fault
        .detail
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let with = |key: &'static str| match detail.is_empty() {
        true => Label::key("web.form.value"),
        false => Label::key_with(key, &[("detail", &detail)]),
    };
    match fault.kind {
        FormKind::Empty => Label::key("web.form.empty"),
        FormKind::Tick => Label::key("web.form.tick"),
        FormKind::Choose => Label::key("web.form.choose"),
        FormKind::List => Label::key("web.form.list"),
        FormKind::File => Label::key("web.form.file"),
        FormKind::Email => Label::key("web.form.email"),
        FormKind::Address => Label::key("web.form.address"),
        FormKind::Number => Label::key("web.form.number"),
        FormKind::Value => Label::key("web.form.value"),
        FormKind::Pattern if detail.is_empty() => Label::key("web.form.pattern"),
        FormKind::Pattern => with("web.form.pattern.said"),
        FormKind::Short => with("web.form.short"),
        FormKind::Long => with("web.form.long"),
        FormKind::Low => with("web.form.low"),
        FormKind::High => with("web.form.high"),
        FormKind::Page => with("web.form.page"),
    }
}

impl<E: WebEngine> Browser<E> {
    /// A form of the page of `tab` was not sent.
    pub(super) fn form_fault(&mut self, tab: TabId, fault: &FormFault) {
        let front = self.state.tabs.active();
        if front.is_some_and(|t| t.engine == tab && t.shows_page()) {
            let toast = Toast::new(MESSAGE, Tone::Warning, message(fault));
            let _ = self.ui.show_toast(toast);
        }
    }
}
