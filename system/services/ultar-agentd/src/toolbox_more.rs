//! More tools on the real system: the radios, the media buttons, a screenshot, the lock
//! screen, sleep, and the help topics.

use crate::help;
use crate::manual;
use crate::toolbox::{done, flag, BusTools, BAD, CALL_TIME};
use crate::tools::Outcome;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::bluetooth::{BtOutcome, Set as SetBluetooth};
use ultar_bus::messages::capture::{Screenshot, ShotOutcome, Text as ScreenText, TextOutcome};
use ultar_bus::messages::lock::Lock;
use ultar_bus::messages::media::{MediaOutcome, Next, PlayPause, Previous};
use ultar_bus::messages::net::{NetOutcome, SetAirplane};
use ultar_bus::messages::power::{ActionOutcome, Suspend};

/// How long reading the screen may take (capture and recognition).
const SEE_TIME: std::time::Duration = std::time::Duration::from_secs(40);
/// Most characters of the screen's text given to the model.
const SEE_CHARS: usize = 4000;

/// `text` cut at a character boundary after at most `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Most hardware lines given to the model.
const DRIVER_LINES: usize = 60;

/// One line of the hardware list: kind, name, and the driver or why there is none.
pub fn driver_line(d: &ultar_bus::messages::device_service::DeviceInfo) -> String {
    use ultar_bus::messages::device_service::DevicePhase;
    let name = d.label.as_deref().unwrap_or(&d.hardware_id);
    let kind = if d.kind.is_empty() { "device" } else { &d.kind };
    let driver = d
        .active
        .as_ref()
        .map(|a| a.id.as_str())
        .or(d.kernel_driver.as_deref());
    let unneeded = d
        .reason
        .as_ref()
        .is_some_and(|r| r.key.ends_with(".not-needed"));
    let state = match (d.phase, driver) {
        (DevicePhase::Active, Some(driver)) => format!("works with {driver}"),
        (DevicePhase::Failed, _) => "driver failed".to_string(),
        (DevicePhase::NoDriver, _) if unneeded => "needs no driver".to_string(),
        (DevicePhase::NoDriver, _) => "NO DRIVER".to_string(),
        _ => "being checked".to_string(),
    };
    format!("{kind}: {name} - {state}")
}

