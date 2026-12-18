//! Rules of the display driver process (`ultar-anzeigetreiber`), kept apart from the device so
//! they can be tested: the virtio-gpu requests (virtio 1.2, 5.7.6) as bytes, the checks of its
//! answers, the modes offered and which bands of the picture go to the host.

/// virtio's vendor and the id of a modern virtio-gpu (`virtio-gpu-pci`, `virtio-vga`).
pub const VIRTIO_GPU: (u16, u16) = (0x1af4, 0x1050);
/// The device offers the monitor's EDID.
pub const F_EDID: u64 = 1 << 1;
pub const CMD_GET_DISPLAY_INFO: u32 = 0x0100;
pub const CMD_RESOURCE_CREATE_2D: u32 = 0x0101;
pub const CMD_RESOURCE_UNREF: u32 = 0x0102;
pub const CMD_SET_SCANOUT: u32 = 0x0103;
pub const CMD_RESOURCE_FLUSH: u32 = 0x0104;
pub const CMD_TRANSFER_TO_HOST_2D: u32 = 0x0105;
pub const CMD_RESOURCE_ATTACH_BACKING: u32 = 0x0106;
pub const CMD_GET_EDID: u32 = 0x010a;
pub const RESP_OK_NODATA: u32 = 0x1100;
pub const RESP_OK_DISPLAY_INFO: u32 = 0x1101;
pub const RESP_OK_EDID: u32 = 0x1104;
/// Blue, green, red, unused: what the console draws (`bgr`).
const FORMAT_B8G8R8X8: u32 = 2;
/// Header of every request and answer.
pub const HDR: usize = 24;
/// Scanouts a device may have.
pub const SCANOUTS_MAX: u32 = 16;
const DISPLAY_ONE: usize = 24;
/// Answer to `GET_DISPLAY_INFO`.
pub const DISPLAY_INFO_LEN: usize = HDR + SCANOUTS_MAX as usize * DISPLAY_ONE;
/// Longest EDID (the kernel takes no more).
pub const EDID_MAX: usize = 1024;
const EDID_BLOCK: usize = 128;
/// Answer to `GET_EDID`.
pub const EDID_RESP_LEN: usize = HDR + 8 + EDID_MAX;
const WIDTH_MIN: u32 = 320;
const HEIGHT_MIN: u32 = 200;
const SIDE_MAX: u32 = 4096;
/// Picture memory: at most this (the kernel's bound too).
pub const BACKING_MAX_BYTES: u64 = 32 << 20;
/// The mode when the host names none.
pub const FALLBACK_MODE: (u32, u32) = (1280, 800);
/// Lines per band compared and sent at once.
pub const BAND_ROWS: u32 = 16;
/// More changed runs than this: one transfer from the first to the last changed band.
pub const RUNS_MAX: usize = 8;
/// Most modes handed to the kernel.
const MODES_MAX: usize = 16;
/// The usual modes offered besides the host's wish.
const MODES: &[(u32, u32)] = &[
    (640, 480),
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1280, 800),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1440),
    (3840, 2160),
];

/// Bytes of a picture of `mode` (4 bytes a pixel, no padding).
pub fn bytes_of(mode: (u32, u32)) -> u64 {
    u64::from(mode.0) * u64::from(mode.1) * 4
}

/// A size the driver shows: not below 320 × 200, no side above 4096, inside `bytes`.
pub fn fits(mode: (u32, u32), bytes: u64) -> bool {
    (WIDTH_MIN..=SIDE_MAX).contains(&mode.0)
        && (HEIGHT_MIN..=SIDE_MAX).contains(&mode.1)
        && bytes_of(mode) <= bytes
}

/// Pages of picture memory to ask for: the host's wish, at least 1920 × 1080, at most 32 MiB.
pub fn backing_pages(wish: (u32, u32)) -> usize {
    let bytes = bytes_of(wish)
        .max(bytes_of((1920, 1080)))
        .min(BACKING_MAX_BYTES);
    bytes.div_ceil(4096) as usize
}

/// Modes offered: the host's wish first, then the usual ones that fit `bytes`.
pub fn modes(preferred: (u32, u32), bytes: u64) -> Vec<(u32, u32)> {
    let mut list = Vec::new();
    if fits(preferred, bytes) {
        list.push(preferred);
    }
    list.extend(
        MODES
            .iter()
            .copied()
            .filter(|m| fits(*m, bytes) && *m != preferred),
    );
    list.truncate(MODES_MAX);
    list
}

/// A request: header of `kind`, then little-endian words.
pub struct Request(Vec<u8>);

impl Request {
    pub fn new(kind: u32) -> Request {
        let mut b = vec![0u8; HDR];
        b[..4].copy_from_slice(&kind.to_le_bytes());
        Request(b)
    }

