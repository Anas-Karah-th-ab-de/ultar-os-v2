//! Anzeige-Schicht des Ultar-Kerns: eine Schnittstelle, getrennte Treiber je Geräteart.
//!
//! | Geräteart            | Anzeige-Treiber                                                              |
//! |----------------------|------------------------------------------------------------------------------|
//! | PC, Laptop, Server   | `gop` (Bildspeicher der UEFI-Firmware) · `ohne-bildschirm` (Ersatz im Speicher, wenn nichts angeschlossen ist) · `gen-bochs-vga` (VMs, Modi umschaltbar) · `virtio-gpu` (VMs, Modi umschaltbar) · Intel-Xe-Anzeige (Bauplan) |
//! | Handy, Tablet (K8)   | Anzeige-Controller des Herstellers (Exynos DECON, Qualcomm MDSS …) – gleiche Schnittstelle |
//!
//! Konsole, Startseite und `/dev/fb0` lesen den Bildspeicher über `console::framebuffer()`; wechselt die
//! Auflösung, bekommen alle den neuen Bildspeicher.

use crate::efi::Framebuffer;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

pub trait Anzeige: Send {
    /// kurzer Name, z. B. "gop", "gen-bochs-vga"
    fn name(&self) -> &'static str;
    /// "firmware", "hand" oder "werkstatt"
    fn herkunft(&self) -> &'static str;
    /// mögliche Auflösungen (Breite, Höhe)
    fn modi(&self) -> Vec<(u32, u32)>;
    /// Auflösung einstellen, liefert den neuen Bildspeicher
    fn setzen(&mut self, w: u32, h: u32) -> Result<Framebuffer, String>;
    /// Lage eines festen Bildspeichers (der Firmware)
    fn speicher(&self) -> Option<u64> {
        None
    }
    /// Die Konsole zeichnet jetzt in den neuen Bildspeicher: der alte darf freigegeben werden
    fn umgeschaltet(&mut self) {}
    /// Modes with refresh rate (width, height, mHz; 0 = not known), preferred first
    fn modi_hz(&self) -> Vec<(u32, u32, u32)> {
        self.modi().into_iter().map(|(w, h)| (w, h, 0)).collect()
    }
    /// Sets a mode with refresh rate (`mhz` 0: the preferred one of that size)
    fn setzen_hz(&mut self, w: u32, h: u32, _mhz: u32) -> Result<Framebuffer, String> {
        self.setzen(w, h)
    }
    /// Refresh rate of the running mode in mHz (0 = not known)
    fn rate(&self) -> u32 {
        0
    }
    /// The monitor's EDID, when the driver read it
    fn edid(&self) -> Option<Vec<u8>> {
        None
    }
}

static ANZEIGEN: Mutex<Vec<Box<dyn Anzeige>>> = Mutex::new(Vec::new());

/// Bildspeicher der Firmware: feste Auflösung (nach ExitBootServices nicht mehr umschaltbar)
struct Gop {
    fb: Framebuffer,
}

impl Anzeige for Gop {
    fn name(&self) -> &'static str {
        "gop"
    }
    fn herkunft(&self) -> &'static str {
        "firmware"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        alloc::vec![(self.fb.width, self.fb.height)]
    }
    fn speicher(&self) -> Option<u64> {
        Some(self.fb.base)
    }
    fn setzen(&mut self, w: u32, h: u32) -> Result<Framebuffer, String> {
        if (w, h) == (self.fb.width, self.fb.height) {
            Ok(self.fb)
        } else {
            Err(format!("Firmware-Bildspeicher hat nur {}x{} (für andere Auflösungen fehlt ein eigener Anzeigetreiber)", self.fb.width, self.fb.height))
        }
    }
}

pub fn init_gop(fb: Option<Framebuffer>) {
    if let Some(fb) = fb {
        ANZEIGEN.lock().push(Box::new(Gop { fb }));
    }
}

