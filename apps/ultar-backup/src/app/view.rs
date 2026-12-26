//! The pages of the window, one column in its middle: how the backup stands, a new one, one that is
//! on a drive already, the versions, and what is running. Gold is the one thing a page is for.

use super::{area_key, BackupApp, Notice, Page, Target};
use crate::job::Order;
use crate::offer::{first, Offer};
use crate::plan::Every;
use crate::store::Last;
use crate::vault::{Version, LEAST};
use std::path::Path;
use ultar_i18n::{session, units};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, EmptyState, InfoBar, Label, Progress, RadioGroup,
    RadioLayout, Scroll, Text, TextField, Tone,
};

/// Widest the column gets.
const WIDE: f32 = 640.0;
/// Least room for the empty state: its texts and buttons as they break on a phone.
const EMPTY: f32 = 320.0;

pub(super) type Done = Result<(), UiError>;

/// A drive or a backup to choose.
struct Choice {
    name: Label,
    detail: Label,
    /// It cannot be chosen; the detail says why.
    off: bool,
}

/// The title of what is running.
fn running(order: &Order) -> &'static str {
    match order {
        Order::Create { .. } => "backup.run.create",
        Order::Unlock { .. } | Order::List => "backup.run.open",
        Order::Run => "backup.run.run",
        Order::Restore { .. } => "backup.run.restore",
        Order::Check => "backup.run.check",
        Order::Forget(_) => "backup.run.forget",
    }
}

impl BackupApp {
    /// Builds the window anew (also after a size change); the focus stays where it was.
    pub fn build(&mut self) -> Done {
        let focused = self.ui.focused();
        let on = focused.and_then(|n| self.targets.iter().find(|(t, _)| *t == n));
        let on = on.map(|(_, target)| *target);
        self.targets.clear();
        self.bar = None;
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = self.ui.root();
        let flex = Flex::column().cross(CrossAlign::Center);
        let scroll = Scroll::new().flex(flex.padding(Padding::all(Space::S16)));
        let scroll = self.ui.add_sized(root, scroll, Sizing::grow(1))?;
        let width = (self.ui.size().w - 2.0 * Space::S16.points()).clamp(1.0, WIDE);
        let column = Flex::column().gap(Space::S16).cross(CrossAlign::Stretch);
        let page = self.ui.add_sized(scroll, column, Sizing::width(width))?;
        match (&self.job, self.page) {
            (Some(_), _) => self.working(page)?,
            (None, Page::SetUp) => self.set_up(page)?,
            (None, Page::Other) => self.other(page)?,
            (None, Page::Versions) => self.choose_version(page)?,
            (None, Page::Home) if self.seen.kept.name.is_empty() => self.nothing_yet(page)?,
            (None, Page::Home) => self.standing(page)?,
        }
        if self.wish.ask {
            self.ask(root)?;
        } else if let Some(other) = self.wish.remove.clone() {
            self.ask_remove(root, &other)?;
        } else {
            self.focus_on(on)?;
        }
        Ok(())
    }

    /// The focus goes to what stands for `target`. Not to what is off now: the drive was pulled
    /// out while its button had the focus.
    pub(super) fn focus_on(&mut self, target: Option<Target>) -> Done {
        let node = target.and_then(|t| self.node(t));
        match node.filter(|n| !self.ui.is_disabled(*n)) {
            Some(node) => self.ui.focus(node),
            None => Ok(()),
        }
    }

    fn title(&mut self, page: NodeId, title: &str) -> Done {
        let spec = TextSpec::new(TypeSize::S20).weight(Weight::Semibold);
        let spec = spec.overflow(Overflow::Wrap);
        self.ui.add(page, Text::new(Label::key(title)).spec(spec))?;
        Ok(())
    }

    pub(super) fn head(&mut self, page: NodeId, title: &str) -> Done {
        let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
        self.ui.add(page, Text::new(Label::key(title)).spec(spec))?;
        Ok(())
    }