    pub fn word(mut self, v: u32) -> Request {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn long(self, v: u64) -> Request {
        self.word(v as u32).word((v >> 32) as u32)
    }

    pub fn rect(self, x: u32, y: u32, w: u32, h: u32) -> Request {
        self.word(x).word(y).word(w).word(h)
    }

    pub fn bytes(self) -> Vec<u8> {
        self.0
    }
}

pub fn get_display_info() -> Vec<u8> {
    Request::new(CMD_GET_DISPLAY_INFO).bytes()
}

pub fn get_edid(scanout: u32) -> Vec<u8> {
    Request::new(CMD_GET_EDID).word(scanout).word(0).bytes()
}

pub fn create_2d(id: u32, mode: (u32, u32)) -> Vec<u8> {
    Request::new(CMD_RESOURCE_CREATE_2D)
        .word(id)
        .word(FORMAT_B8G8R8X8)
        .word(mode.0)
        .word(mode.1)
        .bytes()
}

/// One memory entry: the picture memory from its device address.
pub fn attach_backing(id: u32, addr: u64, bytes: u32) -> Vec<u8> {
    Request::new(CMD_RESOURCE_ATTACH_BACKING)
        .word(id)
        .word(1)
        .long(addr)
        .word(bytes)
        .word(0)
        .bytes()
}

pub fn set_scanout(scanout: u32, id: u32, mode: (u32, u32)) -> Vec<u8> {
    Request::new(CMD_SET_SCANOUT)
        .rect(0, 0, mode.0, mode.1)
        .word(scanout)
        .word(id)
        .bytes()
}

pub fn unref(id: u32) -> Vec<u8> {
    Request::new(CMD_RESOURCE_UNREF).word(id).word(0).bytes()
}

/// Lines `y..y + rows` of a picture `width` wide from the memory to the host's resource.
pub fn transfer(id: u32, width: u32, y: u32, rows: u32) -> Vec<u8> {
    let offset = u64::from(y) * u64::from(width) * 4;
    Request::new(CMD_TRANSFER_TO_HOST_2D)
        .rect(0, y, width, rows)
        .long(offset)
        .word(id)
        .word(0)
        .bytes()
}

pub fn flush(id: u32, width: u32, y: u32, rows: u32) -> Vec<u8> {
    Request::new(CMD_RESOURCE_FLUSH)
        .rect(0, y, width, rows)
        .word(id)
        .word(0)
        .bytes()
}

fn word(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

/// Kind of an answer.
pub fn kind(answer: &[u8]) -> u32 {
    word(answer, 0)
}

/// Size of scanout `index` in a `GET_DISPLAY_INFO` answer, when it is enabled and a size shown.
pub fn display_one(answer: &[u8], index: u32) -> Option<(u32, u32)> {
    let at = HDR + index as usize * DISPLAY_ONE;
    let mode = (word(answer, at + 8), word(answer, at + 12));
    (word(answer, at + 16) != 0 && fits(mode, u64::MAX)).then_some(mode)
}

/// The EDID of a `GET_EDID` answer: whole blocks with the EDID header, as many as its first block
/// announces; `None` for anything else.
pub fn edid_of(answer: &[u8]) -> Option<Vec<u8>> {
    let size = (word(answer, HDR) as usize).min(EDID_MAX);
    let data = answer.get(HDR + 8..HDR + 8 + size)?;
    if size < EDID_BLOCK
        || !size.is_multiple_of(EDID_BLOCK)
        || data[..8] != [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]
    {
        return None;
    }
    Some(data[..size.min((1 + usize::from(data[126])) * EDID_BLOCK)].to_vec())
}

/// Runs of changed bands to send, as `(first, last)`: each run alone, or one span from the
/// first to the last changed band when there are more than [`RUNS_MAX`] runs.
pub fn runs(changed: &[bool]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, c) in changed.iter().enumerate() {
        if !c {
            continue;
        }
        match out.last_mut() {
            Some(r) if r.1 + 1 == i => r.1 = i,
            _ => out.push((i, i)),
        }
    }
    if out.len() > RUNS_MAX {
        let (first, last) = (out[0].0, out[out.len() - 1].1);
        out = vec![(first, last)];
    }
    out
}

/// Lines `(y, rows)` of the bands `first..=last` in a picture `height` high.
pub fn lines(first: usize, last: usize, height: u32) -> (u32, u32) {
    let y = first as u32 * BAND_ROWS;
    let end = ((last as u32 + 1) * BAND_ROWS).min(height);
    (y, end.saturating_sub(y))
}

#[cfg(test)]
mod tests;
