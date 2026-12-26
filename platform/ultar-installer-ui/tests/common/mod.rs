//! Test support: installation media and target disks as image files (and loop devices),
//! the board's devices, app construction and input.
#![allow(dead_code)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use ultar_bus::messages::device_service::{DeviceInfo, DevicePhase, DriverInfo};
use ultar_bus::{Text, TextArg};
use ultar_i18n::Lang;
use ultar_installer_ui::engine::{inspect, DiskInfo};
use ultar_installer_ui::ports::fake::{Fake, Shared, World};
use ultar_installer_ui::wizard::{Step, Wizard};
use ultar_installer_ui::InstallerApp;
use ultar_slots::gpt::{build_entry, build_header, Header};
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::{Point, Size};

pub const MIB: u64 = 1 << 20;

pub fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("ultar-installer-{}-{n}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// Writes a GPT with `parts` (name, first sector, last sector) into an image of `bytes`.
pub fn gpt_image(path: &Path, bytes: u64, parts: &[(&str, u64, u64)]) {
    let f = std::fs::File::create(path).expect("image");
    f.set_len(bytes).expect("size");
    drop(f);
    let n = bytes / 512;
    let mut entries = vec![0u8; 128 * 128];
    for (i, (name, first, last)) in parts.iter().enumerate() {
        build_entry(
            &mut entries[i * 128..],
            [0xAF; 16],
            [i as u8 + 1; 16],
            *first,
            *last,
            name,
        );
    }
    let h = Header {
        my_lba: 1,
        alternate_lba: n - 1,
        first_usable: 34,
        last_usable: n - 34,
        entries_lba: 2,
        entry_count: 128,
        entry_size: 128,
        entries_crc: ultar_slots::crc32(&entries),
        disk_guid: [9; 16],
    };
    let mut img = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open");
    use std::io::{Seek, SeekFrom, Write};
    img.seek(SeekFrom::Start(512)).expect("seek");
    img.write_all(&build_header(&h, &entries)).expect("hdr");
    img.write_all(&entries).expect("entries");
}

/// An installation medium: four partitions, each filled with its own byte pattern.
pub fn medium(dir: &Path) -> PathBuf {
    let path = dir.join("medium.img");
    let parts = [
        ("ULTAR-EFI", 2048, 4095),
        ("ultar-kernel", 4096, 6143),
        ("ultar-compat", 6144, 10239),
        ("ultar-data", 10240, 12287),
    ];
    gpt_image(&path, 8 * MIB, &parts);
    use std::io::{Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open");
    for (i, (_, first, last)) in parts.iter().enumerate() {
        f.seek(SeekFrom::Start(first * 512)).expect("seek");
        let len = ((last - first + 1) * 512) as usize;
        let data: Vec<u8> = (0..len)
            .map(|b| (b as u8).wrapping_mul(31).wrapping_add(i as u8 * 17 + 1))
            .collect();
        f.write_all(&data).expect("fill");
    }
    path
}

/// A target disk image with an existing system ("Windows 11").
pub fn target(dir: &Path, bytes: u64) -> PathBuf {
    let path = dir.join("target.img");
    gpt_image(
        &path,
        bytes,
        &[
            ("EFI system partition", 2048, 4095),
            ("Windows 11", 4096, 8191),
        ],
    );
    path
}

/// [`target`], a disk that was in use: old bytes everywhere outside its partition table. What the
/// installation leaves as it is stays that way, and nothing may take it for its own – a new image
/// file reads as zeros there, and hid that an installed device ran out of inodes (G1, 25.12.2026).
pub fn used_target(dir: &Path, bytes: u64) -> PathBuf {
    let path = target(dir, bytes);
    old_bytes(&path, bytes);
    path
}

/// Fills the image from behind its partition table to the copy at its end with old bytes.
pub fn old_bytes(path: &Path, bytes: u64) {
    use std::io::{Seek, SeekFrom, Write};
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut old = Vec::with_capacity(MIB as usize);
    while old.len() < MIB as usize {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        old.extend_from_slice(&x.to_le_bytes());
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open");
    f.seek(SeekFrom::Start(MIB)).expect("seek");
    for _ in 2..bytes / MIB {
        f.write_all(&old).expect("fill");
    }
}

/// A loop device for `image` (`None` without permission: tests then use the image file).
pub struct Loop(pub PathBuf);

impl Loop {
    pub fn attach(image: &Path) -> Option<Loop> {
        let out = std::process::Command::new("losetup")
            .args(["-f", "--show"])
            .arg(image)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let dev = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        (!dev.is_empty()).then(|| Loop(PathBuf::from(dev)))
    }
}

impl Drop for Loop {
    fn drop(&mut self) {
        let _ = std::process::Command::new("losetup")
            .arg("-d")
            .arg(&self.0)
            .status();
    }
}

pub fn sha(path: &Path) -> Vec<u8> {
    let data = std::fs::read(path).expect("read");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut out = Vec::new();
    for chunk in data.chunks(1 << 16) {
        for b in chunk {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        out.extend_from_slice(&h.to_le_bytes());
    }
    out
}

fn driver(id: &str, class: &str) -> DriverInfo {
    DriverInfo {
        id: id.into(),
        version: "1.0.0".into(),
        class: class.into(),
        name_key: format!("driver.{id}"),
        quarantined: None,
    }
}

pub fn devices() -> Vec<DeviceInfo> {
    let dev = |n: u8, label: &str, id: &str, class: &str, reason: Option<Text>| DeviceInfo {
        address: format!("pci:00:{n:02x}.0"),
        hardware_id: format!("pci:8086:{n:04x}"),
        label: Some(label.into()),
        phase: DevicePhase::Active,
        active: Some(driver(id, class)),
        alternatives: vec![driver(id, class), driver("ultar-generic", class)],
        previous: None,
        capabilities: vec![class.into()],
        reason,
        kind: class.into(),
        kernel_driver: None,
    };
    let mut l = vec![
        dev(
            2,
            "Intel Arc (مدمجة)",
            "ultar-gfx-intel",
            "gpu",
            Some(Text::key("installer.note.full_accel")),
        ),
        dev(20, "Intel AX211", "ultar-wifi-iwl", "wifi", None),
        dev(31, "Realtek RTL8125", "ultar-net-r8125", "net", None),
        dev(14, "Realtek ALC295", "ultar-audio-hda", "audio_out", None),
        dev(21, "Intel AX211", "ultar-bt-intel", "bluetooth", None),
        dev(25, "ELAN I2C", "ultar-input-i2c", "input", None),
        dev(
            26,
            "USB UVC",
            "ultar-cam-uvc",
            "camera",
            Some(Text::key("installer.limited.max_res").with(TextArg::Verbatim("720p".into()))),
        ),
    ];
    l.push(DeviceInfo {
        address: "usb:1-7".into(),
        hardware_id: "usb:27c6:5395".into(),
        label: Some("Goodix 27C6".into()),
        phase: DevicePhase::NoDriver,
        active: None,
        alternatives: vec![],
        previous: None,
        capabilities: vec!["fingerprint".into()],
        reason: Some(Text::key("installer.note.no_fp_login")),
        kind: String::new(),
        kernel_driver: None,
    });
    l
}

pub fn world() -> Shared {
    Rc::new(RefCell::new(World {
        devices: Some(devices()),
        ..World::default()
    }))
}

pub fn app_with(
    world: &Shared,
    wizard: Wizard,
    lang: Lang,
    theme: ThemeKind,
    size: Size,
) -> InstallerApp {
    let tr = ultar_installer_ui::i18n::translator(lang);
    let ui = Ui::new(PaintEnv::new(lang, theme), InputMode::Pointer, size, tr).expect("ui");
    InstallerApp::new(
        ui,
        wizard,
        Box::new(Fake(world.clone())),
        Box::new(Fake(world.clone())),
    )
    .expect("app")
}

/// A wizard on `step` with everything before it filled in (as on the boards).
pub fn wizard_at(source: &Path, disks: Vec<DiskInfo>, step: Step) -> Wizard {
    let mut w = Wizard::new(source.to_path_buf(), disks);
    // plain data unless a test chooses: the engine tests check the copy itself. The graphical
    // installer never offers this (VS-1); tests of the encryption step set it.
    w.encryption = ultar_installer_ui::wizard::Encryption::None;
    w.account = [
        "أنس".into(),
        "anas".into(),
        "ultar-pc".into(),
        String::new(),
    ];
    w.reached = step;
    w.step = step;
    if step >= Step::Disk && !w.disks.is_empty() {
        w.choose_disk(0);
    }
    w
}

pub fn disk_info(path: &Path, name: &str) -> DiskInfo {
    inspect(path, name).expect("inspect")
}

pub fn center(app: &mut InstallerApp, id: NodeId) -> Point {
    app.ui.layout();
    app.ui.rect(id).expect("rect").center()
}

pub fn click(app: &mut InstallerApp, id: NodeId) {
    let pos = center(app, id);
    app.handle(Event::PointerMove { pos }).expect("move");
    app.handle(Event::PointerDown {
        pos,
        button: PointerButton::Primary,
    })
    .expect("down");
    app.handle(Event::PointerUp {
        pos,
        button: PointerButton::Primary,
    })
    .expect("up");
}

pub fn write_png(path: &Path, ui: &mut Ui) {
    let canvas = ultar_ui::snapshot::render(ui).expect("render");
    let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(path, image.encode_png().expect("png")).expect("write");
}

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A medium and a disk with Ultar OS installed from it: (medium, disk).
pub fn installed(dir: &Path) -> (PathBuf, PathBuf) {
    let src = medium(dir);
    let tgt = used_target(dir, 300 * MIB);
    let mut w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Summary);
    w.erase_confirmed = true;
    let (confirm, plan) = w.confirm_install().expect("confirm");
    let mut done = |_d: u64, _t: u64| {};
    ultar_installer_ui::engine::write::execute(&plan, &confirm, &mut done).expect("written");
    (src, tgt)
}

/// The partition `name` of the image `tgt`.
pub fn part(tgt: &Path, name: &str) -> ultar_installer_ui::engine::Existing {
    let info = disk_info(tgt, "Disk");
    info.table
        .unwrap()
        .into_iter()
        .find(|e| e.name == name)
        .unwrap()
}

/// `len` bytes of `path` from byte `first`.
pub fn bytes(path: &Path, first: u64, len: u64) -> Vec<u8> {
    use ultar_installer_ui::engine::BlockDevice;
    let mut f = ultar_installer_ui::engine::FileDevice::open_read(path).unwrap();
    let mut b = vec![0u8; len as usize];
    f.read_at(first, &mut b).unwrap();
    b
}

/// Writes `data` at byte `at` of `path`.
pub fn poke(path: &Path, at: u64, data: &[u8]) {
    use std::os::unix::fs::FileExt;
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.write_all_at(data, at).unwrap();
    f.sync_all().unwrap();
}

/// Puts a kernel image with a start-image signature of `version` at byte `at` of `path` (form only,
/// as the installer reads it).
pub fn put_kernel(path: &Path, at: u64, version: u64) {
    let mut img = vec![0u8; 0x400];
    img[..2].copy_from_slice(b"MZ");
    img[0x3C] = 0x40;
    img[0x40..0x44].copy_from_slice(b"PE\0\0");
    img[0x44..0x46].copy_from_slice(&0x8664u16.to_le_bytes());
    img[0x54..0x56].copy_from_slice(&0x70u16.to_le_bytes()); // optional header, no directories
    img[0x58..0x5A].copy_from_slice(&0x20Bu16.to_le_bytes());
    img[0x58 + 60..0x58 + 64].copy_from_slice(&0x400u32.to_le_bytes()); // size of headers
    let mut trailer = [0u8; 256];
    trailer[..4].copy_from_slice(b"UKS2");
    trailer[4] = 1;
    trailer[8..16].copy_from_slice(&0x400u64.to_le_bytes());
    trailer[16..24].copy_from_slice(&version.to_le_bytes());
    img.extend_from_slice(&trailer);
    poke(path, at, &img);
}
