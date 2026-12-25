//! The questions of the editor window, each a modal dialog built from [`Ask`]: "save
//! changes?", the name of a new document, find and replace, and – when another program wrote
//! the file since it was opened or saved here – "overwrite, save a copy, or cancel". The
//! answers come back through [`Editor::dialog_action`].

use super::*;
use ultar_ui::widgets::{Checkbox, Dialog, TextField};

/// The parts of the find question.
#[derive(Default)]
pub(super) struct FindNodes {
    field: Option<NodeId>,
    repl: Option<NodeId>,
    case: Option<NodeId>,
    regex: Option<NodeId>,
    hits: Option<NodeId>,
    prev: Option<NodeId>,
    one: Option<NodeId>,
    all: Option<NodeId>,
    pub(super) spell: super::spell::SpellNodes,
}

impl Editor {
    pub(super) fn build_dialog(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.ask else {
            return Ok(());
        };
        let root = self.ui.root();
        let name = self
            .doc
            .name()
            .unwrap_or_else(|| self.ui.translator().t("editor.untitled").into_owned());
        let title = match ask {
            Ask::Unsaved(_) => Label::key_with("editor.ask.title", &[("name", &name)]),
            Ask::Many => Label::key("editor.ask.many.title"),
            Ask::Name(_) => Label::key("editor.name.title"),
            Ask::Outside(_) => Label::key_with("editor.outside.title", &[("name", &name)]),
            Ask::Find(_) => Label::key("editor.find.title"),
            Ask::Spell => Label::key("editor.spell.title"),
            Ask::Recover => Label::key("editor.recover.title"),
        };
        let dialog = self.ui.add(root, Dialog::new(title))?;
        self.nodes.dialog = Some(dialog);
        let muted = |key| Text::new(Label::key(key)).color(ColorRole::TextMuted);
        match ask {
            Ask::Unsaved(_) => {
                self.ui.add(dialog, muted("editor.ask.message"))?;
            }
            Ask::Many => {
                for name in self.unsaved_names() {
                    self.ui.add(dialog, Text::new(Label::data(&name)))?;
                }
                self.ui.add(dialog, muted("editor.ask.message"))?;
            }
            Ask::Outside(_) => {
                self.ui.add(dialog, muted("editor.outside.message"))?;
            }
            Ask::Name(_) => {
                let field = TextField::new(Label::key("editor.name.field")).labelled();
                self.nodes.name_field = Some(self.ui.add(dialog, field)?);
            }
            Ask::Find(_) => self.find_body(dialog)?,
            Ask::Spell => self.spell_body(dialog)?,
            Ask::Recover => {
                let of = self.keep.found.as_ref().and_then(|f| f.name.clone());
                let of = of.map_or_else(|| Label::key("editor.untitled"), |n| Label::data(&n));
                self.ui.add(dialog, Text::new(of))?;
                self.ui.add(dialog, muted("editor.recover.message"))?;
            }
        }
        self.dialog_buttons(dialog, ask)?;
        self.ui.open_dialog(dialog)?;
        let field = match ask {
            Ask::Find(true) => self.nodes.finder.repl,
            Ask::Find(false) => self.nodes.finder.field,
            _ => self.nodes.name_field,
        };
        if let Some(field) = field {
            self.ui.focus(field)?;
        }
        Ok(())
    }

    fn find_body(&mut self, dialog: NodeId) -> Result<(), UiError> {
        let field = |key| TextField::new(Label::key(key)).labelled();
        let find = self.ui.add(dialog, field("editor.find.field"))?;
        self.ui.set_text(find, &self.tools.find.needle.clone())?;
        let repl = self.ui.add(dialog, field("editor.replace.field"))?;
        self.ui.set_text(repl, &self.tools.find.repl.clone())?;
        let case = Checkbox::new(Label::key("editor.find.case"), self.tools.find.match_case);
        self.nodes.finder.case = Some(self.ui.add(dialog, case)?);
        let regex = Checkbox::new(Label::key("editor.find.regex"), self.tools.find.regex);
        self.nodes.finder.regex = Some(self.ui.add(dialog, regex)?);
        let hits = Text::new(self.hits_label()).color(ColorRole::TextMuted);
        self.nodes.finder.hits = Some(self.ui.add(dialog, hits)?);
        self.nodes.finder.field = Some(find);
        self.nodes.finder.repl = Some(repl);
        Ok(())
    }