/// Name der Ersatzanzeige.
pub const ERSATZ: &str = "ohne-bildschirm";
/// Ihre Größe (die nächste, wenn der Speicher für die davor nicht reicht).
const ERSATZ_GROESSEN: [(u32, u32); 3] = [(1920, 1080), (1280, 800), (1024, 768)];
/// Ihr Bildspeicher (0: keine). Er wird nie freigegeben: ein Bildschirmfoto kann ihn beim Umschalten noch lesen.
static ERSATZ_BASIS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Ersatzanzeige (OFFEN-PLAN 3.26): ein Bildspeicher fester Größe im Arbeitsspeicher, wenn beim Start kein
/// Bildschirm da ist. Ohne ihn gab es kein `/dev/fb0`, der Compositor endete und mit ihm jede App.
struct Ersatz {
    fb: Framebuffer,
}

impl Anzeige for Ersatz {
    fn name(&self) -> &'static str {
        ERSATZ
    }
    fn herkunft(&self) -> &'static str {
        "hand"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        alloc::vec![(self.fb.width, self.fb.height)]
    }
    fn setzen(&mut self, w: u32, h: u32) -> Result<Framebuffer, String> {
        if (w, h) == (self.fb.width, self.fb.height) {
            Ok(self.fb)
        } else {
            Err(format!("kein Bildschirm angeschlossen: die Ersatzanzeige hat nur {}x{}", self.fb.width, self.fb.height))
        }
    }
}

/// Nach dem Binden der Treiber: hat weder die Firmware noch ein Treiber ein Bild, die Ersatzanzeige einrichten.
pub fn ersatz_einrichten() {
    if crate::console::framebuffer().is_none() {
        ersatz_zeigen();
    }
}

/// Die Ersatzanzeige wird die aktive Anzeige, Konsole und `/dev/fb0` gehen auf sie über.
fn ersatz_zeigen() {
    // schon einmal eingerichtet: derselbe Speicher (er wird nie freigegeben)
    let alt = {
        let mut g = ANZEIGEN.lock();
        g.iter().position(|a| a.name() == ERSATZ).map(|i| {
            let a = g.remove(i);
            g.push(a);
        })
    };
    if alt.is_some() {
        let base = ERSATZ_BASIS.load(core::sync::atomic::Ordering::SeqCst);
        let (w, h) = ANZEIGEN.lock().last().and_then(|a| a.modi().first().copied()).unwrap_or(ERSATZ_GROESSEN[0]);
        crate::console::screen_init(Some(Framebuffer { base, width: w, height: h, stride: w, bgr: true }));
        crate::kprintln!("[anzeige] kein Bildschirm: Ersatzanzeige {w}x{h} im Speicher (/dev/fb0), bis einer da ist");
        return;
    }
    for (w, h) in ERSATZ_GROESSEN {
        let bytes = w as usize * h as usize * 4;
        let Some(base) = crate::mem::alloc_pages(bytes.div_ceil(4096)) else { continue };
        let fb = Framebuffer { base, width: w, height: h, stride: w, bgr: true };
        ERSATZ_BASIS.store(base, core::sync::atomic::Ordering::SeqCst);
        ANZEIGEN.lock().push(Box::new(Ersatz { fb }));
        crate::console::screen_init(Some(fb));
        crate::kprintln!("[anzeige] kein Bildschirm: Ersatzanzeige {w}x{h} im Speicher (/dev/fb0), bis einer da ist");
        return;
    }
    crate::kprintln!("[anzeige] kein Bildschirm und kein Speicher fuer die Ersatzanzeige");
}

/// Zeigt `/dev/fb0` gerade auf die Ersatzanzeige?
pub fn ersatz_zeigt() -> bool {
    let base = ERSATZ_BASIS.load(core::sync::atomic::Ordering::SeqCst);
    base != 0 && crate::console::framebuffer().is_some_and(|f| f.base == base)
}

