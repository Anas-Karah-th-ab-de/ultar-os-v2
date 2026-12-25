//! Devices on a USB4 or Thunderbolt port that want PCIe – the fast way, on which a device reaches the computer's memory
//! (docs/archiv/integration/usb4.md): the device service asks the person once, remembers the answer for this very device
//! and passes it to the kernel. Until then the device's USB and display parts work, its PCIe parts do not.

use super::device_service::{Refusal, SERVICE};
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Where a device stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExternalState {
    /// It is plugged in and waits for a yes.
    Waiting,
    /// It is plugged in and in use.
    On,
    /// It was allowed before and is not plugged in now.
    Known,
}

/// One device.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ExternalDevice {
    /// What [`AllowExternal`] and [`ForbidExternal`] take: the device's own id, or the port of one the firmware connected
    /// (then the yes lasts until it is unplugged).
    pub id: String,
    /// What the device calls itself – data of the device, not interface text; empty when it says nothing.
    pub name: String,
    /// Its maker and model as numbers (`8087:5786`), if known.
    pub hardware: Option<String>,
    /// Where it stands.
    pub state: ExternalState,
}

/// `devices.external` – the devices that wait, are in use or are remembered.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct External {}

/// Answer to [`External`], and the topic `devices.external_state` (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ExternalDevices {
    /// Waiting ones first, then those in use, then the others, each by id.
    pub devices: Vec<ExternalDevice>,
}

/// `devices.allow_external` – the person allows the device `id` PCIe, now and whenever it is plugged in.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AllowExternal {
    /// The device.
    pub id: String,
}

/// `devices.forbid_external` – the yes is taken back. What is in use there is let go of first; while a file on one of
/// its drives is open the call is refused and nothing changes.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ForbidExternal {
    /// The device.
    pub id: String,
}

/// Answer to [`AllowExternal`] and [`ForbidExternal`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ExternalReply {
    /// Why it was not done; `None`: it was.
    pub refused: Option<Refusal>,
}

macro_rules! contract {
    ($($call:ident => $method:literal, $reply:ident;)*) => {$(
        impl Message for $call {
            const VERSION: u16 = 1;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    )*};
}

contract! {
    External => "external", ExternalDevices;
    AllowExternal => "allow_external", ExternalReply;
    ForbidExternal => "forbid_external", ExternalReply;
}

impl Message for ExternalDevices {
    const VERSION: u16 = 1;
}

impl Message for ExternalReply {
    const VERSION: u16 = 1;
}

impl Topic for ExternalDevices {
    const TOPIC: &'static str = "devices.external_state";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode, Text};
    use crate::messages::device_service::RefusalKind;

    #[test]
    fn what_waits_round_trips() {
        let list = ExternalDevices {
            devices: vec![ExternalDevice {
                id: "8087578600000001".into(),
                name: "Example Dock".into(),
                hardware: Some("8087:5786".into()),
                state: ExternalState::Waiting,
            }],
        };
        assert_eq!(
            decode::<ExternalDevices>(&encode(&list).unwrap()).unwrap(),
            list
        );
        let no = ExternalReply {
            refused: Some(Refusal {
                kind: RefusalKind::WrongPhase,
                reason: Text::key("devd.error.external-in-use"),
            }),
        };
        assert_eq!(decode::<ExternalReply>(&encode(&no).unwrap()).unwrap(), no);
        assert_eq!(
            (External::SERVICE, External::METHOD),
            ("devices", "external")
        );
        assert_eq!(AllowExternal::METHOD, "allow_external");
        assert_eq!(ForbidExternal::METHOD, "forbid_external");
        assert_eq!(ExternalDevices::TOPIC, "devices.external_state");
    }
}
