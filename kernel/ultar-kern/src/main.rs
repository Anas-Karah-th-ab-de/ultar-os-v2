//! Ultar-Kern – eigener Rust-Kernel von KM Code Craft.
//!
//! Startet als UEFI-Programm, holt sich Bildschirm, Speicherkarte und ACPI von der Firmware, verlässt sie
//! (ExitBootServices) und betreibt die Maschine danach allein: eigene GDT/IDT, eigener Speicher, eigene
//! Treiber (PCI, virtio, NVMe, Tastatur), eigener Netzwerkstapel – ohne Linux.
//! Geräte ohne Treiber meldet die Treiber-Werkstatt als Bauplan (siehe werkstatt.rs, tools/treiber-werkstatt).

#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]

extern crate alloc;

mod acct;
mod acpi;
mod apic;
mod arch;
mod bild;
mod bootslot;
mod buddy;
mod console;
mod cpuschutz;
mod cred;
mod crypt;
mod devices;
mod driver;
mod drivers;
mod efi;
mod eingabe;
mod ext4;
mod fdcalls;
#[cfg(feature = "ferntest")]
mod ferntest;
mod firewall;
mod flock;
mod fs;
mod geraet;
mod grafik;
mod groups;
mod heap;
mod ident;
mod input;
mod install;
mod iommu;
mod isolation;
mod itimer;
mod kaslr;
mod kpti;
mod memfd;
mod power;
mod prio;
mod rlimit;
mod schutzprobe;
mod scm;
mod shm;
mod sprache;
mod startseite;
mod svcdev;
// shipped kernel: the laboratory's remote test is not compiled at all
mod bigfile;
mod dhcp;
#[cfg(not(feature = "ferntest"))]
#[path = "ferntest_off.rs"]
mod ferntest;
mod filemap;
mod genl;
mod irqwait;
mod kernspeed;
mod klog;
mod kstack;
mod le;
mod lvm;
mod mem;
mod msg;
mod msi;
mod net;
mod ofile;
mod oom;
mod paging;
mod panik;
mod pci;
mod percpu;
mod perm;
mod pipe;
mod proc;
mod procfs;
mod pty;
mod rawpart;
mod route;
mod rtnl;
mod selftest;
mod shell;
mod signal;
mod slab;
mod socket;
mod syscall;
mod testfehler;
mod trap;
mod trybuf;
mod uds;
mod verbund;
mod verity;
mod vmplace;
mod wachhund;
mod waitid;
mod waitkey;
mod werkstatt;
mod zufall;
mod zuteilfehler;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    stop(format_args!("{info}"))
}

/// The kernel stops for good: its own memory is damaged (a free page or block overwritten, an
/// object freed that is not alive, a stack run over) or it panicked. Going on would hand out memory
/// that is in use. Logs the reason, the callers and whose stack a damaged address lies in; during a
/// remote test the machine then ends the test, else it halts.
pub fn stop(why: core::fmt::Arguments) -> ! {
    // the other cores halted first, the console free (panik.rs, K-08)
    panik::eintritt();
    kprintln!("\n{}: {why}", sprache::t("panik"));
    let rsp: u64;
    // SAFETY: reads the stack pointer only.
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp) };
    trap::stop_details(0, rsp & !7);
    let damaged = buddy::DAMAGED.swap(0, core::sync::atomic::Ordering::Relaxed);
    if damaged != 0 {
        proc::stack_report(damaged);
    }
    // record into the firmware, then the restart policy (a trial restarts at once, panik.rs)
    panik::ende()
}

