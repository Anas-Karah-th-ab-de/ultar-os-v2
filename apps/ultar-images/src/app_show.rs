//! The slide show (part of [`crate::app::ImagesApp`]): the pictures of the folder one after the
//! other, alone on a black full screen, each for a few seconds, from the last one on to the
//! first again. The next picture is read while the one before is still shown; one that cannot
//! be read is left out. The controls come when the pointer moves, a key is pressed or a finger
//! taps, and go again by themselves; without a pause the screen stays lit.

use crate::app::{ImagesApp, Shown};
use crate::change;
use crate::load::{Loading, What};
use crate::place::Place;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, IconButton, Label, PixelArea, Select, Toast, Tone};
use ultar_ui::Point;

/// How long a picture may be shown, in seconds.
pub const TIMES: [u64; 5] = [3, 5, 10, 30, 60];
/// The time at the start (an index of [`TIMES`]).
const USUAL: usize = 1;
/// How long the controls stay without anybody moving.
const CONTROLS: Duration = Duration::from_secs(3);
/// A finger that went so far sideways turns to the next picture (points).
const SWIPE: f32 = 60.0;
/// Id of the toast "none of the pictures can be shown".
const TOAST: u32 = 5;

/// A button of the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowCommand {
    /// The picture before.
    Prev,
    /// Pause and go on.
    Pause,
    /// The picture after.
    Next,
    /// Back to the window.
    End,
}

/// The slide show that runs.
pub(crate) struct Show {
    /// The time of a picture (an index of [`TIMES`]).
    time: usize,
    paused: bool,
    /// When the next picture is due.
    due: Instant,
    /// Until when the controls are shown.
    until: Instant,
    /// The picture being read, by its place in the folder's list, and which way it goes.
    next: Option<(usize, isize, Loading)>,
    /// How many in a row could not be read.
    skipped: usize,
    /// Where a finger went down.
    pressed: Option<Point>,
    controls: bool,
    buttons: Vec<(NodeId, ShowCommand)>,
    times: Option<NodeId>,
}

impl Show {
    fn time(&self) -> Duration {
        Duration::from_secs(TIMES[self.time.min(TIMES.len() - 1)])
    }
}

impl ImagesApp {
    /// The slide show runs: the window fills the screen.
    pub fn showing(&self) -> bool {
        self.tools.show.is_some()
    }

    /// The screen must not get dark although nobody touches anything.
    pub fn keeps_lit(&self) -> bool {
        self.tools.show.as_ref().is_some_and(|s| !s.paused)
    }

    /// The controls of the slide show are on the screen.
    pub fn show_controls(&self) -> bool {
        self.tools.show.as_ref().is_some_and(|s| s.controls)
    }

    /// The node of a button of the controls.
    pub fn show_button(&self, command: ShowCommand) -> Option<NodeId> {
        let found = self.tools.show.as_ref()?.buttons.iter();
        found.clone().find(|(_, c)| *c == command).map(|(n, _)| *n)
    }

    /// The list of the times.
    pub fn show_times(&self) -> Option<NodeId> {
        self.tools.show.as_ref()?.times
    }

    /// Starts with the picture shown (or the first that can be).
    pub(crate) fn start_show(&mut self) -> Result<(), UiError> {
        let now = Instant::now();
        self.text.reset();
        self.tools.changes = Default::default();
        self.tools.show = Some(Show {
            time: USUAL,
            paused: false,
            due: now + Duration::from_secs(TIMES[USUAL]),
            until: now + CONTROLS,
            next: None,
            skipped: 0,
            pressed: None,
            controls: true,
            buttons: Vec::new(),
            times: None,
        });
        self.rebuild()
    }

    /// Ends it; the picture shown last is the window's again, whole.
    pub(crate) fn end_show(&mut self) -> Result<(), UiError> {
        self.tools.show = None;
        if let Some(place) = self.folder.place.clone() {
            self.start(place);
        }
        self.rebuild()
    }

    /// Goes on `by` one picture in the folder, around its ends.
    pub(crate) fn show_step(&mut self, by: isize) {
        let from = self.tools.show.as_ref().and_then(|s| s.next.as_ref());
        let at = from.map(|n| n.0).or_else(|| self.at());
        let count = self.folder.siblings.len();
        let next = (at.unwrap_or(0) as isize + by).rem_euclid(count.max(1) as isize) as usize;
        let Some(name) = self.folder.siblings.get(next).cloned() else {
            return;
        };
        let folder = self.folder.place.as_ref().map(|p| p.folder.clone());
        let place = Place {
            folder: folder.unwrap_or_default(),
            name,
        };
        self.slim();
        let what = What::Place(self.folder.areas.clone(), place);
        let painter = self.tools.painter.clone();
        let loading = Loading::start(what, painter, self.inline_work);
        if let Some(show) = &mut self.tools.show {
            show.next = Some((next, by, loading));
        }
    }

