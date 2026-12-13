//! The resources of a Windows program that describe its surface: dialogs (`DLGTEMPLATE` and
//! `DLGTEMPLATEEX`) with their controls, menus (`MENUTEMPLATE`, `MENUEX`), string tables and
//! the version block. Every read is bounded; a broken resource gives what could be read.

use crate::pe::Bytes;
use serde::Serialize;

/// Most controls of one dialog kept.
const MAX_CONTROLS: usize = 256;
/// Most menu entries kept.
const MAX_ITEMS: usize = 512;
/// Longest text kept.
const MAX_TEXT: usize = 200;

/// A control of a dialog.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Control {
    /// What it is: `button`, `checkbox`, `radio`, `group`, `edit`, `number`, `password`,
    /// `text` (a label), `list`, `combo`, `table` (list view), `tree`, `date`, `tabs`,
    /// `progress`, `scrollbar`, or the class name.
    pub kind: String,
    /// Its id.
    pub id: u32,
    /// Its text.
    pub text: String,
    /// Where it sits, in dialog units: x, y, width, height.
    pub at: [i16; 4],
}

/// A dialog: a screen of the program.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Dialog {
    /// Its resource id.
    pub id: u32,
    /// Its title.
    pub title: String,
    /// Its controls, in the order of the template.
    pub controls: Vec<Control>,
}

/// A menu with its entries as `File > Save` paths.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Menu {
    /// Its resource id.
    pub id: u32,
    /// The entries (`path`, command id; 0 for a submenu).
    pub items: Vec<(String, u32)>,
}

struct Reader<'a> {
    b: Bytes<'a>,
    at: usize,
}

impl Reader<'_> {
    fn u16(&mut self) -> Option<u16> {
        let v = self.b.u16(self.at)?;
        self.at += 2;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        let v = self.b.u32(self.at)?;
        self.at += 4;
        Some(v)
    }
    fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    fn align(&mut self, to: usize) {
        self.at = self.at.div_ceil(to) * to;
    }
    /// A NUL-terminated UTF-16 string.
    fn wstr(&mut self) -> Option<String> {
        let mut units = Vec::new();
        loop {
            let u = self.u16()?;
            if u == 0 {
                break;
            }
            if units.len() < MAX_TEXT {
                units.push(u);
            }
        }
        Some(String::from_utf16_lossy(&units))
    }
    /// `sz_Or_Ord`: nothing, an ordinal (`#n`) or a string.
    fn name(&mut self) -> Option<String> {
        match self.b.u16(self.at)? {
            0 => {
                self.at += 2;
                Some(String::new())
            }
            0xffff => {
                self.at += 2;
                Some(format!("#{}", self.u16()?))
            }
            _ => self.wstr(),
        }
    }
}

fn kind(class: &str, style: u32) -> String {
    let edit = |style: u32| {
        if style & 0x2000 != 0 {
            "number"
        } else if style & 0x20 != 0 {
            "password"
        } else {
            "edit"
        }
    };
    let k = match class.to_ascii_lowercase().as_str() {
        "#128" | "button" => match style & 0xf {
            2 | 3 | 5 | 6 => "checkbox",
            4 | 9 => "radio",
            7 => "group",
            _ => "button",
        },
        "#129" | "edit" | "richedit20w" | "richedit50w" => edit(style),
        "#130" | "static" => "text",
        "#131" | "listbox" => "list",
        "#132" | "scrollbar" => "scrollbar",
        "#133" | "combobox" | "comboboxex32" => "combo",
        "syslistview32" => "table",
        "systreeview32" => "tree",
        "sysdatetimepick32" | "sysmonthcal32" => "date",
        "systabcontrol32" => "tabs",
        "msctls_progress32" => "progress",
        "msctls_updown32" => "number",
        other => return other.chars().take(40).collect(),
    };
    k.to_owned()
}

/// A dialog resource.
pub fn dialog(id: u32, bytes: &[u8]) -> Option<Dialog> {
    let mut r = Reader {
        b: Bytes(bytes),
        at: 0,
    };
    let ex = r.b.u16(0)? == 1 && r.b.u16(2)? == 0xffff;
    let (style, count) = if ex {
        r.at = 8;
        let _ex_style = r.u32()?;
        let style = r.u32()?;
        (style, r.u16()?)
    } else {
        let style = r.u32()?;
        let _ex_style = r.u32()?;
        (style, r.u16()?)
    };
    r.at += 8; // x, y, cx, cy
    let _menu = r.name()?;
    let _class = r.name()?;
    let title = r.wstr()?;
    if style & 0x40 != 0 {
        r.u16()?; // point size
        if ex {
            r.at += 4; // weight, italic, charset
        }
        r.wstr()?;
    }
    let mut controls = Vec::new();
    for _ in 0..usize::from(count).min(MAX_CONTROLS) {
        match control(&mut r, ex) {
            Some(c) => controls.push(c),
            None => break,
        }
    }
    Some(Dialog {
        id,
        title,
        controls,
    })
}

