//! The devices a DSDT and its SSDTs declare (ACPI 6.5 §20), read as data: scopes, devices and the names with a
//! constant value in them. A method is skipped by its length, never run; a value only a method knows is
//! [`Value::Code`].
//!
//! AML has one place where reading needs running: a call of a method, whose number of arguments only its declaration
//! tells. Such a call at the level of declarations (rare: firmware that computes while it is loaded) ends the reading of
//! the block it stands in; the blocks around it go on, for each knows its length. How much was given up is counted.

use alloc::string::String;
use alloc::vec::Vec;

/// Most devices kept, and the deepest nesting of blocks followed.
pub const MOST: usize = 1024;
const DEEPEST: usize = 24;

/// A value of a device's object.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Value {
    /// A number.
    Number(u64),
    /// Text.
    Text(String),
    /// Several of them (`_CID`).
    List(Vec<Value>),
    /// Data of another kind (a buffer, a reference).
    Other,
    /// A method computes it: only running the firmware's code would tell.
    Code,
}

/// One declared device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Device {
    /// Where it stands: `\_SB_.PC00.LPCB.PS2K`.
    pub path: String,
    /// What it is (`_HID`).
    pub hid: Option<Value>,
    /// What it is compatible with (`_CID`).
    pub cid: Option<Value>,
    /// Which of several (`_UID`).
    pub uid: Option<Value>,
    /// Its address on the bus above (`_ADR`; PCI: device << 16 | function).
    pub adr: Option<Value>,
    /// Whether it is there (`_STA`: bit 0 present, bit 3 working); none: it is.
    pub sta: Option<Value>,
    /// Its resources (`_CRS`).
    pub crs: Option<Value>,
    /// It stands inside a condition (`If`) nobody evaluated.
    pub conditional: bool,
    /// A PCIe port people plug into from outside (`_DSD` with `ExternalFacingPort`): USB4, Thunderbolt.
    pub outside: bool,
}

impl Device {
    /// The ids it answers to: `_HID` first, then `_CID`.
    pub fn ids(&self) -> Vec<String> {
        fn add(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::Number(n) => out.push(eisa(*n as u32)),
                Value::Text(t) => out.push(t.clone()),
                Value::List(l) => l.iter().for_each(|v| add(v, out)),
                Value::Other | Value::Code => {}
            }
        }
        let mut out = Vec::new();
        [&self.hid, &self.cid].into_iter().flatten().for_each(|v| add(v, &mut out));
        out
    }

    /// Whether it is there, as far as that can be read.
    pub fn present(&self) -> Option<bool> {
        match &self.sta {
            None => Some(true),
            Some(Value::Number(n)) => Some(n & 1 != 0),
            Some(_) => None,
        }
    }

    /// Its address as a PCI function: device and function.
    pub fn function(&self) -> Option<(u8, u8)> {
        match self.adr {
            Some(Value::Number(n)) if n >> 16 < 32 && n & 0xffff < 8 => Some(((n >> 16) as u8, n as u8)),
            _ => None,
        }
    }
}

/// Whether the properties `v` (`_DSD`: groups of pairs, each group behind its UUID) say `name` with a number that is not 0.
fn property(v: &Value, name: &str) -> bool {
    match v {
        Value::List(l) => match l.as_slice() {
            [Value::Text(t), Value::Number(n)] if t == name => *n != 0,
            l => l.iter().any(|v| property(v, name)),
        },
        _ => false,
    }
}

/// An EISA id (`_HID` as a number): three letters and four digits, `PNP0C0D`.
pub fn eisa(n: u32) -> String {
    let v = n.swap_bytes();
    let letter = |s: u32| (((v >> s & 0x1f) as u8).wrapping_add(0x40)) as char;
    let mut t = String::new();
    [26, 21, 16].into_iter().for_each(|s| t.push(letter(s)));
    for s in [12, 8, 4, 0] {
        t.push(char::from_digit(v >> s & 0xf, 16).unwrap_or('0').to_ascii_uppercase());
    }
    t
}

