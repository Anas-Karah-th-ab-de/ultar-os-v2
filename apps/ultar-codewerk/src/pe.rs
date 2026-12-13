//! Reading a Windows program (PE32 / PE32+, `.exe` or `.dll`) without running it – the first
//! step of a rebuild (WERKSTATT-PLAN §12.2, „an den Grenzen beobachten“): which libraries and
//! functions it imports (what it does with files, the registry, the network, a database,
//! printing), its resources (dialogs = screens with their controls, menus, string tables,
//! version) and whether it is .NET or packed.
//!
//! The file is foreign input: every offset is checked, every list and string is capped, and
//! nothing of it is executed. The parser holds no state beyond the bytes it was given.

use crate::pe_res::{self, Dialog, Menu};
use serde::Serialize;

/// Largest program read.
pub const MAX_FILE: u64 = 128 * 1024 * 1024;
/// Most imported libraries kept.
const MAX_LIBS: usize = 128;
/// Most functions kept per library.
const MAX_FUNCS: usize = 512;
/// Most resources of one kind kept.
const MAX_RES: usize = 256;

/// Little-endian reads with bounds.
pub(crate) struct Bytes<'a>(pub &'a [u8]);

impl<'a> Bytes<'a> {
    pub(crate) fn get(&self, at: usize, len: usize) -> Option<&'a [u8]> {
        self.0.get(at..at.checked_add(len)?)
    }
    pub(crate) fn u16(&self, at: usize) -> Option<u16> {
        self.get(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    pub(crate) fn u32(&self, at: usize) -> Option<u32> {
        self.get(at, 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&self, at: usize) -> Option<u64> {
        let b = self.get(at, 8)?;
        Some(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    /// A NUL-terminated byte string at `at` (at most 256 bytes), as text.
    fn cstr(&self, at: usize) -> Option<String> {
        let rest = self.0.get(at..)?;
        let end = rest.iter().take(256).position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}

/// A section of the image.
#[derive(Debug, Clone, Serialize)]
pub struct Section {
    /// Its name (`.text`, `UPX0`).
    pub name: String,
    va: u32,
    vsize: u32,
    raw: u32,
    raw_size: u32,
}

/// What a library is imported for.
#[derive(Debug, Clone, Serialize)]
pub struct Import {
    /// The library (`KERNEL32.dll`).
    pub library: String,
    /// The functions by name (ordinals as `#12`).
    pub functions: Vec<String>,
}

/// Everything read from one program.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Program {
    /// `x86`, `x64`, `arm64` or the machine number.
    pub machine: String,
    /// `gui`, `console` or the subsystem number.
    pub subsystem: String,
    /// 64-bit image (PE32+).
    pub wide: bool,
    /// It is a .NET program (CLR header present).
    pub dotnet: bool,
    /// Signs of a packer or protection (section names, almost no imports).
    pub packed: Vec<String>,
    /// The section names.
    pub sections: Vec<String>,
    /// The imports.
    pub imports: Vec<Import>,
    /// The dialogs (screens) with their controls.
    pub dialogs: Vec<Dialog>,
    /// The menus.
    pub menus: Vec<Menu>,
    /// The string tables (`id: text`).
    pub strings: Vec<(u32, String)>,
    /// The version resource (`ProductName`, `CompanyName`, …).
    pub version: Vec<(String, String)>,
}

struct Image<'a> {
    b: Bytes<'a>,
    sections: Vec<Section>,
}

impl Image<'_> {
    fn offset(&self, rva: u32) -> Option<usize> {
        let s = self.sections.iter().find(|s| {
            let size = s.vsize.max(s.raw_size);
            rva >= s.va && rva - s.va < size
        })?;
        let off = rva - s.va;
        (off < s.raw_size).then(|| s.raw as usize + off as usize)
    }
}

fn headers(b: &Bytes) -> Option<(usize, u16, usize, bool)> {
    if b.get(0, 2)? != b"MZ" {
        return None;
    }
    let pe = b.u32(0x3c)? as usize;
    if b.get(pe, 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let opt = coff + 20;
    let wide = match b.u16(opt)? {
        0x10b => false,
        0x20b => true,
        _ => return None,
    };
    let sections_at = opt + b.u16(coff + 16)? as usize;
    Some((coff, b.u16(coff + 2)?, sections_at, wide))
}

fn machine(m: u16) -> String {
    match m {
        0x14c => "x86".into(),
        0x8664 => "x64".into(),
        0xaa64 => "arm64".into(),
        other => format!("0x{other:x}"),
    }
}

/// Reads `bytes` as a PE program; `None` when it is not one.
pub fn read(bytes: &[u8]) -> Option<Program> {
    let b = Bytes(bytes);
    let (coff, count, sections_at, wide) = headers(&b)?;
    let opt = coff + 20;
    let mut sections = Vec::new();
    for i in 0..usize::from(count.min(96)) {
        let at = sections_at + i * 40;
        let name = b.get(at, 8)?;
        let end = name.iter().position(|&c| c == 0).unwrap_or(8);
        sections.push(Section {
            name: String::from_utf8_lossy(&name[..end]).into_owned(),
            vsize: b.u32(at + 8)?,
            va: b.u32(at + 12)?,
            raw_size: b.u32(at + 16)?,
            raw: b.u32(at + 20)?,
        });
    }
    let image = Image { b, sections };
    let (dirs, n_dirs) = if wide {
        (opt + 112, opt + 108)
    } else {
        (opt + 96, opt + 92)
    };
    let n_dirs = image.b.u32(n_dirs).unwrap_or(0).min(16) as usize;
    let dir = |i: usize| -> Option<(u32, u32)> {
        (i < n_dirs).then_some(())?;
        Some((image.b.u32(dirs + i * 8)?, image.b.u32(dirs + i * 8 + 4)?))
    };
    let subsystem = match image.b.u16(opt + 68).unwrap_or(0) {
        2 => "gui".to_owned(),
        3 => "console".to_owned(),
        other => other.to_string(),
    };
    let mut program = Program {
        machine: machine(image.b.u16(coff).unwrap_or(0)),
        subsystem,
        wide,
        dotnet: dir(14).is_some_and(|(rva, size)| rva != 0 && size != 0),
        sections: image.sections.iter().map(|s| s.name.clone()).collect(),
        ..Program::default()
    };
    if let Some((rva, _)) = dir(1).filter(|(rva, _)| *rva != 0) {
        program.imports = imports(&image, rva, wide);
    }
    if let Some((rva, _)) = dir(2).filter(|(rva, _)| *rva != 0) {
        resources(&image, rva, &mut program);
    }
    program.packed = packed(&program);
    Some(program)
}

fn imports(image: &Image, rva: u32, wide: bool) -> Vec<Import> {
    let mut out = Vec::new();
    let Some(mut at) = image.offset(rva) else {
        return out;
    };
    while out.len() < MAX_LIBS {
        let b = &image.b;
        let (Some(lookup), Some(name), Some(first)) = (b.u32(at), b.u32(at + 12), b.u32(at + 16))
        else {
            break;
        };
        if name == 0 {
            break;
        }
        let library = image
            .offset(name)
            .and_then(|o| b.cstr(o))
            .unwrap_or_default();
        let table = if lookup != 0 { lookup } else { first };
        out.push(Import {
            library,
            functions: thunks(image, table, wide),
        });
        at += 20;
    }
    out
}

fn thunks(image: &Image, rva: u32, wide: bool) -> Vec<String> {
    let mut out = Vec::new();
    let Some(mut at) = image.offset(rva) else {
        return out;
    };
    let step = if wide { 8 } else { 4 };
    while out.len() < MAX_FUNCS {
        let value = if wide {
            image.b.u64(at)
        } else {
            image.b.u32(at).map(u64::from)
        };
        let Some(value) = value.filter(|v| *v != 0) else {
            break;
        };
        let ordinal = if wide {
            value >> 63 == 1
        } else {
            value >> 31 == 1
        };
        let name = if ordinal {
            format!("#{}", value & 0xffff)
        } else {
            let hint = image.offset(value as u32);
            hint.and_then(|o| image.b.cstr(o + 2)).unwrap_or_default()
        };
        out.push(name);
        at += step;
    }
    out
}

/// One leaf of the resource tree: type, id, data.
type Leaf<'a> = (u32, u32, &'a [u8]);

fn resources(image: &Image, rva: u32, program: &mut Program) {
    let Some(base) = image.offset(rva) else {
        return;
    };
    let mut leaves: Vec<Leaf> = Vec::new();
    for (kind, kind_dir) in entries(image, base, base) {
        if ![4, 5, 6, 16].contains(&kind) {
            continue;
        }
        for (id, lang_dir) in entries(image, base, kind_dir) {
            for (_, data) in entries(image, base, lang_dir).into_iter().take(1) {
                if let Some(bytes) = leaf(image, data) {
                    if leaves.len() < MAX_RES * 4 {
                        leaves.push((kind, id, bytes));
                    }
                }
            }
        }
    }
    for (kind, id, bytes) in leaves {
        match kind {
            5 if program.dialogs.len() < MAX_RES => {
                program.dialogs.extend(pe_res::dialog(id, bytes));
            }
            4 if program.menus.len() < MAX_RES => program.menus.extend(pe_res::menu(id, bytes)),
            6 if program.strings.len() < MAX_RES * 16 => {
                program.strings.extend(pe_res::strings(id, bytes));
            }
            16 => program.version = pe_res::version(bytes),
            _ => {}
        }
    }
}

/// The entries of the resource directory at `at`: (name or id, place of what it points to).
/// Named entries get the id `u32::MAX`; a subdirectory's place has its top bit set.
fn entries(image: &Image, base: usize, at: usize) -> Vec<(u32, usize)> {
    let at = at & 0x7fff_ffff_usize;
    let b = &image.b;
    let (Some(named), Some(ids)) = (b.u16(at + 12), b.u16(at + 14)) else {
        return Vec::new();
    };
    let n = (usize::from(named) + usize::from(ids)).min(MAX_RES * 4);
    (0..n)
        .filter_map(|i| {
            let e = at + 16 + i * 8;
            let (name, to) = (b.u32(e)?, b.u32(e + 4)?);
            let id = if name >> 31 == 1 { u32::MAX } else { name };
            let place = base + (to & 0x7fff_ffff) as usize;
            // only subdirectories lie further on; a pointer back would loop
            (place > at || to >> 31 == 0).then_some((id, place | ((to as usize) & 0x8000_0000)))
        })
        .collect()
}

fn leaf<'a>(image: &Image<'a>, place: usize) -> Option<&'a [u8]> {
    if place & 0x8000_0000 != 0 {
        return None;
    }
    let (rva, size) = (image.b.u32(place)?, image.b.u32(place + 4)?);
    image.b.get(image.offset(rva)?, size.min(1 << 20) as usize)
}

fn packed(p: &Program) -> Vec<String> {
    const MARKS: [&str; 9] = [
        "UPX", ".aspack", ".adata", "MPRESS", ".themida", ".vmp", "Themida", ".enigma", "PEC2",
    ];
    let mut out: Vec<String> = p
        .sections
        .iter()
        .filter(|s| MARKS.iter().any(|m| s.starts_with(m)))
        .map(|s| format!("section {s}"))
        .collect();
    // a packer imports only what it needs to load the rest itself
    const LOADER: [&str; 7] = [
        "LoadLibraryA",
        "LoadLibraryW",
        "GetProcAddress",
        "VirtualAlloc",
        "VirtualProtect",
        "VirtualFree",
        "ExitProcess",
    ];
    let functions: Vec<&String> = p.imports.iter().flat_map(|i| &i.functions).collect();
    if !p.dotnet && !functions.is_empty() && functions.iter().all(|f| LOADER.contains(&f.as_str()))
    {
        out.push(format!(
            "only loader functions imported ({})",
            functions.len()
        ));
    }
    out
}
