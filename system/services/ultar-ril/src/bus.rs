//! The modem on the bus (`modem.*`, contract `ultar_bus::messages::modem`): the daemon calls
//! [`ModemService::serve`] after every step of the engine; it answers the waiting commands of
//! the call service and publishes `modem.state` when it changed.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::engine::{Engine, State};
use crate::link::ModemLink;
use crate::tel::CallStatus;
use ultar_bus::messages::call::{check_number, Cellular};
use ultar_bus::messages::modem::{
    ModemAnswer, ModemCall, ModemCallStatus, ModemData, ModemDial, ModemDone, ModemDtmf, ModemHold,
    ModemImei, ModemImeiReply, ModemMute, ModemRelease, ModemSetData, ModemState, ModemSummary,
    ERR_OFFLINE, ERR_REFUSED, MAX_MODEM_CALLS, SERVICE,
};
use ultar_bus::{BusError, Client, ErrorCode, IncomingRequest, ServiceEndpoint};

/// Raw SIM status "no card" of the modem.
const SIM_ABSENT: u8 = 0x80;
/// Registration "home network" and "roaming".
const REG_HOME: u8 = 2;
/// See [`REG_HOME`].
const REG_ROAMING: u8 = 6;
/// Registration "emergency calls only".
const REG_EMERGENCY: u8 = 4;

/// The contract's view of the engine state of slot `slot`.
pub fn state_of(st: &State, airplane: bool, slot: u8) -> ModemState {
    let sim = st.sim.filter(|s| *s != SIM_ABSENT && *s != 0x81);
    let cellular = match (airplane, sim, st.reg_cs.status) {
        (true, _, _) => Cellular::Airplane,
        (false, None, _) => Cellular::NoSim,
        (false, Some(_), REG_HOME | REG_ROAMING) => Cellular::Ready,
        (false, Some(_), REG_EMERGENCY) => Cellular::EmergencyOnly,
        (false, Some(_), _) => Cellular::NoNetwork,
    };
    let calls = st
        .calls
        .iter()
        .take(MAX_MODEM_CALLS)
        .map(|c| ModemCall {
            index: c.id,
            incoming: c.term == 1,
            number: c.number.clone(),
            status: match c.status {
                CallStatus::Dialing => ModemCallStatus::Dialing,
                CallStatus::Alerting => ModemCallStatus::Alerting,
                CallStatus::Incoming => ModemCallStatus::Incoming,
                CallStatus::Waiting => ModemCallStatus::Waiting,
                CallStatus::Holding => ModemCallStatus::Held,
                CallStatus::Active | CallStatus::Other(_) => ModemCallStatus::Active,
            },
        })
        .collect();
    ModemState {
        cellular,
        sims: sim.map(|_| vec![slot]).unwrap_or_default(),
        calls,
    }
}

/// Mobile data connected, as `GPRS_CALL_STATUS` says.
const DATA_ON: u8 = 1;

/// The signal steps 0–4 of the modem's raw value: 0–5 bars, or 0–31 (ASU) on some firmware
/// (// VERIFY against the device, like `net::signal`).
pub fn bars_of(raw: Option<u8>) -> Option<u8> {
    match raw? {
        r @ 0..=5 => Some(r.min(4)),
        r @ 6..=31 => Some(r * 4 / 31),
        _ => None,
    }
}

/// `modem.summary` of `state` and the engine state: the line without any call data.
pub fn summary_of(state: &ModemState, st: &State) -> ModemSummary {
    let up = matches!(state.cellular, Cellular::Ready | Cellular::EmergencyOnly);
    ModemSummary {
        cellular: state.cellular,
        sim: !state.sims.is_empty(),
        network: (up && !st.plmn.is_empty()).then(|| st.plmn.clone()),
        signal_bars: up.then(|| bars_of(st.rssi)).flatten(),
        data_on: up && st.data_status == Some(DATA_ON),
    }
}

/// The modem service on the bus.
pub struct ModemService {
    bus: Client,
    endpoint: ServiceEndpoint,
    published: Option<ModemState>,
    summary: Option<ModemSummary>,
    /// The file that says "mobile data wanted" (read by the daemon's data loop).
    data_flag: std::path::PathBuf,
}

/// Default place of the mobile-data wish (`/run`: off again after a restart, like the
/// old phone).
pub const DATA_FLAG: &str = "/run/ultar/mobiledata.on";