type Seg = [u8; 4];

/// The devices of every table read so far.
#[derive(Default, Debug)]
pub struct Tree {
    /// In the order they were found.
    pub devices: Vec<Device>,
    /// Bytes of blocks whose reading was given up (see the module's text).
    pub given_up: usize,
}

/// Bytes and a place in them; every step is checked.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    fn peek(&self, i: usize) -> Option<u8> {
        self.0.get(i).copied()
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(a)
    }
    fn number(&mut self, n: usize) -> Option<u64> {
        Some(self.take(n)?.iter().rev().fold(0, |v, b| v << 8 | *b as u64))
    }

    /// A block that starts with its length (which counts its own bytes): its content (§20.2.4).
    fn block(&mut self) -> Option<Bytes<'a>> {
        let whole = *self;
        let first = self.byte()?;
        let more = (first >> 6) as usize;
        let len = if more == 0 { (first & 0x3f) as usize } else { (first & 0xf) as usize | (self.number(more)? as usize) << 4 };
        let mut inner = whole;
        let inside = inner.take(len)?;
        self.0 = inner.0;
        Some(Bytes(inside.get(1 + more..)?))
    }

    /// A name (§20.2.2): from the root or not, how many levels up, its segments.
    fn name(&mut self) -> Option<Name> {
        let mut n = Name { root: false, up: 0, segs: Vec::new() };
        while let Some(c @ (b'\\' | b'^')) = self.peek(0) {
            self.byte();
            n.root |= c == b'\\';
            n.up += (c == b'^') as usize;
        }
        let count = match self.peek(0)? {
            0 => {
                self.byte();
                return Some(n);
            }
            0x2e => {
                self.byte();
                2
            }
            0x2f => {
                self.byte();
                self.byte()? as usize
            }
            _ => 1,
        };
        for _ in 0..count {
            let s: Seg = self.take(4)?.try_into().ok()?;
            let lead = |c: u8| c.is_ascii_uppercase() || c == b'_';
            if !lead(s[0]) || !s[1..].iter().all(|&c| lead(c) || c.is_ascii_digit()) {
                return None;
            }
            n.segs.push(s);
        }
        Some(n)
    }

    /// A value given in a declaration (§20.2.3).
    fn value(&mut self, depth: usize) -> Option<Value> {
        Some(match self.peek(0)? {
            0x00 => {
                self.byte();
                Value::Number(0)
            }
            0x01 => {
                self.byte();
                Value::Number(1)
            }
            0xff => {
                self.byte();
                Value::Number(u64::MAX)
            }
            op @ (0x0a | 0x0b | 0x0c | 0x0e) => {
                self.byte();
                Value::Number(self.number(match op {
                    0x0a => 1,
                    0x0b => 2,
                    0x0c => 4,
                    _ => 8,
                })?)
            }
            0x0d => {
                self.byte();
                let end = self.0.iter().position(|b| *b == 0)?;
                let text = self.take(end)?;
                self.byte();
                Value::Text(crate::table::letters(text))
            }
            0x11 => {
                self.byte();
                self.block()?;
                Value::Other
            }
            0x12 | 0x13 => {
                self.byte();
                let mut b = self.block()?;
                b.byte()?;
                let mut list = Vec::new();
                while !b.0.is_empty() && depth > 0 && list.len() < 32 {
                    match b.value(depth - 1) {
                        Some(v) => list.push(v),
                        None => break,
                    }
                }
                Value::List(list)
            }
            0x5b if self.peek(1) == Some(0x30) => {
                self.take(2)?;
                Value::Number(2)
            }
            // a reference to another object
            _ => {
                self.name().filter(|n| !n.segs.is_empty())?;
                Value::Other
            }
        })
    }

    /// Passes over an expression: constants, names, and operators with a fixed number of operands. `None`: a call of a
    /// method, or something else whose end only running it would show.
    fn expression(&mut self, depth: usize) -> Option<()> {
        let depth = depth.checked_sub(1)?;
        let op = self.peek(0)?;
        // operands and targets of the operators (§20.2.5.4): (operands, targets)
        let parts = match op {
            // Add … Xor, ConcatenateResTemplate, Index, Mod, ToString: two operands, one target
            0x72 | 0x73 | 0x74 | 0x77 | 0x79 | 0x7a | 0x7b | 0x7c | 0x7d | 0x7e | 0x7f | 0x84 | 0x85 | 0x88 | 0x9c => (2, 1),
            0x78 => (2, 2),
            // Not, FindSetLeftBit, FindSetRightBit, ToBuffer … ToInteger
            0x80 | 0x81 | 0x82 | 0x96..=0x99 => (1, 1),
            // DerefOf, SizeOf, ObjectType, LNot, Increment, Decrement, RefOf
            0x83 | 0x87 | 0x8e | 0x92 | 0x75 | 0x76 | 0x71 => (1, 0),
            0x90 | 0x91 | 0x93..=0x95 => (2, 0),
            0x9e => (3, 1),
            // locals and arguments
            0x60..=0x6e => (0, 0),
            0x5b if self.peek(1) == Some(0x12) => {
                // CondRefOf: a name and a target
                self.take(2)?;
                self.expression(depth)?;
                return self.target(depth);
            }
            0x5b if self.peek(1) == Some(0x31) => {
                self.take(2)?;
                return Some(());
            }
            _ => return self.value(2).map(|_| ()),
        };
        self.byte();
        (0..parts.0).try_for_each(|_| self.expression(depth))?;
        (0..parts.1).try_for_each(|_| self.target(depth))
    }

    /// Where an operator stores its result: nothing, a name, a local, an index.
    fn target(&mut self, depth: usize) -> Option<()> {
        if self.peek(0)? == 0 {
            self.byte();
            return Some(());
        }
        self.expression(depth)
    }
}

