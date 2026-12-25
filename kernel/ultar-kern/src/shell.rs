//! Kern-Konsole der Testkerne (cargo-Feature `konsole`): Bedienung über serielle Schnittstelle und Tastatur für die
//! Prüfungen in `tools/kern-test` (`qtest.py`). Der ausgelieferte Kern enthält diese Datei nicht (`konsole_aus.rs`,
//! docs/architecture/kern-altlast-3.7.md, S7; `tools/release/check-kern-konsole.sh`).

use crate::driver::{BLOCK, DEVICES, NET};
use crate::start::{desktop_starten, dhcp, info, iommu_stopp, ip, leerlauf, partitions, INSTALLED};
use crate::{arch, kprint, kprintln, mem};
use alloc::string::String;
use alloc::vec;

/// Mark of a kernel with the console, read from the kernel file by `tools/release/check-kern-konsole.sh` and the
/// publication lock (`release-guard.sh`): both refuse it.
pub static KENNUNG: [u8; 24] = *b"ULTAR-KENNUNG:KONSOLE=AN";

/// After the start: the console, unless this kernel starts an installed system without developer access on a machine
/// with a screen - there the two keys follow as in the shipped kernel. Not on the picture in memory (3.26): keys that
/// nobody sees would only take the input away from the serial console.
pub fn nach_dem_start(boot_rt: *mut crate::efi::RuntimeServices, installiert: bool) -> ! {
    core::hint::black_box(&KENNUNG);
    if installiert && !console_open() && crate::console::framebuffer().is_some() && !crate::grafik::ersatz_zeigt() {
        crate::startseite::ende(true);
    }
    crate::console::grafik(false);
    run(boot_rt)
}

fn run(boot_rt: *mut crate::efi::RuntimeServices) -> ! {
    let mut line = String::new();
    let mut utf8: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    prompt();
    loop {
        let c = match crate::console::serial_get() {
            Some(b) if b < 0x80 && utf8.is_empty() => Some(b as char),
            Some(b) => {
                utf8.push(b);
                let need = match utf8[0] {
                    0xc0..=0xdf => 2,
                    0xe0..=0xef => 3,
                    0xf0..=0xf7 => 4,
                    _ => 1,
                };
                if utf8.len() >= need {
                    let r = core::str::from_utf8(&utf8).ok().and_then(|t| t.chars().next());
                    utf8.clear();
                    r
                } else {
                    None
                }
            }
            None => crate::drivers::ps2kbd::poll(),
        };
        let Some(c) = c else {
            leerlauf();
            arch::pause();
            continue;
        };
        match c {
            '\r' | '\n' => {
                kprintln!();
                let cmd = core::mem::take(&mut line);
                exec(cmd.trim(), boot_rt);
                prompt();
            }
            '\x08' | '\x7f' => {
                if line.pop().is_some() {
                    kprint!("\x08 \x08");
                }
            }
            c if !c.is_control() && !('\u{E000}'..='\u{E0FF}').contains(&c) => {
                line.push(c);
                kprint!("{c}");
            }
            _ => {}
        }
    }
}

/// What a closed console answers.
const CLOSED: &str = "console closed: installed system without developer access (neustart, aus)";

/// Whether the kernel console takes commands. It runs every command with the kernel's rights and
/// without a login (programs as root, firewall, raw sectors, the installer), so an installed system
/// offers it only with developer access on ([`crate::fs::developer`], as for `kern-schreiben`). A test
/// image or an installation medium is in the hands of whoever started it and keeps the console.
fn console_open() -> bool {
    !INSTALLED.load(core::sync::atomic::Ordering::Relaxed) || crate::fs::developer()
}

/// What a closed console still does: end the machine.
fn allowed_when_closed(c: &str) -> bool {
    matches!(c, "neustart" | "reboot" | "aus" | "poweroff")
}

