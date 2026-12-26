//! What a person knows an installed app by (part of the launcher's contract, see
//! [`super::launcher`]): its name, whether its program is part of the system, and how much of
//! its room is the person's own data. For the installer, whose list shows every app – also one
//! that no catalogue names.
//!
//! A call of its own beside [`super::launcher::List`]: a Store or a launcher of an earlier
//! version knows nothing of it.

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most apps one [`AboutReply`] tells of.
pub const MAX_ABOUT: usize = 2048;

/// `launcher.about` – the installed apps and language packs as a person knows them.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct About {
    /// Tag of the language the names are wanted in (`de`, `pt-BR`); empty: the one the launcher
    /// asks its own questions in.
    pub lang: String,
}

/// One installed app (or language pack) in an [`AboutReply`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppAbout {
    /// App id (tag of a language pack).
    pub app: String,
    /// What it is called, as in the launcher's questions: the words of its signed manifest, for
    /// a manifest without any the last part of its id.
    pub name: String,
    /// Its program is part of the system: the package unpacked none, and what lies in the app's
    /// program folder is not what it takes.
    pub in_system: bool,
    /// Bytes of its own data alone (data directory, published files); `None`: not measured.
    pub data_bytes: Option<u64>,
}

/// Answer to [`About`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AboutReply {
    /// The apps, by id, then the language packs (together at most [`MAX_ABOUT`]).
    pub apps: Vec<AppAbout>,
}

impl Message for About {
    const VERSION: u16 = 1;
}
impl Message for AboutReply {
    const VERSION: u16 = 1;
}

impl Call for About {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "about";
    type Reply = AboutReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode_versioned, encode};
    use crate::wire::DEFAULT_MAX_FRAME;

    #[test]
    fn a_full_answer_round_trips_and_fits_one_frame() {
        assert_eq!((About::SERVICE, About::METHOD), ("launcher", "about"));
        let ask = About { lang: "de".into() };
        let back: About = decode_versioned(About::VERSION, &encode(&ask).unwrap()).unwrap();
        assert_eq!(back, ask);
        // the longest id and a name of 48 characters with four bytes each
        let app = AppAbout {
            app: "p".repeat(64),
            name: "\u{1f600}".repeat(48),
            in_system: true,
            data_bytes: Some(u64::MAX),
        };
        let full = AboutReply {
            apps: vec![app; MAX_ABOUT],
        };
        let bytes = encode(&full).unwrap();
        assert!(bytes.len() < DEFAULT_MAX_FRAME as usize * 3 / 4);
        let back: AboutReply = decode_versioned(AboutReply::VERSION, &bytes).unwrap();
        assert_eq!(back, full);
    }
}