/// Darf ein Treiber, der jetzt einen Bildschirm bekommt, `/dev/fb0` nicht übernehmen? Nicht unter einem Programm, das
/// auf den bisherigen Bildschirm zeichnet; die Ersatzanzeige sieht niemand, sie weicht (`umschalten`).
pub fn belegt() -> bool {
    crate::memfd::fb_mapped(0) || crate::eingabe::fb_offen() && !ersatz_zeigt()
}

/// Mit welcher Größe ein Treiber mit den Auflösungen `modi` beginnt: mit der der Ersatzanzeige, solange die
/// gilt und der Bildschirm sie kann – dann merken Programme vom Wechsel nichts –, sonst mit `wunsch`.
pub fn erste_groesse(modi: &[(u32, u32)], wunsch: (u32, u32)) -> (u32, u32) {
    match crate::console::framebuffer() {
        Some(f) if ersatz_zeigt() && modi.contains(&(f.width, f.height)) => (f.width, f.height),
        _ => wunsch,
    }
}

/// Der Treiber `name` hat einen Bildschirm selbst eingeschaltet (`fb`), während die Ersatzanzeige galt: er wird
/// die aktive Anzeige, Konsole und `/dev/fb0` gehen auf ihn über. `false`: ein Programm hat den Speicher abgebildet.
pub fn ersatz_abloesen(name: &str, fb: Framebuffer) -> bool {
    if !ersatz_zeigt() || crate::memfd::fb_mapped(0) {
        return false;
    }
    {
        let mut g = ANZEIGEN.lock();
        if let Some(i) = g.iter().position(|a| a.name() == name) {
            let a = g.remove(i);
            g.push(a);
        }
    }
    bild_wechseln(fb);
    true
}

/// Konsole und `/dev/fb0` auf `fb` umstellen. Kommt das Bild von der Ersatzanzeige, zeichnet meist ein
/// Programm: bei gleicher Größe geht sein Bild mit, und ein Ereignis sagt ihm, dass es nachsehen soll.
fn bild_wechseln(fb: Framebuffer) {
    let vorher = crate::console::framebuffer().filter(|_| ersatz_zeigt());
    crate::console::screen_init(Some(fb));
    let Some(alt) = vorher else { return };
    if crate::eingabe::fb_offen() && (alt.width, alt.height) == (fb.width, fb.height) && alt.bgr == fb.bgr {
        for y in 0..alt.height as usize {
            // SAFETY: both are framebuffers of the display layer (identity-mapped, `stride * height` pixels of
            // four bytes); row `y` < height and `width` <= stride of each, and they are different memory.
            unsafe {
                let from = (alt.base as *const u32).add(y * alt.stride as usize);
                let to = (fb.base as *mut u32).add(y * fb.stride as usize);
                core::ptr::copy_nonoverlapping(from, to, alt.width as usize);
            }
        }
    }
    crate::kprintln!("[anzeige] Bildschirm da: {}x{} loest die Ersatzanzeige ab", fb.width, fb.height);
    crate::heap::kernel(|| {
        let vars = [("DEVNAME", String::from("fb0")), ("MAJOR", String::from("29")), ("MINOR", String::from("0"))];
        crate::devices::events::emit("change", "/devices/virtual/graphics/fb0", "graphics", &vars);
    });
}

/// Der Treiber `name` wird von seinem Gerät genommen (`devices::unbind`): seine Anzeige geht, und solange `/dev/fb0` auf
/// seinen Bildspeicher `base` oder in ein Fenster des Geräts `d` zeigte, gilt die Ersatzanzeige – nicht der Bildspeicher der Firmware, der in einem Fenster
/// desselben Geräts liegen kann, das gleich zugeht. Vorher ist geprüft, dass kein Programm ihn benutzt ([`belegt`]).
pub fn abmelden(name: &str, base: u64, d: &crate::pci::PciDev) {
    let weg = |b: u64| b == base || d.bars.iter().flatten().any(|x| !x.io && b >= x.addr && b < x.addr + x.size);
    ANZEIGEN.lock().retain(|a| a.name() != name && !a.speicher().is_some_and(weg));
    if crate::console::framebuffer().is_none_or(|f| weg(f.base)) {
        ersatz_zeigen();
    }
    crate::kprintln!("[anzeige] {name} abgemeldet");
}