fn control(r: &mut Reader, ex: bool) -> Option<Control> {
    r.align(4);
    let style = if ex {
        r.at += 8; // help id, ex style
        r.u32()?
    } else {
        let style = r.u32()?;
        r.at += 4; // ex style
        style
    };
    let at = [r.i16()?, r.i16()?, r.i16()?, r.i16()?];
    let id = if ex { r.u32()? } else { u32::from(r.u16()?) };
    let class = r.name()?;
    let text = r.name()?;
    let extra = usize::from(r.u16()?);
    r.at += extra;
    Some(Control {
        kind: kind(&class, style),
        id,
        text: text.replace('&', ""),
        at,
    })
}

/// A menu resource (both forms).
pub fn menu(id: u32, bytes: &[u8]) -> Option<Menu> {
    let mut r = Reader {
        b: Bytes(bytes),
        at: 0,
    };
    let version = r.u16()?;
    let offset = r.u16()?;
    let mut items = Vec::new();
    if version == 1 {
        r.at = 4 + usize::from(offset);
        menu_ex(&mut r, "", &mut items, 0);
    } else {
        menu_old(&mut r, "", &mut items, 0);
    }
    Some(Menu { id, items })
}

fn join(path: &str, text: &str) -> String {
    let text = text.replace('&', "");
    let text = text.split('\t').next().unwrap_or("").trim().to_owned();
    if path.is_empty() {
        text
    } else {
        format!("{path} > {text}")
    }
}

fn menu_old(
    r: &mut Reader,
    path: &str,
    items: &mut Vec<(String, u32)>,
    depth: usize,
) -> Option<()> {
    while items.len() < MAX_ITEMS && depth < 8 {
        let flags = r.u16()?;
        let command = if flags & 0x10 == 0 {
            u32::from(r.u16()?)
        } else {
            0
        };
        let text = r.wstr()?;
        let here = join(path, &text);
        if !text.is_empty() {
            items.push((here.clone(), command));
        }
        if flags & 0x10 != 0 {
            menu_old(r, &here, items, depth + 1)?;
        }
        if flags & 0x80 != 0 {
            return Some(());
        }
    }
    Some(())
}

fn menu_ex(r: &mut Reader, path: &str, items: &mut Vec<(String, u32)>, depth: usize) -> Option<()> {
    while items.len() < MAX_ITEMS && depth < 8 {
        r.align(4);
        let _kind = r.u32()?;
        let _state = r.u32()?;
        let command = r.u32()?;
        let info = r.u16()?;
        let text = r.wstr()?;
        let here = join(path, &text);
        if !text.is_empty() {
            items.push((here.clone(), if info & 1 != 0 { 0 } else { command }));
        }
        if info & 1 != 0 {
            r.align(4);
            r.u32()?; // help id
            menu_ex(r, &here, items, depth + 1)?;
        }
        if info & 0x80 != 0 {
            return Some(());
        }
    }
    Some(())
}

/// A string table block: 16 strings, ids `(block - 1) * 16 + i`; empty ones are left out.
pub fn strings(block: u32, bytes: &[u8]) -> Vec<(u32, String)> {
    let mut r = Reader {
        b: Bytes(bytes),
        at: 0,
    };
    let mut out = Vec::new();
    for i in 0..16u32 {
        let Some(len) = r.u16() else { break };
        let len = usize::from(len);
        let units: Vec<u16> = (0..len).map_while(|k| r.b.u16(r.at + k * 2)).collect();
        r.at += len * 2;
        if !units.is_empty() {
            let text: String = String::from_utf16_lossy(&units)
                .chars()
                .take(MAX_TEXT)
                .collect();
            out.push((
                block.saturating_sub(1).saturating_mul(16).saturating_add(i),
                text,
            ));
        }
    }
    out
}

/// The texts of the version block (`StringFileInfo`): `ProductName`, `CompanyName`, ….
pub fn version(bytes: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    walk_version(&Bytes(bytes), 0, bytes.len(), 0, &mut out);
    out.truncate(16);
    out
}

fn walk_version(b: &Bytes, at: usize, end: usize, depth: usize, out: &mut Vec<(String, String)>) {
    let mut at = at;
    while at + 6 <= end && depth < 4 && out.len() < 32 {
        let (Some(len), Some(value_len), Some(kind)) = (b.u16(at), b.u16(at + 2), b.u16(at + 4))
        else {
            return;
        };
        let len = usize::from(len);
        if len < 6 || at + len > end {
            return;
        }
        let mut r = Reader {
            b: Bytes(b.0),
            at: at + 6,
        };
        let Some(key) = r.wstr() else { return };
        r.align(4);
        let value_at = r.at;
        if kind == 1 && value_len > 0 && depth >= 2 {
            let mut v = Reader {
                b: Bytes(b.0),
                at: value_at,
            };
            if let Some(value) = v.wstr() {
                out.push((key, value));
            }
        } else {
            let value_bytes = if kind == 1 {
                usize::from(value_len) * 2
            } else {
                usize::from(value_len)
            };
            let children = (value_at + value_bytes).div_ceil(4) * 4;
            walk_version(b, children, at + len, depth + 1, out);
        }
        at = (at + len).div_ceil(4) * 4;
    }
}
