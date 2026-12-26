//! What the services report, as the phone shell shows it: pure functions, tested without a
//! bus (apps from the launcher's list, a notification, a network state, the next
//! appointment).

use crate::model::apps::{self, App};
use crate::model::quick::Toggle;
use crate::model::{Mobile, Note};
use ultar_bus::messages::call::Cellular;
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::shell::{ShellWindows, WindowOf};
use ultar_bus::messages::vpn::{VpnState, VpnStatus};
use ultar_bus::messages::{calendar, net, notify};
use ultar_bus::{Text, TextArg};
use ultar_i18n::{session, Translator};
use ultar_surface::proto::{ShellWindow, WindowState};
use ultar_ui::icon::IconId;

/// Prefix of the shell's names of base-system apps (`org.ultar.files`).
const BASE: &str = "org.ultar.";

/// The launcher's id of an app (`org.ultar.files` → `files`; other ids stay).
pub fn launcher_id(app: &str) -> &str {
    app.strip_prefix(BASE)
        .filter(|rest| !rest.is_empty() && !rest.contains('.'))
        .unwrap_or(app)
}

/// The shell's id of an app the launcher lists (`files` → `org.ultar.files`).
pub fn shell_id(id: &str) -> String {
    if id.contains('.') {
        id.to_owned()
    } else {
        format!("{BASE}{id}")
    }
}

/// The report `shell.windows` for the compositor's window list: the launcher's ids of the
/// apps with at least one window that is not minimised (the launcher holds none of them;
/// on the phone "home" minimises, so an app left with "home" is only one with a window), of
/// all with a window, and of those asked to close all of theirs.
pub fn shown_apps(windows: &[ShellWindow]) -> ShellWindows {
    fn seen(w: &ShellWindow) -> WindowOf<'_> {
        WindowOf {
            app: launcher_id(&w.app_id),
            minimised: w.state == WindowState::Minimized,
            closing: w.closing,
        }
    }
    ShellWindows::of_windows(&windows.iter().map(seen).collect::<Vec<_>>())
}

/// The installed apps in home screen order: the system apps first (in their order), then
/// the others by id.
pub fn apps_from(listed: &[String]) -> Vec<App> {
    let ids: Vec<String> = listed.iter().map(|a| shell_id(a)).collect();
    let mut out: Vec<App> = apps::system_apps()
        .into_iter()
        .filter(|a| ids.contains(&a.id))
        .collect();
    let mut others: Vec<&String> = ids
        .iter()
        .filter(|id| !out.iter().any(|a| &a.id == *id))
        .collect();
    others.sort();
    others.dedup();
    for id in others {
        let name = id.rsplit('.').next().unwrap_or(id);
        out.push(App::named(id, name, IconId::Apps));
    }
    out
}

/// A text of the bus in the shell's language; `None` when the catalog does not know it.
pub fn text_of(text: &Text, tr: &Translator) -> Option<String> {
    let values: Vec<(String, String)> = text
        .args
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let v = match a {
                TextArg::Verbatim(s) => s.clone(),
                TextArg::Number(n) => n.to_string(),
                TextArg::Key(k) => tr.t(k).into_owned(),
            };
            (format!("arg{i}"), v)
        })
        .collect();
    let args: Vec<(&str, ultar_i18n::Arg<'_>)> = values
        .iter()
        .map(|(k, v)| (k.as_str(), ultar_i18n::Arg::Str(v)))
        .collect();
    let out = tr.t_args(&text.key, &args);
    (out != text.key).then_some(out)
}

/// A notification as the shell shows it: a title the catalog does not know stays empty (the
/// card names the app; never its id – R5, B6).
pub fn note_from(p: &notify::Posted, tr: &Translator, offset_s: i32) -> Note {
    let title = text_of(&p.post.title, tr).unwrap_or_default();
    let body = match &p.post.body {
        notify::Body::Empty => String::new(),
        notify::Body::Localized(t) => text_of(t, tr).unwrap_or_default(),
        notify::Body::Verbatim(s) => s.clone(),
    };
    let time = crate::model::time::LocalTime::at(p.timestamp_ms, offset_s)
        .map(|t| t.clock(tr))
        .unwrap_or_default();
    let actions = p
        .post
        .actions
        .iter()
        .take(crate::model::MAX_NOTE_ACTIONS)
        .filter_map(|a| Some((a.id.clone(), text_of(&a.label, tr)?)))
        .collect();
    Note {
        id: p.id,
        app: shell_id(&p.post.app_id),
        sender: p.sender.clone(),
        title,
        body,
        time,
        actions,
    }
}