    pub(super) fn text(&mut self, page: NodeId, text: Label) -> Done {
        let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let text = Text::new(text).spec(spec).color(ColorRole::TextMuted);
        self.ui.add(page, text)?;
        Ok(())
    }

    /// Lines that belong together.
    fn lines(&mut self, page: NodeId, lines: Vec<Label>) -> Done {
        let block = Flex::column().gap(Space::S4).cross(CrossAlign::Stretch);
        let block = self.ui.add(page, block)?;
        lines
            .into_iter()
            .try_for_each(|line| self.text(block, line))
    }

    pub(super) fn row(&mut self, page: NodeId, main: MainAlign) -> Result<NodeId, UiError> {
        let row = Flex::row().wrap().gap(Space::S8).main(main);
        self.ui.add(page, row)
    }

    pub(super) fn button(
        &mut self,
        row: NodeId,
        text: &str,
        variant: ButtonVariant,
        target: Target,
    ) -> Result<NodeId, UiError> {
        let button = Button::new(Label::key(text)).variant(variant);
        let node = self.ui.add(row, button)?;
        self.targets.push((node, target));
        Ok(node)
    }

    /// What happened, where the page begins.
    fn told(&mut self, page: NodeId) -> Done {
        if let Some(Notice { tone, text }) = self.notice.clone() {
            self.ui.add(page, InfoBar::new(tone, text))?;
        }
        Ok(())
    }

    /// There is no backup yet (board *BackupStart*): said in the middle of the window, with the
    /// ways to one right below. A message about what happened stands above it.
    fn nothing_yet(&mut self, page: NodeId) -> Done {
        self.told(page)?;
        let gap = Space::S16.points();
        self.ui.layout();
        let told = self.ui.rect(page).map_or(0.0, |r| r.h);
        let told = if told > 0.0 { told + gap } else { 0.0 };
        let high = (self.ui.size().h - 2.0 * gap - told).max(EMPTY);
        let empty = EmptyState::new(IconId::Backup, Label::key("backup.empty.title"));
        let empty = empty.message(Label::key("backup.empty.message"));
        let sizing = Sizing::AUTO.with_height(high);
        let empty = self.ui.add_sized(page, empty, sizing)?;
        let row = self.row(empty, MainAlign::Center)?;
        self.button(row, "backup.other", ButtonVariant::Plain, Target::Other)?;
        self.button(row, "backup.setup", ButtonVariant::Primary, Target::SetUp)?;
        Ok(())
    }

    /// How the backup stands, and what can be done.
    fn standing(&mut self, page: NodeId) -> Done {
        self.told(page)?;
        self.title(page, "backup.home")?;
        self.how_it_is(page)?;
        let row = self.row(page, MainAlign::Start)?;
        let free = self.seen.there && !self.seen.elsewhere;
        let buttons = [
            ("backup.now", ButtonVariant::Primary, Target::Now),
            ("backup.versions", ButtonVariant::Plain, Target::Versions),
            ("backup.check", ButtonVariant::Plain, Target::Check),
        ];
        for (text, variant, target) in buttons {
            let node = self.button(row, text, variant, target)?;
            self.ui.set_disabled(node, !free)?;
        }
        self.by_itself(page)?;
        self.areas(page)?;
        self.others(page, free)?;
        let row = self.row(page, MainAlign::Start)?;
        self.button(row, "backup.another", ButtonVariant::Quiet, Target::SetUp)?;
        self.button(row, "backup.other", ButtonVariant::Quiet, Target::Other)?;
        Ok(())
    }

