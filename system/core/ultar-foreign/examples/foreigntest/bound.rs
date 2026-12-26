//! A Windows program bound to its address, made here byte by byte: 0x140000000, where a 64-bit one
//! lies unless its maker chose otherwise, and without relocations, so that it runs there or not at
//! all (OFFEN-PLAN 2.22). It calls and reads through whole addresses and brings 64 MiB of empty
//! memory along.

/// What it says.
pub const SAYS: &str = "ultar-windows-fest";

const BASE: u64 = 0x1_4000_0000;
/// Where its code, its data and its empty memory begin, from [`BASE`]; in the file each part has
/// [`PART`] bytes.
const CODE: u32 = 0x1000;
const DATA: u32 = 0x2000;
const EMPTY: u32 = 0x3000;
const EMPTY_SIZE: u32 = 64 << 20;
const PART: usize = 0x200;
const CALLS: [&str; 3] = ["GetStdHandle", "WriteFile", "ExitProcess"];

/// Bytes with the numbers of a Windows program (little endian).
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn put(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    fn n16(&mut self, v: &[u16]) -> &mut Self {
        v.iter().for_each(|v| self.0.extend(v.to_le_bytes()));
        self
    }
    fn n32(&mut self, v: &[u32]) -> &mut Self {
        v.iter().for_each(|v| self.0.extend(v.to_le_bytes()));
        self
    }
    fn n64(&mut self, v: &[u64]) -> &mut Self {
        v.iter().for_each(|v| self.0.extend(v.to_le_bytes()));
        self
    }
    fn part(mut self) -> Vec<u8> {
        assert!(self.0.len() <= PART);
        self.0.resize(PART, 0);
        self.0
    }
}

/// Its data: the import table (two entries of 20 bytes, the second empty), what is looked up and
/// where the loader puts the addresses (four entries of 8 bytes each), the names, the text. Also:
/// where the text begins.
fn data() -> (Vec<u8>, u32) {
    let (wanted, found, names) = (DATA + 40, DATA + 72, DATA + 104);
    let mut text = Bytes::default();
    let mut at = Vec::new();
    for call in CALLS {
        at.push(u64::from(names) + text.0.len() as u64);
        text.put(&[0, 0]).put(call.as_bytes()).put(&[0]);
    }
    let library = names + text.0.len() as u32;
    text.put(b"KERNEL32.dll\0");
    let says = names + text.0.len() as u32;
    text.put(SAYS.as_bytes()).put(b"\r\n");
    let mut d = Bytes::default();
    d.n32(&[wanted, 0, 0, library, found]).n32(&[0; 5]);
    for _ in 0..2 {
        d.n64(&at).n64(&[0]);
    }
    d.put(&text.0);
    (d.part(), says)
}

/// Its code: writes [`SAYS`] to its output and ends with 0.
fn code(says: u32) -> Vec<u8> {
    let call = |n: u64| BASE + u64::from(DATA) + 72 + 8 * n;
    let mut c = Bytes::default();
    // sub rsp, 0x38; mov ecx, STD_OUTPUT_HANDLE; mov rax, …; call [rax]; mov rcx, rax
    c.put(&[0x48, 0x83, 0xec, 0x38, 0xb9, 0xf5, 0xff, 0xff, 0xff]);
    c.put(&[0x48, 0xb8]).n64(&[call(0)]).put(&[0xff, 0x10]);
    c.put(&[0x48, 0x89, 0xc1]);
    // mov rdx, text; mov r8d, length; lea r9, [rsp+0x28]; mov qword [rsp+0x20], 0;
    // mov rax, …; call [rax]
    c.put(&[0x48, 0xba]).n64(&[BASE + u64::from(says)]);
    c.put(&[0x41, 0xb8]).n32(&[SAYS.len() as u32 + 2]);
    c.put(&[0x4c, 0x8d, 0x4c, 0x24, 0x28]);
    c.put(&[0x48, 0xc7, 0x44, 0x24, 0x20, 0, 0, 0, 0]);
    c.put(&[0x48, 0xb8]).n64(&[call(1)]).put(&[0xff, 0x10]);
    // xor ecx, ecx; mov rax, …; call [rax]
    c.put(&[0x31, 0xc9]);
    c.put(&[0x48, 0xb8])
        .n64(&[call(2)])
        .put(&[0xff, 0x10, 0xcc]);
    c.part()
}

fn headers() -> Vec<u8> {
    const NO_RELOCATIONS: u16 = 0x1;
    const PROGRAM_ABOVE_2_GIB: u16 = 0x22;
    let mut h = Bytes::default();
    h.put(b"MZ").put(&[0; 58]).n32(&[0x40]).put(b"PE\0\0");
    // x86-64, three parts, 240 bytes of the header that follows
    h.n16(&[0x8664, 3]).n32(&[0; 3]);
    h.n16(&[240, NO_RELOCATIONS | PROGRAM_ABOVE_2_GIB]);
    h.n16(&[0x20b, 14]);
    h.n32(&[PART as u32, PART as u32, EMPTY_SIZE, CODE, CODE]);
    h.n64(&[BASE]).n32(&[0x1000, PART as u32]);
    h.n16(&[6, 0, 0, 0, 6, 0]);
    h.n32(&[0, EMPTY + EMPTY_SIZE, PART as u32, 0]);
    // for the console; its memory is not executable (and it says nothing of any other address)
    h.n16(&[3, 0x8100]);
    h.n64(&[1 << 20, 0x1000, 1 << 20, 0x1000]).n32(&[0, 16]);
    // of the sixteen tables only the imports
    h.n32(&[0, 0, DATA, 40]).n32(&[0; 28]);
    let parts: [(&[u8; 8], u32, u32, u32, u32); 3] = [
        (b".text\0\0\0", PART as u32, CODE, 0x200, 0x6000_0020),
        (b".data\0\0\0", PART as u32, DATA, 0x400, 0xc000_0040),
        (b".bss\0\0\0\0", EMPTY_SIZE, EMPTY, 0, 0xc000_0080),
    ];
    for (name, size, at, in_file, rights) in parts {
        let stored = if in_file == 0 { 0 } else { PART as u32 };
        h.put(name)
            .n32(&[size, at, stored, in_file, 0, 0, 0, rights]);
    }
    h.part()
}

/// The whole file.
pub fn program() -> Vec<u8> {
    let (data, says) = data();
    [headers(), code(says), data].concat()
}