    fn hits_label(&self) -> Label {
        if self.tools.find.invalid {
            return Label::key("editor.find.invalid");
        }
        let n = self.tools.find.hits.len().to_string();
        Label::key_with("editor.find.count", &[("n", &n)])
    }

    /// The buttons of the question: cancel or close first, the confirming one last (Enter);
    /// Escape cancels.
    fn dialog_buttons(&mut self, dialog: NodeId, ask: Ask) -> Result<(), UiError> {
        let row = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
        let row = self.ui.add(dialog, row)?;
        let mut button = |key, variant| {
            self.ui
                .add(row, Button::new(Label::key(key)).variant(variant))
        };
        let (plain, danger) = (ButtonVariant::Plain, ButtonVariant::Danger);
        let cancel_key = match ask {
            Ask::Find(_) | Ask::Spell => "editor.close",
            _ => "editor.ask.cancel",
        };
        let cancel = button(cancel_key, plain)?;
        let ok_key = match ask {
            Ask::Unsaved(_) => {
                self.nodes.ask_discard = Some(button("editor.ask.discard", danger)?);
                "editor.ask.save"
            }
            Ask::Many => {
                self.nodes.ask_discard = Some(button("editor.ask.discard", danger)?);
                "editor.ask.many.save"
            }
            Ask::Outside(_) => {
                self.nodes.ask_discard = Some(button("editor.outside.overwrite", danger)?);
                "editor.outside.copy"
            }
            Ask::Recover => {
                self.nodes.ask_discard = Some(button("editor.recover.discard", danger)?);
                "editor.recover.ok"
            }
            Ask::Name(_) => "editor.name.ok",
            Ask::Find(_) => {
                self.nodes.finder.prev = Some(button("editor.find.prev", plain)?);
                self.nodes.finder.one = Some(button("editor.find.replace", plain)?);
                self.nodes.finder.all = Some(button("editor.find.replace_all", plain)?);
                "editor.find.next"
            }
            Ask::Spell => "editor.spell.skip",
        };
        if ask == Ask::Spell {
            self.spell_buttons(row)?;
        }
        let ok = self.ui.add(
            row,
            Button::new(Label::key(ok_key)).variant(ButtonVariant::Primary),
        )?;
        self.nodes.ask_cancel = Some(cancel);
        self.nodes.ask_save = Some(ok);
        self.ui.set_default_action(dialog, Some(ok))?;
        self.ui.set_cancel_action(dialog, Some(cancel))
    }

    /// Ctrl+F, Ctrl+H, "Find": opens find and replace; a selection within one line is what
    /// is searched for.
    pub(super) fn open_find(&mut self, replace: bool) -> Result<(), UiError> {
        let selected = self.doc.buffer.selected_text();
        if !selected.is_empty() && !selected.contains('\n') {
            self.tools.find.needle = selected;
        }
        self.tools.find.run(&self.doc);
        self.ask = Some(Ask::Find(replace));
        self.rebuild()
    }

    /// Reads the fields of the find question into its state.
    fn sync_find(&mut self) {
        let text = |node: Option<NodeId>| {
            node.and_then(|n| self.ui.text(n).ok())
                .unwrap_or_default()
                .to_owned()
        };
        self.tools.find.needle = text(self.nodes.finder.field);
        self.tools.find.repl = text(self.nodes.finder.repl);
        if let Some(c) = self.nodes.finder.case {
            self.tools.find.match_case = self.ui.is_checked(c).unwrap_or(false);
        }
        if let Some(r) = self.nodes.finder.regex {
            self.tools.find.regex = self.ui.is_checked(r).unwrap_or(false);
        }
        self.tools.find.run(&self.doc);
    }

