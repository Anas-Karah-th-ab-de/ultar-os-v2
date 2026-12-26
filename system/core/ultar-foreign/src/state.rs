//! What the service remembers: the apps from other systems it registered, what made
//! them and what the person granted – and the launcher manifest each one gets.

use serde::{Deserialize, Serialize};
use std::path::Path;
use ultar_bus::messages::foreign::{
    android_available, AndroidPermission, AndroidState, Choices, ForeignApp, NetworkChoice, Source,
};

/// Prefix of every id (`foreign.<source>-<name>`, see the launcher's `foreign.rs`).
pub const PREFIX: &str = "foreign.";
/// Longest launcher app id.
const MAX_ID: usize = 28;

/// One app from another system.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AppRecord {
    /// Launcher id.
    pub id: String,
    /// Name from its entry.
    pub name: String,
    /// Names by language.
    pub names: Vec<(String, String)>,
    /// Source word (`deb`).
    pub source: String,
    /// The package that brought it.
    pub package: String,
    /// Its entry file's name (without `.desktop`).
    pub entry: String,
    /// The package's version (as the package manager writes it).
    pub version: String,
    /// The symbol's path (or empty).
    pub icon: String,
    /// The program inside the Linux area.
    pub exec: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// What the person granted.
    pub network: bool,
    /// The local network as well.
    pub lan: bool,
    /// The person's folders.
    pub folders: Vec<String>,
    /// The microphone (the person\'s switch; an Android app\'s answer is in [`ApkFacts`]).
    #[serde(default)]
    pub microphone: bool,
    /// Android apps: signers, version number and the person's decisions.
    #[serde(flatten)]
    pub apk: ApkFacts,
}

/// What only an Android app has (written flat into the app's record).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ApkFacts {
    /// SHA-256 fingerprints of the signers' certificates (an update must share one).
    #[serde(default)]
    pub signers: Vec<String>,
    /// The version number (an update never goes back).
    #[serde(default)]
    pub version_code: u32,
    /// The permissions the person decides about.
    #[serde(default)]
    pub android: AndroidDecisions,
}

/// What an Android app declares of the permissions the person decides about, and the
/// person's decisions (words of `ultar_bus::messages::foreign::ANDROID_WORDS`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct AndroidDecisions {
    /// The words its manifest declares.
    #[serde(default)]
    pub declared: Vec<String>,
    /// Allowed from now on.
    #[serde(default)]
    pub granted: Vec<String>,
    /// Refused (the app is not asked for again).
    #[serde(default)]
    pub denied: Vec<String>,
}

impl AndroidDecisions {
    /// The decision about `word`.
    pub fn state(&self, word: &str) -> AndroidState {
        if self.denied.iter().any(|w| w == word) {
            AndroidState::Denied
        } else if self.granted.iter().any(|w| w == word) {
            AndroidState::Granted
        } else {
            AndroidState::NotAsked
        }
    }

    /// Records the person's decision about `word` (`false`: the app does not declare it).
    pub fn set(&mut self, word: &str, allow: bool) -> bool {
        if !self.declared.iter().any(|w| w == word) {
            return false;
        }
        self.granted.retain(|w| w != word);
        self.denied.retain(|w| w != word);
        if allow {
            self.granted.push(word.to_owned());
        } else {
            self.denied.push(word.to_owned());
        }
        true
    }

    /// The decisions of `old` that still apply to what this app declares (an update keeps
    /// the person's answers, never more than the new manifest declares).
    pub fn keep(&mut self, old: &AndroidDecisions) {
        let declared = |w: &String| self.declared.contains(w);
        self.granted = old
            .granted
            .iter()
            .filter(|w| declared(w))
            .cloned()
            .collect();
        self.denied = old.denied.iter().filter(|w| declared(w)).cloned().collect();
    }

    /// The bus form.
    pub fn listed(&self) -> Vec<AndroidPermission> {
        self.declared
            .iter()
            .map(|w| AndroidPermission {
                word: w.clone(),
                state: self.state(w),
                available: android_available(w),
            })
            .collect()
    }
}

/// Everything remembered.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Whose answers the apps carry, and the answers of the others ([`crate::people`]).
    #[serde(default)]
    pub people: crate::people::People,
    /// The apps, by id.
    pub apps: Vec<AppRecord>,
}

