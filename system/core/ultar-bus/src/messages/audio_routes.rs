//! Outputs and microphones beside the ones in use (re-exported from `audio`; OFFEN-PLAN 8.2c
//! T2): calls may have a device of their own, and every app may be given an output. Only
//! Settings › Sound asks (bus policy). A device that is not plugged in keeps its place in the
//! choice; the sound goes to the output in use until it is back.

use super::{AudioReply, Output, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most apps with an output of their own.
pub const MAX_APP_OUTPUTS: usize = 64;

/// `audio.routes` – what was chosen beside the output and the microphone in use.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Routes {}

/// The output one app was given.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppOutput {
    /// The launcher's id of the app.
    pub app: String,
    /// Id from [`super::Outputs`] (it may be unplugged now).
    pub output: String,
}

/// Answer to [`Routes`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RoutesReply {
    /// The output of calls and their ringing (`None`: the output in use).
    pub call_output: Option<String>,
    /// The microphone of calls (`None`: the one of the output of calls when it has one, else
    /// the microphone in use).
    pub call_input: Option<String>,
    /// The apps with an output of their own, sorted by id.
    pub apps: Vec<AppOutput>,
    /// The chosen devices that are not plugged in now, as they were called.
    pub absent: Vec<Output>,
}

/// `audio.set_call_device` – the output and the microphone of calls (kept across restarts).
/// `Invalid`: no such output or microphone now.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SetCallDevice {
    /// Id from [`super::Outputs`]; `None`: the output in use.
    pub output: Option<String>,
    /// Id from [`super::Inputs`]; `None`: as [`RoutesReply::call_input`] says.
    pub input: Option<String>,
}

/// `audio.set_app_output` – the output of one app (kept across restarts, also for streams it
/// opens later). `Invalid`: not an app id, no such output now, or [`MAX_APP_OUTPUTS`] reached.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetAppOutput {
    /// The launcher's id of the app.
    pub app: String,
    /// Id from [`super::Outputs`]; `None`: the output in use.
    pub output: Option<String>,
}

version_one!(Routes, AppOutput, SetCallDevice, SetAppOutput);
version_two!(RoutesReply);

call!(Routes, "routes", RoutesReply);
call!(SetCallDevice, "set_call_device", AudioReply);
call!(SetAppOutput, "set_app_output", AudioReply);

#[cfg(test)]
mod tests {
    use super::super::DeviceKind;
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_routes_round_trip() {
        let r = RoutesReply {
            call_output: Some("usb0".into()),
            call_input: None,
            apps: vec![AppOutput {
                app: "browser".into(),
                output: "card0".into(),
            }],
            absent: vec![Output {
                id: "usb0".into(),
                name: DeviceKind::UsbHeadset.into(),
                active: false,
            }],
        };
        assert_eq!(decode::<RoutesReply>(&encode(&r).unwrap()).unwrap(), r);
        let s = SetCallDevice {
            output: None,
            input: Some("mic1".into()),
        };
        assert_eq!(decode::<SetCallDevice>(&encode(&s).unwrap()).unwrap(), s);
        assert_eq!(<Routes as Call>::METHOD, "routes");
        assert_eq!(<SetCallDevice as Call>::METHOD, "set_call_device");
        assert_eq!(<SetAppOutput as Call>::METHOD, "set_app_output");
    }
}
