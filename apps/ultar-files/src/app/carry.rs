//! Dragging items ([`crate::carry`]) and looking at the folder shown, which another window of
//! Files or another app may change.

use super::App;
use crate::action::{Effect, Target};
use crate::carry;
use crate::fs::{Entry, Loc};
use std::time::{Duration, Instant};
use ultar_ui::event::Event;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::Point;

/// What goes on between this window and others.
#[derive(Default)]
pub(crate) struct Between {
    /// A copy out of a separated area whose bytes are under way (`crate::outer`).
    pub(crate) imports: super::outer::Imports,
    /// Where the items of another window were let go, until they are read.
    landing: Option<Target>,
    watch: Watch,
    /// The text of a picture, read by the service for that.
    pub(crate) text: super::text::PictureText,
}

/// How often the folder shown is looked at.
const EVERY: Duration = Duration::from_secs(1);
/// How often it is listed after items were dragged from it to another window: that one does the
/// work, and a file system that keeps no time for its folders does not say that they are gone.
const LOOKS: u8 = 10;

/// A folder changed at most so many seconds ago is listed once more: another change in the same
/// tick of its file system's clock (some milliseconds, on a stick two seconds) leaves its time as
/// it is.
const FRESH: i64 = 3;

/// When a folder was changed last: seconds, and the part below.
type Stamp = (i64, i64);
/// Two folders, and the time of each.
type Seen = ([Option<Loc>; 2], [Option<Stamp>; 2]);

#[derive(Default)]
struct Watch {
    /// The folder shown, the one of the other side, and their times when they were listed.
    seen: Option<Seen>,
    /// One of them had changed only just then ([`FRESH`]).
    fresh: bool,
    /// Nothing is looked at before.
    next: Option<Instant>,
    /// So many times more it is listed whatever its time says.
    looks: u8,
}

impl App {
    /// The selected items were let go on the node `to` of this window.
    pub(super) fn dropped(&mut self, to: NodeId) -> Vec<Effect> {
        self.read_selection();
        let Some(target) = self.built.targets.get(&to).cloned() else {
            return Vec::new();
        };
        carry::dropped(&self.state, carry::items(&self.state), &target)
    }

    /// The items that are being dragged, once the pointer has left the window with them: for
    /// another window of Files ([`carry::ITEMS`]).
    pub fn dragged_out(&mut self) -> Option<Vec<u8>> {
        let node = self.ui.dragged_out()?;
        let tile = matches!(self.built.targets.get(&node), Some(Target::Item(_)));
        if !(tile || self.built.items == Some(node)) {
            return None;
        }
        self.read_selection();
        let items = carry::items(&self.state);
        let sent = !items.is_empty() && items.len() <= carry::MAX_ITEMS;
        sent.then(|| carry::write(&items))
    }

    /// Something from another window is over this one at `pos`: whether it takes it there. The
    /// place shows it as under a resting pointer. Only items of Files are taken, and only from
    /// Files (`own_app`, as the compositor says).
    pub fn drag_over(&mut self, pos: Point, types: &[String], own_app: bool) -> bool {
        self.ui.handle(Event::PointerMove { pos });
        let items = own_app && types.iter().any(|t| t == carry::ITEMS);
        let target = self.target_at(pos).filter(|_| items);
        target.is_some_and(|t| carry::takes(&self.state, &t))
    }

    /// It left the window again.
    pub fn drag_gone(&mut self) {
        self.ui.handle(Event::PointerLeave);
    }

    /// It is let go at `pos`: whether the window wants the items; they come with
    /// [`App::drag_data`].
    pub fn drag_landed(&mut self, pos: Point, types: &[String], own_app: bool) -> bool {
        let takes = self.drag_over(pos, types, own_app);
        self.between.landing = self.target_at(pos).filter(|_| takes);
        takes
    }

    /// The items that were let go here (`None`: the window they come from is gone).
    pub fn drag_data(&mut self, data: Option<&[u8]>) -> Result<(), UiError> {
        let Some(target) = self.between.landing.take() else {
            return Ok(());
        };
        let items = data.and_then(carry::read).unwrap_or_default();
        let effects = carry::dropped(&self.state, items, &target);
        self.finish(effects, false)
    }

    /// The drag that began here is over; `taken`: another window does something with the items.
    pub fn drag_ended(&mut self, taken: bool) {
        if taken {
            self.between.watch.looks = LOOKS;
        }
    }

    fn target_at(&mut self, pos: Point) -> Option<Target> {
        let node = self.ui.drop_target(pos)?;
        self.built.targets.get(&node).cloned()
    }

    /// The folders shown, with the time of each.
    fn stamps(&self) -> ([Option<Loc>; 2], [Option<Stamp>; 2]) {
        let s = &self.state;
        let other = s.sides.other.as_ref().map(|d| d.pane.folder.clone());
        let folders = [Some(s.folder.clone()), other];
        let time = |folder: &Option<Loc>| {
            let dir = self.fs.dir(folder.as_ref()?).ok()?;
            let stat = rustix::fs::fstat(&dir).ok()?;
            Some((stat.st_mtime, i64::try_from(stat.st_mtime_nsec).ok()?))
        };
        let times = [time(&folders[0]), time(&folders[1])];
        (folders, times)
    }

    /// The folder is about to be listed: only what changes after this is news.
    pub(super) fn looked_at(&mut self) {
        let seen = self.stamps();
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now = since.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let lately = |t: &Option<Stamp>| t.is_some_and(|(at, _)| (now - at).abs() <= FRESH);
        self.between.watch.fresh = seen.1.iter().any(lately);
        self.between.watch.seen = Some(seen);
    }

    /// The entries of the folders shown.
    fn entries(&self) -> Vec<Entry> {
        let other = self.state.sides.other.iter().flat_map(|d| &d.pane.items);
        let items = self.state.items.iter().chain(other);
        items.map(|i| i.entry.clone()).collect()
    }

    /// Lists the folder shown again when somebody else changed it; `true`: it holds something
    /// else now. Not in the middle of a question, a job, a press or an open menu – then later.
    pub(crate) fn poll_folder(&mut self) -> bool {
        let now = Instant::now();
        let s = &self.state;
        let page = s.sides.over.page != crate::overview::Page::Folder;
        let busy = s.job.is_some() || s.dialog.is_some() || self.ui.is_busy();
        let early = self.between.watch.next.is_some_and(|t| now < t);
        if early || busy || page || s.folder.area.is_outer() {
            return false;
        }
        self.between.watch.next = Some(now + EVERY);
        let wanted = self.between.watch.looks > 0 || self.between.watch.fresh;
        if !wanted && self.between.watch.seen.as_ref() == Some(&self.stamps()) {
            return false;
        }
        self.between.watch.looks = self.between.watch.looks.saturating_sub(1);
        let before = self.entries();
        self.reload();
        // a large folder that changes all the time takes a tenth of the time, not all of it
        let pause = (now.elapsed() * 10).max(EVERY);
        self.between.watch.next = Some(Instant::now() + pause);
        before != self.entries()
    }
}