/// A name as it stands in the code.
struct Name {
    root: bool,
    up: usize,
    segs: Vec<Seg>,
}

impl Name {
    /// The whole path of the name seen from `scope`.
    fn from(&self, scope: &[Seg]) -> Vec<Seg> {
        let mut p: Vec<Seg> = if self.root { Vec::new() } else { scope[..scope.len().saturating_sub(self.up)].to_vec() };
        p.extend_from_slice(&self.segs);
        p
    }
}

fn text(path: &[Seg]) -> String {
    let mut t = String::from("\\");
    for (i, s) in path.iter().enumerate() {
        if i > 0 {
            t.push('.');
        }
        t.extend(s.iter().map(|b| *b as char));
    }
    t
}

impl Tree {
    /// Reads the body of a DSDT or SSDT.
    pub fn read(&mut self, body: &[u8]) {
        self.list(Bytes(body), &[], false, DEEPEST);
    }

    /// The declarations of one block, whose names stand below `scope`.
    fn list(&mut self, mut b: Bytes<'_>, scope: &[Seg], conditional: bool, depth: usize) {
        while !b.0.is_empty() {
            let before = b.0.len();
            if depth == 0 || self.one(&mut b, scope, conditional, depth - 1).is_none() || b.0.len() >= before {
                self.given_up += before;
                return;
            }
        }
    }

