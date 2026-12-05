//! The problem solver of an area (UI plan L4, L6b, S18): three to five checks made from what
//! the services already report (`net.state`, `audio.state`, `bluetooth.state`, the display
//! service), each with its result in plain words and, where the system can fix it, the fix
//! (no new rights: every fix is a call the page itself already makes). The first check that
//! fails is the cause; the checks after it wait for it ([`Verdict::Waits`]).

use crate::state::State;
use ultar_bus::messages::net::{Internet, LinkState, NetLink, NetState};

/// Brightness below which a display counts as dark (percent).
pub const DARK: i64 = 10;
/// The brightness and volume a fix sets (percent).
pub const HALF: u8 = 50;

/// The areas that have a problem solver.
pub const AREAS: [&str; 5] = ["wifi", "network", "sound", "bluetooth", "displays"];

/// `true` when area `id` has a problem solver.
pub fn offered(id: &str) -> bool {
    AREAS.contains(&id)
}

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// In order.
    Ok,
    /// The cause: something is wrong here.
    Problem,
    /// Not checked: an earlier check failed.
    Waits,
}

/// What the system can do about a problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fix {
    /// Turn the Wi-Fi radio on (`net.set_wifi`; asks first).
    WifiOn,
    /// Leave airplane mode (`net.set_airplane`; asks first).
    AirplaneOff,
    /// Choose a network on the Wi-Fi page.
    ChooseNetwork,
    /// Ask the DHCP server of the interface again (`net.set_ipv4 … Renew`; asks first).
    Renew(String),
    /// Turn sound on again (`audio.set_mute`).
    Unmute,
    /// Set the volume to half (`audio.set_volume`).
    VolumeUp,
    /// Choose an output on the Sound page.
    ChooseOutput,
    /// Turn the Bluetooth radio on (`bluetooth.set`; asks first).
    BluetoothOn,
    /// Pair a device on the Bluetooth page.
    PairDevice,
    /// Look for displays again (`display.detect`).
    DetectDisplays,
    /// Make nearly dark displays half bright (their brightness setting).
    Brighter,
}

impl Fix {
    /// The fix changes something the person should agree to first.
    pub fn asks(&self) -> bool {
        matches!(
            self,
            Fix::WifiOn | Fix::AirplaneOff | Fix::Renew(_) | Fix::BluetoothOn
        )
    }

    /// The fix only opens the area's page.
    pub fn opens_page(&self) -> bool {
        matches!(
            self,
            Fix::ChooseNetwork | Fix::ChooseOutput | Fix::PairDevice
        )
    }

    /// Catalog key of its button (`app.settings.fix.<id>`).
    pub fn key(&self) -> &'static str {
        match self {
            Fix::WifiOn => "app.settings.fix.wifi_on",
            Fix::AirplaneOff => "app.settings.fix.airplane_off",
            Fix::ChooseNetwork => "app.settings.fix.choose_network",
            Fix::Renew(_) => "app.settings.fix.renew",
            Fix::Unmute => "app.settings.fix.unmute",
            Fix::VolumeUp => "app.settings.fix.volume_up",
            Fix::ChooseOutput => "app.settings.fix.choose_output",
            Fix::BluetoothOn => "app.settings.fix.bluetooth_on",
            Fix::PairDevice => "app.settings.fix.pair",
            Fix::DetectDisplays => "app.settings.fix.detect",
            Fix::Brighter => "app.settings.fix.brighter",
        }
    }
}

/// One check: its id (`app.settings.check.<area>.<id>` names it, `….<id>.ok` /
/// `….<id>.problem` say the result), what it found, and the fix of a problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Id within the area.
    pub id: &'static str,
    /// Result.
    pub verdict: Verdict,
    /// What can be done (only for a problem).
    pub fix: Option<Fix>,
}

impl Step {
    /// Catalog key of the check's name.
    pub fn name_key(&self, area: &str) -> String {
        format!("app.settings.check.{area}.{}", self.id)
    }

