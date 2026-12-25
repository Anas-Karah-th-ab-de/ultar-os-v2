//! The launcher's configuration file (`/etc/ultar/launcher.toml`).
//!
//! Every key is checked; unknown keys refuse the file. Paths must be
//! absolute and normalised. `accept_missing` is the operator's explicit
//! decision to run apps although the kernel lacks an isolation feature –
//! empty in the shipped file (fail closed), used by development machines
//! and tests that run without root.

use crate::manifest::normalised_absolute;
use crate::platform::Feature;
use crate::store::UidRange;
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// Largest configuration file.
const MAX_BYTES: u64 = 64 * 1024;
/// Most entries of `system_view` and `shares`.
const MAX_VIEW: usize = 32;

/// Why the configuration was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConfigError {
    /// The file could not be read.
    Io(std::io::ErrorKind),
    /// Not TOML, an unknown key or a wrong type.
    Syntax,
    /// A path that is not absolute and normalised (key name).
    Path(&'static str),
    /// The user id range is empty, contains root or the unknown id.
    Range,
    /// A bound out of range (key name).
    Bound(&'static str),
    /// An unknown word in `accept_missing`.
    Feature,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(kind) => write!(f, "launcher.config.io ({kind})"),
            Self::Syntax => f.write_str("launcher.config.syntax"),
            Self::Path(key) => write!(f, "launcher.config.path ({key})"),
            Self::Range => f.write_str("launcher.config.range"),
            Self::Bound(key) => write!(f, "launcher.config.bound ({key})"),
            Self::Feature => f.write_str("launcher.config.feature"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    paths: RawPaths,
    uid_first: u32,
    uid_last: u32,
    #[serde(default)]
    system_view: Vec<String>,
    #[serde(default)]
    shares: Vec<String>,
    #[serde(default)]
    accept_missing: Vec<String>,
    max_running: Option<u32>,
    stop_grace_ms: Option<u64>,
    areas_group: Option<u32>,
    #[serde(default)]
    publishers: Vec<String>,
    install_reserve_mb: Option<u64>,
    sleep: Option<crate::sleep::RawSleep>,
    jobs: Option<crate::jobs::RawJobs>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPaths {
    state_dir: String,
    data_root: String,
    cell_root: String,
    group_root: Option<String>,
    system_keys: String,
    store_keys: String,
    compositor_rights: Option<String>,
    output_socket: Option<String>,
    bus_socket: Option<String>,
    policy: Option<String>,
    app_bus: Option<String>,
    bus_apps: Option<String>,
    areas_root: Option<String>,
    /// `foreign_*` and the keys of [`RawAppPaths`]: unknown keys still refuse the file
    /// (`deny_unknown_fields` above covers the flattened parts).
    #[serde(flatten)]
    foreign: RawForeignPaths,
    #[serde(flatten)]
    apps: RawAppPaths,
}

/// The keys of `[paths]` for the programs of installed packages.
#[derive(Deserialize)]
struct RawAppPaths {
    publish_root: Option<String>,
    programs_root: Option<String>,
    people_root: Option<String>,
    compositor_socket: Option<String>,
    drives_root: Option<String>,
    apps_camera: Option<String>,
    locales_root: Option<String>,
    ident_secret: Option<String>,
    image_keys: Option<String>,
    image_apps: Option<String>,
    name_servers: Option<String>,
}

/// The keys of `[paths]` for apps from other systems.
#[derive(Deserialize)]
struct RawForeignPaths {
    foreign_runtime: Option<String>,
    foreign_bridge: Option<String>,
    foreign_setup: Option<String>,
    foreign_sound: Option<String>,
    foreign_camera: Option<String>,
}

impl RawPaths {
    fn check(self) -> Result<Paths, ConfigError> {
        Ok(Paths {
            state_dir: path("state_dir", &self.state_dir)?,
            data_root: path("data_root", &self.data_root)?,
            cell_root: path("cell_root", &self.cell_root)?,
            group_root: optional("group_root", self.group_root)?,
            system_keys: path("system_keys", &self.system_keys)?,
            store_keys: path("store_keys", &self.store_keys)?,
            compositor_rights: optional("compositor_rights", self.compositor_rights)?,
            output_socket: optional("output_socket", self.output_socket)?,
            bus_socket: optional("bus_socket", self.bus_socket)?,
            policy: optional("policy", self.policy)?,
            app_bus: optional("app_bus", self.app_bus)?,
            bus_apps: optional("bus_apps", self.bus_apps)?,
            areas_root: optional("areas_root", self.areas_root)?,
            apps: AppPaths {
                publish_root: optional("publish_root", self.apps.publish_root)?,
                programs_root: optional("programs_root", self.apps.programs_root)?,
                people_root: optional("people_root", self.apps.people_root)?,
                compositor_socket: optional("compositor_socket", self.apps.compositor_socket)?,
                drives_root: optional("drives_root", self.apps.drives_root)?,
                camera: optional("apps_camera", self.apps.apps_camera)?,
                locales_root: optional("locales_root", self.apps.locales_root)?,
                ident_secret: optional("ident_secret", self.apps.ident_secret)?
                    .unwrap_or_else(crate::ident::default_secret),
                image_keys: optional("image_keys", self.apps.image_keys)?,
                image_apps: optional("image_apps", self.apps.image_apps)?,
                names: optional("name_servers", self.apps.name_servers)?,
            },
            foreign: ForeignPaths {
                runtime: optional("foreign_runtime", self.foreign.foreign_runtime)?,
                bridge: optional("foreign_bridge", self.foreign.foreign_bridge)?,
                setup: optional("foreign_setup", self.foreign.foreign_setup)?,
                sound: optional("foreign_sound", self.foreign.foreign_sound)?,
                camera: optional("foreign_camera", self.foreign.foreign_camera)?,
            },
        })
    }
}

/// Directories and files the launcher works with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Paths {
    /// The launcher's own state (`0700`).
    pub state_dir: PathBuf,
    /// Root of the apps' data directories (`0700`).
    pub data_root: PathBuf,
    /// Root of the cells' mount points (`0700`).
    pub cell_root: PathBuf,
    /// The memory group tree; `None`: none is used.
    pub group_root: Option<PathBuf>,
    /// Trusted keys of system apps (`app.system`).
    pub system_keys: PathBuf,
    /// Trusted keys of store apps (`app.standard`).
    pub store_keys: PathBuf,
    /// The rights file of the compositor for app ids.
    pub compositor_rights: Option<PathBuf>,
    /// Output channel of the log service.
    pub output_socket: Option<PathBuf>,
    /// The launcher's bus socket.
    pub bus_socket: Option<PathBuf>,
    /// Bus policy (who has `launcher.admin`).
    pub policy: Option<PathBuf>,
    /// Directory of the apps' bus socket (`bus.sock`), bound read-only into
    /// the cell of an app whose manifest declares bus access – and only there.
    pub app_bus: Option<PathBuf>,
    /// The broker's map of app user ids (`uid = "app.<id>"` for apps that
    /// declare bus access), read by `ultar-busd --app-map`.
    pub bus_apps: Option<PathBuf>,
    /// The user's file areas (`<areas_root>/<name>`, see `areas.rs`).
    pub areas_root: Option<PathBuf>,
    /// What native apps get from the launcher (`[paths] publish_root`, `programs_root`, `compositor_socket`).
    pub apps: AppPaths,
    /// What apps from other systems need (`[paths] foreign_*`).
    pub foreign: ForeignPaths,
}

/// Paths for the native apps of installed packages (`programs.rs`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AppPaths {
    /// Where apps named in `publishers` publish for the system (`<publish_root>/<id>`, `0755`,
    /// owned by the app; the root is the launcher's own `0755` directory).
    pub publish_root: Option<PathBuf>,
    /// Where the payloads of installed packages are unpacked (`<programs_root>/<id>`, the
    /// launcher's own `0755` tree; an app's cell sees its directory read-only at `/app`).
    /// `None`: nothing is unpacked and a package that names a program of its own is refused.
    pub programs_root: Option<PathBuf>,
    /// Where the files and the app data of the persons who are not in front lie
    /// (`<people_root>/<uid>`, the launcher's own `0700`; [`crate::people`]). On the file system
    /// of `areas_root` and `data_root`. `None`: people are not told apart.
    pub people_root: Option<PathBuf>,
    /// The compositor's socket (in a directory of `shares`): handed to every native app as
    /// `ULTAR_COMPOSITOR`, so a package needs no arguments to find its window server.
    pub compositor_socket: Option<PathBuf>,
    /// Where the drives of the device appear, one folder each (the kernel's `/media`): bound
    /// at `/areas/removable` for a system app that declares `removable` (writable with
    /// `removable:rw`; the kernel itself writes only removable drives).
    pub drives_root: Option<PathBuf>,
    /// The directory of the camera service's socket for the system's own apps
    /// (`apps_camera`; `ultar-camerad --native-socket`), bound read-only at
    /// `/.ultar-camera` in the cell of an app that declares the camera (`devices =
    /// ["camera"]` in its manifest). No app has the kernel right: the service alone opens the
    /// camera. `None`: no camera for them.
    pub camera: Option<PathBuf>,
    /// Where language packs (packages of kind `locale`) are unpacked, `<locales_root>/<tag>`
    /// (the system's `/data/ultar/locales`, read by every program). `None`: none are taken.
    pub locales_root: Option<PathBuf>,
    /// The installation secret of `ultar-ident` (`ident_secret`; default
    /// `/run/ultar/ident/secret`): every app gets its per-app id derived from it
    /// ([`crate::ident`]). Read once at start; without it apps start without that id.
    pub ident_secret: PathBuf,
    /// Keys of the system image's own system apps (`image_keys`): the key a release build makes
    /// for itself and throws away (tools/vm/make-vmware.sh). It is no trust anchor of the device:
    /// it counts only for a package lying directly in `image_apps`, the image's read-only app
    /// directory, which the image's verity signature already covers. Every other package needs a
    /// key of `system_keys` or `store_keys` (DEMO-1, 20.12.2026).
    pub image_keys: Option<PathBuf>,
    /// The image's app directory (`image_apps`, `/usr/lib/ultar/apps`): see `image_keys`.
    pub image_apps: Option<PathBuf>,
    /// The folder where the network service keeps `resolv.conf` (`name_servers`; `ultar-netd
    /// --run`), bound read-only in the cell of a native app granted the network: it asks the
    /// servers of the network the device is in now. `None`: it gets a copy at its start.
    pub names: Option<PathBuf>,
}

/// Directories for apps from other systems (`foreign.rs`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ForeignPaths {
    /// Root of the Linux area (`foreign_runtime`): what their cells see as `/`,
    /// read-only. `None`: such apps do not start.
    pub runtime: Option<PathBuf>,
    /// Directory holding the Wayland bridge (`foreign_bridge`; `ultar-wayland`, static),
    /// bound read-only at `/.ultar` in their cells. `None`: they start without a window.
    pub bridge: Option<PathBuf>,
    /// Root of the installers of Windows programs (`foreign_setup`; `ultar-foreign
    /// --root`/setup): the directory named like a foreign app is bound read-only at
    /// `/.setup` in its cell, so that the program installs itself in its own cell on its
    /// first start. `None`: none.
    pub setup: Option<PathBuf>,
    /// Directory holding the sound server's stream socket for apps from other systems
    /// (`foreign_sound`; `ultar-audiod --streams app.foreign:profile`), bound read-only at
    /// `/.ultar-sound` in their cells: nothing else of the sound server is visible there.
    /// `None`: they run silent.
    pub sound: Option<PathBuf>,
    /// Directory holding the camera service's stream socket for apps from other systems
    /// (`foreign_camera`; `ultar-camerad --socket`), bound read-only at `/.ultar-camera`
    /// in the cells of Android apps: nothing else of the camera is visible there, and the
    /// camera service serves only the apps the person allowed. `None`: no camera.
    pub camera: Option<PathBuf>,
}

