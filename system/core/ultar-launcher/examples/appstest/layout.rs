//! The run's own copy of the system's configuration below its work directory: the shipped service
//! files and policies with their paths moved there, the launcher's and init's settings.

use super::{
    Run, AREAS, ASKING, BEHIND, ETC, FOREIGN, LAUNCHER, MESH, MORE_SERVICES, NOTICES, PROFILE, RUN,
    SERVICES, SHELL, TRUSTED,
};
use std::path::{Path, PathBuf};

fn io(what: &str, e: std::io::Error) -> String {
    format!("layout {what}: {e}")
}

impl Run {
    pub(super) fn at(&self, path: &str) -> PathBuf {
        self.work.join(path)
    }

    /// A shipped file with its data, configuration and programs moved (`/run/ultar` stays, and so do the
    /// person's areas: their path is part of what Files, Settings and the launcher say, `files.picked`).
    fn moved(&self, text: &str) -> String {
        let work = self.work.display().to_string();
        text.replace(AREAS, "\0areas")
            .replace("/data/ultar/", &format!("{work}/data/"))
            .replace("\0areas", AREAS)
            .replace("/etc/ultar/", &format!("{work}/etc/"))
            .replace("/usr/bin/", &format!("{}/", self.bin.display()))
    }

    /// The shipped definition, moved, started at once on any edition (`manual = true` dropped,
    /// a `[profiles]` table's `system = "manual"` made `start`).
    fn service(&self, text: &str) -> String {
        self.moved(text)
            .lines()
            .filter(|l| !l.starts_with("manual") && !l.starts_with("editions"))
            .map(|l| {
                if l.trim() == "system = \"manual\"" {
                    "system = \"start\""
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The launcher's configuration as the image ships it (missing network namespaces
    /// accepted, tools/vm/make-vmware.sh), its system view this machine's.
    fn launcher_config(&self) -> String {
        let mut view = vec!["\"/bin\"".to_owned(), "\"/usr\"".to_owned()];
        // the Store checks catalogues against the keys at their shipped place
        if self.publisher.is_some() {
            view.push(format!("\"{TRUSTED}\""));
        }
        let bin = format!("\"{}\"", self.bin.display());
        if !view.contains(&bin) {
            view.push(bin);
        }
        let group_root = self
            .groups
            .as_ref()
            .map(|g| format!("group_root = \"{}\"", g.display()));
        self.moved(LAUNCHER)
            .lines()
            .filter(|l| group_root.is_some() || !l.starts_with("group_root"))
            .map(|l| match l {
                l if l.starts_with("system_view") => format!("system_view = [{}]", view.join(", ")),
                l if l.starts_with("accept_missing") => "accept_missing = [\"net\"]".to_owned(),
                l if l.starts_with("group_root") => group_root.clone().unwrap_or_default(),
                l => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The service files of the run, below `services`.
    fn write_services(&self, services: &Path) -> Result<(), String> {
        for (name, text, _) in SERVICES {
            let mut service = self.service(text);
            if name == "compositor" {
                // the session after the first unlock: no lock screen in this run
                let before = service.lines().count();
                service = service
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("\"--start-locked-in\""))
                    .collect::<Vec<_>>()
                    .join("\n");
                if service.lines().count() + 1 != before {
                    return Err("compositor.toml: no \"--start-locked-in\" line".into());
                }
            }
            std::fs::write(services.join(format!("{name}.toml")), service)
                .map_err(|e| io(name, e))?;
        }
        for (name, text) in MORE_SERVICES.iter().filter(|_| self.console) {
            // without the device service nobody reports a display: the settings read a profile
            let profile = format!(
                "args = [\n    \"--profile\", \"{}\",",
                self.at("etc/profile.toml").display()
            );
            let mut text = self.moved(text);
            if *name == "settingsd" {
                text = text.replacen("args = [", &profile, 1);
            }
            std::fs::write(services.join(format!("{name}.toml")), text).map_err(|e| io(name, e))?;
        }
        if self.console {
            let (name, text) = SHELL;
            let mut shell = self.service(text);
            if !shell.contains("/ultar-desktop\"") {
                return Err(format!("{name}.toml: another program than ultar-desktop"));
            }
            if !self.desktop {
                shell = shell.replace("/ultar-desktop\"", "/huelldoppel\"");
            }
            std::fs::write(services.join(format!("{name}.toml")), shell)
                .map_err(|e| io(name, e))?;
        }
        let asking = ASKING.iter().filter(|_| self.asks());
        let behind = BEHIND.iter().filter(|_| self.behind);
        let behind = behind.chain(MESH.iter().filter(|_| self.mesh));
        let foreign = [FOREIGN];
        let foreign = foreign.iter().filter(|_| self.foreign);
        let notices = [NOTICES];
        let notices = notices.iter().filter(|_| self.desktop);
        for (name, text) in asking.chain(behind).chain(foreign).chain(notices) {
            std::fs::write(services.join(format!("{name}.toml")), self.service(text))
                .map_err(|e| io(name, e))?;
        }
        Ok(())
    }

    pub(super) fn layout(&self) -> Result<PathBuf, String> {
        let services = self.at("etc/services");
        std::fs::create_dir_all(&services).map_err(|e| io("services", e))?;
        std::fs::create_dir_all("/data/ultar").map_err(|e| io("/data/ultar", e))?;
        std::fs::create_dir_all(self.at("etc/trusted-keys/system")).map_err(|e| io("keys", e))?;
        self.write_services(&services)?;
        std::fs::write(self.at("etc/profile.toml"), PROFILE).map_err(|e| io("profile", e))?;
        for (name, text) in ETC {
            std::fs::write(self.at(&format!("etc/{name}")), self.moved(text))
                .map_err(|e| io(name, e))?;
        }
        std::fs::write(self.at("etc/launcher.toml"), self.launcher_config())
            .map_err(|e| io("launcher.toml", e))?;
        let group_root = match &self.groups {
            Some(root) => format!("group_root = \"{}\"\n", root.display()),
            None => String::new(),
        };
        let config = self.at("etc/init.toml");
        std::fs::write(
            &config,
            format!(
                "shutdown_grace_ms = 5000\nservice_dirs = [\"{}\"]\noutput_socket = \"{RUN}/log/init.sock\"\n\
                 bus_socket = \"{RUN}/bus/init.sock\"\nbus_policy = \"{}\"\ncontrol_socket = \"{}\"\n\
                 launcher = \"{}\"\n{group_root}",
                services.display(),
                self.at("etc/bus-policy.toml").display(),
                self.at("ctl.sock").display(),
                self.bin.join("ultar-init").display(),
            ),
        )
        .map_err(|e| io("init.toml", e))?;
        Ok(config)
    }

    /// The ids of `apps.txt`, in order.
    pub(super) fn app_ids(&self) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(self.apps.join("apps.txt"))
            .map_err(|e| format!("apps.txt {e}"))?;
        let ids: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if ids.is_empty() {
            return Err("apps.txt names no app".into());
        }
        Ok(ids)
    }
}