    /// The last version, the drive, and what went wrong since.
    fn how_it_is(&mut self, page: NodeId) -> Done {
        let kept = self.seen.kept.clone();
        let drive = [("drive", kept.drive.as_str())];
        let mut lines = match &kept.last {
            None => vec![Label::key("backup.never")],
            Some(last) => self.last(last),
        };
        if self.seen.there {
            lines.push(Label::key_with("backup.drive.there", &drive));
        }
        self.lines(page, lines)?;
        let unread = kept.last.map_or(0, |l| l.unread as i64);
        if unread > 0 {
            let unread = Label::key_count("backup.last.unread", "count", unread);
            self.ui.add(page, InfoBar::new(Tone::Warning, unread))?;
        }
        if let Some(why) = kept.failed {
            let bar = InfoBar::new(Tone::Danger, Label::key("backup.failed"));
            self.ui.add(page, bar.message(Label::key(why)))?;
        }
        let bar = match (self.seen.elsewhere, self.seen.there) {
            (true, _) => InfoBar::new(Tone::Info, Label::key("backup.elsewhere")),
            (_, true) => return Ok(()),
            (_, false) => InfoBar::new(Tone::Info, Label::key_with("backup.drive.away", &drive))
                .message(Label::key("backup.drive.connect")),
        };
        self.ui.add(page, bar)?;
        Ok(())
    }

    fn last(&self, last: &Last) -> Vec<Label> {
        let when = session::moment(last.time, self.tr());
        let size = units::format_size(last.added, self.tr());
        vec![
            Label::key_with("backup.last", &[("when", &when)]),
            Label::key_count("backup.last.files", "count", last.files as i64),
            Label::key_with("backup.last.added", &[("size", &size)]),
        ]
    }

    /// When it runs by itself; the settings say so.
    fn by_itself(&mut self, page: NodeId) -> Done {
        self.head(page, "backup.auto")?;
        let plan = &self.seen.known.plan;
        let at = session::clock(plan.at as u16, self.tr());
        let keep = plan.keep as i64;
        let when = match plan.every {
            _ if !plan.on => "backup.auto.off",
            Every::Never => "backup.auto.off",
            Every::Hour => "backup.auto.hour",
            Every::Day => "backup.auto.day",
            Every::Week => "backup.auto.week",
        };
        let keep = Label::key_count("backup.auto.keep", "count", keep);
        self.lines(page, vec![Label::key_with(when, &[("time", &at)]), keep])?;
        let row = self.row(page, MainAlign::Start)?;
        self.button(
            row,
            "backup.auto.settings",
            ButtonVariant::Plain,
            Target::Settings,
        )?;
        Ok(())
    }

    /// What is backed up, area by area.
    fn areas(&mut self, page: NodeId) -> Done {
        self.head(page, "backup.what")?;
        let list = self
            .ui
            .add(page, Flex::column().cross(CrossAlign::Stretch))?;
        for area in self.places.areas() {
            let on = !self.seen.kept.skipped.iter().any(|a| a == area);
            let text = Label::key(area_key(Path::new(area)));
            let node = self.ui.add(list, Checkbox::new(text, on).wide())?;
            self.targets.push((node, Target::Area(area)));
        }
        self.text(page, Label::key("backup.what.not"))
    }

    /// A field for a passphrase, with what is wrong with it.
    fn words(&mut self, page: NodeId, target: Target, wrong: Option<&'static str>) -> Done {
        let (name, text) = match target {
            Target::Again => ("backup.words.again", &self.form.again),
            _ => ("backup.words", &self.form.words),
        };
        let field = TextField::password(Label::key(name)).text(text.show());
        let field = self.ui.add(page, field.labelled())?;
        self.targets.push((field, target));
        let least = LEAST.to_string();
        let wrong = wrong.map(|key| Label::key_with(key, &[("least", &least)]));
        self.ui.set_error(field, wrong)
    }

    /// The drives (or backups) to choose from, the one at `chosen` chosen.
    fn places(
        &mut self,
        page: NodeId,
        name: &str,
        choices: Vec<Choice>,
        chosen: Option<usize>,
    ) -> Done {
        self.head(page, name)?;
        let names = choices.iter().map(|c| c.name.clone()).collect();
        let mut group = RadioGroup::new(Label::key(name), names).layout(RadioLayout::Cards);
        for (i, choice) in choices.into_iter().enumerate() {
            group = match choice.off {
                true => group.unavailable(i, choice.detail),
                false => group.detail(i, choice.detail),
            };
        }
        if let Some(i) = chosen {
            group = group.selected(i);
        }
        let group = self.ui.add(page, group)?;
        self.targets.push((group, Target::Place));
        Ok(())
    }