/// The configuration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    /// Directories and files.
    pub paths: Paths,
    /// App user ids.
    pub uids: UidRange,
    /// Host directories every cell sees read-only.
    pub system_view: Vec<PathBuf>,
    /// Host directories with sockets every cell sees read-only.
    pub shares: Vec<PathBuf>,
    /// Features the operator accepts as missing.
    pub accept_missing: Vec<Feature>,
    /// Most instances running at once.
    pub max_running: u32,
    /// Time between the stop signal and the hard end.
    pub stop_grace: std::time::Duration,
    /// Group of the user's file areas (the only supplementary group of an app with areas).
    pub areas_group: Option<u32>,
    /// System apps that get a publish directory (`paths.publish_root`): what they write there
    /// every other user may read, so only apps whose readers check it (a signed catalogue).
    pub publishers: Vec<String>,
    /// Bytes that stay free beyond what an installation takes (`install_reserve_mb`): a
    /// package whose program would leave less is refused as "no space" before unpacking.
    pub install_reserve: u64,
    /// Light sleep for apps (`[sleep]`, [`crate::sleep`]); without the table: off.
    pub sleep: crate::sleep::Rules,
    /// Computing jobs of the device mesh (`[jobs]`, [`crate::jobs`]); without the table
    /// none runs.
    pub jobs: Option<crate::jobs::Rules>,
}

