//! The question before formatting (board DisksFormat) and the dialog of a running format
//! (board DisksFormatProgress).

use super::*;
use ultar_i18n::unseen::without_unseen;

impl DisksApp {
    /// "Format…": only a removable drive is ever asked about (the service refuses others too).
    /// One that has a password now is offered one again.
    pub(super) fn ask_format(&mut self, id: String) {
        let locked = self.encrypted.iter().any(|e| e.id == id);
        // it keeps its label, when it has one that can be read, but nothing in it nobody sees
        let drive = self.drives.iter().find(|d| d.id == id);
        let name = drive.map(|d| without_unseen(&d.label)).unwrap_or_default();
        self.asking = self.formats(&id).then_some(Ask {
            id,
            name,
            fs: FileSystem::ExFat,
            wipe: false,
            encrypt: locked,
            locked,
        });
        self.notice = None;
    }

    /// The question before formatting (board DisksFormat): the new name, the file system with
    /// what reads it, format only or erase completely, what is lost; "Cancel" first, the
    /// erase in red.
    pub(super) fn question(&mut self, ask: &Ask) -> Result<(), UiError> {
        let name = self.name_of(&ask.id);
        // a phone: the choices as rows without their second line, the warning without the
        // note on flash drives – the whole question fits the screen
        let compact = self.ui.size().w < COMPACT;
        let root = self.ui.root();
        let title = Label::key_with("disks.confirm.title", &[("name", &name)]);
        let dialog = self.ui.add(root, Dialog::new(title).alert())?;
        if !compact {
            self.ui.add(
                dialog,
                Text::new(Label::key("disks.format.intro")).color(ColorRole::TextMuted),
            )?;
        }
        // the choices scroll between the title and the warning when the window is low; what is
        // lost stands right above the button in any window
        let room = self.ui.size().h - CHROME - LOST;
        let high = room.clamp(BODY_MIN, BODY_MAX);
        let scroll = Scroll::new().flex(BODY);
        let body = self
            .ui
            .add_sized(dialog, scroll, Sizing::AUTO.with_height(high))?;
        self.choices = Some(body);
        let field = TextField::new(Label::key("disks.format.name"))
            .text(&ask.name)
            .labelled();
        let field = self.ui.add(body, field)?;
        self.buttons.push((field, Target::Name));
        let max = ask.fs.max_label().to_string();
        let hint = Label::key_with(
            "disks.format.name_hint",
            &[("max", &max), ("fs", fs_name(ask.fs))],
        );
        self.ui
            .add(body, Text::new(hint).color(ColorRole::TextMuted))?;
        self.name_error(field, ask.name_error())?;
        self.choices(body, ask, compact)?;
        self.warning(dialog, ask, room < BODY_MAX)?;
        let row = self.ui.add(
            dialog,
            Flex::row().wrap().gap(Space::S8).main(MainAlign::End),
        )?;
        let cancel = self.ui.add(
            row,
            Button::new(Label::key("disks.confirm.cancel")).variant(ButtonVariant::Plain),
        )?;
        self.buttons.push((cancel, Target::Cancel));
        let go = Button::new(Label::key("disks.format.go"))
            .variant(ButtonVariant::Danger)
            .icon(IconId::Trash);
        let go = self.ui.add(row, go)?;
        self.ui.set_disabled(go, ask.name_error().is_some())?;
        self.buttons.push((go, Target::Go));
        self.ui.set_cancel_action(dialog, Some(cancel))?;
        self.ui.open_dialog(dialog)?;
        Ok(())
    }

    /// The choice of a file system, with what reads it (on a phone as rows without that line).
    pub(super) fn fs_choice(
        &mut self,
        body: NodeId,
        chosen: FileSystem,
        compact: bool,
    ) -> Result<(), UiError> {
        let mut fs = RadioGroup::new(
            Label::key("disks.format.fs"),
            FILE_SYSTEMS
                .iter()
                .map(|f| Label::data(fs_name(*f)))
                .collect(),
        )
        .layout(if compact {
            RadioLayout::List
        } else {
            RadioLayout::Cards
        });
        if !compact {
            for (i, f) in FILE_SYSTEMS.iter().enumerate() {
                fs = fs.detail(i, Label::key(fs_what(*f)));
            }
        }
        let chosen = FILE_SYSTEMS.iter().position(|f| *f == chosen).unwrap_or(0);
        let fs = self.ui.add(body, fs.selected(chosen))?;
        self.buttons.push((fs, Target::FileSystem));
        Ok(())
    }