/// Eigener Anzeigetreiber meldet sich an; er übernimmt das Umschalten (die Firmware-Anzeige bleibt als Rückfall)
pub fn anmelden(a: Box<dyn Anzeige>) {
    crate::kprintln!("[anzeige] {} ({}): {} Auflösungen", a.name(), a.herkunft(), a.modi().len());
    ANZEIGEN.lock().push(a);
}

/// aktive Anzeige = zuletzt angemeldete (eigener Treiber vor Firmware)
pub fn aktiv() -> Option<&'static str> {
    ANZEIGEN.lock().last().map(|a| a.name())
}

/// Auflösung wechseln (über den aktiven Treiber), Konsole neu aufbauen
pub fn modus(w: u32, h: u32) -> Result<Framebuffer, String> {
    if crate::eingabe::fb_offen() && !ersatz_zeigt() {
        return Err("eine Oberfläche benutzt gerade den Bildschirm".into());
    }
    umschalten(w, h, 0)
}

/// Switches the first screen; also while a program draws on it (`FBIOPUT_VSCREENINFO` of its
/// owner): the program writes through `/dev/fb0` into whatever buffer is current. Refused while a
/// program has the screen memory mapped (the mapping would keep pointing at the old buffer).
fn umschalten(w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
    if crate::memfd::fb_mapped(0) {
        return Err("a program has the screen memory mapped".into());
    }
    let fb = {
        let mut g = ANZEIGEN.lock();
        let a = g.last_mut().ok_or("keine Anzeige")?;
        a.setzen_hz(w, h, mhz)?
    };
    // the same buffer (another refresh rate only): nothing for the console to redraw
    if crate::console::framebuffer().is_some_and(|f| f.base == fb.base && f.width == fb.width) {
        return Ok(fb);
    }
    bild_wechseln(fb);
    if let Some(a) = ANZEIGEN.lock().last_mut() {
        a.umgeschaltet();
    }
    Ok(fb)
}