    /// "Back" and what the page is for.
    fn end(&mut self, page: NodeId, go: &str, ready: bool) -> Done {
        let row = self.row(page, MainAlign::End)?;
        self.button(row, "backup.back", ButtonVariant::Plain, Target::Back)?;
        let go = self.button(row, go, ButtonVariant::Primary, Target::Go)?;
        self.ui.set_disabled(go, !ready)
    }

    /// The drives for a new backup, with how much room each has.
    fn drives(&mut self, page: NodeId) -> Done {
        let offers = &self.seen.offers;
        if offers.is_empty() {
            let bar = InfoBar::new(Tone::Info, Label::key("backup.setup.none"));
            let bar = bar.message(Label::key("backup.setup.none_what"));
            self.ui.add(page, bar)?;
            return Ok(());
        }
        // (once: another drive that is put in later does not take its place)
        if self.form.place.is_none() {
            self.form.place = first(offers).map(|o| o.root.clone());
        }
        let size = |bytes| units::format_size(bytes, self.tr());
        let choice = |offer: &Offer| {
            let (free, needs) = (size(offer.free), self.too_small(offer));
            let detail = match needs {
                Some(needs) => {
                    let sizes = [("size", free.as_str()), ("needs", &size(needs))];
                    Label::key_with("backup.setup.small", &sizes)
                }
                None => Label::key_with("backup.setup.free", &[("size", &free)]),
            };
            let name = Label::data(&self.called(&offer.root));
            let off = needs.is_some();
            Choice { name, detail, off }
        };
        let choices = self.seen.offers.iter().map(choice).collect();
        let is = |o: &Offer| Some(&o.root) == self.form.place.as_ref();
        let chosen = self.seen.offers.iter().position(is);
        self.places(page, "backup.setup.drive", choices, chosen)
    }