    /// The choices of the question: the file system, the way of erasing (on a phone as rows
    /// without their second line), whether it gets a password.
    fn choices(&mut self, body: NodeId, ask: &Ask, compact: bool) -> Result<(), UiError> {
        self.fs_choice(body, ask.fs, compact)?;
        let erase = RadioGroup::new(
            Label::key("disks.format.erase"),
            vec![
                Label::key("disks.confirm.quick"),
                Label::key("disks.confirm.full"),
            ],
        )
        .selected(usize::from(ask.wipe));
        let erase = if compact {
            erase.layout(RadioLayout::List)
        } else {
            erase
                .layout(RadioLayout::CardRow)
                .detail(0, Label::key("disks.format.quick_what"))
                .detail(1, Label::key("disks.format.full_what"))
        };
        let erase = self.ui.add(body, erase)?;
        self.buttons.push((erase, Target::Erase));
        let encrypt = Checkbox::new(Label::key("disks.format.encrypt"), ask.encrypt)
            .sublabel(Label::key("disks.format.encrypt_what"));
        let encrypt = self.ui.add(body, encrypt)?;
        self.buttons.push((encrypt, Target::Encrypt));
        Ok(())
    }

    /// What is lost; of an encrypted drive the key too, so that nobody reads its old content.
    /// `short`: without the note on flash drives, where the choices need the room.
    fn warning(&mut self, dialog: NodeId, ask: &Ask, short: bool) -> Result<(), UiError> {
        let name = self.name_of(&ask.id);
        let lost = Label::key_with("disks.format.lost", &[("name", &name)]);
        let mut warn = InfoBar::new(Tone::Danger, lost);
        if ask.locked {
            warn = warn.message(Label::key("disks.format.key_lost"));
        } else if !short {
            warn = warn.message(Label::key("disks.confirm.flash"));
        }
        self.ui.add(dialog, warn)?;
        Ok(())
    }

    /// The dialog of a running format (board DisksFormatProgress): the per cent, what is
    /// done, "In the background".
    pub(super) fn running(&mut self, f: &Formatting) -> Result<(), UiError> {
        let name = self.name_of(&f.id);
        let root = self.ui.root();
        let title = Label::key_with("disks.progress.title", &[("name", &name)]);
        let dialog = self.ui.add(root, Dialog::new(title))?;
        self.ui.add(
            dialog,
            Text::new(Label::key("disks.progress.close")).color(ColorRole::TextMuted),
        )?;
        let percent = f.percent.to_string();
        let key = if f.wipe {
            "disks.progress.writing"
        } else {
            "disks.progress.making"
        };
        self.ui.add(
            dialog,
            Text::new(Label::key_with(key, &[("percent", &percent)])),
        )?;
        self.ui.add(
            dialog,
            Progress::new(Label::key("disks.progress.bar")).value(f32::from(f.percent) / 100.0),
        )?;
        let how = self
            .ui
            .translator()
            .t(if f.wipe {
                "disks.confirm.full"
            } else {
                "disks.confirm.quick"
            })
            .into_owned();
        let fs = fs_name(f.fs);
        let line = Label::key_with(
            "disks.progress.what",
            &[("how", &how), ("fs", fs), ("label", &f.label)],
        );
        self.ui
            .add(dialog, Text::new(line).color(ColorRole::TextMuted))?;
        let row = self
            .ui
            .add(dialog, Flex::row().gap(Space::S8).main(MainAlign::End))?;
        let back = self.ui.add(
            row,
            Button::new(Label::key("disks.progress.background")).variant(ButtonVariant::Plain),
        )?;
        self.buttons.push((back, Target::Background));
        self.ui.set_cancel_action(dialog, Some(back))?;
        self.ui.open_dialog(dialog)?;
        Ok(())
    }

    /// "Format" of the question: the service erases the drive and gives it the chosen file
    /// system; the dialog with the per cent shows at once.
    pub(super) fn go(&mut self) {
        let Some(ask) = self.asking.clone() else {
            return;
        };
        if ask.name_error().is_some() {
            return;
        }
        self.asking = None;
        let (id, label) = (ask.id.clone(), ask.name.trim().to_owned());
        let name = self.name_of(&id);
        let started = self.port.format(&Format {
            id: id.clone(),
            label: label.clone(),
            wipe: ask.wipe,
            fs: ask.fs,
            encrypt: ask.encrypt,
        });
        if started && ask.encrypt {
            // the system dialog asks for the password first; the service's list says when it
            // begins
            self.notice = None;
            return;
        }
        if started {
            self.drives.retain(|d| d.id != id);
            // the dialog with the per cent shows at once; the service's list follows
            if !self.formatting.iter().any(|f| f.id == id) {
                self.formatting.push(Formatting {
                    id: id.clone(),
                    label,
                    fs: ask.fs,
                    wipe: ask.wipe,
                    percent: 0,
                });
            }
        }
        let key = if started {
            FORMATTING
        } else {
            "disks.notice.refused"
        };
        self.notice = Some((key, name));
    }
}
