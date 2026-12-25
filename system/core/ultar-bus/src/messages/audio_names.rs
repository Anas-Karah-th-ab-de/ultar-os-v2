//! What a sound device is and what it is called (re-exported from `audio`, OFFEN-PLAN 4.24). The
//! sound service says what it knows; the words are put together where they are read, in the
//! person's language ([`DeviceName::text`]).

use serde::{Deserialize, Serialize};
use ultar_i18n::sound::sound_name;
use ultar_i18n::Translator;

/// What a sound device is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DeviceKind {
    /// Nothing is known but its name.
    #[default]
    Other,
    /// The speakers of the device.
    Speakers,
    /// Its socket for headphones.
    Headphones,
    /// Its line out.
    LineOut,
    /// Its digital output.
    DigitalOut,
    /// A monitor on HDMI.
    Hdmi,
    /// A monitor on DisplayPort.
    DisplayPort,
    /// A microphone of the device, wherever it is.
    Microphone,
    /// The microphone built into the device.
    BuiltInMicrophone,
    /// Its socket for a microphone.
    MicrophoneSocket,
    /// Its line in.
    LineIn,
    /// A device on USB that plays and records.
    UsbHeadset,
    /// One that only records.
    UsbMicrophone,
    /// One that only plays.
    UsbSpeakers,
}

impl DeviceKind {
    /// Stable lower-case word ([`ultar_i18n::sound`]).
    pub fn word(self) -> &'static str {
        match self {
            DeviceKind::Other => "other",
            DeviceKind::Speakers => "speakers",
            DeviceKind::Headphones => "headphones",
            DeviceKind::LineOut => "line_out",
            DeviceKind::DigitalOut => "digital_out",
            DeviceKind::Hdmi => "hdmi",
            DeviceKind::DisplayPort => "displayport",
            DeviceKind::Microphone => "microphone",
            DeviceKind::BuiltInMicrophone => "built_in_microphone",
            DeviceKind::MicrophoneSocket => "microphone_socket",
            DeviceKind::LineIn => "line_in",
            DeviceKind::UsbHeadset => "usb_headset",
            DeviceKind::UsbMicrophone => "usb_microphone",
            DeviceKind::UsbSpeakers => "usb_speakers",
        }
    }
}

/// What a sound device is called, as far as it is known.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DeviceName {
    /// What it is.
    pub kind: DeviceKind,
    /// What it calls itself: a stranger's text (empty: it does not say).
    pub own: String,
    /// Who made it, where it has no name: a stranger's text as well.
    pub maker: String,
    /// From 2 on: which one of the devices that read the same.
    pub number: u8,
}

impl From<DeviceKind> for DeviceName {
    fn from(kind: DeviceKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }
}

impl DeviceName {
    /// A device of which only the name is known.
    pub fn called(own: &str) -> Self {
        Self {
            own: own.to_owned(),
            ..Self::default()
        }
    }

    /// The name in the language of `tr`.
    pub fn text(&self, tr: &Translator) -> String {
        sound_name(self.kind.word(), &self.own, &self.maker, self.number, tr)
    }

    /// Whether both read the same, but for the number.
    pub fn reads_like(&self, other: &Self) -> bool {
        let plug = |k| matches!(k, DeviceKind::Hdmi | DeviceKind::DisplayPort);
        if self.own.trim().is_empty() || plug(self.kind) || plug(other.kind) {
            let same = (self.kind, self.maker.trim()) == (other.kind, other.maker.trim());
            return same && self.own.trim() == other.own.trim();
        }
        self.own.trim() == other.own.trim()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn a_name_is_read_in_the_language_of_the_person() {
        let mut headset = DeviceName::from(DeviceKind::UsbHeadset);
        assert_eq!(headset.text(&Translator::new(Lang::De)), "USB-Headset");
        headset.own = "Jabra Link 380".into();
        headset.number = 2;
        assert_eq!(headset.text(&Translator::new(Lang::Ar)), "Jabra Link 380 2");
        let card = DeviceName::called("HDA Intel PCH");
        assert_eq!(card.text(&Translator::new(Lang::En)), "HDA Intel PCH");
    }

    #[test]
    fn devices_that_read_the_same_are_known_as_such() {
        let of = |kind, own: &str, maker: &str| DeviceName {
            kind,
            own: own.into(),
            maker: maker.into(),
            number: 0,
        };
        let (headset, mic) = (DeviceKind::UsbHeadset, DeviceKind::UsbMicrophone);
        // the name alone is read: who made it and what it is does not tell them apart
        assert!(of(headset, "USB Audio", "A").reads_like(&of(mic, "USB Audio ", "B")));
        assert!(!of(headset, "USB Audio", "").reads_like(&of(headset, "", "")));
        assert!(of(headset, "", "A").reads_like(&of(headset, "", "A")));
        assert!(!of(headset, "", "A").reads_like(&of(headset, "", "B")));
        assert!(!of(headset, "", "A").reads_like(&of(mic, "", "A")));
        let tv = |kind| of(kind, "LG TV", "");
        assert!(
            !tv(DeviceKind::Hdmi).reads_like(&tv(headset)),
            "one says HDMI"
        );
    }
}