    /// What is missing for a new backup besides the passphrase.
    fn missing(&self) -> Option<&'static str> {
        let mut offers = self.seen.offers.iter();
        match () {
            () if self.chosen_areas().next().is_none() => Some("backup.setup.nothing"),
            // (it says so where the drives would stand)
            () if self.seen.offers.is_empty() || self.drive().is_some() => None,
            () if offers.all(|o| self.too_small(o).is_some()) => Some("backup.setup.all_small"),
            () => Some("backup.setup.choose"),
        }
    }

    /// A new backup: the drive, what goes into it, and the passphrase.
    fn set_up(&mut self, page: NodeId) -> Done {
        self.told(page)?;
        self.title(page, "backup.setup")?;
        self.drives(page)?;
        self.areas(page)?;
        let wrong = self.form.wrong;
        self.words(page, Target::Words, wrong.0)?;
        self.words(page, Target::Again, wrong.1)?;
        self.text(page, Label::key("backup.setup.hint"))?;
        let bar = InfoBar::new(Tone::Warning, Label::key("backup.setup.lost"));
        let bar = bar.message(Label::key("backup.setup.lost_what"));
        self.ui.add(page, bar)?;
        let missing = self.missing();
        if let Some(missing) = missing {
            self.text(page, Label::key(missing))?;
        }
        let ready = missing.is_none() && self.drive().is_some();
        self.end(page, "backup.setup.go", ready)
    }

    /// A backup that is on a drive already: which one, and its passphrase.
    fn other(&mut self, page: NodeId) -> Done {
        self.told(page)?;
        self.title(page, "backup.other.title")?;
        let choice = |dir: &std::path::PathBuf| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            Choice {
                name: Label::data(&self.called(dir)),
                detail: Label::key_with("backup.other.name", &[("name", &name)]),
                off: false,
            }
        };
        let backups = &self.seen.backups;
        let choices: Vec<_> = backups.iter().map(choice).collect();
        let chosen = self.form.place.take().filter(|p| backups.contains(p));
        self.form.place = chosen.or_else(|| backups.first().cloned());
        let chosen = backups
            .iter()
            .position(|p| Some(p) == self.form.place.as_ref());
        let ready = !choices.is_empty();
        if ready {
            self.places(page, "backup.other.which", choices, chosen)?;
            self.words(page, Target::Words, self.form.wrong.0)?;
        } else {
            let bar = InfoBar::new(Tone::Info, Label::key("backup.other.none"));
            let bar = bar.message(Label::key("backup.other.none_what"));
            self.ui.add(page, bar)?;
        }
        self.end(page, "backup.other.go", ready)
    }

    /// The versions, the folders of the chosen one, and where they go.
    fn choose_version(&mut self, page: NodeId) -> Done {
        self.told(page)?;
        self.title(page, "backup.versions.title")?;
        let Some(chosen) = self.versions.get(self.form.version).cloned() else {
            self.text(page, Label::key("backup.never"))?;
            return self.end(page, "backup.versions.go", false);
        };
        let tr = self.tr();
        let when = |v: &Version| Label::data(&session::moment(v.time, tr));
        let names = self.versions.iter().map(when).collect();
        let mut group = RadioGroup::new(Label::key("backup.versions.which"), names);
        for (i, v) in self.versions.iter().enumerate() {
            group = group.detail(i, self.whose(v));
        }
        self.head(page, "backup.versions.which")?;
        let group = group.layout(RadioLayout::Cards).selected(self.form.version);
        let group = self.ui.add(page, group)?;
        self.targets.push((group, Target::Version));
        let folders = chosen.folders.iter().map(|f| Label::key(area_key(f)));
        let folders = RadioGroup::new(Label::key("backup.versions.folder"), folders.collect());
        self.head(page, "backup.versions.folder")?;
        let folders = folders
            .layout(RadioLayout::Cards)
            .selected(self.form.folder);
        let folders = self.ui.add(page, folders)?;
        self.targets.push((folders, Target::Folder));
        self.text(page, Label::key("backup.versions.where"))?;
        self.end(page, "backup.versions.go", !chosen.folders.is_empty())
    }

    /// What is running, how far it is, and the way to end it.
    fn working(&mut self, page: NodeId) -> Done {
        let Some(job) = &self.job else {
            return Ok(());
        };
        let (title, share, stopping) = (running(&job.order), job.meter.share(), job.stopping());
        self.title(page, title)?;
        let mut bar = Progress::new(Label::key("backup.run.bar"));
        if let Some(share) = share {
            bar = bar.value(share);
        }
        self.bar = Some(self.ui.add(page, bar)?);
        let text = match stopping {
            true => "backup.run.stopping",
            false => "backup.run.what",
        };
        self.text(page, Label::key(text))?;
        let row = self.row(page, MainAlign::End)?;
        let stop = self.button(row, "backup.run.stop", ButtonVariant::Plain, Target::Stop)?;
        self.ui.set_disabled(stop, stopping)
    }

    /// The question before the window closes while something is running.
    fn ask(&mut self, root: NodeId) -> Done {
        let dialog = Dialog::new(Label::key("backup.close.title")).alert();
        let dialog = self.ui.add(root, dialog)?;
        self.text(dialog, Label::key("backup.close.what"))?;
        let row = self.row(dialog, MainAlign::End)?;
        self.button(
            row,
            "backup.close.quit",
            ButtonVariant::Danger,
            Target::Quit,
        )?;
        let on = self.button(row, "backup.close.on", ButtonVariant::Plain, Target::GoOn)?;
        self.ui.set_default_action(dialog, Some(on))?;
        self.ui.set_cancel_action(dialog, Some(on))?;
        self.ui.open_dialog(dialog)
    }
}
