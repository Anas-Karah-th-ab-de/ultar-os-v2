#![allow(dead_code)]
//! The real programs for the tests that run them: a publisher with `uupdate-sign`, a device for
//! `ultar-updated` on a real bus, and `uupdate` against it.

use crate::common::Rng;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_update::bootctl::Slot;
use ultar_update::filectl::FileBootControl;
use ultar_update::manifest::Role;

pub const SIGN: &str = env!("CARGO_BIN_EXE_uupdate-sign");
pub const DAEMON: &str = env!("CARGO_BIN_EXE_ultar-updated");
pub const CLI: &str = env!("CARGO_BIN_EXE_uupdate");

pub fn run(program: &str, args: &[&str]) -> (i32, String) {
    let output = Command::new(program)
        .args(args)
        .args(["--lang", "en"])
        .env_remove("ULTAR_BUS_SOCKET")
        .output()
        .unwrap();
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap_or(-1), text)
}

pub fn sign_ok(args: &[&str]) -> String {
    let (code, text) = run(SIGN, args);
    assert_eq!(code, 0, "uupdate-sign {args:?}: {text}");
    text
}

/// Runs a program with a command line given as one string (words split at spaces; the
/// temporary paths used here contain none).
pub fn run_line(program: &str, line: &str) -> (i32, String) {
    let words: Vec<&str> = line.split_whitespace().collect();
    run(program, &words)
}

pub fn sign_line(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    sign_ok(&words)
}

pub struct Publisher {
    pub dir: PathBuf,
    pub kernel: Vec<u8>,
    pub system: Vec<u8>,
}

impl Publisher {
    pub fn path(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    /// Copies the public release key into a new key directory, as an image build would.
    pub fn key_dir(&self, name: &str) -> PathBuf {
        let keys = self.dir.join(name);
        std::fs::create_dir_all(&keys).unwrap();
        std::fs::copy(
            self.dir.join("release.ed25519"),
            keys.join("release.ed25519"),
        )
        .unwrap();
        keys
    }
}

pub fn write_manifest(dir: &Path, version: &str, index: &str, payloads: &str) {
    let out = dir.join("manifest.txt").display().to_string();
    sign_line(&format!(
        "manifest --out {out} --version {version} --rollback-index {index} --channel stable \
         --edition desktop --arch x86_64 --devices pc-uefi,vm --min-version 0.7.0 \
         --notes-key update.notes.generic --created 1795000000 --expires 1820000000 \
         --critical {payloads}"
    ));
    let manifest = std::fs::read_to_string(dir.join("manifest.txt")).unwrap();
    assert!(manifest.contains("devices=pc-uefi,vm\n") && manifest.contains("critical=1\n"));
}

/// Builds keys and a signed bundle (`release.uup`) with the real tool.
pub fn publish(dir: &Path, version: &str, index: &str) -> Publisher {
    let p = |name: &str| dir.join(name).display().to_string();
    let mut rng = Rng(0xB1AA_0000 + version.len() as u64);
    let (kernel, system) = (rng.bytes(90_000), rng.bytes(300_000));
    std::fs::write(dir.join("kernel.efi"), &kernel).unwrap();
    std::fs::write(dir.join("system.img"), &system).unwrap();
    if !dir.join("release.secret").exists() {
        let (secret, public) = (p("release.secret"), p("release.ed25519"));
        let text = sign_line(&format!("keygen --secret {secret} --public {public}"));
        assert!(text.contains("Key id: "), "{text}");
    }
    let root = "5a".repeat(32);
    let kernel_arg = format!("--payload kernel={}", p("kernel.efi"));
    let system_arg = format!("--payload system={}:{root}", p("system.img"));
    write_manifest(dir, version, index, &format!("{system_arg} {kernel_arg}"));
    let (manifest, secret, signed) = (p("manifest.txt"), p("release.secret"), p("manifest.sig"));
    sign_line(&format!(
        "sign --manifest {manifest} --key {secret} --out {signed}"
    ));
    let (out, system_plain) = (p("release.uup"), p("system.img"));
    sign_line(&format!(
        "bundle --signed {signed} --out {out} {kernel_arg} --payload system={system_plain}"
    ));
    Publisher {
        dir: dir.to_path_buf(),
        kernel,
        system,
    }
}

pub struct Daemon(pub Child);

impl Daemon {
    /// Starts the daemon and waits until it reports that the service is registered.
    pub fn start(config: &Path, socket: &Path) -> Self {
        Self::start_with(config, socket, |_| {})
    }

    /// Like [`Daemon::start`], with more words or variables on its command line.
    pub fn start_with(config: &Path, socket: &Path, more: impl FnOnce(&mut Command)) -> Self {
        let (config, socket) = (config.display().to_string(), socket.display().to_string());
        let mut command = Command::new(DAEMON);
        command.args(["--config", &config, "--socket", &socket, "--lang", "en"]);
        more(&mut command);
        let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stderr.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line.trim(), "Update service ready");
        Self(child)
    }