    /// Shows the number of hits and the selected one in the text.
    fn show_hits(&mut self) -> Result<(), UiError> {
        if let Some(n) = self.nodes.finder.hits {
            let label = self.hits_label();
            self.ui.set_label(n, label)?;
        }
        self.titled()?;
        let rows = self.rows();
        self.view.reveal(self.doc.caret().line, rows);
        self.buttons()?;
        self.status()?;
        self.draw_text()
    }

    /// "Next", "Previous", "Replace", "Replace all" of the find question; `false` for any
    /// other button.
    fn find_button(&mut self, node: Option<NodeId>) -> Result<bool, UiError> {
        let n = &self.nodes.finder;
        let (next, prev) = (node == self.nodes.ask_save, node == n.prev);
        let (one, all) = (node == n.one, node == n.all);
        if !(next || prev || one || all) {
            return Ok(false);
        }
        self.sync_find();
        let mut replaced = None;
        if all {
            let count = self.tools.find.replace_all(&mut self.doc).to_string();
            replaced = Some(Label::key_with("editor.find.replaced", &[("n", &count)]));
        } else if one {
            self.tools.find.replace_current(&mut self.doc);
        } else {
            self.tools.find.step(&mut self.doc, next);
        }
        self.tools.find.run(&self.doc);
        self.show_hits()?;
        if let (Some(said), Some(n)) = (replaced, self.nodes.finder.hits) {
            // how many were replaced, in the question and afterwards in the status line
            self.ui.set_label(n, said.clone())?;
            self.message = Some(said);
            self.status()?;
        }
        Ok(true)
    }

    /// An action of the widgets while a question is open.
    pub(super) fn dialog_action(&mut self, a: &Action) -> Result<(), UiError> {
        let node = Some(a.node);
        let in_find = matches!(self.ask, Some(Ask::Find(_)));
        let field = node == self.nodes.finder.field || node == self.nodes.finder.repl;
        match a.kind {
            ActionKind::TextChanged | ActionKind::Toggled(_) if in_find => {
                self.sync_find();
                return self.show_hits();
            }
            ActionKind::Closed if node == self.nodes.dialog => {
                // Escape: the cancelling button already answered; nothing else stays open
                self.recover_later();
                self.stay();
                self.ask = None;
                return self.rebuild();
            }
            ActionKind::Submitted if in_find && field => {
                self.find_button(self.nodes.ask_save)?;
                return Ok(());
            }
            ActionKind::Activated | ActionKind::Submitted => {}
            _ => return Ok(()),
        }
        let in_spell = self.ask == Some(Ask::Spell);
        if (in_find && self.find_button(node)?) || (in_spell && self.spell_button(node)?) {
            return Ok(());
        }
        let n = &self.nodes;
        if node == n.ask_cancel {
            self.recover_later();
            self.stay();
            self.ask = None;
            return self.rebuild();
        }
        let ask = self.ask;
        if node == n.ask_discard {
            self.ask = None;
            return match ask {
                Some(Ask::Unsaved(then)) => self.discarded(then),
                Some(Ask::Many) => self.give_up(),
                Some(Ask::Outside(then)) => {
                    self.rebuild()?;
                    self.save_over(then)
                }
                Some(Ask::Recover) => self.recover_discard(),
                _ => self.rebuild(),
            };
        }
        if node == n.ask_save || node == n.name_field {
            return self.dialog_save(ask);
        }
        Ok(())
    }

    /// The saving button (or Enter in the name field) of the question `ask`.
    fn dialog_save(&mut self, ask: Option<Ask>) -> Result<(), UiError> {
        match ask {
            Some(Ask::Unsaved(then)) => {
                self.ask = None;
                self.rebuild()?;
                self.save(then)
            }
            Some(Ask::Many) => {
                self.ask = None;
                self.save_all()
            }
            Some(Ask::Outside(then)) => {
                self.ask = None;
                self.rebuild()?;
                self.save_copy(then)
            }
            Some(Ask::Name(then)) => self.save_named(then),
            Some(Ask::Recover) => self.recover_take(),
            _ => Ok(()),
        }
    }
}
