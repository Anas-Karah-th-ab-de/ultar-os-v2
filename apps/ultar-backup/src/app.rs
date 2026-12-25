//! The window: a backup is set up or opened, the files are backed up and brought back, and what is
//! backed up is chosen. What takes a while runs as a [`Job`]; the window shows how far it is and
//! is asked by the program ([`BackupApp::poll`]) every moment.

use crate::job::{Job, Order, Outcome};
use crate::offer::{offers, Offer, Weights};
use crate::others::Other;
use crate::outside::{Known, Outside};
use crate::places::{area_of, stamp, Places, Stick, AREAS};
use crate::secret::Secret;
use crate::store::{Kept, Store};
use crate::vault::{Fault, Version, LEAST};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_i18n::{tz, Translator};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Label, Tone};

mod others;
mod view;

/// How often the window looks which drives there are and what the background program did.
const LOOK: Duration = Duration::from_secs(1);

/// What a node of the window is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    /// Set up a new backup.
    SetUp,
    /// Open one that is on a drive already.
    Other,
    /// Back to the first page.
    Back,
    /// The drive or the backup to choose, a radio group.
    Place,
    /// The passphrase.
    Words,
    /// The passphrase once more.
    Again,
    /// Do what the page is for: make the backup, open it, bring the files back.
    Go,
    /// Add a version now.
    Now,
    /// Look at the versions.
    Versions,
    /// The version, a radio group.
    Version,
    /// The folder of the version, a radio group.
    Folder,
    /// Read the whole backup and compare.
    Check,
    /// This area is backed up, a check row.
    Area(&'static str),
    /// Open the settings.
    Settings,
    /// Remove what this other device has in the backup (its place in the list): it asks first.
    Remove(usize),
    /// The question before it goes: remove it.
    Forget,
    /// The question before it goes: leave it there.
    Keep,
    /// End what is running.
    Stop,
    /// The question before the window closes: go on.
    GoOn,
    /// The question before the window closes: end it and close.
    Quit,
}

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// How it stands, or that there is no backup yet.
    #[default]
    Home,
    /// A new backup.
    SetUp,
    /// One that is on a drive already.
    Other,
    /// The versions.
    Versions,
}

/// What was typed and chosen on the page.
#[derive(Default)]
struct Form {
    /// The folder of the drive or the backup that is chosen. It stays chosen whatever else is
    /// put in or pulled out: its place in the list would stand for another one then.
    place: Option<PathBuf>,
    words: Secret,
    again: Secret,
    /// What is wrong with the first and the second field (text keys).
    wrong: (Option<&'static str>, Option<&'static str>),
    version: usize,
    folder: usize,
}

/// What the window looks at outside of itself.
#[derive(Default, PartialEq)]
struct Seen {
    kept: Kept,
    known: Known,
    sticks: Vec<Stick>,
    offers: Vec<Offer>,
    backups: Vec<PathBuf>,
    /// The device's backup is on a drive that is there.
    there: bool,
    /// The background program is at it.
    elsewhere: bool,
}

/// A line that says what happened.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// Good or bad.
    pub tone: Tone,
    /// What.
    pub text: Label,
}

/// What the person wants of the window itself.
#[derive(Default)]
struct Wish {
    /// To close it: it asks first, something is running.
    ask: bool,
    /// To close it once that has ended.
    close: bool,
    /// To see the settings.
    settings: bool,
    /// To remove what this device has in the backup: it asks first.
    remove: Option<Other>,
}

/// The window of the app.
pub struct BackupApp {
    /// The widget tree (the program swaps it into its window).
    pub ui: Ui,
    store: Store,
    places: Places,
    outside: Outside,
    seen: Seen,
    looked: Instant,
    page: Page,
    form: Form,
    versions: Vec<Version>,
    /// What the areas hold, while a new backup is set up.
    weights: Weights,
    job: Option<Job>,
    notice: Option<Notice>,
    wish: Wish,
    targets: Vec<(NodeId, Target)>,
    bar: Option<NodeId>,
}

