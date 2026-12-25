//! What the shell says of the windows of the apps (`shell.windows`), kept for each app from its
//! start on. With it the launcher tells an app that crashed from one the person closed, and one
//! that never opened from one that was in use ([`crate::unexpected`]).

use crate::appid::AppId;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use ultar_bus::messages::shell::ShellWindows;

/// An app whose last window went away longer than this before its end was closed, by the person
/// or by itself: how it ends then is nothing to tell. (When an app crashes, its windows go with
/// it.)
const AWAY: Duration = Duration::from_secs(3);
/// An app that ends without ever having shown a window "could not be opened" up to this long
/// after its start: an Android app on a slow device takes a minute and more to open.
const OPENING: Duration = Duration::from_secs(180);
/// The person is told about an app at most once in this time.
const ONCE_IN: Duration = Duration::from_secs(60);

/// What the end of an app nobody asked to end was for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// It was in use and is gone.
    Crashed,
    /// It never showed a window.
    NeverOpened,
}

/// The windows of one run of an app.
#[derive(Clone, Copy, Debug, Default)]
struct Run {
    /// It showed one.
    shown: bool,
    /// It was asked to close all it has, or had when they went away.
    closing: bool,
    /// The last one went away then.
    away: Option<Instant>,
}

/// The windows of the apps, each since its start, and whom the person heard about.
#[derive(Debug, Default)]
pub(crate) struct Windows {
    runs: BTreeMap<AppId, Run>,
    told: BTreeMap<AppId, Instant>,
}

impl Windows {
    /// `app` starts: what was said of its windows before counts no more.
    pub(crate) fn starts(&mut self, app: &AppId) {
        self.runs.insert(app.clone(), Run::default());
    }

    /// The shell said which apps have windows now.
    pub(crate) fn report(&mut self, said: &ShellWindows, now: Instant) {
        for (app, run) in &mut self.runs {
            let named = |set: &[String]| set.iter().any(|a| a == app.as_str());
            if named(&said.open) {
                *run = Run {
                    shown: true,
                    closing: named(&said.closing),
                    away: None,
                };
            } else if run.shown {
                run.away = run.away.or(Some(now));
            }
        }
    }

    /// What the end of `app` at `ended`, after it `ran` so long, was for the person; `None`:
    /// what they wanted – they had closed it.
    pub(crate) fn fate(&self, app: &AppId, ran: Duration, ended: Instant) -> Option<Fate> {
        let run = self.runs.get(app).copied().unwrap_or_default();
        if !run.shown {
            let opening = ran < OPENING;
            return Some(if opening {
                Fate::NeverOpened
            } else {
                Fate::Crashed
            });
        }
        let long_away = |at| ended.saturating_duration_since(at) > AWAY;
        (!run.closing && !run.away.is_some_and(long_away)).then_some(Fate::Crashed)
    }

    /// Whether the person may be told about `app` at `now`. Then they count as told.
    pub(crate) fn may_tell(&mut self, app: &AppId, now: Instant) -> bool {
        self.told
            .retain(|_, at| now.saturating_duration_since(*at) < ONCE_IN);
        if self.told.contains_key(app) {
            return false;
        }
        self.told.insert(app.clone(), now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::shell::WindowOf;

    const SOON: Duration = Duration::from_secs(20);

    fn id(app: &str) -> AppId {
        AppId::new(app).unwrap()
    }

    /// What the shell says of one window of the editor.
    fn window(minimised: bool, closing: bool) -> ShellWindows {
        ShellWindows::of_windows(&[WindowOf {
            app: "editor",
            minimised,
            closing,
        }])
    }

    fn started() -> (Windows, AppId, Instant) {
        let (mut windows, editor) = (Windows::default(), id("editor"));
        windows.starts(&editor);
        (windows, editor, Instant::now())
    }

    #[test]
    fn an_app_that_never_showed_a_window_could_not_be_opened() {
        let (mut windows, editor, t0) = started();
        let fate = |w: &Windows, ran| w.fate(&editor, ran, t0 + ran);
        assert_eq!(fate(&windows, SOON), Some(Fate::NeverOpened));
        // the window of another app is not its own
        windows.report(&ShellWindows::of(["files"]), t0);
        assert_eq!(fate(&windows, SOON), Some(Fate::NeverOpened));
        // one that ran for long without any did open – for whatever it does
        assert_eq!(fate(&windows, OPENING), Some(Fate::Crashed));
        windows.report(&window(false, false), t0);
        assert_eq!(fate(&windows, SOON), Some(Fate::Crashed));
        // the next start begins anew
        windows.starts(&editor);
        assert_eq!(fate(&windows, SOON), Some(Fate::NeverOpened));
    }

    #[test]
    fn an_app_that_was_closed_ends_as_the_person_wanted() {
        let (mut windows, editor, t0) = started();
        let fate = |w: &Windows, at| w.fate(&editor, at - t0, at);
        // a crash takes the window along; whichever is heard first
        windows.report(&window(false, false), t0);
        windows.report(&ShellWindows::default(), t0 + SOON);
        assert_eq!(fate(&windows, t0 + SOON), Some(Fate::Crashed));
        // it was put away, not closed: still there
        windows.report(&window(true, false), t0);
        assert_eq!(fate(&windows, t0 + SOON), Some(Fate::Crashed));
        // asked to close, the window still there or gone
        windows.report(&window(false, true), t0);
        assert_eq!(fate(&windows, t0 + SOON), None);
        windows.report(&ShellWindows::default(), t0 + SOON);
        assert_eq!(fate(&windows, t0 + SOON), None);
        // "Cancel", and the person went on
        windows.report(&window(false, false), t0);
        assert_eq!(fate(&windows, t0 + SOON), Some(Fate::Crashed));
        // it closed its window itself and ended later
        windows.report(&ShellWindows::default(), t0);
        assert_eq!(fate(&windows, t0 + AWAY), Some(Fate::Crashed));
        assert_eq!(fate(&windows, t0 + SOON), None);
    }

    #[test]
    fn the_person_hears_of_an_app_once_a_minute() {
        let (mut windows, editor, t0) = started();
        assert!(windows.may_tell(&editor, t0));
        assert!(!windows.may_tell(&editor, t0 + SOON));
        assert!(windows.may_tell(&id("files"), t0 + SOON), "another app");
        assert!(windows.may_tell(&editor, t0 + ONCE_IN));
    }
}