/// What the driver of the second screen (`/dev/fb1`) can do with it.
pub trait Zweiter: Sync {
    /// Its modes (width, height, mHz; 0 = not known), preferred first.
    fn modi(&self) -> Vec<(u32, u32, u32)>;
    /// The monitor's EDID, when the driver read it.
    fn edid(&self) -> Option<Vec<u8>>;
    /// Sets a mode (`mhz` 0: the preferred one of that size); the picture memory from then on.
    fn schalten(&self, w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String>;
    /// `/dev/fb1` is the new picture memory now: the one before may go.
    fn umgeschaltet(&self) {}
}

/// The second screen (`/dev/fb1`), set by the display driver that lit it.
static ZWEITER: Mutex<Option<(Framebuffer, &'static dyn Zweiter)>> = Mutex::new(None);

fn zweiter() -> Option<(Framebuffer, &'static dyn Zweiter)> {
    *ZWEITER.lock()
}

/// Further screens with picture memory of their own (`/dev/fb2`, `/dev/fb3`: the screens of a
/// USB dock), set by the driver that feeds them.
static WEITERE: Mutex<[Option<Framebuffer>; 2]> = Mutex::new([None; 2]);

/// A driver offers (or takes back) screen `idx` (2 or 3).
#[cfg(feature = "displaylink")]
pub fn weiterer_setzen(idx: u8, fb: Option<Framebuffer>) {
    if let Some(slot) = WEITERE.lock().get_mut(usize::from(idx).wrapping_sub(2)) {
        *slot = fb;
    }
}

/// A display driver lit (or turned off) a second screen.
pub fn zweiter_setzen(fb: Option<(Framebuffer, &'static dyn Zweiter)>) {
    *ZWEITER.lock() = fb;
}

/// The second screen came (`add`), went (`remove`) or has other modes (`change`): the compositor looks for displays again.
pub fn zweiter_ereignis(action: &str) {
    let vars = [("DEVNAME", String::from("fb1")), ("MINOR", String::from("1"))];
    crate::devices::events::emit(action, "/devices/virtual/graphics/fb1", "graphics", &vars);
}

/// Screen `idx`: 0 = the console's, 1 = the second one.
pub fn fb(idx: u8) -> Option<Framebuffer> {
    match idx {
        0 => crate::console::framebuffer(),
        1 => zweiter().map(|z| z.0),
        _ => WEITERE.lock().get(usize::from(idx) - 2).copied().flatten(),
    }
}

/// Refresh rate of screen `idx` in mHz (0 = not known).
pub fn rate(idx: u8) -> u32 {
    match idx {
        0 => ANZEIGEN.lock().last().map_or(0, |a| a.rate()),
        2.. => 60_000,
        _ => zweiter().and_then(|z| z.1.modi().first().map(|m| m.2)).unwrap_or(0),
    }
}

/// `FBIOBLANK` on screen `idx`: `level` 0 switches it on, any other level off (monitor without
/// signal, standby). Only the Intel display driver can; the firmware picture stays on.
pub fn fb_blank(idx: u8, level: u64) -> Option<Vec<u8>> {
    if idx >= 2 || aktiv() != Some("intel-display") {
        return if level == 0 { Some(Vec::new()) } else { None };
    }
    match crate::drivers::intel_display::sleep::set(idx, level != 0) {
        Ok(()) => Some(Vec::new()),
        Err(e) => {
            let what = if level == 0 { "on" } else { "off" };
            crate::kprintln!("[grafik] screen {idx} {what}: {e}");
            None
        }
    }
}

/// Brightness of screen `idx`, `(now, most)`, where its monitor lets it be set.
pub fn helligkeit(idx: u8) -> Option<(u16, u16)> {
    crate::drivers::intel_display::helligkeit::value(idx)
}

/// The brightness of screen `idx` shall be `value` (at most its `most`); `false`: it cannot be set.
pub fn helligkeit_setzen(idx: u8, value: u64) -> bool {
    crate::drivers::intel_display::helligkeit::want(idx, value.min(0xffff) as u16)
}

/// Something about the monitor of screen `idx` is known now: the compositor looks again.
pub fn bildschirm_ereignis(idx: u8) {
    let vars = [("DEVNAME", format!("fb{idx}")), ("MINOR", format!("{idx}"))];
    crate::devices::events::emit("change", &format!("/devices/virtual/graphics/fb{idx}"), "graphics", &vars);
}

/// `FBIOPUT_VSCREENINFO` on screen `idx`: the mode of `xres`/`yres` (words 0/1); Ultar extension:
/// the refresh rate in mHz in `reserved[0]` (word 36, 0 = the preferred one). Answers the new
/// `fb_var_screeninfo`; `None` refuses (the program keeps the mode it has).
pub fn fb_put(idx: u8, arg: u64) -> Option<Vec<u8>> {
    let v = crate::syscall::get(arg, 160)?;
    let word = |i: usize| u32::from_le_bytes([v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]]);
    let (w, h, mhz) = (word(0), word(1), word(36));
    let now = fb(idx)?;
    // the mode it has (programs put back what they read): nothing to switch
    if (now.width, now.height) == (w, h) && (mhz == 0 || mhz.abs_diff(rate(idx)) < ultar_intel_display::modelist::SAME_RATE_MHZ) {
        return Some(var_bytes(&now, rate(idx)));
    }
    let r = match idx {
        0 => umschalten(w, h, mhz),
        2.. => Err(alloc::string::String::from("this screen has one mode")),
        _ => {
            let z = zweiter()?.1;
            z.schalten(w, h, mhz).inspect(|f| {
                zweiter_setzen(Some((*f, z)));
                z.umgeschaltet();
            })
        }
    };
    match r {
        Ok(f) => Some(var_bytes(&f, rate(idx))),
        Err(e) => {
            crate::kprintln!("[anzeige] fb{idx} {w}x{h}: {e}");
            None
        }
    }
}

/// `struct fb_var_screeninfo` of `fb` (words; refresh rate in `reserved[0]`).
pub fn var_bytes(fb: &Framebuffer, mhz: u32) -> Vec<u8> {
    let mut v = [0u32; 40];
    v[0] = fb.width;
    v[1] = fb.height;
    v[2] = fb.width;
    v[3] = fb.height;
    v[6] = 32;
    // Farbkanäle {offset, länge, msb_rechts}: bgr = Speicher B,G,R,X → Rot bei Bit 16
    let (r, b) = if fb.bgr { (16, 0) } else { (0, 16) };
    v[8] = r;
    v[9] = 8;
    v[11] = 8;
    v[12] = 8;
    v[14] = b;
    v[15] = 8;
    v[17] = 24;
    v[22] = u32::MAX; // height in mm unbekannt
    v[23] = u32::MAX;
    v[36] = mhz;
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Grafikkarten im Rechner und welcher Weg sie betreibt (für /proc/ultar/geraet und die Werkstatt)
fn karten() -> Vec<String> {
    let mut v = Vec::new();
    for b in crate::driver::DEVICES.lock().iter().filter(|b| b.dev.class == 0x03) {
        let d = &b.dev;
        let weg = match (b.driver, d.vendor) {
            (Some(n), _) => format!("Treiber {n}"),
            (None, 0x8086) => String::from("Firmware-Bildspeicher; eigener Treiber: Bauplan intel-xe-anzeige"),
            (None, 0x10de) => String::from("Firmware-Bildspeicher; NVIDIA: Opt-in-Erkennung vorhanden, kein Ausgabesteuerungstreiber"),
            (None, 0x1002) => String::from("Firmware-Bildspeicher; AMD: Bauplan amd-dcn-anzeige"),
            (None, _) => String::from("Firmware-Bildspeicher"),
        };
        v.push(format!("{:04x}:{:04x} {}", d.vendor, d.device, weg));
    }
    v
}

pub fn text() -> String {
    let mut s = String::new();
    if let Some(f) = crate::console::framebuffer() {
        s += &format!("anzeige={} {}x{}\n", aktiv().unwrap_or("-"), f.width, f.height);
    } else {
        s += "anzeige=keine\n";
    }
    if aktiv() == Some("intel-display") {
        let st = crate::drivers::intel_display::sleep::state;
        s += &format!("bildschirm-an=0:{},1:{}\n", st(0), st(1));
        s += &crate::drivers::intel_display::ton::text();
    }
    for (idx, (now, most)) in (0..2).filter_map(|i| Some((i, helligkeit(i)?))) {
        s += &format!("helligkeit{idx}={now}/{most}\n");
    }
    if let Some(a) = ANZEIGEN.lock().last() {
        s += &format!("modi={}\n", modi_zeile(&a.modi_hz()));
        if let Some(e) = a.edid() {
            s += &format!("edid={}\n", hex(&e));
        }
    }
    if let Some((f, z)) = zweiter() {
        s += &format!("zweiter={}x{}\n", f.width, f.height);
        s += &format!("zweiter-modi={}\n", modi_zeile(&z.modi()));
        if let Some(e) = z.edid() {
            s += &format!("zweiter-edid={}\n", hex(&e));
        }
    }
    for (i, k) in karten().iter().enumerate() {
        s += &format!("grafik{i}={k}\n");
    }
    if let Some(t) = crate::drivers::intel_display::text() {
        s += &format!("intel-display={t}\n");
    }
    s += &format!("intel-display-start={}\n", crate::drivers::intel_display::guard::text());
    if let Some(t) = crate::drivers::intel_display::pipes_text() {
        s += &format!("intel-display-pipes={t}\n");
    }
    if let Some(t) = crate::drivers::intel_display::gt::text() {
        s += &format!("intel-gt={t}\n");
        s += &format!("intel-gt-start={}\n", crate::drivers::intel_display::gt_start::text());
        s += &format!("intel-gt-tabelle={}\n", crate::drivers::intel_display::gt_mem::text());
        s += &format!("intel-gt-grund={}\n", crate::drivers::intel_display::gt_job::ground_text());
    }
    if let Some(t) = crate::drivers::nvidia_display::text() {
        s += &format!("nvidia-display={t}\n");
    }
    if let Some(t) = crate::drivers::virtio_gpu::text() {
        s += &format!("virtio-gpu={t}\n");
    }
    if let Some(t) = crate::svcdev::pci::anzeige::line() {
        s += &format!("anzeigebruecke={t}\n");
    }
    if let Some(t) = crate::drivers::intel_npu::text() {
        s += &format!("intel-npu={t}\n");
    }
    s
}

/// `1920x1080@60000 1280x720@0 …` (the format of `modelist::line`).
fn modi_zeile(m: &[(u32, u32, u32)]) -> String {
    let v: Vec<String> = m.iter().map(|(w, h, r)| format!("{w}x{h}@{r}")).collect();
    v.join(" ")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Konsole: `anzeige` (Liste), `anzeige 1280x720`, `anzeige zweiter` (zweiten Bildschirm suchen),
/// `anzeige treiber=auto|on|off` (Intel display from the next start)
pub fn befehl(arg: Option<&str>) {
    match arg {
        None => {
            for a in ANZEIGEN.lock().iter() {
                crate::kprintln!("{:<14} {:<9} {}", a.name(), a.herkunft(), modi_zeile(&a.modi_hz()));
            }
            for k in karten() {
                crate::kprintln!("Grafikkarte   {k}");
            }
            if let Some((f, _)) = zweiter() {
                crate::kprintln!("second screen: {}x{} (/dev/fb1)", f.width, f.height);
            }
            if let Some(f) = crate::console::framebuffer() {
                crate::kprintln!("aktiv: {} {}x{}", aktiv().unwrap_or("-"), f.width, f.height);
            }
        }
        Some("zweiter") => crate::kprintln!("[anzeige] {}", crate::drivers::intel_display::second::search()),
        Some(t) if t.starts_with("gpu=") => match crate::drivers::intel_display::gt_start::choose(&t[4..]) {
            Ok(()) => crate::kprintln!("[anzeige] intel-gt from the next start: {}", &t[4..]),
            Err(e) => crate::kprintln!("[anzeige] {e}"),
        },
        Some(t) if t.starts_with("treiber=") => match crate::drivers::intel_display::guard::choose(&t[8..]) {
            Ok(()) => crate::kprintln!("[anzeige] intel-display from the next start: {}", &t[8..]),
            Err(e) => crate::kprintln!("[anzeige] {e}"),
        },
        Some(m) => {
            let mut it = m.split(['x', 'X', '*']);
            let (Some(w), Some(h)) = (it.next().and_then(|x| x.parse().ok()), it.next().and_then(|x| x.parse().ok())) else {
                return crate::kprintln!("anzeige <breite>x<höhe> | zweiter | treiber=auto|on|off | gpu=auto|on|off");
            };
            match modus(w, h) {
                Ok(f) => crate::kprintln!("[anzeige] {}x{} über {}", f.width, f.height, aktiv().unwrap_or("-")),
                Err(e) => crate::kprintln!("[anzeige] {e}"),
            }
        }
    }
}