impl BackupApp {
    /// The window over what the device keeps in `store` and the areas in `places`.
    pub fn new(
        ui: Ui,
        store: Store,
        places: Places,
        outside: Outside,
    ) -> Result<BackupApp, UiError> {
        let mut app = BackupApp {
            ui,
            store,
            places,
            outside,
            seen: Seen::default(),
            looked: Instant::now(),
            page: Page::Home,
            form: Form::default(),
            versions: Vec::new(),
            weights: Weights::default(),
            job: None,
            notice: None,
            wish: Wish::default(),
            targets: Vec::new(),
            bar: None,
        };
        app.seen = app.look();
        app.build()?;
        Ok(app)
    }

    /// What the window shows.
    pub fn page(&self) -> Page {
        self.page
    }

    /// What it says happened.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// What is running.
    pub fn job(&self) -> Option<&Job> {
        self.job.as_ref()
    }

    /// The versions that were read.
    pub fn versions(&self) -> &[Version] {
        &self.versions
    }

    /// The node for `target`.
    pub fn node(&self, target: Target) -> Option<NodeId> {
        let mut nodes = self.targets.iter();
        nodes.find(|(_, t)| *t == target).map(|(n, _)| *n)
    }

    /// Everything in the window that can be used.
    pub fn targets(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.targets.iter().map(|(n, _)| *n)
    }

    fn look(&self) -> Seen {
        let (kept, known) = (self.store.read(), self.outside.known());
        let sticks = self.places.sticks();
        Seen {
            there: self.places.backup(&kept.name).is_some(),
            elsewhere: self.job.is_none() && self.store.busy(),
            offers: offers(&sticks, &known),
            sticks,
            backups: self.places.backups(),
            known,
            kept,
        }
    }

    fn tr(&self) -> &Translator {
        self.ui.translator()
    }

    /// What the drive that holds `path` is called.
    fn called(&self, path: &Path) -> String {
        let mut above = path.ancestors();
        let sticks = &self.seen.sticks;
        let stick = above.find(|a| sticks.iter().any(|s| s.root == *a));
        self.seen.known.called(stick.unwrap_or(path), self.tr())
    }

    /// What the chosen areas hold; `None`: not counted yet.
    fn needs(&self) -> Option<u64> {
        self.weights.of(self.chosen_areas())
    }

    /// The areas that are backed up.
    fn chosen_areas(&self) -> impl Iterator<Item = &'static str> + '_ {
        let left_out = |a: &&str| self.seen.kept.skipped.iter().any(|s| s == a);
        let areas = self.places.areas().into_iter();
        areas.filter(move |a| !left_out(a))
    }

    /// What the chosen areas need where `offer` has too little room.
    fn too_small(&self, offer: &Offer) -> Option<u64> {
        self.needs().filter(|needs| *needs > offer.free)
    }

    /// The drive that is chosen and large enough.
    fn drive(&self) -> Option<&Offer> {
        let chosen = self.form.place.as_ref()?;
        let offer = self.seen.offers.iter().find(|o| o.root == *chosen)?;
        self.too_small(offer).is_none().then_some(offer)
    }

    /// The person chose the drive or the backup at place `i` of the list.
    fn choose(&mut self, i: usize) {
        let place = match self.page {
            Page::Other => self.seen.backups.get(i).cloned(),
            _ => self.seen.offers.get(i).map(|o| o.root.clone()),
        };
        self.form.place = place.or(self.form.place.take());
    }