impl BusTools<'_> {
    /// The hardware of this device and its drivers (`devices.list`), the parts without driver first.
    pub(crate) fn drivers(&self) -> Outcome {
        use ultar_bus::messages::device_service::{DevicePhase, List};
        let Ok(reply) = self.client.call(&List {}, CALL_TIME) else {
            return done(false, "the device service is not reachable");
        };
        let mut devices: Vec<_> = reply.devices.iter().collect();
        let missing = |d: &ultar_bus::messages::device_service::DeviceInfo| {
            matches!(d.phase, DevicePhase::NoDriver | DevicePhase::Failed)
                && !d
                    .reason
                    .as_ref()
                    .is_some_and(|r| r.key.ends_with(".not-needed"))
        };
        devices.sort_by_key(|d| !missing(d));
        let without = devices.iter().filter(|d| missing(d)).count();
        let lines: Vec<String> = devices
            .iter()
            .take(DRIVER_LINES)
            .map(|d| driver_line(d))
            .collect();
        done(
            true,
            &format!(
                "{} parts, {without} without a working driver; {}",
                devices.len(),
                lines.join("; ")
            ),
        )
    }

    pub(crate) fn bluetooth(&self, on: &str) -> Outcome {
        let Some(on) = flag(on) else {
            return done(false, BAD);
        };
        let reply = self.client.call(&SetBluetooth { on }, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == BtOutcome::Done), "")
    }

    pub(crate) fn airplane(&self, on: &str) -> Outcome {
        let Some(on) = flag(on) else {
            return done(false, BAD);
        };
        let reply = self.client.call(&SetAirplane { on }, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == NetOutcome::Done), "")
    }

    pub(crate) fn media(&self, button: &str) -> Outcome {
        let reply = match button {
            "play_pause" => self.client.call(&PlayPause {}, CALL_TIME),
            "next" => self.client.call(&Next {}, CALL_TIME),
            "previous" => self.client.call(&Previous {}, CALL_TIME),
            _ => return done(false, BAD),
        };
        done(reply.is_ok_and(|r| r.outcome == MediaOutcome::Done), "")
    }

    pub(crate) fn screenshot(&self) -> Outcome {
        let reply = self.client.call(&Screenshot { output: None }, CALL_TIME);
        match reply.map(|r| r.outcome) {
            Ok(ShotOutcome::Saved(path)) => done(true, &format!("saved as {path}")),
            _ => done(false, "no screenshot was taken"),
        }
    }

    /// Seeing the screen (`assistant.see_screen`): the person consents in the system dialog
    /// first; without that nothing is captured. The picture is saved for the person; the
    /// helper tells where it is.
    pub(crate) fn see_screen(&self) -> Outcome {
        if !self.confirmed("see_screen") {
            return (
                StepOutcome::NotConfirmed,
                "the person did not confirm".to_owned(),
            );
        }
        // the text on the screen is what the helper can work with; nothing is saved for it
        let read = self.client.call(&ScreenText { output: None }, SEE_TIME);
        match read.map(|r| r.outcome) {
            Ok(TextOutcome::Lines(lines)) if lines.is_empty() => {
                done(true, "the screen shows no text")
            }
            Ok(TextOutcome::Lines(lines)) => {
                let text = cut(&ultar_bus::messages::ocr::plain(&lines), SEE_CHARS);
                done(true, &format!("the screen shows this text:\n{text}"))
            }
            // a device that cannot read text: the picture is saved for the person instead
            Ok(TextOutcome::NoReader) | Err(_) => self.screenshot(),
            Ok(_) => done(false, "the screen could not be read"),
        }
    }

    pub(crate) fn lock(&self) -> Outcome {
        let reply = self.client.call(&Lock {}, CALL_TIME);
        done(reply.is_ok_and(|r| r.locked), "")
    }

    pub(crate) fn suspend(&self) -> Outcome {
        let reply = self.client.call(&Suspend {}, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == ActionOutcome::Done), "")
    }

    /// The handbook's section for `topic` (the person's question or a section id); the
    /// short texts of the smallest help where the handbook has nothing.
    /// The tool `calculate` (fend-core, see [`crate::calc`]).
    pub(crate) fn calculate(expression: &str) -> Outcome {
        match crate::calc::calculate(expression) {
            Ok(result) => done(true, &result),
            Err(why) => done(false, &why),
        }
    }

    pub(crate) fn help(topic: &str) -> Outcome {
        if let Some(text) = manual::for_model(topic) {
            return done(true, &text);
        }
        match help::text(topic) {
            Some(text) => done(true, text),
            None => {
                let sections: Vec<String> = manual::contents("en")
                    .into_iter()
                    .map(|(id, title)| format!("{id} ({title})"))
                    .collect();
                done(
                    false,
                    &format!(
                        "nothing in the handbook fits; ask with other words or name a section: {}",
                        sections.join(", ")
                    ),
                )
            }
        }
    }
}

#[cfg(test)]
mod driver_tests {
    use super::driver_line;
    use ultar_bus::messages::device_service::{DeviceInfo, DevicePhase};
    use ultar_bus::Text;

    fn part(phase: DevicePhase, kernel: Option<&str>, reason: Option<&str>) -> DeviceInfo {
        DeviceInfo {
            address: "pci:00:14.0".into(),
            hardware_id: "pci:8086:777d".into(),
            label: Some("Intel USB Controller".into()),
            phase,
            active: None,
            alternatives: Vec::new(),
            previous: None,
            capabilities: Vec::new(),
            reason: reason.map(Text::key),
            kind: "usb".into(),
            kernel_driver: kernel.map(str::to_string),
        }
    }

    #[test]
    fn a_line_names_the_part_and_what_runs_it() {
        let works = part(DevicePhase::Active, Some("gen-xhci"), None);
        assert_eq!(
            driver_line(&works),
            "usb: Intel USB Controller - works with gen-xhci"
        );
        let none = part(DevicePhase::NoDriver, None, Some("devd.reason.no-package"));
        assert!(driver_line(&none).ends_with("NO DRIVER"));
        let idle = part(DevicePhase::NoDriver, None, Some("devd.reason.not-needed"));
        assert!(driver_line(&idle).ends_with("needs no driver"));
    }
}
