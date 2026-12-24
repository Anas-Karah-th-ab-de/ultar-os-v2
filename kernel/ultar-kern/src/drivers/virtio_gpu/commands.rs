//! The commands of the control queue (virtio 1.2, 5.7.6): building a request and naming the answer it needs.

use super::device::{Answer, Device, HDR, SCANOUTS_MAX};
use super::screen::sane;

const CMD_GET_DISPLAY_INFO: u32 = 0x0100;
const CMD_RESOURCE_CREATE_2D: u32 = 0x0101;
const CMD_RESOURCE_UNREF: u32 = 0x0102;
const CMD_SET_SCANOUT: u32 = 0x0103;
const CMD_RESOURCE_FLUSH: u32 = 0x0104;
const CMD_TRANSFER_TO_HOST_2D: u32 = 0x0105;
const CMD_RESOURCE_ATTACH_BACKING: u32 = 0x0106;
const CMD_GET_EDID: u32 = 0x010a;
const RESP_OK_DISPLAY_INFO: u32 = 0x1101;
const RESP_OK_EDID: u32 = 0x1104;
/// Memory order B, G, R, X: what the console and `/dev/fb0` write (`Framebuffer::bgr`).
const FORMAT_B8G8R8X8: u32 = 2;

/// One `virtio_gpu_display_one`: rectangle (x, y, width, height), enabled, flags.
const DISPLAY_ONE: usize = 24;
const DISPLAY_INFO_LEN: usize = HDR + SCANOUTS_MAX as usize * DISPLAY_ONE;
/// Size, padding and 1024 bytes of EDID.
const EDID_RESP_LEN: usize = HDR + 8 + 1024;

impl Device {
    /// The displays of the host: the size each one is wished to have, `None` where it is off (or its size is no size).
    pub(super) fn displays(&mut self) -> Answer<[Option<(u32, u32)>; SCANOUTS_MAX as usize]> {
        self.begin(CMD_GET_DISPLAY_INFO);
        self.run(HDR, DISPLAY_INFO_LEN, RESP_OK_DISPLAY_INFO)?;
        let mut all = [None; SCANOUTS_MAX as usize];
        for (i, one) in all.iter_mut().enumerate().take(self.scanouts as usize) {
            let at = HDR + i * DISPLAY_ONE;
            let (mode, enabled) = ((self.get(at + 8), self.get(at + 12)), self.get(at + 16) != 0);
            *one = (enabled && sane(mode)).then_some(mode);
        }
        Ok(all)
    }

    /// Asks for the EDID of `scanout`: the size the device names; the bytes are read with [`Device::copy`].
    pub(super) fn get_edid(&mut self, scanout: u32) -> Answer<u32> {
        self.begin(CMD_GET_EDID).put(HDR, scanout);
        self.run(HDR + 8, EDID_RESP_LEN, RESP_OK_EDID)?;
        Ok(self.get(HDR))
    }

    pub(super) fn create(&mut self, id: u32, mode: (u32, u32)) -> Answer<()> {
        let r = self.begin(CMD_RESOURCE_CREATE_2D);
        [id, FORMAT_B8G8R8X8, mode.0, mode.1].into_iter().enumerate().for_each(|(i, v)| r.put(HDR + 4 * i, v));
        self.run_plain(HDR + 16)
    }

    /// Gives resource `id` the memory (first byte, size) as its backing (one entry).
    pub(super) fn attach(&mut self, id: u32, (base, bytes): (u64, u32)) -> Answer<()> {
        let r = self.begin(CMD_RESOURCE_ATTACH_BACKING);
        r.put(HDR, id);
        r.put(HDR + 4, 1);
        r.put64(HDR + 8, base);
        r.put(HDR + 16, bytes);
        self.run_plain(HDR + 24)
    }

    /// Shows resource `id` on `scanout` (`id` 0 turns it off).
    pub(super) fn show(&mut self, scanout: u32, id: u32, mode: (u32, u32)) -> Answer<()> {
        let r = self.begin(CMD_SET_SCANOUT);
        r.put_rect(HDR, (0, 0), mode);
        r.put(HDR + 16, scanout);
        r.put(HDR + 20, id);
        self.run_plain(HDR + 24)
    }

    pub(super) fn unref(&mut self, id: u32) -> Answer<()> {
        self.begin(CMD_RESOURCE_UNREF).put(HDR, id);
        self.run_plain(HDR + 8)
    }

    /// Copies `rows` full lines of `width` pixels from line `y` on of resource `id` to the host and shows them; nobody waits for
    /// the two answers ([`Device::answers`]).
    pub(super) fn present(&mut self, id: u32, width: u32, y: u32, rows: u32) {
        let r = self.next(CMD_TRANSFER_TO_HOST_2D);
        r.put_rect(HDR, (0, y), (width, rows));
        r.put64(HDR + 16, u64::from(y) * u64::from(width) * 4);
        r.put(HDR + 24, id);
        self.send(HDR + 32);
        let r = self.next(CMD_RESOURCE_FLUSH);
        r.put_rect(HDR, (0, y), (width, rows));
        r.put(HDR + 16, id);
        self.send(HDR + 24);
    }
}
