//! The person's settings about notifications (`notifications.*`): whether an app may send any,
//! whether they appear on the screen, make a sound, and what the lock screen tells – and "do
//! not disturb", switched on by hand or every day between two times. Nothing here touches the
//! bus; until the settings are known the schema's defaults hold.

use std::collections::HashMap;
use ultar_bus::messages::notify::{Category, Post, Urgency};
use ultar_bus::messages::notify_show::{app_part, LockShow, Show};
use ultar_bus::messages::settings::SettingValue;

/// The settings panel.
pub const PANEL: &str = "notifications";
/// The setting of the time zone the times of the schedule are meant in.
pub const ZONE: &str = "datetime.timezone.name";
/// Most apps with settings of their own that are kept.
const MAX_APPS: usize = 512;

/// The settings of one app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct App {
    enabled: bool,
    banner: bool,
    sound: bool,
    lock_screen: bool,
    important: bool,
}

impl Default for App {
    fn default() -> App {
        App {
            enabled: true,
            banner: true,
            sound: true,
            lock_screen: true,
            important: false,
        }
    }
}

/// The settings about notifications.
#[derive(Clone, Debug)]
pub struct Rules {
    quiet: bool,
    schedule: bool,
    /// Minutes of the day.
    from: u16,
    until: u16,
    lock: bool,
    lock_text: bool,
    zone: Option<String>,
    apps: HashMap<String, App>,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            quiet: false,
            schedule: false,
            from: 22 * 60,
            until: 7 * 60,
            lock: true,
            lock_text: false,
            zone: None,
            apps: HashMap::new(),
        }
    }
}

/// How one notification is shown and whether it is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// On the screen.
    pub show: Show,
    /// With the sound.
    pub sound: bool,
}

