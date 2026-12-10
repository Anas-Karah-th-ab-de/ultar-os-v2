//! Firmware-Nachlader. Der Kernel (4.4, FW_LOADER_USER_HELPER_FALLBACK) wartet nach einem fehlgeschlagenen
//! Direktladen auf den Userspace: /sys/class/firmware/<name>/{loading,data}. Unter Android bedient das
//! ueventd; ohne Bediener wartet der Treiber bis zum Zeitlimit und gibt auf.
//!
//! Wichtig für fest eingebaute Treiber, die ihre Firmware bei den initcalls anfordern – lange bevor PID 1
//! etwas einbindet (A30: Audio-DSP „Calliope" bei t≈1,3 s → ohne Nachlader bleibt der Ton tot).
//! Ablauf: einmal alle offenen Anfragen bedienen, danach per Kernel-Ereignis (uevent) ohne Polling.
//! Nicht vorhandene Firmware wird sofort abgelehnt (loading = -1) → kein Hängen im Treiber.

use std::fs;

const DIRS: &[&str] = &[
    "/lib/firmware",
    "/vendor/firmware",
    "/vendor/etc/wifi",
    "/vendor/etc",
    "/data/ultar/firmware",
    "/compat/lib/firmware",
];
const CLASS: &str = "/sys/class/firmware";

fn find(name: &str) -> Option<String> {
    if name.contains("..") {
        return None;
    }
    DIRS.iter()
        .map(|d| format!("{d}/{name}"))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file()))
}

/// Eine offene Anfrage bedienen (sysfs-Verzeichnis der Anfrage, Firmware-Name).
fn serve(dir: &str, name: &str) {
    let loading = format!("{dir}/loading");
    if fs::metadata(&loading).is_err() {
        return;
    }
    let data = find(name).and_then(|p| fs::read(&p).ok().map(|d| (p, d)));
    match data {
        Some((p, d)) => {
            let ok =
                fs::write(&loading, "1").is_ok() && fs::write(format!("{dir}/data"), &d).is_ok();
            let _ = fs::write(&loading, if ok { "0" } else { "-1" });
            crate::log(&format!(
                "Firmware {name}: {} ({} Bytes aus {p})",
                if ok {
                    "geladen"
                } else {
                    "FEHLER beim Schreiben"
                },
                d.len()
            ));
        }
        None => {
            let _ = fs::write(&loading, "-1");
            crate::log(&format!(
                "Firmware {name}: nicht vorhanden – Anfrage sofort abgelehnt"
            ));
        }
    }
}

fn serve_pending() {
    let Ok(rd) = fs::read_dir(CLASS) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name != "timeout" {
            serve(&format!("{CLASS}/{name}"), &name);
        }
    }
}

/// Im Hintergrund starten (nach dem Einbinden von /vendor).
pub fn start() {
    std::thread::spawn(|| {
        // Erst den Ereigniskanal öffnen, dann den Bestand bedienen – so geht keine Anfrage verloren.
        let sock = ultar_sys::uevent::UeventSocket::open().ok();
        serve_pending();
        // Ab jetzt wird jede Anfrage sofort bedient oder abgelehnt; das Zeitlimit greift nur noch als Reserve.
        let _ = fs::write(format!("{CLASS}/timeout"), "10");
        let Some(sock) = sock else {
            crate::log("Firmware-Nachlader: kein uevent-Kanal – Rückfall auf Abfrage alle 500 ms");
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                serve_pending();
            }
        };
        loop {
            let ev = match sock.next(None) {
                Ok(Some(ev)) => ev,
                Ok(None) | Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    continue;
                }
            };
            if ev.action != "add" {
                continue;
            }
            let (path, fw) = (
                ev.var("DEVPATH").unwrap_or(""),
                ev.var("FIRMWARE").unwrap_or(""),
            );
            if ev.subsystem == "firmware" && !fw.is_empty() && !path.is_empty() {
                serve(&format!("/sys{path}"), fw);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_traversal() {
        assert!(super::find("../etc/passwd").is_none());
    }
}