    /// Whether it ends by itself within `most`, and with which exit code.
    pub fn ends_within(&mut self, most: Duration) -> Option<Option<i32>> {
        let end = Instant::now() + most;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return Some(status.code());
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Who has a socket on the device's bus.
const IDENTITIES: [&str; 5] = [
    "system.updated",
    "system.settings",
    "app.files",
    "system.settingsd",
    "system.net",
];

/// A device for the daemon: burned-in key, file-based slots with a factory system, the
/// configuration file, and a bus with one socket per identity.
pub struct DaemonDevice {
    pub boot: FileBootControl,
    pub config: PathBuf,
    pub sockets: PathBuf,
    _broker: Broker,
}

impl DaemonDevice {
    pub fn new(publisher: &Publisher, server: &str) -> Self {
        let dir = &publisher.dir;
        let keys = publisher.key_dir("update-keys");
        let boot_dir = dir.join("boot");
        let boot = FileBootControl::create(&boot_dir, &[Role::Kernel, Role::System]).unwrap();
        for role in [Role::Kernel, Role::System] {
            let path = boot.image_path(Slot::A, role);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"factory").unwrap();
        }
        let config = dir.join("update.conf");
        let text = format!(
            "device=vm\narch=x86_64\nedition=desktop\nversion=0.7.0\nrollback_index=1\n\
             roles=kernel,system\nboot_dir={}\nstate_dir={}\nkeys_dir={}\nserver={server}\n\
             admin=system.settings\nreserve_mib=1\nhealth_service=none\n",
            boot_dir.display(),
            dir.join("state").display(),
            keys.display(),
        );
        std::fs::write(&config, text).unwrap();
        // The bus: one socket per identity (the broker binds identity to the socket).
        let sockets = dir.join("bus");
        std::fs::create_dir_all(&sockets).unwrap();
        let mut builder = Broker::builder(Policy::allow_all());
        for identity in IDENTITIES {
            let auth = Arc::new(FixedIdentity::new(Identity::new(identity).unwrap()));
            builder = builder.listen(&sockets.join(identity), auth);
        }
        Self {
            boot,
            config,
            sockets,
            _broker: builder.start().unwrap(),
        }
    }

    pub fn start_daemon(&self) -> Daemon {
        Daemon::start(&self.config, &self.sockets.join("system.updated"))
    }

    /// The daemon as `ultar-init` starts it from its service file: with a folder that keeps
    /// what the next run must know, and `idle` seconds of quiet after which it ends.
    pub fn start_resting(&self, idle: u64) -> Daemon {
        let socket = self.sockets.join("system.updated");
        let run_dir = self.sockets.with_file_name("run");
        Daemon::start_with(&self.config, &socket, |command| {
            command.arg("--run-dir").arg(&run_dir);
            command.env("ULTAR_IDLE_STOP", idle.to_string());
        })
    }

    /// A connection of `identity` to the device's bus.
    pub fn client(&self, identity: &str) -> Client {
        let options = ClientOptions::named(identity);
        Client::connect(&self.sockets.join(identity), options).unwrap()
    }

    /// Runs `uupdate <command>` as `identity`.
    pub fn cli(&self, identity: &str, command: &str) -> (i32, String) {
        let socket = self.sockets.join(identity).display().to_string();
        run_line(CLI, &format!("{command} --socket {socket}"))
    }

    /// Download as a user, refused install as a user, install as an administrator.
    pub fn download_and_install(&self, publisher: &Publisher) {
        let (code, text) = self.cli("app.files", "status");
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("Running version: 0.7.0 (slot a)"), "{text}");
        // No network service reports here: the connection counts as metered, and only the
        // administrator can decide to use it.
        let (code, text) = self.cli("app.files", "download --metered");
        assert_eq!(code, 1, "{text}");
        let (code, text) = self.cli("system.settings", "download --metered");
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("The update is ready to install"), "{text}");
        assert!(text.contains("Important security update"), "{text}");
        let (code, text) = self.cli("app.files", "apply");
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("administrator rights"), "{text}");
        let (code, text) = self.cli("system.settings", "apply");
        assert_eq!(code, 0, "{text}");
        assert!(
            text.contains("Restart the device to finish the update"),
            "{text}"
        );
        let image = |role| std::fs::read(self.boot.image_path(Slot::B, role)).unwrap();
        assert_eq!(image(Role::Kernel), publisher.kernel);
        assert_eq!(image(Role::System), publisher.system);
        assert_eq!(self.boot.verity_root(Slot::B).unwrap(), Some([0x5a; 32]));
    }
}