    /// Catalog key of the result in plain words.
    pub fn result_key(&self, area: &str) -> String {
        let r = match self.verdict {
            Verdict::Ok => "ok",
            Verdict::Problem => "problem",
            Verdict::Waits => return "app.settings.check.waits".to_owned(),
        };
        format!("app.settings.check.{area}.{}.{r}", self.id)
    }
}

/// A check: id, and either `Ok(())` or the problem with its fix.
type Check = (&'static str, Result<(), Option<Fix>>);

/// The checks in order: the first problem is the cause, the later ones wait.
fn steps(checks: Vec<Check>) -> Vec<Step> {
    let mut cause = false;
    checks
        .into_iter()
        .map(|(id, result)| {
            let (verdict, fix) = match (cause, result) {
                (true, _) => (Verdict::Waits, None),
                (false, Ok(())) => (Verdict::Ok, None),
                (false, Err(fix)) => {
                    cause = true;
                    (Verdict::Problem, fix)
                }
            };
            Step { id, verdict, fix }
        })
        .collect()
}

fn check(ok: bool, fix: Option<Fix>) -> Result<(), Option<Fix>> {
    if ok {
        Ok(())
    } else {
        Err(fix)
    }
}

/// The checks of area `id` (`None`: the area has no solver, or its service cannot be read –
/// the page then says the service is missing).
pub fn run(state: &State, id: &str) -> Option<Vec<Step>> {
    let s = &state.status;
    let checks = match id {
        "wifi" => wifi(s.net.as_ref()?),
        "network" => wired(s.net.as_ref()?),
        "sound" => {
            let a = s.audio.as_ref()?;
            vec![
                ("card", check(a.present, None)),
                (
                    "output",
                    check(!a.output_name.is_empty(), Some(Fix::ChooseOutput)),
                ),
                ("muted", check(!a.muted, Some(Fix::Unmute))),
                ("volume", check(a.volume_percent > 0, Some(Fix::VolumeUp))),
            ]
        }
        "bluetooth" => {
            let b = s.bluetooth.as_ref()?;
            vec![
                ("adapter", check(b.present, None)),
                ("switch", check(!b.switch_off, None)),
                ("radio", check(b.on, Some(Fix::BluetoothOn))),
                ("device", check(b.connected > 0, Some(Fix::PairDevice))),
            ]
        }
        "displays" => {
            let d = &state.display;
            if !d.outputs_known {
                return None;
            }
            // a display whose brightness can be set and is nearly dark
            let dark = d
                .displays
                .iter()
                .any(|e| e.caps.brightness && e.brightness < DARK);
            // every display shows a picture: it has a resolution
            let shows = d.displays.iter().all(|e| !e.resolution.is_empty());
            vec![
                (
                    "found",
                    check(!d.displays.is_empty(), Some(Fix::DetectDisplays)),
                ),
                ("mode", check(shows, Some(Fix::DetectDisplays))),
                ("brightness", check(!dark, Some(Fix::Brighter))),
            ]
        }
        _ => return None,
    };
    Some(steps(checks))
}

/// Wi-Fi: the adapter, the radio (airplane mode, the switch), a network, the address and
/// its name servers, the internet.
fn wifi(n: &NetState) -> Vec<Check> {
    let radio = if n.airplane {
        Err(Some(Fix::AirplaneOff))
    } else if n.wifi_switch_off {
        Err(None)
    } else {
        check(n.wifi_on, Some(Fix::WifiOn))
    };
    let link = n.wifi_link.as_ref();
    vec![
        ("adapter", check(n.wifi_present, None)),
        ("radio", radio),
        (
            "network",
            check(
                ultar_netui::connected_name(n).is_some(),
                Some(Fix::ChooseNetwork),
            ),
        ),
        ("address", address(link)),
        ("internet", internet(n, link)),
    ]
}

/// The cable: the adapter, the cable, the address and its name servers, the internet.
fn wired(n: &NetState) -> Vec<Check> {
    let link = n.wired_link();
    let cable = link.is_some_and(|l| l.state != LinkState::NoCarrier && l.state != LinkState::Off);
    vec![
        ("adapter", check(link.is_some(), None)),
        ("cable", check(cable, None)),
        ("address", address(link)),
        ("internet", internet(n, link)),
    ]
}

/// An address with name servers; asking for it again is the fix.
fn address(link: Option<&NetLink>) -> Result<(), Option<Fix>> {
    let renew = link.map(|l| Fix::Renew(l.name.clone()));
    check(
        link.is_some_and(|l| l.address.is_some() && !l.dns.is_empty()),
        renew,
    )
}

/// The internet as the network service found it (while it checks: not a problem yet).
fn internet(n: &NetState, link: Option<&NetLink>) -> Result<(), Option<Fix>> {
    let ok = matches!(n.internet, Internet::Connected | Internet::Checking);
    check(ok, link.map(|l| Fix::Renew(l.name.clone())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_problem_is_the_cause_and_the_rest_wait() {
        let s = steps(vec![
            ("a", Ok(())),
            ("b", Err(Some(Fix::WifiOn))),
            ("c", Err(None)),
        ]);
        assert_eq!(s[0].verdict, Verdict::Ok);
        assert_eq!(s[1].verdict, Verdict::Problem);
        assert_eq!(s[1].fix, Some(Fix::WifiOn));
        assert_eq!(s[2].verdict, Verdict::Waits);
        assert_eq!(s[2].result_key("wifi"), "app.settings.check.waits");
        assert!(s[1].result_key("wifi").ends_with(".wifi.b.problem"));
    }

    /// Every check of every area and every fix has its words in every language.
    #[test]
    fn every_check_and_fix_has_its_words() {
        const CHECKS: [(&str, &[&str]); 5] = [
            (
                "wifi",
                &["adapter", "radio", "network", "address", "internet"],
            ),
            ("network", &["adapter", "cable", "address", "internet"]),
            ("sound", &["card", "output", "muted", "volume"]),
            ("bluetooth", &["adapter", "switch", "radio", "device"]),
            ("displays", &["found", "mode", "brightness"]),
        ];
        let fixes = [
            Fix::WifiOn,
            Fix::AirplaneOff,
            Fix::ChooseNetwork,
            Fix::Renew(String::new()),
            Fix::Unmute,
            Fix::VolumeUp,
            Fix::ChooseOutput,
            Fix::BluetoothOn,
            Fix::PairDevice,
            Fix::DetectDisplays,
            Fix::Brighter,
        ];
        for lang in ultar_i18n::Lang::ALL {
            let tr = crate::i18n::translator(lang, None);
            let has = |key: &str| assert!(tr.t(key) != key, "{lang:?}: {key}");
            for (area, ids) in CHECKS {
                assert!(AREAS.contains(&area));
                for id in ids {
                    for verdict in [Verdict::Ok, Verdict::Problem] {
                        let step = Step {
                            id,
                            verdict,
                            fix: None,
                        };
                        has(&step.name_key(area));
                        has(&step.result_key(area));
                    }
                }
            }
            for fix in &fixes {
                has(fix.key());
                if fix.asks() {
                    has(&format!("{}.ask", fix.key()));
                }
            }
        }
    }

    #[test]
    fn a_radio_that_is_off_is_the_cause_with_its_fix() {
        let net = NetState {
            wifi_present: true,
            ..NetState::default()
        };
        let mut state = State::default();
        state.status.net = Some(net);
        let s = run(&state, "wifi").unwrap();
        assert_eq!(s.len(), 5);
        assert_eq!((s[1].id, s[1].verdict), ("radio", Verdict::Problem));
        assert_eq!(s[1].fix, Some(Fix::WifiOn));
        assert!(Fix::WifiOn.asks() && !Fix::Unmute.asks());
        assert_eq!(run(&State::default(), "wifi"), None);
        assert_eq!(run(&state, "keyboard"), None);
    }
}