#[no_mangle]
pub extern "efiapi" fn efi_main(image: efi::Handle, st: *mut efi::SystemTable) -> efi::Status {
    // KASLR first: the kernel continues in a copy at a random place (kaslr.rs); nothing ran before
    // SAFETY: the first step of the first call, firmware phase, `image`/`st` as the firmware passed them.
    if let Some(status) = unsafe { kaslr::verlegen(image, st) } {
        return status;
    }
    // VS-1: the sealed data key from the loader (or why there is none), copied and wiped at the source
    {
        let mut h = [0u8; ultar_slots::seal::HANDOFF_LEN];
        // SAFETY: firmware phase; `image`/`st` are what the firmware passed.
        let (got, tpm) = unsafe { efi::seal_handoff(image, st, &mut h) };
        crypt::take_handoff(got.then_some(&h[..]), tpm);
        crypt::wipe(&mut h);
    }
    // A/B start: the slot the loader chose (load options), before anything else depends on it
    let mut options = [0u16; ultar_slots::layout::OPTIONS_MAX];
    // SAFETY: still in the firmware phase; `image`/`st` are what the firmware passed.
    let n = unsafe { efi::load_options(image, st, &mut options) };
    // the display driver's opt-in word is not one of the A/B chain's (which refuses unknown ones)
    let n = drivers::intel_display::take_boot_option(&mut options, n);
    let n = drivers::nvidia_display::take_boot_option(&mut options, n);
    let n = drivers::intel_npu::take_boot_option(&mut options, n);
    let n = drivers::disk_irq::take_boot_option(&mut options, n);
    let n = kpti::take_boot_option(&mut options, n);
    bootslot::init(&options[..n]);
    let mut schalter = [0u8; 8];
    // SAFETY: still in the firmware phase; `image`/`st` are what the firmware passed.
    unsafe { drivers::intel_display::guard::firmware_phase(image, st) };
    // SAFETY: as above.
    unsafe { drivers::intel_display::gt_start::firmware_phase(image, st) };
    // SAFETY: firmware image, system table and file buffer remain valid in the boot phase.
    if let Some(k) =
        unsafe { efi::datei_lesen(image, st, drivers::nvidia_display::FILE_PATH, &mut schalter) }
    {
        drivers::nvidia_display::opt_in_file(&schalter[..k]);
    }
    // SAFETY: firmware phase; `image`/`st` are what the firmware passed.
    unsafe { drivers::intel_npu::firmware_phase(image, st) };
    // SAFETY: as above.
    unsafe { drivers::disk_irq::firmware_phase(image, st) };
    // SAFETY: as above (KPTI switch \ultar\kpti, kpti.rs).
    unsafe { kpti::firmware_phase(image, st) };
    // SAFETY: as above (owner's choice for machines without VT-d, \ultar\dma-schutz, iommu.rs).
    unsafe { iommu::firmware_phase(image, st) };
    // SAFETY: as above (devices for driver processes, \ultar\treiberprozess, drivers/mod.rs).
    unsafe { drivers::firmware_phase(image, st) };
    // SAFETY: firmware phase; `st` is what the firmware passed (record of the last kernel stop, panik.rs).
    unsafe { panik::firmware_phase(st) };
    // remote hardware test: its flag as the firmware reads it (the test works without Ultar's disk drivers)
    #[cfg(feature = "ferntest")]
    {
        let mut fern = [0u8; 64];
        // SAFETY: firmware image, system table and file buffer remain valid in the boot phase.
        if let Some(k) = unsafe { efi::datei_lesen(image, st, ferntest::EFI_PATH, &mut fern) } {
            ferntest::frueh(&fern[..k]);
        }
    }
    // Systemsprache von der Startpartition (installiertes System): gilt ab dem ersten Bild
    // SAFETY: firmware phase; `image`/`st` are what the firmware passed.
    if let Some(l) = unsafe { efi::sprache_lesen(image, st) } {
        sprache::set(l);
        sprache::FEST.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    // SAFETY: firmware phase (ConOut valid); `st` is what the firmware passed.
    unsafe { efi::print(st, concat!(ultar_brand::product!(), " ...\n")) };
    // Installationsmedium mit bereits installierter Platte: installiertes System starten (Taste I = Installation)
    // SAFETY: firmware phase; `image`/`st` are what the firmware passed.
    unsafe { efi::kettenstart(image, st) };
    // the firmware's memory attributes table (W^X of its runtime code), while its memory is still its own
    // SAFETY: firmware phase; `st` is what the firmware passed.
    unsafe { paging::wx::firmware::read_mat(st) };
    // SAFETY: once, still in the firmware phase; no boot service is used after this call.
    let boot = unsafe { efi::take_over(image, st) };
    efi::set_runtime(boot.runtime);
    // Ab hier gehört die Maschine dem Ultar-Kern
    arch::cli();
    console::serial_init();
    console::screen_init(boot.fb);
    // installiertes System: ruhiger Start (Protokoll nur seriell und über `protokoll`), Startbild statt Textflut
    let ruhig = sprache::FEST.load(core::sync::atomic::Ordering::Relaxed);
    console::grafik(ruhig);
    // SAFETY: the boot core alone, interrupts off, in the order each start-up function asks for
    // (`# Safety` of percpu::init, arch::init_gdt/init_idt, trap::init, paging::init, apic::init …):
    // GDT before IDT, the kernel's page table before memory and W^X, all before the other cores start.
    unsafe {
        percpu::init(0);
        arch::init_gdt();
        arch::init_idt();
        trap::init();
        arch::calibrate_tsc();
        bootslot::report();
        panik::melden();
        let fb = boot
            .fb
            .map(|f| (f.base, f.stride as u64 * f.height as u64 * 4));
        // Prozessor-Schutz an: SMEP/SMAP/UMIP (der Kern greift auf Benutzerspeicher nur über die Seitentabelle zu)
        arch::haerten();
        arch::pat_setzen();
        arch::hwp_an();
        // without NX there is no W^X: no start (clear message)
        paging::wx::nx_required();
        paging::init(mem::top(&boot), fb);
        cpuschutz::wp_an();
        mem::init(&boot);
        // W^X without exceptions: kernel code read-only, everything else not executable; the firmware's
        // runtime code only during a runtime call (paging/wx/firmware.rs). Without it: no start.
        let mut rt = [(0u64, 0u64); 64];
        for (slot, d) in rt.iter_mut().zip(boot.regions().filter(|d| d.typ == 5)) {
            *slot = (d.phys, d.phys + d.pages * 4096);
        }
        if !paging::wx::protect(&rt) {
            console::grafik(false);
            kprintln!("{}", msg::WX_REFUSED);
            arch::halt_forever();
        }
        // the image the firmware loaded is not the running one any more (KASLR): wiped, nothing stays
        // at the predictable address
        kaslr::alte_kopie_loeschen();
        kprintln!("{}", msg::wx_selfcheck(paging::wx::selfcheck()));
        // KPTI (Meltdown): Vorlage der Benutzer-Sicht, bevor ein Prozess oder ein weiterer Kern entsteht
        kpti::init();
        // the random service before anything that needs tokens or sequence numbers (and before the
        // other cores start, so the seeding runs once, undisturbed)
        zufall::init();
        apic::init();
        ferntest::armieren();
        #[cfg(feature = "remote-test")]
        apic::arm_deadline(match option_env!("ULTAR_DEADLINE_MS") {
            Some(ms) => ms.parse().unwrap_or(180_000),
            None => 180_000,
        });
        // freie Seite unter 1 MB für den Startcode der weiteren Kerne (bevorzugt 0x8000)
        let free = |a: u64| {
            boot.regions().any(|d| {
                crate::efi::usable(d.typ) && d.phys <= a && d.phys + d.pages * 4096 >= a + 0x1000
            })
        };
        // zwei Seiten: Startcode + Kopie der obersten Seitentabelle (muss unter 4 GB liegen)
        let ok2 = |a: u64| free(a) && free(a + 0x1000);
        let tramp = if ok2(0x8000) {
            0x8000
        } else {
            (0x1000..0x9e000u64)
                .step_by(0x1000)
                .find(|&a| ok2(a))
                .unwrap_or(0)
        };
        if tramp == 0 {
            for d in boot.regions().filter(|d| d.phys < 0x10_0000) {
                kprintln!(
                    "[smp] Speicher unter 1 MB: {:#x} +{} Seiten Typ {}",
                    d.phys,
                    d.pages,
                    d.typ
                );
            }
        }
        apic::start_aps(boot.rsdp, tramp);
    }
    kernspeed::mark("kern");
    startseite::startbild(15, "p_kern");
    kprintln!(
        concat!(
            "Ultar-Kern {} – eigener Kernel von ",
            ultar_brand::vendor!(),
            " (Rust, ohne Linux)"
        ),
        env!("CARGO_PKG_VERSION")
    );
    kprintln!(
        "[schutz] Prozessor: {}, Netz standardmäßig zu (nichts von außen erreichbar)",
        cpuschutz::kurz()
    );
    if let Some(f) = boot.fb {
        kprintln!(
            "[kern] Bildschirm {}x{} ({})",
            f.width,
            f.height,
            if f.bgr { "BGR" } else { "RGB" }
        );
    }
    kprintln!("[kern] ACPI-Wurzel {:#x}", boot.rsdp);
    power::init(boot.rsdp);
    grafik::init_gop(boot.fb);
    geraet::init(boot.smbios, boot.rsdp);
    shell::info();

    kernspeed::mark("hardware");
    startseite::startbild(35, "p_hw");
    match pci::init_ecam(boot.rsdp) {
        0 => kprintln!(
            "[pci] kein ECAM (MCFG fehlt): erweiterter Konfigurationsraum nicht verfügbar"
        ),
        b => kprintln!(
            "[pci] ECAM bei {:#x}: erweiterter Konfigurationsraum verfügbar",
            b
        ),
    }
    let devs = pci::scan();
    kprintln!("[pci] {} Gerät(e) gefunden", devs.len());
    wachhund::init(&devs);
    bootslot::report_trial();
    // DMA-Schutz (VT-d) einschalten, bevor die Treiber mit DMA beginnen
    if ferntest::noiommu() {
        kprintln!("[iommu] off for this remote test (noiommu)");
        iommu::protection_ranges_off(boot.rsdp);
    } else {
        iommu::init(boot.rsdp, &boot, &devs);
    }
    driver::bind_all(devs);
    kernspeed::mark("treiber gebunden");
    iommu::report();
    kernspeed::mark("netz");
    startseite::startbild(60, "p_net");
    if !driver::NET.lock().is_empty() {
        // nicht lange auf den Server warten: was nicht gleich antwortet, holt `dhcp::tick` nach
        dhcp::DHCP_WAIT_MS.store(500, core::sync::atomic::Ordering::Relaxed);
        shell::dhcp();
        dhcp::DHCP_WAIT_MS.store(4500, core::sync::atomic::Ordering::Relaxed);
    }
    kernspeed::mark("dhcp");
    let n = driver::BLOCK.lock().len();
    for i in 0..n {
        shell::partitions(i);
    }
    kernspeed::mark("platten");
    startseite::startbild(80, "p_disk");
    rawpart::scan();
    fs::mount();
    fs::packages();
    drivers::intel_display::guard::confirm_start();
    drivers::disk_irq::confirm_start();
    drivers::gen_iwl::after_mount();
    kernspeed::mark("dateisysteme");
    perm::standard_dirs();
    sprache::laden();
    power::optionen();
    firewall::laden();
    syscall::init_clock();
    proc::check_window();
    shell::entwickler_starten();
    ferntest::starten();
    verity::kennung();
    kernspeed::mark("bereit");
    if selftest::wanted() {
        selftest::run();
    } else {
        werkstatt::report();
    }
    kprintln!(
        "{}",
        sprache::t("bereit").replace("{}", &alloc::format!("{}", arch::uptime_ms()))
    );
    // an installed system (quiet start, started by the A/B loader, or with a system language) offers the
    // kernel console only with developer access; a test image or an installation medium keeps it
    shell::set_installed(
        // the rescue image of the loader counts as installed: its console stays closed without developer access
        bootslot::rescue()
            || (!install::startmedium_ist_installer()
                && (ruhig
                    || bootslot::slot().is_some()
                    || fs::stat("/etc/ultar/sprache").is_some())),
    );
    // Installationsmedium (Startpartition ULTAR-INSTALL): die Sitzung des Installers starten (ultar-init, Profil
    // installer: ultar-installer-ui). Der Kern selbst hat keinen Installer; ohne Sitzung folgt die Konsole.
    if install::startmedium_ist_installer() {
        if !install::sitzung_starten() {
            kprintln!("[installer] no installer session: the medium's marker has no line session=init (or ultar-init did not start); the kernel has no installer of its own, the console follows");
        }
    } else if !selftest::wanted() && (ruhig || fs::read_all("/etc/ultar/sprache").is_some()) {
        // installiertes System: Oberfläche in der Systemsprache; „Terminal“ führt zur Konsole
        startseite::startbild(100, "p_fertig");
        // Desktop-Oberfläche ohne Linux (ultar-shell als Programm auf dem Ultar-Kern); ohne sie die Startseite
        // endet sie (oder fehlt sie), folgt die Startseite des Kerns
        // with `/etc/ultar/session` = init the service manager owns the session (services, compositor)
        if !shell::init_starten() {
            let _ = shell::desktop_starten();
        }
        startseite::run();
    }
    console::grafik(false);
    shell::run(boot.runtime)
}

/// Angriffsfläche auf einen Blick (/proc/ultar/sicherheit, Konsole `sicherheit`)
pub fn sicherheit_text() -> alloc::string::String {
    alloc::format!(
        "prozessor {}\nnx {}\n{}\n{}\naslr an (programme, lader, stapel, mmap, heap)\ndma-schutz (vt-d) {}\nunterbrechungs-umleitung {}\nnetz von aussen: {}\nping-antwort {}\nverbund {}\nverworfen {}\nzufall chacha20-drbg {} ({})\ntcp-folgenummern zufaellig (drbg)\nports zufaellig\ngrenzen: sockets 4096, halboffen 64/port, empfangspuffer 256k, arp 256\n",
        cpuschutz::kurz(),
        if cpuschutz::nx_an() { "an" } else { "AUS (CPU ohne NX)" },
        paging::wx::text(),
        kaslr::text(),
        { if iommu::active() && iommu::faults() > 0 { "an (DMA-Fehler gemeldet)" } else { iommu::state_text() } },
        iommu::ir::text(),
        { let t = firewall::text(); if t.contains("offen ") { "nur geoeffnete ports" } else { "alles zu" } },
        if firewall::PING.load(core::sync::atomic::Ordering::Relaxed) { "an" } else { "aus" },
        if verbund::aktiv() { "an (47800/47801)" } else { "aus" },
        firewall::VERWORFEN.load(core::sync::atomic::Ordering::Relaxed),
        if zufall::seeded() { "gesaet" } else { "ungesaet" },
        zufall::quellen()
    )
}
