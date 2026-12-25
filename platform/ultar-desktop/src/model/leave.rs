//! Signing out, switching users, restarting and switching off wait for the open windows (each of
//! them ends the apps, `docs/archiv/architecture/adr-personen.md`): every app is asked to close its
//! windows first, as with the close button. An app with unsaved work asks its own
//! question then and keeps the window; what was asked for happens as soon as the last window is
//! gone. When some stay for a moment, a notice names them and offers "anyway" and "cancel" –
//! nothing typed is lost without a word (found 24.12.2026: the apps ended without being asked).

use super::notes::LOCAL_IDS;
use super::services::Call;
use super::Desktop;
use ultar_bus::messages::notify::{Action, Body, Category, Post, Posted, Urgency};
use ultar_bus::{Text, TextArg};

/// How long the windows get to close before the person is told which ones stay.
pub const CLOSE_MS: u64 = 3_000;
/// The notice's buttons: do it anyway, or stay.
pub const ANYWAY: &str = "leave:anyway";
/// See [`ANYWAY`].
pub const STAY: &str = "leave:stay";
/// Its fixed id among the shell's own notices: the one below those counted down by
/// [`crate::model::notes::Notes::post_local`].
const NOTE: u64 = LOCAL_IDS - 1024;
/// Most windows named in the notice.
const NAMED: usize = 3;

/// What waits for the windows to close.
#[derive(Debug, Clone, PartialEq)]
pub struct Leave {
    call: Call,
    asked_ms: u64,
    /// The person was told which windows stay.
    told: bool,
    /// The person said "anyway".
    anyway: bool,
}

impl Call {
    /// It ends the session: every open window would end with it.
    pub fn ends_session(&self) -> bool {
        matches!(
            self,
            Call::SignOut | Call::SwitchUser | Call::Restart | Call::PowerOff
        )
    }
}

impl Desktop {
    /// `call` ([`Call::ends_session`]) was asked for: the windows to close first. The same call
    /// again changes nothing but the wait; another one takes its place.
    pub fn leave(&mut self, call: Call, now: u64) -> Vec<u32> {
        self.stay();
        self.svc.power.leaving = Some(Leave {
            call,
            asked_ms: now,
            told: false,
            anyway: false,
        });
        self.windows.iter().map(|w| w.id).collect()
    }

    /// One look at what waits: the call to make now (no window left, or "anyway"), and whether
    /// a notice came or went. `now` counts from the shell's start, `at` is the time of day.
    pub fn leave_due(&mut self, now: u64, at: u64) -> (Option<Call>, bool) {
        let Some(leaving) = &mut self.svc.power.leaving else {
            return (None, false);
        };
        if self.windows.is_empty() || leaving.anyway {
            let (call, told) = (leaving.call.clone(), leaving.told);
            self.stay();
            return (Some(call), told);
        }
        if leaving.told || now.saturating_sub(leaving.asked_ms) < CLOSE_MS {
            return (None, false);
        }
        leaving.told = true;
        self.tell_open_windows(at);
        (None, true)
    }

    /// Nothing waits any more ("Stay"), and its notice goes.
    pub fn stay(&mut self) {
        self.svc.power.leaving = None;
        self.notes.dismiss(NOTE);
    }

    /// The person pressed a button of the notice; `false`: not one of these buttons.
    pub fn leave_pressed(&mut self, action: &str) -> bool {
        match action {
            ANYWAY => {
                if let Some(leaving) = &mut self.svc.power.leaving {
                    leaving.anyway = true;
                }
            }
            STAY => self.stay(),
            _ => return false,
        }
        true
    }

    fn tell_open_windows(&mut self, now: u64) {
        let mut names: Vec<String> = Vec::new();
        for w in self.windows.iter().rev() {
            let title: String = w.title.chars().take(40).collect();
            if !names.contains(&title) && names.len() < NAMED {
                names.push(title);
            }
        }
        let body = Text::key("desk.leave.open.body").with(TextArg::Verbatim(names.join(" · ")));
        let button = |id: &str, key: &str| Action {
            id: id.to_owned(),
            label: Text::key(key),
        };
        self.notes.add(Posted {
            id: NOTE,
            timestamp_ms: now,
            sender: "system.shell".to_owned(),
            post: Post {
                urgency: Urgency::High,
                category: Category::System,
                app_id: "org.ultar.shell".to_owned(),
                title: Text::key("desk.leave.open"),
                body: Body::Localized(body),
                actions: vec![
                    button(STAY, "desk.leave.stay"),
                    button(ANYWAY, "desk.leave.anyway"),
                ],
            },
            show: Default::default(),
        });
        self.notes.show_banner(NOTE, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;
    use ultar_surface::proto::{OutputId, ShellWindow, WindowState};

    fn window(id: u32, title: &str) -> ShellWindow {
        ShellWindow {
            id,
            app_id: "org.ultar.editor".into(),
            title: title.into(),
            state: WindowState::Normal,
            focused: false,
            unresponsive: false,
            output: OutputId(0),
            workspace: 0,
            waiting: false,
            on_top: false,
            closing: false,
        }
    }

    #[test]
    fn with_nothing_open_it_happens_at_once() {
        let mut d = Desktop::new(Lang::En);
        assert!(d.leave(Call::PowerOff, 5).is_empty());
        assert_eq!(d.leave_due(5, 5), (Some(Call::PowerOff), false));
        assert_eq!(d.leave_due(6, 6), (None, false), "once");
    }

    #[test]
    fn it_waits_for_the_windows_and_names_the_ones_that_stay() {
        let mut d = Desktop::new(Lang::En);
        d.windows = vec![window(1, "a.txt"), window(2, "b.txt")];
        assert_eq!(d.leave(Call::SignOut, 1_000), [1, 2]);
        assert_eq!(d.leave_due(1_500, 1_500), (None, false));
        d.windows.remove(0);
        assert_eq!(
            d.leave_due(1_000 + CLOSE_MS, 1_000 + CLOSE_MS),
            (None, true),
            "told"
        );
        let banner = d.notes.banners(5_000)[0].clone();
        assert_eq!(banner.title.key, "desk.leave.open");
        assert!(format!("{:?}", banner.body).contains("b.txt"));
        assert!(!format!("{:?}", banner.body).contains("a.txt"), "closed");
        assert_eq!(
            d.leave_due(60_000, 60_000),
            (None, false),
            "it waits on, said once"
        );
        // the person saves and the app closes its window: signed out
        d.windows.clear();
        assert_eq!(d.leave_due(61_000, 61_000), (Some(Call::SignOut), true));
        assert!(d.notes.banners(61_000).is_empty());
    }

    #[test]
    fn the_person_decides_about_what_stays_open() {
        let mut d = Desktop::new(Lang::En);
        d.windows = vec![window(1, "a.txt")];
        d.leave(Call::Restart, 0);
        d.leave_due(CLOSE_MS, CLOSE_MS);
        assert!(d.leave_pressed(STAY));
        assert_eq!(
            d.leave_due(CLOSE_MS * 9, CLOSE_MS * 9),
            (None, false),
            "nothing happens"
        );
        assert!(d.notes.banners(CLOSE_MS).is_empty());
        d.leave(Call::Restart, 0);
        d.leave_due(CLOSE_MS, CLOSE_MS);
        assert!(d.leave_pressed(ANYWAY));
        assert_eq!(d.leave_due(CLOSE_MS, CLOSE_MS), (Some(Call::Restart), true));
        assert!(!d.leave_pressed("files:///run/ultar/media/u/USB"));
    }
}