/// `treiberprozess <programm> <vvvv:dddd> [<vvvv:dddd>] [+eingabe]`: starts a driver process in the
/// background with the one right `DEVICE_HANDLE` and a device window of the ids named; `+eingabe`
/// adds `INPUT_INJECT` for a driver whose devices are keyboards and mice (ultar-usbtreiber).
fn treiberprozess(args: &[&str]) {
    // what follows `--` goes to the program
    let cut = args.iter().position(|a| *a == "--").unwrap_or(args.len());
    let (args, rest) = (&args[..cut], args.get(cut + 1..).unwrap_or(&[]));
    let input = args.last() == Some(&"+eingabe");
    let args = &args[..args.len() - input as usize];
    let id = |s: &&str| s.split_once(':').and_then(|(v, d)| Some((u32::from_str_radix(v, 16).ok()? & 0xffff) << 16 | u32::from_str_radix(d, 16).ok()? & 0xffff));
    let ids: alloc::vec::Vec<u32> = args.iter().skip(1).filter_map(id).collect();
    let (Some(&path), 1..=2, true) = (args.first(), ids.len(), ids.len() + 1 == args.len()) else {
        return kprintln!("treiberprozess <programm> <vvvv:dddd> [<vvvv:dddd>] [+eingabe] [-- <argument> ...]");
    };
    let Some(prog) = find_program(path) else { return kprintln!("{path}: nicht gefunden") };
    let window = crate::svcdev::pci::DeviceWindow::of([ids[0], ids.get(1).copied().unwrap_or(0)]);
    let envp = alloc::vec![String::from("PATH=/usr/sbin:/usr/bin:/sbin:/bin")];
    let argv = core::iter::once(path).chain(rest.iter().copied()).map(String::from).collect();
    let rights = if input { "die rechte device_handle und input_inject" } else { "nur das recht device_handle" };
    match crate::proc::spawn_treiber(&prog, argv, envp, window, input) {
        Ok(pid) => kprintln!("[treiber] prozess {pid}: {path}, {rights}, geraete {}", args[1..].join(" ")),
        Err(e) => kprintln!("[treiber] {path} startet nicht: {e}"),
    }
}

fn prompt() {
    crate::console::set_color(0xE6C454);
    let ar = crate::drivers::ps2kbd::ARABIC.load(core::sync::atomic::Ordering::Relaxed);
    kprint!("ultar-kern:{}{}> ", cwd(), if ar { " [ع]" } else { "" });
    crate::console::set_color(0xE6E8EE);
}

/// Arbeitsverzeichnis der Konsole
pub fn cwd() -> String {
    let c = crate::proc::SHELL_CWD.lock().clone();
    if c.is_empty() { String::from("/") } else { c }
}

fn is_dir(p: &str) -> bool {
    matches!(crate::fs::stat(p), Some((1, _))) || matches!(crate::fs::open(p), Some(crate::fs::Node::Dir(_)))
}

/// Buchstabenvarianten angleichen (أ إ آ → ا, ى → ي, ة → ه), Tatweel und Vokalzeichen weg
fn ar_norm(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c as u32, 0x0640 | 0x064b..=0x0652 | 0x0670))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            c => c,
        })
        .collect()
}

/// Arabische Befehlsnamen → Kernbefehl
fn ar_befehl(c: &str) -> Option<&'static str> {
    Some(match ar_norm(c).as_str() {
        "مساعده" | "تعليمات" => "hilfe-ar",
        "معلومات" => "info",
        "انويه" | "الانويه" | "معالجات" => "kerne",
        "اجهزه" | "الاجهزه" => "geraete",
        "تعريفات" | "التعريفات" => "treiber",
        "ورشه" | "الورشه" => "werkstatt",
        "شاشه" | "الشاشه" => "bildschirm",
        "صوت" | "نغمه" => "ton",
        "اقراص" | "الاقراص" => "platten",
        "اقسام" | "الاقسام" => "partitionen",
        "قراءه" | "اقرا" => "lesen",
        "شبكه" | "الشبكه" => "netz",
        "عنوان" => "ipfest",
        "اتحاد" | "شبكه_الاجهزه" => "verbund",
        "ملفات" | "الملفات" | "قائمه" => "ls",
        "اعرض" | "عرض" => "zeige",
        "شغل" | "تشغيل" => "start",
        "عمليات" | "العمليات" => "prozesse",
        "تتبع" => "spur",
        "لوحه_المفاتيح" | "لوحه" | "مفاتيح" => "tastatur",
        "سجل" | "السجل" => "protokoll",
        "اعاده_تشغيل" | "اعاده" => "neustart",
        "ايقاف" | "اطفاء" => "aus",
        "انتقل" | "اذهب" | "ادخل" => "cd",
        "المسار" | "اين" => "pwd",
        "مسح" | "نظف" => "clear",
        "لغه" | "اللغه" => "sprache",
        "بدء" | "نظام" => "init",
        "ارسل_نبض" | "نبض" => "ping",
        _ => return None,
    })
}

/// Arabische Werte für Schalter
fn ar_wert(a: &str) -> String {
    match ar_norm(a).as_str() {
        "تشغيل" | "شغل" | "نعم" => String::from("an"),
        "ايقاف" | "اطفاء" | "لا" => String::from("aus"),
        "عربي" | "عربيه" | "العربيه" => String::from("ar"),
        "الماني" | "المانيه" => String::from("de"),
        "انجليزي" | "انكليزي" => String::from("us"),
        _ => String::from(a),
    }
}