impl State {
    /// Reads the state at `path` (missing: empty; damaged: an error).
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Writes it (`0600`, atomically).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let text = toml::to_string(self).map_err(|_| std::io::ErrorKind::InvalidData)?;
        let tmp = path.with_extension("tmp");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    }

    /// The app with `id`.
    pub fn get(&self, id: &str) -> Option<&AppRecord> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// Puts `record` in place of the app with its id (or adds it).
    pub fn put(&mut self, record: AppRecord) {
        self.apps.retain(|a| a.id != record.id);
        self.apps.push(record);
        self.apps.sort_by(|a, b| a.id.cmp(&b.id));
    }

    /// Whether another app than `except` still comes from `package`.
    pub fn package_used(&self, package: &str, except: &str) -> bool {
        self.apps
            .iter()
            .any(|a| a.package == package && a.id != except)
    }

    /// A free id for the entry `file` of `source`, keeping one this package already has.
    pub fn id_for(&self, source: Source, package: &str, file: &str) -> Option<String> {
        let head = format!("{PREFIX}{}-", source.word());
        let base = slug(file, MAX_ID - head.len() - 2)?;
        for n in 1..10 {
            let id = if n == 1 {
                format!("{head}{base}")
            } else {
                format!("{head}{base}-{n}")
            };
            match self.get(&id) {
                None => return Some(id),
                Some(a) if a.package == package && a.entry == file => return Some(id),
                Some(_) => continue,
            }
        }
        None
    }
}

impl State {
    /// Answer to `foreign.list`.
    pub fn listed(&self) -> ultar_bus::messages::foreign::ListReply {
        let apps = self
            .apps
            .iter()
            .take(ultar_bus::messages::foreign::MAX_APPS);
        ultar_bus::messages::foreign::ListReply {
            apps: apps.map(AppRecord::listed).collect(),
        }
    }

    /// The apps the person allowed the microphone (answer to `foreign.microphones`).
    pub fn microphones(&self) -> ultar_bus::messages::foreign::MicrophonesReply {
        let apps = self.apps.iter().filter(|a| a.may_record());
        ultar_bus::messages::foreign::MicrophonesReply {
            apps: apps
                .take(ultar_bus::messages::foreign::MAX_APPS)
                .map(|a| a.id.clone())
                .collect(),
        }
    }
}

impl State {
    /// The Android apps the person allowed the camera (answer to `foreign.cameras`).
    /// `once`: the apps whose running instance has it "this time only".
    pub fn cameras(&self, once: &[&str]) -> ultar_bus::messages::foreign::CamerasReply {
        let apps = self
            .apps
            .iter()
            .filter(|a| a.may_film(once.contains(&a.id.as_str())));
        ultar_bus::messages::foreign::CamerasReply {
            apps: apps
                .take(ultar_bus::messages::foreign::MAX_APPS)
                .map(|a| a.id.clone())
                .collect(),
        }
    }
}

impl AppRecord {
    /// What the person granted, in the bus form.
    pub fn choices(&self) -> Choices {
        Choices {
            network: if self.network {
                NetworkChoice::Internet
            } else {
                NetworkChoice::None
            },
            lan: self.lan,
            folders: self.folders.clone(),
            microphone: self.microphone,
        }
    }

    /// Sets what the person granted.
    pub fn set_choices(&mut self, choices: &Choices) {
        self.network = choices.network == NetworkChoice::Internet;
        self.lan = self.network && choices.lan;
        self.folders = choices.folders.clone();
        self.microphone = choices.microphone;
    }

    /// Whether the person allowed the app the microphone: the switch (Linux, Windows) or the
    /// answer to an Android app's question.
    pub fn may_record(&self) -> bool {
        self.microphone || self.apk.android.state("microphone") == AndroidState::Granted
    }

    /// Whether the person allowed the app the camera: the stored answer to an Android
    /// app's question – or, with nothing stored, "this time only" for the running instance
    /// (`once`) – and only for an app whose manifest declares the camera. A stored refusal
    /// ends "this time only".
    pub fn may_film(&self, once: bool) -> bool {
        let android = &self.apk.android;
        let allowed = match android.state("camera") {
            AndroidState::Granted => true,
            AndroidState::NotAsked => once,
            AndroidState::Denied => false,
        };
        self.source == Source::Apk.word()
            && android.declared.iter().any(|w| w == "camera")
            && allowed
    }

