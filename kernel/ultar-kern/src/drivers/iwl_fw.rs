//! Intel-WLAN-Firmware (`iwlwifi-*.ucode`): das TLV-Format auswerten (Stufe W1a).
//! Aufbau: 4 Byte 0, Magie "IWL\n" (0x0a4c5749), 64 Byte Klartext-Fassung, Fassung (u32), Bau (u32),
//! 8 Byte frei, dann Einträge `Typ u32 | Länge u32 | Daten` (auf 4 Byte aufgefüllt). Abschnitte der
//! Laufzeit-Firmware (Typ 19) beginnen mit ihrer Zieladresse; zwei Trenner teilen sie in CPU1/CPU2 und
//! Auslagerung (Paging).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const MAGIC: u32 = 0x0a4c_5749;
const HEADER: usize = 4 + 4 + 64 + 4 + 4 + 8;

/// Trenner zwischen den Abschnitten von CPU1 und CPU2.
pub const SEP_CPU: u32 = 0xffff_cccc;
/// Trenner vor den ausgelagerten Abschnitten.
pub const SEP_PAGING: u32 = 0xaaaa_bbbb;

/// Ein Eintrag der Firmware-Datei.
pub struct Tlv<'a> {
    pub typ: u32,
    pub data: &'a [u8],
}

/// Kopf der Datei: Klartext-Fassung, Fassung, Bau.
pub struct Header {
    pub text: String,
    pub ver: u32,
    pub build: u32,
}

fn le32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

/// Kopf und Einträge; `None` bei falscher Magie oder abgeschnittener Datei.
pub fn parse(b: &[u8]) -> Option<(Header, Vec<Tlv<'_>>)> {
    if le32(b, 0)? != 0 || le32(b, 4)? != MAGIC {
        return None;
    }
    let raw = b.get(8..72)?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let text = String::from_utf8_lossy(&raw[..end]).into_owned();
    let h = Header {
        text,
        ver: le32(b, 72)?,
        build: le32(b, 76)?,
    };
    let mut v = Vec::new();
    let mut o = HEADER;
    while o + 8 <= b.len() {
        let typ = le32(b, o)?;
        let len = le32(b, o + 4)? as usize;
        let data = b.get(o + 8..o + 8 + len)?;
        v.push(Tlv { typ, data });
        o += 8 + ((len + 3) & !3);
    }
    Some((h, v))
}

/// Name eines Eintragstyps (die für das Laden wichtigen).
fn name(typ: u32) -> &'static str {
    match typ {
        19 => "sec-runtime",
        20 => "sec-init",
        21 => "sec-wowlan",
        27 => "num-cpu",
        29 => "api-changes",
        30 => "capa",
        31 => "scan-channels",
        32 => "paging",
        36 => "fw-version",
        48 => "cmd-versions",
        51 => "mem-segments",
        52 => "iml",
        58 => "hw-type",
        60 => "fseq-version",
        62 => "pnvm-version",
        _ => "",
    }
}

/// Lesbare Zusammenfassung für `/proc/ultar/wlan`.
pub fn describe(b: &[u8]) -> String {
    let Some((h, tlvs)) = parse(b) else {
        return String::from("ucode invalid\n");
    };
    let mut t = format!(
        "ucode \"{}\" ver {:#x} build {}\ntlvs {}\n",
        h.text,
        h.ver,
        h.build,
        tlvs.len()
    );
    let (mut cpu, mut paging) = (1u32, false);
    let (mut sect, mut sect_bytes, mut paged) = (0usize, 0usize, 0usize);
    let mut counts: Vec<(u32, usize, usize)> = Vec::new();
    for x in &tlvs {
        match counts.iter_mut().find(|c| c.0 == x.typ) {
            Some(c) => {
                c.1 += 1;
                c.2 += x.data.len();
            }
            None => counts.push((x.typ, 1, x.data.len())),
        }
        if x.typ != 19 {
            continue;
        }
        match le32(x.data, 0) {
            Some(SEP_CPU) => cpu += 1,
            Some(SEP_PAGING) => paging = true,
            Some(_) if paging => paged += 1,
            Some(_) => {
                sect += 1;
                sect_bytes += x.data.len().saturating_sub(4);
            }
            None => {}
        }
    }
    counts.sort_by_key(|c| c.0);
    for (typ, n, bytes) in counts {
        let nm = name(typ);
        if !nm.is_empty() {
            t += &format!("tlv {typ} {nm} n={n} bytes={bytes}\n");
        }
    }
    t += &format!("runtime sections={sect} bytes={sect_bytes} cpus={cpu} paged={paged}\n");
    if let Some(i) = tlvs.iter().find(|x| x.typ == 36) {
        let v: Vec<u32> = (0..3).filter_map(|k| le32(i.data, k * 4)).collect();
        t += &format!("fw-version {v:?}\n");
    }
    t
}

/// Eingebettetes PNVM (Typ 74): ab der BZ-Familie nimmt Linux dieses statt der `.pnvm`-Datei.
pub fn embedded_pnvm(b: &[u8]) -> Option<&[u8]> {
    parse(b)?
        .1
        .into_iter()
        .find(|t| t.typ == 74)
        .map(|t| t.data)
}

/// Ob die Firmware die Fähigkeit `bit` meldet (Einträge Typ 30: Index u32, Bits u32).
pub fn has_capa(b: &[u8], bit: u32) -> bool {
    let Some((_, tlvs)) = parse(b) else {
        return false;
    };
    tlvs.iter().filter(|t| t.typ == 30).any(|t| {
        le32(t.data, 0) == Some(bit / 32)
            && le32(t.data, 4).is_some_and(|v| v & (1 << (bit % 32)) != 0)
    })
}

/// PHY-Grundwerte der Firmware: `phy_config` (Typ 23) und die Kalibrier-Auslöser der Laufzeit-Firmware
/// (Typ 22: ucode_type 0 = REGULAR, dann flow/event trigger); fehlt ein Eintrag, 0.
pub fn phy_defaults(b: &[u8]) -> (u32, u32, u32) {
    let Some((_, tlvs)) = parse(b) else {
        return (0, 0, 0);
    };
    let phy = tlvs
        .iter()
        .find(|t| t.typ == 23)
        .and_then(|t| le32(t.data, 0))
        .unwrap_or(0);
    let cal = tlvs
        .iter()
        .find(|t| t.typ == 22 && le32(t.data, 0) == Some(0));
    let flow = cal.and_then(|t| le32(t.data, 4)).unwrap_or(0);
    let event = cal.and_then(|t| le32(t.data, 8)).unwrap_or(0);
    (phy, flow, event)
}

/// Die Fassung des Befehls `opcode`, die die Firmware in ihrer Befehlsliste nennt (Typ 48, je
/// Eintrag Befehl, Gruppe, Befehlsfassung, Meldungsfassung). Alte Befehle stehen dort in Gruppe 0
/// oder 1 (die lange Gruppe, in der sie gesendet werden); `None`: nicht genannt.
pub fn cmd_version(b: &[u8], opcode: u8) -> Option<u8> {
    let (_, tlvs) = parse(b)?;
    let entries = || {
        tlvs.iter()
            .filter(|t| t.typ == 48)
            .flat_map(|t| t.data.chunks_exact(4))
    };
    [0u8, 1].into_iter().find_map(|g| {
        entries()
            .find(|e| e[0] == opcode && e[1] == g)
            .map(|e| e[2])
    })
}

/// Fassung von `MAC_PM_POWER_TABLE` der laufenden Firmware (0: nicht genannt, wie Linux).
pub static MAC_POWER_VERSION: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