/// Keeps or asks the mobile-data wish in `flag`.
pub fn set_data(flag: &std::path::Path, on: Option<bool>) -> std::io::Result<bool> {
    match on {
        Some(true) => {
            if let Some(dir) = flag.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(flag, "1")?;
        }
        Some(false) => match std::fs::remove_file(flag) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        },
        None => {}
    }
    Ok(flag.exists())
}

/// The IMEI the modem told, if it is a valid one (`None` before the modem answered or for a
/// damaged value: the apps never show a wrong IMEI).
pub fn imei_of(st: &State) -> Option<String> {
    ultar_ident::imei_valid(&st.imei).then(|| st.imei.clone())
}

fn refused(_: std::io::Error) -> ErrorCode {
    ErrorCode::Service(ERR_REFUSED)
}

impl ModemService {
    /// Registers `modem` on `bus`.
    pub fn new(bus: Client) -> Result<ModemService, BusError> {
        let endpoint = bus.register(SERVICE)?;
        Ok(ModemService {
            bus,
            endpoint,
            published: None,
            summary: None,
            data_flag: DATA_FLAG.into(),
        })
    }

    /// The same service keeping the mobile-data wish in `flag` (tests).
    pub fn with_data_flag(mut self, flag: std::path::PathBuf) -> ModemService {
        self.data_flag = flag;
        self
    }

    /// Answers every waiting command and publishes the state if it changed.
    pub fn serve<L: ModemLink>(
        &mut self,
        engine: &mut Engine<L>,
        state: ModemState,
    ) -> Result<(), BusError> {
        while let Some(request) = self.endpoint.try_recv()? {
            let online = state.cellular != Cellular::Airplane && engine.st.powered;
            // The data wish is kept even while the modem is off (it applies when it comes up).
            if request.method() == "set_data" {
                let flag = self.data_flag.clone();
                let _ = request.respond::<ModemSetData>(|r| {
                    set_data(&flag, r.on)
                        .map(|on| ModemData { on })
                        .map_err(refused)
                });
                continue;
            }
            // The IMEI is known from the first power-up on (also with the radio off); without it
            // the answer is "none", never an error, so About and *#06# just leave the line out.
            if request.method() == "imei" {
                let imei = imei_of(&engine.st);
                let _ = request.respond::<ModemImei>(|_| Ok(ModemImeiReply { imei }));
                continue;
            }
            // A failed answer concerns one request only (caller gone, hostile payload).
            let _ = handle(engine, request, online);
        }
        let summary = summary_of(&state, &engine.st);
        if self.summary.as_ref() != Some(&summary) {
            self.bus.publish(&summary)?;
            self.summary = Some(summary);
        }
        if self.published.as_ref() != Some(&state) {
            self.bus.publish(&state)?;
            self.published = Some(state);
        }
        Ok(())
    }
}