    /// The bus form of the app.
    pub fn listed(&self) -> ForeignApp {
        ForeignApp {
            id: self.id.clone(),
            name: self.name.clone(),
            names: self.names.clone(),
            source: Source::from_word(&self.source).unwrap_or(Source::Unknown),
            package: self.package.clone(),
            version: self.version.clone(),
            icon: self.icon.clone(),
            choices: self.choices(),
            android: self.apk.android.listed(),
        }
    }

    /// The launcher manifest (kind `compat-deb`, `compat-exe` or `compat-apk`, launcher `foreign.rs`).
    pub fn manifest(&self) -> String {
        let mut root = toml::Table::new();
        let text = |s: &str| toml::Value::String(s.to_owned());
        root.insert("id".into(), text(&self.id));
        root.insert(
            "version".into(),
            text(&crate::desktop::launcher_version(&self.version)),
        );
        let kind = match Source::from_word(&self.source) {
            Some(Source::Exe | Source::Msi) => "compat-exe",
            Some(Source::Apk) => "compat-apk",
            _ => "compat-deb",
        };
        root.insert("kind".into(), text(kind));
        root.insert("exec".into(), text(&self.exec));
        root.insert(
            "args".into(),
            toml::Value::Array(self.args.iter().map(|a| text(a)).collect()),
        );
        root.insert("name".into(), text(&self.name));
        root.insert("package".into(), text(&self.package));
        let mut perms = toml::Table::new();
        let network = if self.network { "allowed" } else { "none" };
        perms.insert("network".into(), text(network));
        perms.insert(
            "files".into(),
            toml::Value::Array(
                self.folders
                    .iter()
                    .map(|f| text(&format!("{f}:rw")))
                    .collect(),
            ),
        );
        root.insert("permissions".into(), toml::Value::Table(perms));
        if kind == "compat-apk" {
            let mut limits = toml::Table::new();
            let memory = toml::Value::Integer(crate::memory::APP_MB);
            limits.insert("memory_mb".into(), memory);
            root.insert("limits".into(), toml::Value::Table(limits));
        }
        let mut foreign = toml::Table::new();
        foreign.insert("lan".into(), toml::Value::Boolean(self.network && self.lan));
        root.insert("foreign".into(), toml::Value::Table(foreign));
        toml::to_string(&root).unwrap_or_default()
    }
}