fn exec(cmd: &str, rt: *mut crate::efi::RuntimeServices) {
    let mut words = split_args(cmd);
    let Some(first) = words.first().cloned() else { return };
    // arabischer Befehl? → Kernbefehl, Schalterwerte übersetzen
    if let Some(k) = ar_befehl(&first) {
        words[0] = String::from(k);
        for w in words.iter_mut().skip(1) {
            *w = ar_wert(w);
        }
    }
    let c = words[0].as_str();
    let args: alloc::vec::Vec<&str> = words[1..].iter().map(|s| s.as_str()).collect();
    if !allowed_when_closed(c) && !console_open() {
        return kprintln!("{CLOSED}");
    }
    match c {
        "cd" => {
            let ziel = match args.first().copied() {
                None | Some("~") => if is_dir("/root") { String::from("/root") } else { String::from("/") },
                Some(a) => crate::fs::normalize(&cwd(), a),
            };
            if is_dir(&ziel) {
                *crate::proc::SHELL_CWD.lock() = ziel;
            } else {
                kprintln!("cd: {ziel}: {}", crate::sprache::t("kein_verz"));
            }
        }
        "pwd" => kprintln!("{}", cwd()),
        "desktop" | "سطح-المكتب" => {
            if !desktop_starten() {
                kprintln!("ultar-shell nicht gefunden (/usr/bin/ultar-shell)");
            }
        }
        "clear" | "leeren" => kprint!("\x1b[2J\x1b[H"),
        "hilfe-ar" => {
            kprintln!("الأوامر العربية (والأمر المقابل):");
            kprintln!("مساعدة            هذه القائمة              (hilfe)");
            kprintln!("معلومات           المعالج والذاكرة          (info)");
            kprintln!("أنوية             أنوية المعالج            (kerne)");
            kprintln!("أجهزة             أجهزة PCI مع التعريف     (geraete)");
            kprintln!("تعريفات           التعريفات المدمجة         (treiber)");
            kprintln!("ورشة              أجهزة بلا تعريف          (werkstatt)");
            kprintln!("شاشة [1920x1080]  دقة الشاشة               (bildschirm)");
            kprintln!("صوت [هرتز] [مللي]  نغمة اختبار الصوت        (ton)");
            kprintln!("أقراص / أقسام 0   الأقراص والأقسام          (platten, partitionen)");
            kprintln!("شبكة / نبض <ip>   حالة الشبكة               (netz, ping)");
            kprintln!("اتحاد تشغيل|إيقاف  اتحاد أجهزة Ultar        (verbund)");
            kprintln!("ملفات [مسار]      محتوى المجلد             (ls)");
            kprintln!("اعرض <ملف>        عرض ملف                  (zeige)");
            kprintln!("انتقل <مجلد>      تغيير المجلد             (cd)");
            kprintln!("المسار            المجلد الحالي            (pwd)");
            kprintln!("شغل <برنامج>      تشغيل برنامج             (start)");
            kprintln!("عمليات            العمليات الجارية          (prozesse)");
            kprintln!("لوحة عربي|ألماني|إنجليزي  تخطيط لوحة المفاتيح (tastatur) – أو Alt+Shift");
            kprintln!("سجل               سجل النواة               (protokoll)");
            kprintln!("مسح               مسح الشاشة               (clear)");
            kprintln!("لغة عربي|ألماني|إنجليزي  لغة النظام     (sprache)");
            kprintln!("إعادة_تشغيل | إيقاف  (neustart | aus)");
        }
        "hilfe" | "help" | "?" if crate::sprache::get() == crate::sprache::AR => exec("hilfe-ar", rt),
        "hilfe" | "help" | "?" => {
            kprintln!("info          Prozessor, Speicher, Laufzeit");
            kprintln!("geraete       alle PCI-Geräte mit Treiber");
            kprintln!("treiber       eingebaute Treiber");
            kprintln!("werkstatt     Geräte ohne Treiber als Bauplan (für tools/treiber-werkstatt)");
            kprintln!("anzeige [BxH]  Auflösung zeigen/umstellen (auch: bildschirm);  ton [hz] [ms]  Prüfton;  smbus [adr reg];  zufall");
            kprintln!("platten       Datenträger (platten irq [nvme|ahci=auto|on|off]);  partitionen <n>;  lesen <n> <sektor>");
            kprintln!("netz          Netzwerk-Zustand;  dhcp;  ping <ip>;  ipfest <a.b.c.d/nn> [router]");
            kprintln!("firewall [offen [tcp|udp] <port> [nutzer <uid>] | zu [tcp|udp] <port> | sperre|entsperre [tcp|udp] <port>|ziel <a.b.c.d[/n]> | ping an|aus]  Brandmauer (Standard: eingehend alles zu);  sicherheit;  iommu [probe|quarantaene|grenze|fehlertest|umleitung eigen|fremd|alt]");
            kprintln!("gruppen       Gruppen: Speicher und Prozesse je Gruppe, Grenzen, Schutzregeln");
            kprintln!("verbund [an|aus]  Ultar-Verbund: Schalter und Geräte im Netz (auch /proc/ultar/verbund)");
            kprintln!("dateien [pfad]  Dateibaum (FAT der Startpartition + RAM);  zeige <datei>");
            kprintln!("start <programm> [argumente]  Linux-Programm (statisch, x86_64) starten – auch direkt: busybox sh");
            kprintln!("init [pfad]   ultar-init als PID 1 starten (Dienste aus /etc/ultar/services)");
            kprintln!("prozesse      laufende Prozesse;  kerne  Prozessorkerne;  spur an|aus  Systemaufrufe zeigen");
            kprintln!("cd <pfad>     Verzeichnis wechseln;  pwd  aktuelles Verzeichnis;  clear  Bild löschen");
            kprintln!("tastatur de|us|ar   (Alt+Shift schaltet Arabisch um)");
            kprintln!("sprache ar|de|en  Systemsprache (wird gespeichert)");
            kprintln!("مساعدة        arabische Befehle (z. B. معلومات، ملفات، انتقل، شبكة)");
            kprintln!("geraet        Geräteart (PC/Laptop/Server/Handy), Ausgabe, Grafik");
            kprintln!("anzeige [BxH] Anzeigen und Auflösungen; z. B. anzeige 1920x1080");
            kprintln!("protokoll     Kernprotokoll");
            kprintln!("absturz       Protokoll des letzten Kernstopps (aus der Firmware)");
            kprintln!("neustart | aus");
        }
        "info" => info(),
        "kerne" => {
            let (on, all) = crate::apic::cpu_count();
            kprintln!("{on} von {all} Prozessorkernen aktiv, Zeitgeber {} Hz, {} Takte", crate::apic::HZ, crate::apic::ticks());
        }
        "dateien" => {
            let p = crate::fs::normalize(&cwd(), args.first().copied().unwrap_or("."));
            match crate::fs::open(&p) {
                Some(crate::fs::Node::Dir(v)) => {
                    for e in v {
                        if e.kind == crate::fs::Kind::Dir {
                            kprintln!("  {}/", e.name);
                        } else {
                            kprintln!("  {:<28} {:>10}", e.name, e.size);
                        }
                    }
                }
                Some(_) => kprintln!("{p}: keine Verzeichnis"),
                None => kprintln!("{p}: nicht gefunden"),
            }
        }
        "zeige" => {
            let p = crate::fs::normalize(&cwd(), args.first().copied().unwrap_or(""));
            if matches!(crate::fs::open(&p), Some(crate::fs::Node::Dev(crate::fs::EIO_NODE))) {
                kprintln!("{p}: E/A-Fehler (EIO)");
                return;
            }
            match crate::fs::read_all(&p) {
                Some(d) => kprint!("{}", String::from_utf8_lossy(&d[..d.len().min(16384)])),
                None => kprintln!("{p}: nicht gefunden"),
            }
        }
        "spur" if args.first() == Some(&"fehler") => {
            // only failing calls (not ENOENT/EAGAIN/EINTR) of processes whose name holds the word
            let word = args.get(1).copied().unwrap_or("");
            crate::syscall::trace_errors(Some(word));
            kprintln!("Spur der fehlschlagenden Systemaufrufe an ({})", if word.is_empty() { "alle Prozesse" } else { word });
        }
        // read throughput of one file from its disk (the measurement of the verified start, OFFEN-PLAN 7.3):
        // file data is not cached, so every call reads (and on a verified slot checks) all of its blocks
        "lesezeit" => {
            let p = crate::fs::normalize(&cwd(), args.first().copied().unwrap_or(""));
            let t0 = crate::arch::rdtsc();
            let node = crate::fs::open(&p);
            let us = crate::arch::rdtsc().wrapping_sub(t0).saturating_mul(1000) / crate::arch::tsc_khz().max(1);
            match node {
                Some(crate::fs::Node::File(d)) => {
                    kprintln!("lesezeit {p}: {} Bytes in {us} us ({} MB/s)", d.len(), if us == 0 { 0 } else { d.len() as u64 / us })
                }
                Some(crate::fs::Node::Dev(crate::fs::EIO_NODE)) => kprintln!("{p}: E/A-Fehler (EIO)"),
                _ => kprintln!("{p}: keine Datei"),
            }
        }
        "spur" => {
            let on = args.first() != Some(&"aus");
            if !on {
                crate::syscall::trace_errors(None);
            }
            crate::syscall::TRACE.store(on, core::sync::atomic::Ordering::Relaxed);
            kprintln!("Systemaufruf-Spur {}", if on { "an" } else { "aus" });
        }
        "prozesse" | "ps" => {
            for p in crate::proc::list::all().unwrap_or_default() {
                kprintln!("{:>5} {:>5}  {:<20} {:?}", p.pid, p.ppid, &*p.name, p.state);
            }
        }
        "init" => {
            // ultar-init als PID 1 auf dem eigenen Kern
            let path = args.first().copied().unwrap_or("/sbin/ultar-init");
            let Some(p) = find_program(path) else { return kprintln!("{path}: nicht gefunden") };
            let envp = ["PATH=/usr/sbin:/usr/bin:/sbin:/bin", "HOME=/root", "TERM=linux", "ULTAR_EDITION=desktop"].iter().map(|s| String::from(*s)).collect();
            match crate::proc::spawn_init(&p, alloc::vec![String::from("ultar-init")], envp) {
                Ok(_) => crate::proc::run_all(),
                Err(e) => kprintln!("{e}"),
            }
        }
        "start" => {
            if let Some(&prog) = args.first() {
                run_program(prog, &args);
            } else {
                kprintln!("start <programm> [argumente]");
            }
        }
        // a driver in user mode on a kernel without init: only the right device_handle and its devices
        "treiberprozess" => treiberprozess(&args),
        // tests only (OFFEN-PLAN P4.5): a program whose system calls see refused memory
        "zuteilfehler" => zuteilfehler(&args),
        "geraete" => {
            for b in DEVICES.lock().iter().filter(|b| !b.gone) {
                let d = &b.dev;
                let drv = b.driver.unwrap_or(if b.error.is_some() { "FEHLER" } else { "-" });
                kprintln!("{}  {:<26} {}", d.id(), d.class_name(), drv);
            }
        }
        "treiber" => {
            for d in crate::drivers::ALL {
                let n = DEVICES.lock().iter().filter(|b| b.driver == Some(d.name())).count();
                kprintln!("{:<14} {:<10} {} Gerät(e)", d.name(), d.origin(), n);
            }
            kprintln!("{:<14} {:<10} Tastatur (Abfrage)", "ps2kbd", "hand");
        }
        "werkstatt" => crate::werkstatt::report(),
        "ton" => {
            let hz = args.first().and_then(|a| a.parse::<u64>().ok()).unwrap_or(880);
            let ms = args.get(1).and_then(|a| a.parse::<u64>().ok()).unwrap_or(400);
            match crate::drivers::gen_hda::info() {
                None => kprintln!("ton: keine Tonausgabe (kein HD-Audio-Gerät mit Treiber)"),
                Some(i) => match crate::drivers::gen_hda::ton(hz, ms) {
                    Ok(n) => kprintln!("[ton] {hz} Hz, {} ms ({n} Byte) über {i}", n as u64 * 1000 / 192_000),
                    Err(e) => kprintln!("ton: {e}"),
                },
            }
        }
        "smbus" => {
            use crate::drivers::gen_smbus as s;
            let zahl = |a: &str| u8::from_str_radix(a.trim_start_matches("0x"), 16).ok();
            match (args.first().and_then(|a| zahl(a)), args.get(1).and_then(|a| zahl(a))) {
                (Some(adr), Some(reg)) => match s::lies(adr, reg) {
                    Some(v) => kprintln!("smbus {adr:#04x} Register {reg:#04x} = {v:#04x}"),
                    None => kprintln!("smbus: keine Antwort von {adr:#04x}"),
                },
                _ => match s::geraete() {
                    None => kprintln!("smbus: kein Controller mit Treiber"),
                    Some(g) => {
                        kprintln!("{} Gerät(e) – lesen: smbus <adr-hex> <reg-hex>", g.len());
                        for (adr, typ) in g {
                            kprintln!("{adr:#04x}  Speicherriegel-Kennung (SPD): {}", s::speichertyp(typ));
                        }
                    }
                },
            }
        }
        "zufall" => {
            let mut b = [0u8; 16];
            let n = crate::drivers::virtio_rng::fuelle(&mut b);
            let hex: alloc::string::String = b[..n].iter().map(|x| alloc::format!("{x:02x}")).collect();
            if n > 0 {
                kprintln!("virtio-rng: {hex}");
            }
            kprintln!("Kern-Vorrat: {:016x}", crate::arch::zufall());
        }
        "geraet" | "geraeteart" => crate::kprint!("{}", crate::geraet::text()),
        "anzeige" | "aufloesung" | "bildschirm" => crate::grafik::befehl(args.first().copied()),
        "usb4" | "thunderbolt" => crate::drivers::usb4_cmd::befehl(&args),
        "platten" if args.first() == Some(&"irq") => crate::drivers::disk_irq::command(args.get(1).copied()),
        "platten" if args.first() == Some(&"probe") => match crate::svcdev::pci::block_probe(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX)) {
            Ok(ms) => kprintln!("PLATTEN-PROBE: ALLES OK (lesen in stuecken, schreiben, leeren, zuruecklesen; {ms} ms)"),
            Err(e) => kprintln!("PLATTEN-PROBE: FEHLER: {e}"),
        },
        "einhaengen" => {
            let lines = crate::fs::mount_late();
            for l in &lines {
                kprintln!("{l}");
            }
            if lines.is_empty() {
                kprintln!("keine neue platte");
            }
        }
        "platten" => {
            for (i, b) in BLOCK.lock().iter().enumerate() {
                kprintln!("{i}: {}  {} MB  Sektor {} B", b.name(), b.sectors() * b.sector_size() as u64 >> 20, b.sector_size());
            }
        }
        "lesen" => {
            let n: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let lba: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            let mut bl = BLOCK.lock();
            let Some(d) = bl.get_mut(n) else { return kprintln!("keine Platte {n}") };
            let mut buf = vec![0u8; d.sector_size()];
            match d.read(lba, &mut buf) {
                Ok(()) => hexdump(&buf[..256]),
                Err(e) => kprintln!("Fehler: {e}"),
            }
        }
        "partitionen" => {
            let n: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            partitions(n);
        }
        "netz" => {
            match *crate::net::CONFIG.lock() {
                Some(c) => kprintln!("IP {}  Maske {}  Router {}  DNS {}", ip(c.ip), ip(c.mask), ip(c.gw), ip(c.dns)),
                None => kprintln!("keine Adresse ({} Netzwerkgerät(e)) – `dhcp`", NET.lock().len()),
            }
            for l in crate::socket::list() {
                kprintln!("  {l}");
            }
            let ix = crate::drivers::gen_ixgbe::irq_count();
            if ix > 0 {
                kprintln!("  10G MSI-X-Unterbrechungen: {ix}");
            }
        }
        "dhcp" => dhcp(),
        "ipfest" => {
            let Some(a) = args.first() else { return kprintln!("ipfest <a.b.c.d/nn> [router]") };
            let (ipt, nn) = a.split_once('/').unwrap_or((a, "24"));
            let (Some(i), Ok(nn)) = (crate::net::parse_ip(ipt), nn.parse::<u32>()) else { return kprintln!("ungültig") };
            let m = if nn == 0 { 0 } else { u32::MAX << (32 - nn.min(32)) }.to_be_bytes();
            let gw = args.get(1).and_then(|g| crate::net::parse_ip(g)).unwrap_or([i[0], i[1], i[2], 1]);
            crate::net::set_static(crate::net::active_nic(), crate::net::Config { ip: i, mask: m, gw, dns: gw, ..Default::default() });
            kprintln!("[netz] fest: IP {} Maske {} Router {}", ip(i), ip(m), ip(gw));
        }
        "firewall" => match crate::firewall::befehl(&args.join(" ")) {
            Ok(t) => kprint!("{t}{}", if t.ends_with('\n') { "" } else { "\n" }),
            Err(e) => kprintln!("{e}"),
        },
        "sicherheit" => kprint!("{}", crate::sicherheit_text()),
        // DMA domains per device (same text as /proc/ultar/iommu)
        "iommu" => {
            if args.first().copied() == Some("probe") {
                // isolation check: virtio-rng is offered a page outside its domain (the device is
                // switched off afterwards)
                match crate::drivers::virtio_rng::dma_probe() {
                    None => kprintln!("iommu probe: kein virtio-rng"),
                    Some(kept) => {
                        crate::iommu::report();
                        kprintln!("iommu probe: fremde seite {}", if kept { "unberuehrt (getrennt)" } else { "BESCHRIEBEN (nicht getrennt)" });
                    }
                }
            }
            if args.first().copied() == Some("quarantaene") {
                // fail-closed check: a buffer whose IOTLB invalidation counts as unconfirmed is held
                kprintln!("{}", crate::iommu::check_quarantine());
            }
            if args.first().copied() == Some("domaene") {
                // the entry of virtio-rng names a foreign table: found and put right (OFFEN-PLAN 7.27)
                kprintln!("{}", crate::iommu::check_domain());
            }
            if args.first().copied() == Some("umleitung") {
                // interrupt remapping: virtio-rng sends a message with its own / a foreign entry /
                // the old format (one foreign or old per start: the host then drops the device)
                kprintln!("{}", crate::iommu::ir::check(args.get(1).copied().unwrap_or("eigen")));
            }
            if args.first().copied() == Some("grenze") {
                // the quarantine's limit: over it, the device stops and its domain is released
                // (virtio-rng only, stopped until the next start)
                kprintln!("{}", crate::iommu::check_limit());
            }
            if args.first().copied() == Some("stopp") {
                // what a fault storm (`sturm`, lifted after a completed reset) or an unconfirmed
                // invalidation (`fest`, until the next start) does to a device: bus mastering off,
                // its driver process gets EIO (HW-11, tools/kern-test/pci-griff.sh)
                iommu_stopp(args.get(1).copied().unwrap_or(""), args.get(2).copied().unwrap_or("sturm"));
            }
            if args.first().copied() == Some("fehlertest") {
                // fail-closed check for foreign memory: unconfirmed removal -> bus mastering off
                // (virtio-rng only, stopped until the next start)
                kprintln!("{}", crate::iommu::check_stop());
            }
            kprint!("{}", crate::iommu::text())
        }
        // resource groups: use, limits and the dynamic rules (same text as /proc/ultar/gruppen)
        "gruppen" => kprint!("{}", crate::groups::files::table().unwrap_or_default()),
        "verbund" => {
            match args.first().copied() {
                Some("an") => crate::verbund::schalten(true),
                Some("aus") => crate::verbund::schalten(false),
                _ => {}
            }
            crate::socket::poll();
            let g = crate::verbund::geraete();
            kprintln!("Ultar-Verbund {} – {} Gerät(e) im Netz", if crate::verbund::aktiv() { "AN" } else { "AUS" }, g.len());
            for x in g {
                kprintln!("  {}  {:<16} {:<8} {} Port {}  {}/{} Kerne frei", x.kennung, x.name, x.ausgabe, ip(x.ip), x.port, x.frei, x.kerne);
            }
        }
        "ping" => {
            let Some(dst) = args.first().and_then(|s| crate::net::parse_ip(s)) else { return kprintln!("ping <a.b.c.d>") };
            match crate::net::ping(crate::net::active_nic(), dst) {
                Some(ms) => kprintln!("Antwort von {} in {ms} ms", ip(dst)),
                None => kprintln!("keine Antwort von {}", ip(dst)),
            }
        }
        "tastatur" => {
            use core::sync::atomic::Ordering::Relaxed;
            let wahl = args.first().copied().unwrap_or("de");
            let ar = wahl == "ar";
            crate::drivers::ps2kbd::ARABIC.store(ar, Relaxed);
            if !ar {
                crate::drivers::ps2kbd::GERMAN.store(wahl != "us", Relaxed);
            }
            match wahl {
                "ar" => kprintln!("لوحة المفاتيح: عربي (Alt+Shift للتبديل)"),
                "us" => kprintln!("Tastatur: US"),
                _ => kprintln!("Tastatur: deutsch"),
            }
        }
        "protokoll" => {
            let mut v = alloc::vec::Vec::new();
            crate::klog::dump(|b| v.extend_from_slice(b));
            kprint!("{}", String::from_utf8_lossy(&v));
        }
        // the record of the last kernel stop (panik.rs)
        "absturz" => kprint!("{}", crate::panik::text()),
        // test kernels only (ULTAR_TEST_FEHLER, testfehler.rs): faults on purpose
        "testfehler" if crate::testfehler::AN => {
            if !crate::testfehler::geraet(&args) && !crate::testfehler::ausloesen(args.first().copied().unwrap_or("")) {
                kprintln!("testfehler panik|kstapel|wachhund|schleife|stand|xhci|stumm <vvvv:dddd>|steckplatz <n>|geraet <vvvv:dddd> toetet|mitten|haengt|unsinn|dma-weg|domaene");
            }
        }
        "neustart" | "reboot" => {
            kprintln!("{}", crate::sprache::t("neustart"));
            crate::fs::settle_all();
            crate::power::neustart()
        }
        "aus" | "poweroff" => {
            kprintln!("{}", crate::sprache::t("aus"));
            crate::fs::settle_all();
            crate::power::aus()
        }
        "sprache" | "language" => {
            match args.first().and_then(|a| crate::sprache::aus_code(a)) {
                Some(l) => {
                    crate::sprache::set(l);
                    crate::sprache::speichern();
                }
                None => kprintln!("sprache ar|de|en"),
            }
            kprintln!("{}", crate::sprache::code());
        }
        _ => {
            let mut all = alloc::vec![c];
            all.extend(args.iter().copied());
            if find_program(c).is_some() {
                run_program(c, &all);
            } else {
                kprintln!("{}: {c} ({})", crate::sprache::t("unbekannt"), crate::sprache::t("hilfe"))
            }
        }
    }
}