    /// Looks what changed outside and how far the job is. `false`: the window may close now.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        // the news wait for the person's hand (the bar goes on): the buttons name what they are for
        // by its place in what the window looked at last
        let busy = self.ui.is_busy();
        if let Some(end) = self.job.as_ref().filter(|_| !busy).and_then(Job::take) {
            let job = self.job.take();
            self.ended(job.map(|j| j.order), end);
            self.seen = self.look();
            self.build()?;
            return Ok(!self.wish.close);
        }
        if !busy && self.weights.poll() {
            self.build()?;
        }
        if let (Some(job), Some(bar)) = (&self.job, self.bar) {
            let share = job.meter.share();
            if self.ui.progress(bar)? != share {
                self.ui.set_progress(bar, share)?;
            }
        } else if !busy && self.looked.elapsed() >= LOOK {
            self.looked = Instant::now();
            let seen = self.look();
            if seen != self.seen {
                self.seen = seen;
                self.build()?;
            }
        }
        Ok(true)
    }

    fn start(&mut self, order: Order) {
        let plan = &self.seen.known.plan;
        self.notice = None;
        self.job = Some(Job::start(order, &self.store, &self.places, plan));
    }

    fn say(&mut self, tone: Tone, text: Label) {
        self.notice = Some(Notice { tone, text });
    }

    fn ended(&mut self, order: Option<Order>, end: Result<Outcome, Fault>) {
        self.wish.ask = false;
        match end {
            Ok(Outcome::Backed(done)) => {
                let files = done.version.files as i64;
                self.home();
                self.say(
                    Tone::Success,
                    Label::key_count("backup.done", "count", files),
                );
            }
            Ok(Outcome::Versions(mut versions)) => {
                // the areas in the order they are shown everywhere
                let place = |f: &PathBuf| AREAS.iter().position(|a| area_of(f) == Some(*a));
                for version in &mut versions {
                    version
                        .folders
                        .sort_by_key(|f| place(f).unwrap_or(AREAS.len()));
                }
                self.versions = versions;
                self.form = Form::default();
                self.page = Page::Versions;
            }
            Ok(Outcome::Back(to)) => {
                let folder = to.file_name().unwrap_or_default().to_string_lossy();
                let text = Label::key_with("backup.back.done", &[("folder", &folder)]);
                self.say(Tone::Success, text);
            }
            Ok(Outcome::Whole) => self.say(Tone::Success, Label::key("backup.check.whole")),
            Ok(Outcome::Gone(versions)) => {
                let gone = Label::key_count("backup.others.gone", "count", versions as i64);
                self.say(Tone::Success, gone);
            }
            // the passphrase is said where it was typed
            Err(Fault::Passphrase) if matches!(order, Some(Order::Unlock { .. })) => {
                self.form.wrong.0 = Some(Fault::Passphrase.key());
            }
            Err(Fault::Stopped) => {
                self.home();
                self.say(Tone::Info, Label::key(Fault::Stopped.key()));
            }
            Err(fault) => {
                // the backup was made, only its first run was not whole: it is there now
                if self.store.read().name != self.seen.kept.name {
                    self.home();
                }
                self.say(Tone::Danger, Label::key(fault.key()));
            }
        }
    }

    fn home(&mut self) {
        self.weights.end();
        self.page = Page::Home;
        self.form = Form::default();
        self.versions.clear();
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            let hit = self.targets.iter().find(|(n, _)| *n == action.node);
            let Some((node, target)) = hit.copied() else {
                continue;
            };
            match (target, action.kind) {
                (Target::Words | Target::Again, ActionKind::TextChanged) => {
                    self.typed(target, node)?;
                }
                (Target::Words | Target::Again, ActionKind::Submitted) => self.press(Target::Go)?,
                (Target::Place, ActionKind::Selected(i)) => {
                    self.choose(i);
                    self.build()?;
                }
                (Target::Folder, ActionKind::Selected(i)) => self.form.folder = i,
                (Target::Version, ActionKind::Selected(i)) => {
                    (self.form.version, self.form.folder) = (i, 0);
                    self.build()?;
                }
                (Target::Area(area), ActionKind::Toggled(on)) => self.leave_out(area, !on)?,
                (target, ActionKind::Activated) => self.press(target)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn typed(&mut self, target: Target, node: NodeId) -> Result<(), UiError> {
        let text = Secret::new(self.ui.text(node)?);
        match target {
            Target::Words => self.form.words = text,
            _ => self.form.again = text,
        }
        self.form.wrong = (None, None);
        for field in [Target::Words, Target::Again] {
            if let Some(field) = self.node(field) {
                self.ui.set_error(field, None)?;
            }
        }
        Ok(())
    }

    fn leave_out(&mut self, area: &'static str, out: bool) -> Result<(), UiError> {
        let kept = self.store.change(|k| {
            k.skipped.retain(|a| a != area);
            if out {
                k.skipped.push(area.to_owned());
            }
        });
        match kept {
            Ok(kept) => self.seen.kept = kept,
            Err(_) => self.say(Tone::Danger, Label::key(Fault::Files.key())),
        }
        self.build()
    }

    fn press(&mut self, target: Target) -> Result<(), UiError> {
        match target {
            Target::SetUp => self.turn_to(Page::SetUp),
            Target::Other => self.turn_to(Page::Other),
            Target::Back => self.home(),
            Target::Go => self.go(),
            Target::Now => self.start(Order::Run),
            Target::Versions => self.start(Order::List),
            Target::Check => self.start(Order::Check),
            Target::Settings => self.wish.settings = true,
            Target::Remove(i) => self.wish.remove = self.seen.kept.others.get(i).cloned(),
            Target::Keep => return self.leave_there(),
            Target::Forget => {
                if let Some(other) = self.wish.remove.take() {
                    self.start(Order::Forget(other.ids));
                }
            }
            Target::Stop => {
                if let Some(job) = &self.job {
                    job.stop();
                }
            }
            Target::GoOn => self.wish.ask = false,
            Target::Quit => {
                (self.wish.ask, self.wish.close) = (false, true);
                return self.press(Target::Stop);
            }
            _ => {}
        }
        self.build()
    }

    fn turn_to(&mut self, page: Page) {
        self.home();
        self.notice = None;
        self.page = page;
        if page == Page::SetUp {
            self.weights = Weights::count(&self.places);
        }
    }

    /// What the page is for.
    fn go(&mut self) {
        match self.page {
            Page::SetUp => self.create(),
            Page::Other => self.unlock(),
            Page::Versions => self.restore(),
            Page::Home => {}
        }
    }

    fn create(&mut self) {
        let words = &self.form.words;
        self.form.wrong = match () {
            () if words.show().chars().count() < LEAST => (Some("backup.setup.short"), None),
            () if *words != self.form.again => (None, Some("backup.setup.differ")),
            () => (None, None),
        };
        let (Some(drive), (None, None)) = (self.drive(), self.form.wrong) else {
            return;
        };
        let order = Order::Create {
            drive: drive.root.clone(),
            called: self.called(&drive.root),
            passphrase: words.clone(),
        };
        self.start(order);
    }

    fn unlock(&mut self) {
        let Some(dir) = self.form.place.clone() else {
            return;
        };
        if self.form.words.show().is_empty() {
            self.form.wrong.0 = Some("backup.other.empty");
            return;
        }
        let order = Order::Unlock {
            called: self.called(&dir),
            dir,
            passphrase: self.form.words.clone(),
        };
        self.start(order);
    }

    fn restore(&mut self) {
        let Some(version) = self.versions.get(self.form.version) else {
            return;
        };
        let Some(folder) = version.folders.get(self.form.folder) else {
            return;
        };
        let area = Label::key(area_key(folder)).resolve(self.tr()).into_owned();
        let date = stamp(version.time, tz::session_offset(version.time));
        let order = Order::Restore {
            version: version.id.clone(),
            folder: folder.clone(),
            to: format!("{area} {date}"),
        };
        self.start(order);
    }

    /// Whether the person wants to see the settings: the program opens them, once
    /// ([`BackupApp::open_settings`]).
    pub fn wants_settings(&mut self) -> bool {
        std::mem::take(&mut self.wish.settings)
    }

    /// Opens the settings; `token` is the compositor's for the press.
    pub fn open_settings(&self, token: Option<u64>) {
        self.outside.open_settings(token);
    }

    /// The person wants to close the window. `true`: it may close; otherwise it asks first,
    /// because something is running.
    pub fn close(&mut self) -> Result<bool, UiError> {
        if self.job.is_none() {
            return Ok(true);
        }
        self.wish.ask = !self.wish.close;
        self.build()?;
        Ok(false)
    }
}

/// The text key of what the folder of a version is.
fn area_key(folder: &Path) -> String {
    match area_of(folder) {
        Some(area) => format!("backup.area.{area}"),
        None => "backup.area.other".to_owned(),
    }
}