    /// The place of the picture shown in the folder's list.
    fn at(&self) -> Option<usize> {
        self.position().map(|(_, index, _)| index - 1)
    }

    /// Moves the show on to the moment `now`; `true` when the window changed.
    pub fn play_show(&mut self, now: Instant) -> Result<bool, UiError> {
        if self.take_next(now)? {
            return Ok(true);
        }
        let times = self.show_times();
        let open = times.is_some_and(|t| self.ui.is_open(t));
        let Some(show) = &mut self.tools.show else {
            return Ok(false);
        };
        if !show.paused && show.next.is_none() && now >= show.due {
            self.show_step(1);
            // (read on this thread in tests: it is there already)
            return self.take_next(now);
        }
        // a pause keeps the controls: how else would it end
        let controls = show.paused || open || now < show.until;
        let changed = controls != show.controls;
        show.controls = controls;
        if changed {
            self.rebuild()?;
        }
        Ok(changed)
    }

    /// Shows the next picture once it is read.
    fn take_next(&mut self, now: Instant) -> Result<bool, UiError> {
        let count = self.folder.siblings.len();
        let Some(show) = &mut self.tools.show else {
            return Ok(false);
        };
        let Some((at, by, loading)) = &show.next else {
            return Ok(false);
        };
        let (at, by) = (*at, *by);
        let Some(read) = loading.take() else {
            return Ok(false);
        };
        if read.is_err() {
            show.skipped += 1;
            if show.skipped >= count {
                let none = Toast::new(TOAST, Tone::Danger, Label::key("images.show.none"));
                self.end_show()?;
                self.ui.show_toast(none)?;
                return Ok(true);
            }
            self.show_step(by);
            return self.take_next(now);
        }
        (show.next, show.skipped) = (None, 0);
        show.due = now + show.time();
        if let Some(name) = self.folder.siblings.get(at).cloned() {
            if let Some(place) = &mut self.folder.place {
                place.name = name;
            }
        }
        self.serial += 1;
        self.show(read);
        self.rebuild()?;
        Ok(true)
    }

    /// Keeps the picture shown only in the size of the screen while the next one is read: two
    /// of the largest pictures at once would take more memory than the app has.
    fn slim(&mut self) {
        let (Shown::Picture(picture), Some(area)) = (&self.shown.clone(), self.area()) else {
            return;
        };
        let scale = self.view.scale((picture.width, picture.height), area);
        if scale < 1.0 && self.playing.is_none() {
            let size = |edge: u32| ((edge as f32 * scale).round() as u32).max(1);
            let small = change::smaller(picture, size(picture.width), size(picture.height));
            self.shown = Shown::Picture(Arc::new(small));
        }
    }

    /// The picture alone, and the controls over it while they are wanted.
    pub(crate) fn build_show(&mut self) -> Result<(), UiError> {
        self.ui
            .set_root_flex(Flex::stack().main(MainAlign::Center).cross(CrossAlign::End));
        let root = self.ui.root();
        let area = PixelArea::new(Label::key("images.picture"));
        self.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
        let Some(show) = &mut self.tools.show else {
            return Ok(());
        };
        show.buttons.clear();
        show.times = None;
        let (paused, time) = (show.paused, show.time);
        if show.controls {
            self.controls(root, paused, time)?;
        }
        self.redraw()
    }

    fn controls(&mut self, root: NodeId, paused: bool, time: usize) -> Result<(), UiError> {
        // (the bar stands off the edge of the screen)
        let room = self.ui.add(
            root,
            Flex::column().padding(Padding::symmetric(Space::S8, Space::S24)),
        )?;
        let row = Flex::row()
            .padding(Padding::all(Space::S8))
            .gap(Space::S4)
            .cross(CrossAlign::Center);
        let bar = self.ui.add(room, Card::new().flex(row).floating())?;
        let pause = if paused {
            (IconId::Play, "images.show.go_on")
        } else {
            (IconId::Pause, "images.show.pause")
        };
        // the signs point the way the line runs
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let (prev, next) = if rtl {
            (IconId::Next, IconId::Prev)
        } else {
            (IconId::Prev, IconId::Next)
        };
        for (command, (icon, key)) in [
            (ShowCommand::Prev, (prev, "images.prev")),
            (ShowCommand::Pause, pause),
            (ShowCommand::Next, (next, "images.next")),
        ] {
            self.control(bar, command, icon, key)?;
        }
        let seconds = |s: &u64| Label::key_count("images.show.seconds", "count", *s as i64);
        let names = TIMES.iter().map(seconds).collect();
        let select = Select::new(Label::key("images.show.time"), names).fit();
        let select = self.ui.add(bar, select.selected(time))?;
        if let Some(show) = &mut self.tools.show {
            show.times = Some(select);
        }
        self.control(bar, ShowCommand::End, IconId::Close, "images.show.end")
    }

