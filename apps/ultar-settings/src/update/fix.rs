//! The problem solver's clicks (UI plan L6b, S18) and the breadcrumb of pages below an area:
//! "Solve a problem" opens the solver, a fix is done at once – or after "Yes" in a dialog when
//! it switches a radio or drops the address ([`Fix::asks`]) – with the calls the area's own
//! page makes; afterwards the checks run again on what the services report.

use super::{ask, close, load_page, open_area, Ctl, Outcome};
use crate::action::Act;
use crate::areas::{index_of, AREAS, HOME};
use crate::service::connect::{AudioCall, NetCall};
use crate::service::BtCall;
use crate::state::{DialogPurpose, SubPage};
use crate::troubleshoot::{self, Fix, HALF};
use ultar_bus::messages::settings::SettingValue;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::Troubleshoot | Act::FixStep(_) | Act::Crumb(_))
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated {
        return Outcome::default();
    }
    match act {
        Act::Troubleshoot => {
            c.state.sub = SubPage::Troubleshoot;
            c.state.dialog = None;
            load_page(c.state, c.ports);
            Outcome::rebuild()
        }
        Act::Crumb(0) => match index_of(HOME) {
            Some(home) => Outcome {
                nav: true,
                ..open_area(c.state, c.ports, home)
            },
            None => Outcome::default(),
        },
        Act::Crumb(_) => up(c),
        Act::FixStep(n) => step(c, n),
        _ => Outcome::default(),
    }
}

/// From a page below an area to the area (the back button of the solver, its breadcrumb).
pub fn up(c: &mut Ctl<'_>) -> Outcome {
    let area = c.state.area;
    open_area(c.state, c.ports, area)
}

/// The fix of check `n`.
fn step(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let id = AREAS.get(c.state.area).map_or("", |a| a.id);
    let steps = troubleshoot::run(c.state, id).unwrap_or_default();
    let Some(fix) = steps.get(n).and_then(|s| s.fix.clone()) else {
        return Outcome::default();
    };
    if fix.opens_page() {
        return up(c);
    }
    if fix.asks() {
        c.state.fix = Some(fix);
        return ask(c.state, DialogPurpose::Fix);
    }
    apply(c, fix)
}

/// A button of the dialog of a fix: only "Yes" does it.
pub fn dialog(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    dialog_ok(c, act == Act::DialogOk && kind == ActionKind::Activated)
}

/// "Yes" or "No" in the dialog of a fix.
pub fn dialog_ok(c: &mut Ctl<'_>, yes: bool) -> Outcome {
    let fix = c.state.fix.take();
    let closed = close(c.state);
    match (yes, fix) {
        (true, Some(fix)) => Outcome {
            dialog: true,
            ..apply(c, fix)
        },
        _ => closed,
    }
}

/// Does a fix and runs the checks again.
fn apply(c: &mut Ctl<'_>, fix: Fix) -> Outcome {
    let status = &mut c.ports.status;
    let result = match &fix {
        Fix::WifiOn => status.change_net(NetCall::SetWifi(true)),
        Fix::AirplaneOff => status.change_net(NetCall::Airplane(false)),
        Fix::Renew(interface) => status.change_net(NetCall::Renew(interface.clone())),
        Fix::Unmute => status.change_audio(AudioCall::Mute(false)),
        Fix::VolumeUp => status.change_audio(AudioCall::Volume(HALF)),
        Fix::BluetoothOn => status.bt_call(BtCall::Power(true)),
        Fix::DetectDisplays => c.ports.display.detect().map(|_| ()),
        Fix::Brighter => brighter(c),
        Fix::ChooseNetwork | Fix::ChooseOutput | Fix::PairDevice => Ok(()),
    };
    load_page(c.state, c.ports);
    match result {
        Ok(()) => Outcome {
            toast: Some((Tone::Success, ultar_bus::Text::key("app.settings.fix.done"))),
            ..Outcome::rebuild()
        },
        Err(e) => Outcome {
            rebuild: true,
            ..Outcome::error(&e)
        },
    }
}

/// Every nearly dark display whose brightness can be set becomes half bright.
fn brighter(c: &mut Ctl<'_>) -> crate::service::PortResult<()> {
    let dark: Vec<String> = c
        .state
        .display
        .displays
        .iter()
        .filter(|d| d.caps.brightness && d.brightness < troubleshoot::DARK)
        .map(|d| d.id.clone())
        .collect();
    for id in dark {
        let key = format!("display.{id}.brightness");
        c.ports
            .settings
            .set(&key, SettingValue::Integer(i64::from(HALF)))?;
    }
    Ok(())
}
