//! ACPI devices: what the firmware's tables describe, read as data (`ultar_acpi`; this kernel runs no AML). Listed
//! below `/sys/bus/acpi/devices` with the names and files Linux gives them, and all together in `/proc/ultar/acpi`.
//! Read once at start: which devices a table declares does not change while the system runs.
//!
//! What only the firmware's code knows is not made up: where `_STA` is a method there is no `status` file, and
//! `ultar_code` names every value of the device that would need the code (docs/integration/kernel-device-interfaces.md).

use crate::fs::{DirEnt, Node};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use ultar_acpi::aml::{Device, Tree, Value};
use ultar_acpi::table::{self, letters};

/// A device as it is listed: `PNP0C0A:00`, one without an id `device:1f` (Linux names).
struct Listed {
    name: String,
    dev: Device,
}

struct Found {
    devices: Vec<Listed>,
    /// One line for each table.
    tables: String,
    /// Bytes of AML, and how many of them were not read (behind a call at the level of declarations).
    aml: (usize, usize),
}

static FOUND: spin::Once<Found> = spin::Once::new();

/// Reads the firmware's tables; once, at start, before the PCIe ports are taken over (HEST).
pub fn init(rsdp: u64) {
    // SAFETY: `rsdp` is the firmware's (`efi::Boot::rsdp`, main.rs), after `paging::init`.
    let all = unsafe { crate::acpi::tables(rsdp) };
    let (mut tree, mut tables, mut aml) = (Tree::default(), String::new(), 0);
    for t in all.iter().filter_map(|raw| table::read(raw)) {
        let sum = if t.sound { "ok" } else { "falsch" };
        tables += &format!("{} {} {} rev {} laenge {} pruefsumme {sum}\n", letters(&t.signature), letters(&t.oem.0), letters(&t.oem.1), t.revision, t.body.len() + table::HEADER);
        match &t.signature {
            b"DSDT" | b"SSDT" => {
                tree.read(t.body);
                aml += t.body.len();
            }
            b"HEST" => crate::pcie::firmware_first(ultar_acpi::hest::firmware_first(t.body)),
            _ => {}
        }
    }
    let f = Found { devices: named(tree.devices), tables, aml: (aml, tree.given_up) };
    crate::kprintln!("[acpi] {} geraete beschrieben, {} tabellen, aml {} byte ({} nicht gelesen)", f.devices.len(), f.tables.lines().count(), f.aml.0, f.aml.1);
    FOUND.call_once(|| f);
}

/// The names: the id and a number counted for each id.
fn named(devices: Vec<Device>) -> Vec<Listed> {
    let mut seen: Vec<(String, usize)> = Vec::new();
    devices
        .into_iter()
        .map(|dev| {
            // a name stands in a path: an id with something else in it (a broken table) does not become one
            let id = dev.ids().into_iter().next().filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric()));
            let id = id.unwrap_or_else(|| String::from("device"));
            let n = match seen.iter_mut().find(|s| s.0 == id) {
                Some(s) => {
                    s.1 += 1;
                    s.1
                }
                None => {
                    seen.push((id.clone(), 0));
                    0
                }
            };
            Listed { name: format!("{id}:{n:02x}"), dev }
        })
        .collect()
}

/// Whether the firmware calls the port `dev`.`func` of the first PCI bus one people plug into from outside.
pub fn outside(dev: u8, func: u8) -> bool {
    let root = |path: &str| {
        let above = path.rsplit_once('.').map_or("", |(above, _)| above);
        devices().iter().any(|l| l.dev.path == above && l.dev.ids().iter().any(|i| i == "PNP0A08" || i == "PNP0A03"))
    };
    devices().iter().any(|l| l.dev.outside && l.dev.function() == Some((dev, func)) && root(&l.dev.path))
}

fn devices() -> &'static [Listed] {
    FOUND.get().map_or(&[], |f| &f.devices)
}

fn number(v: &Option<Value>) -> Option<u64> {
    match v {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

impl Listed {
    /// Content of one of its files, without the line's end.
    fn text(&self, file: &str) -> Option<String> {
        let d = &self.dev;
        let ids = d.ids();
        let alias = || format!("acpi:{}", ids.iter().map(|i| format!("{i}:")).collect::<String>());
        match file {
            "path" => Some(d.path.clone()),
            "hid" => ids.first().cloned(),
            "modalias" => (!ids.is_empty()).then(alias),
            "uevent" => Some(if ids.is_empty() { String::new() } else { format!("MODALIAS={}", alias()) }),
            "uid" => match &d.uid {
                Some(Value::Text(t)) => Some(t.clone()),
                v => number(v).map(|n| format!("{n}")),
            },
            "adr" => number(&d.adr).map(|n| if n > u32::MAX as u64 { format!("0x{n:016x}") } else { format!("0x{n:08x}") }),
            // without the object the device is there, working and to be shown (ACPI 6.5 §6.3.7)
            "status" => if d.sta.is_none() { Some(String::from("15")) } else { number(&d.sta).map(|n| format!("{n}")) },
            "ultar_code" => Some(self.code()).filter(|c| !c.is_empty()),
            _ => None,
        }
    }

    /// The values only the firmware's code knows.
    fn code(&self) -> String {
        let d = &self.dev;
        let v = [("_HID", &d.hid), ("_CID", &d.cid), ("_UID", &d.uid), ("_ADR", &d.adr), ("_STA", &d.sta), ("_CRS", &d.crs)];
        let mut n: Vec<&str> = v.iter().filter(|(_, v)| **v == Some(Value::Code)).map(|(n, _)| *n).collect();
        if d.conditional {
            n.push("If");
        }
        n.join(" ")
    }
}

const FILES: [&str; 8] = ["adr", "hid", "modalias", "path", "status", "uevent", "uid", "ultar_code"];

/// Names below `/sys/bus/acpi/devices`.
pub fn names() -> impl Iterator<Item = String> {
    devices().iter().map(|l| l.name.clone())
}

/// Node of a device: the directory (`file` none) or one of its files.
pub fn node(name: &str, file: Option<&str>) -> Option<Node> {
    let l = devices().iter().find(|l| l.name == name)?;
    match file {
        Some(f) => l.text(f).map(|t| Node::File(Arc::new((t + "\n").into_bytes()))),
        None => Some(Node::Dir(FILES.iter().filter(|f| l.text(f).is_some()).map(|f| DirEnt { name: String::from(*f), dir: false, size: 0 }).collect())),
    }
}

/// `/proc/ultar/acpi`: the tables, a summary, one line for each device.
pub fn text() -> String {
    let Some(f) = FOUND.get() else { return String::from("nicht gelesen\n") };
    let count = |p: &dyn Fn(&Listed) -> bool| f.devices.iter().filter(|l| p(l)).count();
    let mut s = f.tables.clone();
    s += &format!(
        "geraete {} mit kennung {} anwesenheit nur durch code {} in bedingung {} aml {} nicht gelesen {}\n",
        f.devices.len(),
        count(&|l| !l.dev.ids().is_empty()),
        count(&|l| l.dev.present().is_none()),
        count(&|l| l.dev.conditional),
        f.aml.0,
        f.aml.1
    );
    for l in &f.devices {
        let one = |k: &str| l.text(k).unwrap_or_else(|| String::from("-"));
        let code = l.code();
        s += &format!("{} {} status {} adr {} uid {}{}{code}\n", l.name, l.dev.path, one("status"), one("adr"), one("uid"), if code.is_empty() { "" } else { " code " });
    }
    s
}