/// Signal percent → bars 0–4.
pub fn bars(percent: Option<u8>) -> Option<u8> {
    percent.map(|p| (u16::from(p.min(100)) * 4 / 100).max(1) as u8)
}

/// What the network service reports: the tiles, the bars and which tiles exist at all.
pub fn apply_net(m: &mut Mobile, n: &net::NetState) {
    m.status.net = Some(n.clone());
    m.hardware.wifi = n.wifi_present;
    m.hardware.airplane = n.airplane_possible;
    m.quick.set(Toggle::Wifi, n.wifi_on);
    m.quick.set(Toggle::Airplane, n.airplane);
    m.quick.network = n.ssid.clone();
    m.status.wifi = if n.ssid.is_some() {
        bars(n.signal_percent).or(Some(1))
    } else {
        None
    };
}

/// What the modem service reports for the shell (`modem.summary` – never a number, never a
/// call): whether there is a modem at all, and the signal while registered.
pub fn apply_modem(m: &mut Mobile, s: &ModemSummary) {
    m.hardware.modem = s.cellular != Cellular::NoModem;
    m.status.cell = match s.cellular {
        Cellular::Ready | Cellular::EmergencyOnly => Some(s.signal_bars.unwrap_or(0).min(4)),
        _ => None,
    };
}

/// What the VPN service reports: the tile exists only when a VPN can be used.
pub fn apply_vpn(m: &mut Mobile, v: &VpnState) {
    m.hardware.vpn = v.available && !v.profiles.is_empty();
    // (also one that could not start: the switch is what opens its lock again)
    let running = matches!(v.status, VpnStatus::Up | VpnStatus::Connecting);
    m.quick.set(Toggle::Vpn, running || v.active.is_some());
}