fn handle<L: ModemLink>(
    engine: &mut Engine<L>,
    request: IncomingRequest,
    online: bool,
) -> Result<(), BusError> {
    if !online {
        return request.fail(ErrorCode::Service(ERR_OFFLINE));
    }
    let done = |r: std::io::Result<()>| r.map(|()| ModemDone).map_err(refused);
    match request.method() {
        "dial" => request.respond::<ModemDial>(|d| {
            check_number(&d.number).map_err(|_| ErrorCode::BadPayload)?;
            done(engine.dial(&d.number))
        }),
        "answer" => request.respond::<ModemAnswer>(|_| done(engine.answer())),
        "release" => request.respond::<ModemRelease>(|r| done(engine.release(r.index))),
        "hold" => request.respond::<ModemHold>(|h| done(engine.hold_swap(h.index))),
        "dtmf" => request.respond::<ModemDtmf>(|d| done(engine.dtmf(d.key))),
        "mute" => request.respond::<ModemMute>(|m| done(engine.mute(m.on))),
        _ => request.fail(ErrorCode::UnknownMethod),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tel::CallEntry;

    #[test]
    fn engine_state_maps_to_the_contract() {
        let mut st = State {
            sim: Some(0x82),
            ..State::default()
        };
        st.reg_cs.status = REG_HOME;
        st.calls = vec![CallEntry {
            id: 2,
            term: 1,
            status: CallStatus::Holding,
            number: "0933".into(),
        }];
        let m = state_of(&st, false, 1);
        assert_eq!(m.cellular, Cellular::Ready);
        assert_eq!(m.sims, vec![1]);
        assert_eq!(m.calls[0].status, ModemCallStatus::Held);
        assert!(m.calls[0].incoming);
        assert_eq!(state_of(&st, true, 1).cellular, Cellular::Airplane);
        st.reg_cs.status = REG_EMERGENCY;
        assert_eq!(state_of(&st, false, 1).cellular, Cellular::EmergencyOnly);
        st.reg_cs.status = 3;
        assert_eq!(state_of(&st, false, 1).cellular, Cellular::NoNetwork);
        st.sim = Some(SIM_ABSENT);
        assert_eq!(state_of(&st, false, 1).cellular, Cellular::NoSim);
    }

    #[test]
    fn the_summary_says_sim_network_signal_and_data_and_no_call() {
        let mut st = State {
            sim: Some(0x82),
            plmn: "41701".into(),
            rssi: Some(3),
            data_status: Some(DATA_ON),
            ..State::default()
        };
        st.reg_cs.status = REG_HOME;
        st.calls = vec![CallEntry {
            id: 1,
            term: 1,
            status: CallStatus::Incoming,
            number: "0933123456".into(),
        }];
        let state = state_of(&st, false, 1);
        let sum = summary_of(&state, &st);
        assert_eq!(sum.cellular, Cellular::Ready);
        assert!(sum.sim && sum.data_on);
        assert_eq!(sum.network.as_deref(), Some("41701"));
        assert_eq!(sum.signal_bars, Some(3));
        assert!(!format!("{sum:?}").contains("0933"), "no call data");
        // airplane: no network, no signal, no data
        let off = summary_of(&state_of(&st, true, 1), &st);
        assert_eq!(off.cellular, Cellular::Airplane);
        assert!(off.network.is_none() && off.signal_bars.is_none() && !off.data_on);
        st.sim = Some(SIM_ABSENT);
        assert!(!summary_of(&state_of(&st, false, 1), &st).sim);
        assert_eq!(bars_of(Some(5)), Some(4));
        assert_eq!(bars_of(Some(31)), Some(4));
        assert_eq!(bars_of(Some(99)), None);
    }

    #[test]
    fn builders_and_engine_commands_reach_the_link() {
        use crate::link::MockLink;
        use crate::rfs::Rfs;
        let dir = std::env::temp_dir().join(format!("ril-bus-{}", std::process::id()));
        let mut e = Engine::new(
            MockLink::new(),
            Rfs::new(dir.to_string_lossy().into_owned()),
        );
        e.dtmf(b'5').unwrap();
        assert!(e.dtmf(b'x').is_err());
        e.mute(true).unwrap();
        e.hold_swap(1).unwrap();
        assert!(e.release(3).is_err(), "unknown call index");
        assert!(e.link.sent.len() >= 5);
        assert_eq!(crate::tel::build_manage_call(2, 1), vec![2, 1]);
        assert_eq!(crate::tel::build_mute(false), vec![0]);
        assert_eq!(crate::tel::build_dtmf(1, b'#'), Some(vec![1, b'#']));
    }
}

#[cfg(test)]
mod data_tests {
    use super::set_data;

    #[test]
    fn the_data_wish_is_kept_asked_and_dropped() {
        let dir = std::env::temp_dir().join(format!("ril-data-{}", std::process::id()));
        let flag = dir.join("run/mobiledata.on");
        assert!(!set_data(&flag, None).unwrap());
        assert!(set_data(&flag, Some(true)).unwrap());
        assert!(set_data(&flag, None).unwrap());
        assert!(!set_data(&flag, Some(false)).unwrap());
        assert!(!set_data(&flag, Some(false)).unwrap(), "off twice is fine");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod imei_tests {
    use super::*;

    #[test]
    fn only_a_valid_imei_is_passed_on() {
        let mut st = State::default();
        assert_eq!(imei_of(&st), None, "the modem has not told it yet");
        st.imei = "490154203237518".into();
        assert_eq!(imei_of(&st).as_deref(), Some("490154203237518"));
        st.imei = "490154203237519".into();
        assert_eq!(imei_of(&st), None, "wrong check digit");
        st.imei = "35209900176148".into();
        assert_eq!(imei_of(&st), None, "14 digits");
    }
}