    fn control(
        &mut self,
        bar: NodeId,
        command: ShowCommand,
        icon: IconId,
        key: &str,
    ) -> Result<(), UiError> {
        let node = self.ui.add(bar, IconButton::new(icon, Label::key(key)))?;
        if let Some(show) = &mut self.tools.show {
            show.buttons.push((node, command));
        }
        Ok(())
    }

    /// An action of the controls; `false`: not one of them.
    pub(crate) fn show_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let Some(show) = &mut self.tools.show else {
            return Ok(false);
        };
        show.until = Instant::now() + CONTROLS;
        if show.times == Some(action.node) {
            if let ActionKind::Selected(i) = action.kind {
                show.time = i.min(TIMES.len() - 1);
                show.due = Instant::now() + show.time();
            }
            return Ok(true);
        }
        let hit = show.buttons.iter().find(|(n, _)| *n == action.node);
        let (Some((_, command)), ActionKind::Activated) = (hit.copied(), action.kind) else {
            return Ok(false);
        };
        self.show_run(command)?;
        Ok(true)
    }

    fn show_run(&mut self, command: ShowCommand) -> Result<(), UiError> {
        let now = Instant::now();
        match command {
            ShowCommand::Prev => self.show_step(-1),
            ShowCommand::Next => self.show_step(1),
            ShowCommand::End => return self.end_show(),
            ShowCommand::Pause => {
                if let Some(show) = &mut self.tools.show {
                    show.paused = !show.paused;
                    show.due = now + show.time();
                }
                return self.rebuild();
            }
        }
        self.take_next(now).map(|_| ())
    }

    /// Shows the controls for a while.
    fn wake(&mut self) -> Result<(), UiError> {
        let Some(show) = &mut self.tools.show else {
            return Ok(());
        };
        show.until = Instant::now() + CONTROLS;
        if show.controls {
            return Ok(());
        }
        show.controls = true;
        self.rebuild()
    }

    /// A key during the show: the arrows step, Space pauses, Escape and F5 end it.
    pub(crate) fn show_key(&mut self, key: Key) -> Result<(), UiError> {
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let command = match key {
            Key::Escape | Key::F(5) => ShowCommand::End,
            Key::Space => ShowCommand::Pause,
            Key::ArrowRight if rtl => ShowCommand::Prev, // physical
            Key::ArrowLeft if rtl => ShowCommand::Next,  // physical
            Key::ArrowRight | Key::PageDown => ShowCommand::Next, // physical
            Key::ArrowLeft | Key::PageUp => ShowCommand::Prev, // physical
            _ => return self.wake(),
        };
        self.show_run(command)
    }

    /// The pointer or a finger during the show: any move brings the controls, a finger
    /// swept sideways steps.
    pub(crate) fn show_event(&mut self, event: Event) -> Result<(), UiError> {
        let Some(show) = &mut self.tools.show else {
            return Ok(());
        };
        match event {
            Event::TouchDown { pos, .. } => show.pressed = Some(pos),
            Event::TouchUp { pos, .. } => {
                let went = show.pressed.take().map_or(0.0, |from| pos.x - from.x);
                if went.abs() < SWIPE {
                    return self.wake();
                }
                // the next picture lies towards the end of the line: a finger pulls it in
                let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
                let forward = (went < 0.0) != rtl;
                self.show_run(if forward {
                    ShowCommand::Next
                } else {
                    ShowCommand::Prev
                })?;
            }
            Event::PointerMove { .. } | Event::PointerDown { .. } | Event::Scroll { .. } => {
                return self.wake();
            }
            _ => {}
        }
        Ok(())
    }

    /// How long the window may wait before the show changes something, at most `most`.
    pub(crate) fn show_wait(&self, most: Duration) -> Duration {
        let Some(show) = &self.tools.show else {
            return most;
        };
        if show.next.is_some() {
            return most;
        }
        let now = Instant::now();
        let mut wait = most;
        if !show.paused {
            wait = wait.min(show.due.saturating_duration_since(now));
        }
        if show.controls && !show.paused {
            wait = wait.min(show.until.saturating_duration_since(now));
        }
        wait.max(Duration::from_millis(5))
    }
}