/// The next appointment of the day after `minute` (`14:00 · Dentist`).
pub fn next_of(events: &[calendar::DayEvent], minute: u16, tr: &Translator) -> Option<String> {
    events
        .iter()
        .filter(|e| e.start_minute >= minute)
        .min_by_key(|e| e.start_minute)
        .map(|e| format!("{} · {}", session::clock(e.start_minute, tr), e.title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn launcher_ids_map_both_ways() {
        assert_eq!(launcher_id("org.ultar.files"), "files");
        assert_eq!(
            launcher_id("km-code-craft.appbuilder"),
            "km-code-craft.appbuilder"
        );
        assert_eq!(shell_id("files"), "org.ultar.files");
        assert_eq!(shell_id("a.b"), "a.b");
    }

    #[test]
    fn the_report_names_the_apps_with_a_window_that_is_not_minimised() {
        let window = |id, app: &str, state| ShellWindow {
            id,
            app_id: app.into(),
            title: String::new(),
            state,
            focused: false,
            unresponsive: false,
            output: ultar_surface::proto::OutputId::default(),
            workspace: 0,
            waiting: false,
            on_top: false,
            closing: false,
        };
        let mut list = vec![
            window(1, "org.ultar.files", WindowState::Maximized),
            window(2, "foreign.apk-chat", WindowState::Maximized),
        ];
        assert_eq!(shown_apps(&list).apps, ["files", "foreign.apk-chat"]);
        // "home": every window is minimised, and still there
        list[0].state = WindowState::Minimized;
        list[1].state = WindowState::Minimized;
        let home = shown_apps(&list);
        assert!(home.apps.is_empty() && home.closing.is_empty());
        assert_eq!(home.open, ["files", "foreign.apk-chat"]);
        // swiped away in the recent apps
        list[0].closing = true;
        assert_eq!(shown_apps(&list).closing, ["files"]);
        // opened again from the recent apps, the other one closed
        list[1].state = WindowState::Maximized;
        list.remove(0);
        assert_eq!(shown_apps(&list).apps, ["foreign.apk-chat"]);
    }

    #[test]
    fn installed_apps_keep_the_system_order_then_the_others() {
        let listed = ["store", "x.game", "files", "settings", "a.tool"].map(String::from);
        let ids: Vec<String> = apps_from(&listed).into_iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            [
                "org.ultar.settings",
                "org.ultar.files",
                "org.ultar.store",
                "a.tool",
                "x.game"
            ]
        );
    }

    #[test]
    fn a_notification_keeps_a_person_s_text_and_falls_back_for_unknown_keys() {
        let tr = crate::i18n::translator(Lang::En).unwrap();
        let p = notify::Posted {
            id: 7,
            timestamp_ms: 1_795_636_560_000,
            sender: "phone".into(),
            post: notify::Post {
                app_id: "phone".into(),
                title: Text::key("phone.missed"),
                body: notify::Body::Verbatim("Layla".into()),
                urgency: notify::Urgency::default(),
                category: notify::Category::Call,
                actions: Vec::new(),
            },
            show: Default::default(),
        };
        let n = note_from(&p, &tr, 0);
        assert_eq!(
            (n.id, n.app.as_str(), n.title.as_str()),
            (7, "org.ultar.phone", "")
        );
        assert_eq!((n.body.as_str(), n.time.as_str()), ("Layla", "19:56"));
    }

    /// An app ended without anybody having asked it to (`ultar-launcher`, `unexpected.rs`).
    #[test]
    fn the_launchers_notice_names_the_app_and_its_button_opens_it() {
        let key = |word: &str| Text::key(&format!("launcher.fell.{word}"));
        let posted = notify::Posted {
            id: 8,
            timestamp_ms: 0,
            sender: "system.launcher".into(),
            post: notify::Post {
                app_id: "camera".into(),
                title: key("crashed").with(TextArg::Verbatim("Camera".into())),
                body: notify::Body::Localized(key("crashed.why")),
                urgency: notify::Urgency::Normal,
                category: notify::Category::System,
                actions: vec![notify::Action {
                    id: notify::OPEN_APP.into(),
                    label: key("again"),
                }],
            },
            show: Default::default(),
        };
        for lang in Lang::ALL {
            let n = note_from(&posted, &crate::i18n::translator(lang).unwrap(), 0);
            assert_eq!(n.app, "org.ultar.camera");
            assert!(n.title.contains("Camera") && !n.body.is_empty(), "{lang:?}");
            assert_eq!(n.actions.len(), 1, "{lang:?}: the button has its words");
            assert_eq!(n.actions[0].0, notify::OPEN_APP);
        }
    }

    #[test]
    fn the_network_state_sets_tiles_and_bars() {
        let mut m = Mobile::default();
        let n = net::NetState {
            wifi_present: true,
            wifi_on: true,
            ssid: Some("KM".into()),
            signal_percent: Some(60),
            airplane: false,
            ..net::NetState::default()
        };
        apply_net(&mut m, &n);
        assert!(m.quick.is_on(Toggle::Wifi));
        assert_eq!(
            (m.quick.network.as_deref(), m.status.wifi),
            (Some("KM"), Some(2))
        );
        assert_eq!(bars(Some(0)), Some(1));
        assert_eq!(bars(Some(100)), Some(4));
    }

    #[test]
    fn the_modem_summary_decides_the_data_tile_and_the_bars() {
        let mut m = Mobile::default();
        apply_modem(&mut m, &ModemSummary::default());
        assert!(!m.hardware.modem, "no modem: no data tile");
        assert_eq!(m.status.cell, None);
        let ready = ModemSummary {
            cellular: Cellular::Ready,
            sim: true,
            network: Some("41701".into()),
            signal_bars: Some(3),
            data_on: true,
        };
        apply_modem(&mut m, &ready);
        assert!(m.hardware.modem);
        assert_eq!(m.status.cell, Some(3));
        apply_modem(
            &mut m,
            &ModemSummary {
                cellular: Cellular::NoSim,
                ..ready
            },
        );
        assert!(m.hardware.modem && m.status.cell.is_none());
    }

    #[test]
    fn without_a_wifi_adapter_there_is_no_wifi_tile() {
        let mut m = Mobile::default();
        apply_net(
            &mut m,
            &net::NetState {
                wifi_present: false,
                airplane_possible: false,
                ..net::NetState::default()
            },
        );
        assert!(!m.hardware.offers(Toggle::Wifi) && !m.hardware.offers(Toggle::Airplane));
        assert!(m.status.net.is_some());
    }

    #[test]
    fn the_next_appointment_is_the_first_still_to_come() {
        let e = |start: u16, title: &str| calendar::DayEvent {
            id: 1,
            start_minute: start,
            duration_minutes: 30,
            title: title.into(),
        };
        let events = [e(600, "A"), e(840, "B"), e(720, "C")];
        let tr = Translator::new(ultar_i18n::Lang::En);
        assert_eq!(next_of(&events, 700, &tr).as_deref(), Some("12:00 · C"));
        assert_eq!(next_of(&events, 900, &tr), None);
    }
}
