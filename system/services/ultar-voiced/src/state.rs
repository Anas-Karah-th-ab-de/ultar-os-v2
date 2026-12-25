//! What the person chose and enrolled, kept in the service's state directory (own user, files
//! mode 0600, written atomically and checked by `ultar_svckit::store`), each person's in a
//! folder of their own (`people/<account>`, OFFEN-PLAN 1.6): a word that one person trained
//! wakes nothing for the next, and voice control is off for them until they switch it on.

use crate::detect::{VoicePrint, WakeWord};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::RawEvent;
use ultar_svckit::{person, store};

/// The standard wake word, shown in Settings.
pub const DEFAULT_WAKE_WORD: &str = "Hey KM";

/// The speech languages: Arabic first.
pub const LANGUAGES: [&str; 3] = ["ar", "en", "de"];

/// The person's choices. Voice control is off until they switch it on.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Voice control is on.
    pub enabled: bool,
    /// Speech language tag: `ar`, `en` or `de`.
    pub language: String,
    /// Chosen speech-to-text model (empty: the best installed one).
    pub model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            language: LANGUAGES[0].to_owned(),
            model: String::new(),
        }
    }
}

/// The enrolled templates and print (only this is stored; no request is ever stored).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Enrollment {
    /// The wake word template.
    pub wake: Option<WakeWord>,
    /// The secret word template (works while locked).
    pub secret: Option<WakeWord>,
    /// The person's voice print.
    pub print: Option<VoicePrint>,
}

/// The two state files of a person.
const SETTINGS: &str = "settings";
const ENROLLMENT: &str = "enrollment";

/// The state files of the service.
pub struct Store {
    state: PathBuf,
    /// The folder of the person in front (`None`: nobody, nothing is kept); `state` itself
    /// while nobody ever was.
    own: Option<PathBuf>,
}

impl Store {
    /// State files below `dir`, of nobody in front yet ([`Store::turn_to`]).
    pub fn new(dir: &Path) -> Self {
        let mut store = Self {
            state: dir.to_owned(),
            own: None,
        };
        store.turn_to(None);
        store
    }

    /// `user` is in front now (`None`: nobody): from here on their files count.
    pub fn turn_to(&mut self, user: Option<&str>) {
        self.own = person::own_folder(&self.state, user, &[SETTINGS, ENROLLMENT]);
    }

    /// Deletes the settings and the voice prints of removed accounts; `true` when `event` was
    /// about them.
    pub fn forget_removed(&self, event: &RawEvent) -> bool {
        person::forget_removed(Some(&self.state), event)
    }

    fn read<T: Default + DeserializeOwned>(&self, name: &str) -> T {
        let file = self.own.as_ref().map(|own| own.join(name));
        let kept = file.and_then(|file| store::load(&file).ok());
        kept.unwrap_or_default()
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> bool {
        let file = self.own.as_ref().map(|own| own.join(name));
        file.is_some_and(|file| store::save(&file, value).is_ok())
    }

    /// Reads both files; a missing or damaged file falls back to the defaults (voice control
    /// off, nothing enrolled).
    pub fn load(&self) -> (Settings, Enrollment) {
        (self.read(SETTINGS), self.read(ENROLLMENT))
    }

    /// At the first start: voice control on when the person switched "Hey KM" on while
    /// installing (`[models] voice` of the installer's record at `selection`, owned by `owner`,
    /// OFFEN-PLAN 5.14c). Only while the service has no settings of its own yet: a later choice
    /// in Settings always wins. `true` when it was switched on.
    pub fn take_installer_choice(&self, selection: &Path, owner: u32) -> bool {
        // (once somebody was in front the choice is theirs already, or they made another)
        let first = self.own.as_ref().filter(|own| **own == self.state);
        if first.is_none_or(|own| own.join(SETTINGS).exists()) {
            return false;
        }
        let wanted = ultar_modelpack::selection::read(selection, owner).is_some_and(|c| c.voice);
        let settings = Settings {
            enabled: wanted,
            ..Settings::default()
        };
        // written also when off: the record is read once
        self.save_settings(&settings) && wanted
    }

    /// Writes the settings atomically.
    pub fn save_settings(&self, settings: &Settings) -> bool {
        self.write(SETTINGS, settings)
    }

    /// Writes the enrolment atomically.
    pub fn save_enrollment(&self, enrollment: &Enrollment) -> bool {
        self.write(ENROLLMENT, enrollment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mfcc::Mfcc;
    use std::os::unix::fs::PermissionsExt;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("voiced-state-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn defaults_are_off_with_the_arabic_language() {
        let s = Settings::default();
        assert!(!s.enabled);
        assert_eq!(s.language, "ar");
        assert!(s.model.is_empty());
        let d = dir("none");
        let (settings, enrollment) = Store::new(&d).load();
        assert_eq!(settings, Settings::default());
        assert_eq!(enrollment, Enrollment::default());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn choices_and_enrolment_round_trip_and_only_the_owner_can_read_them() {
        let d = dir("round");
        let store = Store::new(&d);
        let settings = Settings {
            enabled: true,
            language: "de".into(),
            model: "base".into(),
        };
        let takes: Vec<Vec<f32>> = [1.0f32, 1.1]
            .iter()
            .map(|s| {
                (0..(12_000.0 * s) as usize)
                    .map(|i| (i as f32 * 0.05 / s).sin() * 0.3)
                    .collect()
            })
            .collect();
        let wake = WakeWord::from_takes(&Mfcc::new(), &takes).ok();
        let enrollment = Enrollment {
            wake,
            ..Enrollment::default()
        };
        assert!(store.save_settings(&settings) && store.save_enrollment(&enrollment));
        let (s, e) = store.load();
        assert_eq!(s, settings);
        assert_eq!(e, enrollment);
        for name in ["settings", "enrollment"] {
            let mode = std::fs::metadata(d.join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "{name} is private");
        }
        // a damaged file means the safe default: off and not enrolled
        std::fs::write(d.join("settings"), b"damaged").unwrap();
        assert_eq!(store.load().0, Settings::default());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn hey_km_chosen_in_the_installer_is_on_at_the_first_start_only() {
        use std::os::unix::fs::MetadataExt;
        let d = dir("installer");
        let record = d.join("selection.toml");
        std::fs::write(
            &record,
            "[models]\npack = \"\"\nsource = \"later\"\nvoice = true\n",
        )
        .unwrap();
        std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o644)).unwrap();
        let me = std::fs::metadata(&record).unwrap().uid();
        let store = Store::new(&d.join("state"));
        std::fs::create_dir_all(d.join("state")).unwrap();
        // a record of another owner is not taken
        assert!(!Store::new(&d.join("other")).take_installer_choice(&record, me + 1));
        assert!(store.take_installer_choice(&record, me));
        assert!(store.load().0.enabled);
        // the person switches it off in Settings: the record is not read again
        assert!(store.save_settings(&Settings::default()));
        assert!(!store.take_installer_choice(&record, me));
        assert!(!store.load().0.enabled);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