/// An id part from an entry's file name (`org.xfce.mousepad` → `mousepad`): lower-case
/// letters, digits and single `-`, starting with a letter, at most `max` bytes.
pub fn slug(file: &str, max: usize) -> Option<String> {
    let last = file.rsplit('.').next().unwrap_or(file);
    let mut out = String::new();
    for ch in last.chars().flat_map(char::to_lowercase) {
        let c = if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            ch
        } else {
            '-'
        };
        if c == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push(c);
    }
    let mut out: String = out.trim_matches('-').chars().take(max).collect();
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return None;
    }
    if !out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out.insert(0, 'a');
        out.truncate(max);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, package: &str) -> AppRecord {
        AppRecord {
            id: id.into(),
            name: "Mousepad".into(),
            names: Vec::new(),
            source: "deb".into(),
            package: package.into(),
            entry: "org.xfce.mousepad".into(),
            version: "1:0.6.2~rc1-1".into(),
            icon: String::new(),
            exec: "/usr/bin/mousepad".into(),
            args: vec!["--new".into()],
            network: true,
            lan: false,
            folders: vec!["documents".into()],
            microphone: false,
            apk: ApkFacts::default(),
        }
    }

    #[test]
    fn the_apk_facts_stay_flat_in_the_state_file() {
        let mut app = record("foreign.apk-chat", "org.example.chat");
        app.apk.signers = vec!["ab".into()];
        app.apk.version_code = 7;
        app.apk.android.declared = vec!["notifications".into()];
        assert!(app.apk.android.set("notifications", true));
        let state = State {
            apps: vec![app],
            ..State::default()
        };
        let text = toml::to_string(&state).unwrap();
        assert!(text.contains("version_code = 7") && text.contains("signers = [\"ab\"]"));
        assert_eq!(toml::from_str::<State>(&text).unwrap(), state);
        // a state written before the decisions existed is read as "nothing decided"
        let old: State = toml::from_str(
            "[[apps]]\nid = \"foreign.apk-a\"\nname = \"A\"\nnames = []\nsource = \"apk\"\n\
             package = \"a.b\"\nentry = \"a.b\"\nversion = \"1\"\nicon = \"\"\nexec = \"/x\"\n\
             args = []\nnetwork = false\nlan = false\nfolders = []\nsigners = [\"cd\"]\n\
             version_code = 3\n",
        )
        .unwrap();
        assert_eq!(old.apps[0].apk.version_code, 3);
        assert_eq!(old.apps[0].apk.android, AndroidDecisions::default());
    }

    #[test]
    fn android_decisions_follow_the_declared_words() {
        let mut d = AndroidDecisions {
            declared: vec!["camera".into(), "notifications".into()],
            ..AndroidDecisions::default()
        };
        assert!(!d.set("location", true), "not declared");
        assert!(d.set("camera", true) && d.set("notifications", false));
        assert!(
            d.set("camera", false) && d.set("camera", true),
            "the last answer counts"
        );
        assert_eq!(d.state("camera"), AndroidState::Granted);
        assert_eq!(d.state("notifications"), AndroidState::Denied);
        let listed = d.listed();
        assert_eq!(listed.len(), 2);
        assert!(listed[0].available && listed[1].available);
        // what Android apps cannot use on this version is listed as such
        let unreachable = AndroidDecisions {
            declared: vec!["location".into()],
            ..AndroidDecisions::default()
        };
        assert!(!unreachable.listed()[0].available);
        // an update that no longer declares the camera loses its grant
        let mut newer = AndroidDecisions {
            declared: vec!["notifications".into(), "location".into()],
            ..AndroidDecisions::default()
        };
        newer.keep(&d);
        assert!(newer.granted.is_empty());
        assert_eq!(newer.denied, vec!["notifications".to_owned()]);
        assert_eq!(newer.state("location"), AndroidState::NotAsked);
    }

    #[test]
    fn ids_are_short_valid_and_free() {
        assert_eq!(slug("org.xfce.mousepad", 14).as_deref(), Some("mousepad"));
        assert_eq!(slug("7zip_GUI", 14).as_deref(), Some("a7zip-gui"));
        assert_eq!(
            slug("a-very-long-program-name", 14).as_deref(),
            Some("a-very-long-pr")
        );
        assert_eq!(slug("---", 14), None);
        let mut s = State::default();
        let id = s
            .id_for(Source::Deb, "mousepad", "org.xfce.mousepad")
            .unwrap();
        assert_eq!(id, "foreign.deb-mousepad");
        assert!(id.len() <= MAX_ID);
        s.put(record(&id, "other-package"));
        assert_eq!(
            s.id_for(Source::Deb, "mousepad", "org.xfce.mousepad")
                .as_deref(),
            Some("foreign.deb-mousepad-2")
        );
    }

    #[test]
    fn the_manifest_is_what_the_launcher_reads() {
        let m = record("foreign.deb-mousepad", "mousepad").manifest();
        let t: toml::Table = toml::from_str(&m).unwrap();
        assert_eq!(t["kind"].as_str(), Some("compat-deb"));
        assert_eq!(t["version"].as_str(), Some("1.0.6.2.rc1-1"));
        assert_eq!(t["permissions"]["network"].as_str(), Some("allowed"));
        assert_eq!(
            t["permissions"]["files"].as_array().unwrap()[0].as_str(),
            Some("documents:rw")
        );
        assert!(!t.contains_key("bus") && !t.contains_key("limits"));
        // an Android app brings its whole runtime along
        let mut apk = record("foreign.apk-chat", "org.example.chat");
        apk.source = "apk".into();
        let t: toml::Table = toml::from_str(&apk.manifest()).unwrap();
        assert_eq!(t["limits"]["memory_mb"].as_integer(), Some(2048));
    }

    #[test]
    fn state_round_trip() {
        let dir = std::env::temp_dir().join(format!("ufs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.toml");
        assert_eq!(State::load(&path).unwrap(), State::default());
        let mut s = State::default();
        s.put(record("foreign.deb-mousepad", "mousepad"));
        s.save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap(), s.clone());
        assert!(!s.package_used("mousepad", "foreign.deb-mousepad"));
        std::fs::write(&path, "apps = 3").unwrap();
        assert!(State::load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