    /// One declaration. `None`: not one that can be read.
    fn one(&mut self, b: &mut Bytes<'_>, scope: &[Seg], conditional: bool, depth: usize) -> Option<()> {
        match b.byte()? {
            0x5b => return self.extended(b, scope, conditional, depth),
            // Scope: the names in it belong to a place declared before
            0x10 => {
                let mut inner = b.block()?;
                let at = inner.name()?.from(scope);
                self.list(inner, &at, conditional, depth);
            }
            // Name: an object with a value
            0x08 => {
                let at = b.name()?.from(scope);
                let v = b.value(4)?;
                self.object(&at, v);
            }
            // Method: passed over by its length
            0x14 => {
                let mut inner = b.block()?;
                let at = inner.name()?.from(scope);
                self.object(&at, Value::Code);
            }
            0x06 => {
                b.name()?;
                b.name()?;
            }
            0x15 => {
                b.name()?;
                b.take(2)?;
            }
            // If, Else: what is in it may be there or not
            0xa0 => {
                let mut inner = b.block()?;
                match inner.expression(8) {
                    Some(()) => self.list(inner, scope, true, depth),
                    None => self.given_up += inner.0.len(),
                }
            }
            0xa1 => self.list(b.block()?, scope, true, depth),
            0xa3 => {}
            // Store: an expression and where it goes
            0x70 => {
                b.expression(8)?;
                b.target(8)?;
            }
            // CreateDWordField … CreateQWordField: source, index, name
            0x8a..=0x8d | 0x8f => {
                b.expression(8)?;
                b.expression(8)?;
                b.name()?;
            }
            _ => return None,
        }
        Some(())
    }

    /// Declarations with the extended prefix 0x5b.
    fn extended(&mut self, b: &mut Bytes<'_>, scope: &[Seg], conditional: bool, depth: usize) -> Option<()> {
        match b.byte()? {
            0x82 => {
                let mut inner = b.block()?;
                let at = inner.name()?.from(scope);
                self.device(&at, conditional);
                self.list(inner, &at, conditional, depth);
            }
            // Processor (old form): id, address and length of its block; thermal zone: declarations as in a device
            0x83 => {
                let mut inner = b.block()?;
                let at = inner.name()?.from(scope);
                inner.take(6)?;
                self.list(inner, &at, conditional, depth);
            }
            0x85 => {
                let mut inner = b.block()?;
                let at = inner.name()?.from(scope);
                self.list(inner, &at, conditional, depth);
            }
            // PowerResource, Field, IndexField, BankField: nothing in them is a device
            0x81 | 0x84 | 0x86 | 0x87 => {
                b.block()?;
            }
            // OperationRegion: name, space, offset, length
            0x80 => {
                b.name()?;
                b.byte()?;
                b.expression(8)?;
                b.expression(8)?;
            }
            0x88 => {
                b.name()?;
                (0..3).try_for_each(|_| b.expression(8))?;
            }
            0x01 => {
                b.name()?;
                b.byte()?;
            }
            0x02 => {
                b.name()?;
            }
            // CreateField: source, first bit, bits, name
            0x13 => {
                (0..3).try_for_each(|_| b.expression(8))?;
                b.name()?;
            }
            _ => return None,
        }
        Some(())
    }

    fn device(&mut self, at: &[Seg], conditional: bool) {
        let path = text(at);
        if self.devices.len() < MOST && !self.devices.iter().any(|d| d.path == path) {
            self.devices.push(Device { path, hid: None, cid: None, uid: None, adr: None, sta: None, crs: None, conditional, outside: false });
        }
    }

    /// The object at `at` has the value `v`: kept when it is one of a device's.
    fn object(&mut self, at: &[Seg], v: Value) {
        let Some((name, of)) = at.split_last() else { return };
        if name[0] != b'_' {
            return;
        }
        let of = text(of);
        let Some(d) = self.devices.iter_mut().find(|d| d.path == of) else { return };
        if name == b"_DSD" {
            d.outside |= property(&v, "ExternalFacingPort");
            return;
        }
        let slot = match name {
            b"_HID" => &mut d.hid,
            b"_CID" => &mut d.cid,
            b"_UID" => &mut d.uid,
            b"_ADR" => &mut d.adr,
            b"_STA" => &mut d.sta,
            b"_CRS" => &mut d.crs,
            _ => return,
        };
        *slot = Some(v);
    }
}

#[cfg(test)]
#[path = "aml_tests.rs"]
mod tests;