/// `install_reserve_mb` when the file names none: room for the launcher's state, the logs
/// and the app's first data after the installation.
pub const DEFAULT_RESERVE_MB: u64 = 64;
/// Largest `install_reserve_mb` (in bytes it still fits the counters).
const MAX_RESERVE_MB: u64 = 1 << 40;

fn path(key: &'static str, text: &str) -> Result<PathBuf, ConfigError> {
    if normalised_absolute(text) {
        Ok(PathBuf::from(text))
    } else {
        Err(ConfigError::Path(key))
    }
}

fn optional(key: &'static str, text: Option<String>) -> Result<Option<PathBuf>, ConfigError> {
    text.map(|t| path(key, &t)).transpose()
}

fn list(key: &'static str, items: &[String]) -> Result<Vec<PathBuf>, ConfigError> {
    if items.len() > MAX_VIEW {
        return Err(ConfigError::Bound(key));
    }
    items.iter().map(|t| path(key, t)).collect()
}

fn publishers(ids: Vec<String>) -> Result<Vec<String>, ConfigError> {
    let valid = ids.len() <= MAX_VIEW && ids.iter().all(|id| crate::appid::AppId::new(id).is_ok());
    valid.then_some(ids).ok_or(ConfigError::Bound("publishers"))
}

impl Config {
    /// Reads the configuration text.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let raw: Raw = toml::from_str(text).map_err(|_| ConfigError::Syntax)?;
        if raw.uid_first == 0 || raw.uid_first > raw.uid_last || raw.uid_last >= 65534 {
            return Err(ConfigError::Range);
        }
        let max_running = raw.max_running.unwrap_or(32);
        let grace = raw.stop_grace_ms.unwrap_or(3000);
        if !(1..=256).contains(&max_running) {
            return Err(ConfigError::Bound("max_running"));
        }
        if !(100..=60_000).contains(&grace) {
            return Err(ConfigError::Bound("stop_grace_ms"));
        }
        let reserve_mb = raw.install_reserve_mb.unwrap_or(DEFAULT_RESERVE_MB);
        if reserve_mb > MAX_RESERVE_MB {
            return Err(ConfigError::Bound("install_reserve_mb"));
        }
        let accept_missing = raw
            .accept_missing
            .iter()
            .map(|w| Feature::from_word(w).ok_or(ConfigError::Feature))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            paths: raw.paths.check()?,
            uids: UidRange {
                first: raw.uid_first,
                last: raw.uid_last,
            },
            system_view: list("system_view", &raw.system_view)?,
            shares: list("shares", &raw.shares)?,
            accept_missing,
            max_running,
            stop_grace: std::time::Duration::from_millis(grace),
            areas_group: raw.areas_group,
            publishers: publishers(raw.publishers)?,
            install_reserve: reserve_mb << 20,
            sleep: crate::sleep::Rules::check(raw.sleep)?,
            jobs: crate::jobs::Rules::check(
                raw.jobs,
                UidRange {
                    first: raw.uid_first,
                    last: raw.uid_last,
                },
            )?,
        })
    }

    /// Reads the configuration file `file`.
    pub fn load(file: &Path) -> Result<Self, ConfigError> {
        let bytes = crate::atomic::read(file, MAX_BYTES).map_err(|e| ConfigError::Io(e.kind()))?;
        let text = std::str::from_utf8(&bytes).map_err(|_| ConfigError::Syntax)?;
        Self::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/launcher.toml");

    #[test]
    fn the_shipped_file_is_valid_and_fails_closed() {
        let config = Config::parse(SHIPPED).unwrap();
        assert!(config.accept_missing.is_empty());
        assert!(config.uids.first > 1000 && config.uids.last < 65534);
        assert!(config.paths.group_root.is_some());
        assert!(config.system_view.iter().all(|p| p.is_absolute()));
        // the Linux area is the one ultar-foreign writes (its --root/linux)
        let foreign = include_str!("../../../../rootfs/etc/ultar/services/foreign.toml");
        let runtime = config.paths.foreign.runtime.unwrap();
        let root = runtime.parent().unwrap().display().to_string();
        assert!(foreign.contains(&format!("\"--root\", \"{root}\"")));
        assert_eq!(runtime.file_name().unwrap(), "linux");
        assert!(config.paths.foreign.bridge.unwrap().is_absolute());
        assert_eq!(
            config.paths.foreign.setup.unwrap(),
            Path::new(&root).join("setup")
        );
    }

    #[test]
    fn the_app_range_is_reserved_in_ids_toml_and_holds_no_fixed_id() {
        let ids: toml::Table = include_str!("../../../../rootfs/etc/ultar/ids.toml")
            .parse()
            .unwrap();
        let range = ids["ranges"]["apps"].as_str().unwrap();
        let config = Config::parse(SHIPPED).unwrap();
        assert_eq!(range, format!("{}-{}", config.uids.first, config.uids.last));
        for section in ["users", "groups"] {
            for (name, id) in ids[section].as_table().unwrap() {
                let id = u32::try_from(id.as_integer().unwrap()).unwrap();
                assert!(
                    !config.uids.contains(id),
                    "{name} = {id} lies in the app range"
                );
            }
        }
        assert_eq!(ids["users"]["launcher"].as_integer(), Some(805));
        // the compositor follows the same range and owner
        let compositor = include_str!("../../../../rootfs/etc/ultar/services/compositor.toml");
        assert!(compositor.contains(&format!("\"--app-uids\", \"{range}\"")));
        assert!(compositor.contains("\"--app-rights-owner\", \"805\""));
        let rights = config.paths.compositor_rights.unwrap();
        assert!(compositor.contains(&format!("\"--app-rights\", \"{}\"", rights.display())));
        // the broker reads the launcher's app map of the same range and owner, on the apps' socket
        let bus = include_str!("../../../../rootfs/etc/ultar/services/bus.toml");
        let map = config.paths.bus_apps.unwrap();
        let socket = config.paths.app_bus.unwrap().join("bus.sock");
        assert!(bus.contains(&format!("\"--listen-apps\", \"{}\"", socket.display())));
        assert!(bus.contains(&format!("\"--app-map\", \"{}\"", map.display())));
        assert!(bus.contains("\"--app-map-owner\", \"805\""));
        assert!(bus.contains(&format!("\"--app-uids\", \"{range}\"")));
        // no cell gets the apps' socket for free: only through a declaration
        assert!(!config
            .shares
            .iter()
            .any(|s| s.starts_with("/run/ultar/appbus")));
    }

    #[test]
    fn bad_files_are_refused() {
        let good = SHIPPED.to_owned();
        let cases: [(&str, &str, ConfigError); 7] = [
            ("uid_first = 20000", "uid_first = 0", ConfigError::Range),
            ("uid_last = 49999", "uid_last = 65534", ConfigError::Range),
            ("uid_last = 49999", "uid_last = 100", ConfigError::Range),
            (
                "state_dir = \"/data/ultar/launcher\"",
                "state_dir = \"data\"",
                ConfigError::Path("state_dir"),
            ),
            (
                "state_dir = \"/data/ultar/launcher\"",
                "state_dir = \"/data/../etc\"",
                ConfigError::Path("state_dir"),
            ),
            (
                "accept_missing = []",
                "accept_missing = [\"seccomp\"]",
                ConfigError::Feature,
            ),
            (
                "max_running = 32",
                "max_running = 0",
                ConfigError::Bound("max_running"),
            ),
        ];
        for (from, to, error) in cases {
            assert!(good.contains(from), "{from}");
            assert_eq!(Config::parse(&good.replacen(from, to, 1)), Err(error));
        }
        assert_eq!(Config::parse("x = 1"), Err(ConfigError::Syntax));
        assert_eq!(
            Config::parse(&format!("{good}\nsurprise = 1\n")),
            Err(ConfigError::Syntax)
        );
        assert!(matches!(
            Config::load(Path::new("/nonexistent/launcher.toml")),
            Err(ConfigError::Io(_))
        ));
        assert_eq!(ConfigError::Range.to_string(), "launcher.config.range");
    }

    /// The keys for apps from other systems are a part of their own but `[paths]` still
    /// refuses unknown keys and checks every path.
    #[test]
    fn the_paths_of_foreign_apps_are_checked_like_the_others() {
        let runtime = "foreign_runtime = \"/data/ultar/foreign/linux\"";
        assert!(SHIPPED.contains(runtime));
        let unknown = SHIPPED.replacen(runtime, &format!("{runtime}\nforeign_other = \"/x\""), 1);
        assert_eq!(Config::parse(&unknown), Err(ConfigError::Syntax));
        let wrong_type = SHIPPED.replacen(runtime, "foreign_runtime = 1", 1);
        assert_eq!(Config::parse(&wrong_type), Err(ConfigError::Syntax));
        let relative = SHIPPED.replacen(runtime, "foreign_runtime = \"linux\"", 1);
        assert_eq!(
            Config::parse(&relative),
            Err(ConfigError::Path("foreign_runtime"))
        );
        let none = SHIPPED.replacen(runtime, "", 1);
        assert_eq!(Config::parse(&none).unwrap().paths.foreign.runtime, None);
        // the camera service's directory: shipped, checked, and nothing without the key
        let camera = "foreign_camera = \"/run/ultar/camera/app.foreign\"";
        assert_eq!(
            Config::parse(SHIPPED).unwrap().paths.foreign.camera,
            Some(PathBuf::from("/run/ultar/camera/app.foreign"))
        );
        let relative = SHIPPED.replacen(camera, "foreign_camera = \"camera\"", 1);
        assert_eq!(
            Config::parse(&relative),
            Err(ConfigError::Path("foreign_camera"))
        );
        let none = SHIPPED.replacen(camera, "", 1);
        assert_eq!(Config::parse(&none).unwrap().paths.foreign.camera, None);
    }

    /// The secret the per-app ids come from: where `ultar-ident` writes it, by default too, and
    /// readable by the launcher through the group the boot step gives it.
    #[test]
    fn the_ident_secret_is_ultar_idents_and_the_launcher_is_in_its_group() {
        let shipped = Config::parse(SHIPPED).unwrap().paths.apps.ident_secret;
        assert_eq!(shipped, crate::ident::default_secret());
        let key = "ident_secret = \"/run/ultar/ident/secret\"";
        assert!(SHIPPED.contains(key));
        let none = SHIPPED.replacen(key, "", 1);
        assert_eq!(
            Config::parse(&none).unwrap().paths.apps.ident_secret,
            shipped
        );
        let relative = SHIPPED.replacen(key, "ident_secret = \"secret\"", 1);
        assert_eq!(
            Config::parse(&relative),
            Err(ConfigError::Path("ident_secret"))
        );
        let ids: toml::Table = include_str!("../../../../rootfs/etc/ultar/ids.toml")
            .parse()
            .unwrap();
        let gid = ids["groups"]["ident"].as_integer().unwrap();
        let service = include_str!("../../../../rootfs/etc/ultar/services/launcher.toml");
        let groups = service
            .lines()
            .find(|l| l.starts_with("groups = "))
            .unwrap();
        assert!(groups.contains(&gid.to_string()), "{groups}");
        let step = include_str!("../../../../rootfs/etc/ultar/services/ident.toml");
        assert!(step.contains(&format!("\"--group\", \"{gid}\"")));
        assert!(step.contains(&format!("group = {gid}")));
    }

    #[test]
    fn only_the_store_publishes_and_a_bad_name_is_refused() {
        let config = Config::parse(SHIPPED).unwrap();
        assert_eq!(config.publishers, ["store"]);
        let root = config.paths.apps.publish_root.unwrap();
        assert_eq!(root, PathBuf::from("/data/ultar/publish"));
        assert_eq!(
            config.paths.apps.programs_root,
            Some(PathBuf::from("/data/ultar/programs"))
        );
        let socket = config.paths.apps.compositor_socket.unwrap();
        assert!(config.shares.iter().any(|dir| socket.starts_with(dir)));
        let bad = SHIPPED.replace("publishers = [\"store\"]", "publishers = [\"../etc\"]");
        assert_eq!(Config::parse(&bad), Err(ConfigError::Bound("publishers")));
        let none = SHIPPED.replace("publishers = [\"store\"]", "");
        assert!(Config::parse(&none).unwrap().publishers.is_empty());
    }
}