/// Befehlszeile zerlegen: Leerzeichen trennen, '…' und "…" halten zusammen
fn split_args(s: &str) -> alloc::vec::Vec<String> {
    let mut out = alloc::vec::Vec::new();
    let mut cur = String::new();
    let mut q: Option<char> = None;
    let mut any = false;
    for c in s.chars() {
        match (q, c) {
            (None, '\'') | (None, '"') => {
                q = Some(c);
                any = true;
            }
            (Some(x), c) if c == x => q = None,
            (None, c) if c.is_whitespace() => {
                if any {
                    out.push(core::mem::take(&mut cur));
                    any = false;
                }
            }
            (_, c) => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

fn find_program(name: &str) -> Option<String> {
    let cands: alloc::vec::Vec<String> = if name.contains('/') {
        alloc::vec![crate::fs::normalize(&cwd(), name)]
    } else {
        ["/bin/", "/usr/bin/", "/ultar/bin/", "/boot/efi/bin/", "/"].iter().map(|d| alloc::format!("{d}{name}")).collect()
    };
    cands.into_iter().find(|p| matches!(crate::fs::stat(p), Some((0, _))))
}

/// `zuteilfehler <n> <saat> <programm> [argumente]`: run the program in the foreground with about one in
/// `n` refusable memory requests of its system calls (and its children's) refused (`zuteilfehler.rs`;
/// `n` = 0: none), then report the injected refusals and the free pages before and after – the line
/// the test tools/kern-test/zuteilfehler.sh compares across runs to find a leak.
fn zuteilfehler(args: &[&str]) {
    let (Some(n), Some(seed), Some(&prog)) = (args.first().and_then(|a| a.parse::<u64>().ok()), args.get(1).and_then(|a| a.parse::<u64>().ok()), args.get(2)) else {
        return kprintln!("zuteilfehler <n> <saat> <programm> [argumente]  (etwa jede n-te verweigerbare Anfrage scheitert, 0 = keine)");
    };
    let Some(path) = find_program(prog) else { return kprintln!("{prog}: nicht gefunden (dateien /bin)") };
    let argv: alloc::vec::Vec<String> = args[2..].iter().map(|s| String::from(*s)).collect();
    let envp = ["PATH=/bin:/ultar/bin", "HOME=/", "TERM=linux", "USER=root"].iter().map(|s| String::from(*s)).collect();
    let page = |b: u64| b / crate::mem::PAGE;
    let before = page(mem::free_bytes());
    crate::zuteilfehler::set(n, seed);
    match crate::proc::spawn(&path, argv, envp) {
        Ok(pid) => {
            crate::zuteilfehler::mark(pid);
            crate::proc::run_all();
        }
        Err(e) => kprintln!("{e}"),
    }
    let (asked, injected) = crate::zuteilfehler::stats();
    crate::zuteilfehler::set(0, 0);
    let (_, held, used, _) = mem::stats();
    kprintln!(
        "[zuteilfehler] 1/{n} Saat {seed}: {injected} von {asked} Anfragen verweigert; frei vorher {before} nachher {} Seiten; Heap {} KiB belegt in {} KiB; Fehlfreigaben {}",
        page(mem::free_bytes()),
        used >> 10,
        held >> 10,
        mem::bad_frees()
    );
}

/// Programm im Vordergrund ausführen, bis es (und alle Kinder) beendet ist
fn run_program(name: &str, args: &[&str]) {
    let Some(path) = find_program(name) else { return kprintln!("{name}: nicht gefunden (dateien /bin)") };
    let argv: alloc::vec::Vec<String> = args.iter().map(|s| String::from(*s)).collect();
    let envp = ["PATH=/bin:/ultar/bin", "HOME=/", "TERM=linux", "USER=root", "SHELL=/bin/sh", "PS1=ultar$ "].iter().map(|s| String::from(*s)).collect();
    match crate::proc::spawn(&path, argv, envp) {
        Ok(_) => crate::proc::run_all(),
        Err(e) => kprintln!("{e}"),
    }
}

fn hexdump(b: &[u8]) {
    for (i, row) in b.chunks(16).enumerate() {
        kprint!("{:04x}  ", i * 16);
        for x in row {
            kprint!("{x:02x} ");
        }
        kprint!(" ");
        for &x in row {
            kprint!("{}", if (0x20..0x7f).contains(&x) { x as char } else { '.' });
        }
        kprintln!();
    }
}