/// "22:30" as minutes of the day.
fn minutes(text: &str) -> Option<u16> {
    let (h, m) = text.split_once(':')?;
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl Rules {
    /// Takes a setting; `false`: it is none of these.
    pub fn apply(&mut self, key: &str, value: &SettingValue) -> bool {
        if let Some(rest) = key.strip_prefix("notifications.app.") {
            return self.apply_app(rest, value);
        }
        match (key, value) {
            ("notifications.do_not_disturb", SettingValue::Flag(on)) => self.quiet = *on,
            ("notifications.dnd_schedule.enabled", SettingValue::Flag(on)) => self.schedule = *on,
            ("notifications.dnd_schedule.start", SettingValue::Text(t)) => {
                self.from = minutes(t).unwrap_or(self.from);
            }
            ("notifications.dnd_schedule.end", SettingValue::Text(t)) => {
                self.until = minutes(t).unwrap_or(self.until);
            }
            ("notifications.lock_screen.show", SettingValue::Flag(on)) => self.lock = *on,
            ("notifications.lock_screen.show_content", SettingValue::Flag(on)) => {
                self.lock_text = *on;
            }
            (ZONE, SettingValue::Text(zone)) => {
                self.zone = ultar_i18n::tz::valid(zone).then(|| zone.clone());
            }
            _ => return false,
        }
        true
    }

    fn apply_app(&mut self, rest: &str, value: &SettingValue) -> bool {
        let (Some((app, what)), SettingValue::Flag(on)) = (rest.split_once('.'), value) else {
            return false;
        };
        if !self.apps.contains_key(app) && self.apps.len() >= MAX_APPS {
            return false;
        }
        let rule = self.apps.entry(app.to_owned()).or_default();
        match what {
            "enabled" => rule.enabled = *on,
            "banner" => rule.banner = *on,
            "sound" => rule.sound = *on,
            "lock_screen" => rule.lock_screen = *on,
            "important" => rule.important = *on,
            _ => return false,
        }
        true
    }

    /// "Do not disturb" holds at `now_ms`: switched on, or by the schedule.
    pub fn quiet_at(&self, now_ms: u64) -> bool {
        if self.quiet || !self.schedule || self.from == self.until {
            return self.quiet;
        }
        let seconds = i64::try_from(now_ms / 1000).unwrap_or(0);
        let offset = self
            .zone
            .as_deref()
            .map_or(0, |z| ultar_i18n::tz::offset(z, seconds));
        let local = (seconds + i64::from(offset)).rem_euclid(86_400) / 60;
        let (from, until) = (i64::from(self.from), i64::from(self.until));
        if from < until {
            (from..until).contains(&local)
        } else {
            local >= from || local < until // over midnight
        }
    }

    /// How `post` of `sender` is shown at `now_ms`; `None`: the person wants none of this app.
    ///
    /// An app is known by its bus identity (`app.<id>`), which it cannot choose; a part of the
    /// system names the app it speaks for.
    pub fn verdict(&self, sender: &str, post: &Post, now_ms: u64) -> Option<Verdict> {
        let own = sender.strip_prefix("app.");
        let app = own.unwrap_or(&post.app_id);
        let rule = app_part(app).and_then(|a| self.apps.get(&a)).copied();
        let rule = rule.unwrap_or_default();
        // a part of the system that speaks for itself (battery, updates) has no switch
        let system = own.is_none() && post.category == Category::System;
        if !rule.enabled && !system {
            return None;
        }
        // (an app only says so: calls are announced by the system alone)
        let call = own.is_none() && post.category == Category::Call;
        let held = self.quiet_at(now_ms) && !rule.important && !call;
        let banner = !held && rule.banner && post.urgency > Urgency::Low;
        let lock = match (self.lock && rule.lock_screen, self.lock_text) {
            (false, _) => LockShow::Nothing,
            (true, false) => LockShow::App,
            (true, true) => LockShow::Text,
        };
        Some(Verdict {
            show: Show { banner, lock },
            // a call has its own ringing
            sound: !held && rule.sound && post.urgency > Urgency::Low && !call,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::notify::Body;
    use ultar_bus::Text;
    use SettingValue::Flag;

    fn post(app_id: &str, urgency: Urgency) -> Post {
        Post {
            urgency,
            category: Category::Message,
            app_id: app_id.into(),
            title: Text::key("x"),
            body: Body::Empty,
            actions: Vec::new(),
        }
    }

    /// 2026-12-24 at this time of day, UTC.
    fn at(hour: u64, minute: u64) -> u64 {
        (1_798_070_400 + hour * 3600 + minute * 60) * 1000
    }

    #[test]
    fn an_app_is_switched_off_by_its_identity_whatever_it_calls_itself() {
        let mut r = Rules::default();
        let chat = post("org.ultar.phone", Urgency::Normal);
        let normal = r.verdict("app.chat", &chat, 0).unwrap();
        assert_eq!((normal.show, normal.sound), (Show::default(), true));
        assert!(r.apply("notifications.app.chat.enabled", &Flag(false)));
        assert_eq!(r.verdict("app.chat", &chat, 0), None);
        assert!(r.verdict("app.phone", &chat, 0).is_some());
        // a service speaks for the app it names (a foreign app's notification)
        r.apply("notifications.app.foreign-apk-chat.enabled", &Flag(false));
        let foreign = post("foreign.apk-chat", Urgency::Normal);
        assert_eq!(r.verdict("system.foreign", &foreign, 0), None);
        // what the system says about itself cannot be switched off
        r.apply("notifications.app.power.enabled", &Flag(false));
        let mut battery = post("org.ultar.power", Urgency::High);
        battery.category = Category::System;
        assert!(r.verdict("system.powerd", &battery, 0).is_some());
    }

    #[test]
    fn banner_sound_and_lock_screen_follow_their_switches() {
        let mut r = Rules::default();
        let p = post("chat", Urgency::Normal);
        r.apply("notifications.app.chat.banner", &Flag(false));
        r.apply("notifications.app.chat.lock_screen", &Flag(false));
        let v = r.verdict("app.chat", &p, 0).unwrap();
        assert!(!v.show.banner && v.sound && v.show.lock == LockShow::Nothing);
        r.apply("notifications.app.chat.lock_screen", &Flag(true));
        r.apply("notifications.app.chat.sound", &Flag(false));
        r.apply("notifications.lock_screen.show_content", &Flag(true));
        let v = r.verdict("app.chat", &p, 0).unwrap();
        assert!(!v.sound && v.show.lock == LockShow::Text);
        r.apply("notifications.lock_screen.show", &Flag(false));
        assert_eq!(
            r.verdict("app.chat", &p, 0).unwrap().show.lock,
            LockShow::Nothing
        );
        let low = r
            .verdict("app.other", &post("other", Urgency::Low), 0)
            .unwrap();
        assert!(!low.show.banner && !low.sound, "in the list only");
        assert!(!r.apply("notifications.app.chat.colour", &Flag(true)));
        assert!(!r.apply("power.mode", &Flag(true)));
    }

    #[test]
    fn do_not_disturb_holds_back_what_is_not_important() {
        let mut r = Rules::default();
        r.apply("notifications.do_not_disturb", &Flag(true));
        let p = post("chat", Urgency::High);
        let v = r.verdict("app.chat", &p, 0).unwrap();
        assert!(!v.show.banner && !v.sound);
        r.apply("notifications.app.chat.important", &Flag(true));
        let v = r.verdict("app.chat", &p, 0).unwrap();
        assert!(v.show.banner && v.sound);
        let mut call = post("phone", Urgency::High);
        call.category = Category::Call;
        let v = r.verdict("system.calld", &call, 0).unwrap();
        assert!(
            v.show.banner && !v.sound,
            "a call is shown and rings by itself"
        );
        assert!(!r.verdict("app.game", &call, 0).unwrap().show.banner);
    }

    #[test]
    fn the_schedule_holds_over_midnight_in_the_persons_time_zone() {
        let mut r = Rules::default();
        let text = |t: &str| SettingValue::Text(t.into());
        r.apply("notifications.dnd_schedule.enabled", &Flag(true));
        assert!(!r.quiet_at(at(21, 59)) && r.quiet_at(at(22, 0)));
        assert!(r.quiet_at(at(6, 59)) && !r.quiet_at(at(7, 0)));
        // Berlin is an hour ahead in winter
        r.apply(ZONE, &text("Europe/Berlin"));
        assert!(r.quiet_at(at(21, 0)) && !r.quiet_at(at(6, 0)));
        r.apply("notifications.dnd_schedule.start", &text("12:00"));
        r.apply("notifications.dnd_schedule.end", &text("13:30"));
        assert!(r.quiet_at(at(12, 29)) && !r.quiet_at(at(12, 30)) && !r.quiet_at(at(10, 59)));
        // a damaged time changes nothing, equal times are no time at all
        r.apply("notifications.dnd_schedule.end", &text("25:00"));
        assert!(r.quiet_at(at(12, 0)));
        r.apply("notifications.dnd_schedule.end", &text("12:00"));
        assert!(!r.quiet_at(at(11, 30)));
    }
}
