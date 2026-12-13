//! The commands of the virtio-gpu control queue (virtio 1.2, 5.7.6): building a request in the
//! request page, sending it and checking the answer. Moved unchanged out of `virtio_gpu.rs`.

use super::*;

impl Gpu {
    pub(super) fn put(&self, at: usize, value: u32) {
        debug_assert!(at + 4 <= PAGE as usize);
        // SAFETY: `request` is a page owned by this driver; `at` stays inside it (constants).
        unsafe { write_volatile((self.request + at as u64) as *mut u32, value) }
    }

    pub(super) fn put64(&self, at: usize, value: u64) {
        self.put(at, value as u32);
        self.put(at + 4, (value >> 32) as u32);
    }

    pub(super) fn put_rect(&self, at: usize, x: u32, y: u32, width: u32, height: u32) {
        self.put(at, x);
        self.put(at + 4, y);
        self.put(at + 8, width);
        self.put(at + 12, height);
    }

    pub(super) fn get(&self, at: usize) -> u32 {
        debug_assert!(at + 4 <= PAGE as usize);
        // SAFETY: `response` is a page owned by this driver; `at` stays inside it (constants).
        unsafe { read_volatile((self.response + at as u64) as *const u32) }
    }

    /// Starts a request of type `kind`: header and fixed part zeroed.
    pub(super) fn begin(&self, kind: u32) {
        // SAFETY: the first 64 bytes of the request page (the longest request is 48 bytes).
        unsafe { core::ptr::write_bytes(self.request as *mut u8, 0, 64) };
        self.put(0, kind);
    }

    /// Sends the request of `request_len` bytes and waits for an answer of type `want` with at
    /// least `answer_len` bytes.
    pub(super) fn run(&mut self, request_len: usize, answer_len: usize, want: u32) -> Answer<()> {
        if self.stopped {
            return Err(Fault::Stopped);
        }
        // SAFETY: the header of the response page; the device is idle (one request at a time).
        unsafe { core::ptr::write_bytes(self.response as *mut u8, 0, HDR) };
        let head = self.ctrl.submit(&[
            Buf {
                addr: self.request,
                len: request_len as u32,
                write: false,
            },
            Buf {
                addr: self.response,
                len: answer_len as u32,
                write: true,
            },
        ]);
        self.ctrl.kick();
        let Some((id, written)) = self.ctrl.wait(TIMEOUT_MS) else {
            // a late answer would be taken for the next request's: no further requests
            self.stopped = true;
            return Err(Fault::Timeout);
        };
        if id != head {
            self.stopped = true;
            return Err(Fault::Stray);
        }
        let kind = self.get(0);
        if kind != want {
            return Err(Fault::Refused(kind));
        }
        if (written as usize) < answer_len {
            return Err(Fault::Short(written));
        }
        Ok(())
    }

    pub(super) fn run_plain(&mut self, request_len: usize) -> Answer<()> {
        self.run(request_len, HDR, RESP_OK_NODATA)
    }

    /// Size of scanout `index` if the device has it enabled with a usable size.
    pub(super) fn display_one(&self, index: u32) -> Option<(u32, u32)> {
        let at = HDR + index as usize * DISPLAY_ONE;
        let (mode, enabled) = (
            (self.get(at + 8), self.get(at + 12)),
            self.get(at + 16) != 0,
        );
        (enabled && sane(mode)).then_some(mode)
    }

    /// Reads the scanouts; `choose`: take the first enabled one as ours. Sets `preferred`.
    pub(super) fn read_display(&mut self, choose: bool) -> Answer<()> {
        self.begin(CMD_GET_DISPLAY_INFO);
        self.run(HDR, DISPLAY_INFO_LEN, RESP_OK_DISPLAY_INFO)?;
        if choose {
            self.scanout = (0..self.scanouts)
                .find(|i| self.display_one(*i).is_some())
                .unwrap_or(0);
        }
        self.preferred = self.display_one(self.scanout).unwrap_or(FALLBACK_MODE);
        Ok(())
    }

    /// Reads the EDID of our scanout (kept only if it looks like one).
    pub(super) fn read_edid(&mut self) -> Answer<()> {
        self.edid.len = 0;
        if self.features & F_EDID == 0 {
            return Ok(());
        }
        self.begin(CMD_GET_EDID);
        self.put(HDR, self.scanout);
        self.run(HDR + 8, EDID_RESP_LEN, RESP_OK_EDID)?;
        let size = (self.get(HDR) as usize).min(EDID_MAX);
        if size < EDID_BLOCK || size % EDID_BLOCK != 0 {
            return Ok(());
        }
        // SAFETY: `size` <= EDID_MAX bytes behind header and size word, inside the response page.
        unsafe {
            core::ptr::copy_nonoverlapping(
                (self.response + HDR as u64 + 8) as *const u8,
                self.edid.bytes.as_mut_ptr(),
                size,
            )
        };
        if self.edid.bytes[..8] == [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0] {
            // the base block names its extension blocks; the device pads to its buffer size
            self.edid.len = size.min((1 + usize::from(self.edid.bytes[126])) * EDID_BLOCK);
        }
        Ok(())
    }

    pub(super) fn create(&mut self, id: u32, mode: (u32, u32)) -> Answer<()> {
        self.begin(CMD_RESOURCE_CREATE_2D);
        self.put(HDR, id);
        self.put(HDR + 4, FORMAT_B8G8R8X8);
        self.put(HDR + 8, mode.0);
        self.put(HDR + 12, mode.1);
        self.run_plain(HDR + 16)
    }

    /// Gives resource `id` the first `bytes` of the picture memory as its backing (one entry).
    pub(super) fn attach(&mut self, id: u32, bytes: u32) -> Answer<()> {
        self.begin(CMD_RESOURCE_ATTACH_BACKING);
        self.put(HDR, id);
        self.put(HDR + 4, 1);
        self.put64(HDR + 8, self.backing.base);
        self.put(HDR + 16, bytes);
        self.run_plain(HDR + 24)
    }

    /// Shows resource `id` on our scanout (`id` 0 turns the scanout off).
    pub(super) fn show(&mut self, id: u32, mode: (u32, u32)) -> Answer<()> {
        self.begin(CMD_SET_SCANOUT);
        self.put_rect(HDR, 0, 0, mode.0, mode.1);
        self.put(HDR + 16, self.scanout);
        self.put(HDR + 20, id);
        self.run_plain(HDR + 24)
    }

    pub(super) fn unref(&mut self, id: u32) -> Answer<()> {
        self.begin(CMD_RESOURCE_UNREF);
        self.put(HDR, id);
        self.run_plain(HDR + 8)
    }

    /// Copies `rows` full lines from line `y` on to the host and shows them.
    pub(super) fn present(&mut self, y: u32, rows: u32) -> Answer<()> {
        let (width, id) = (self.mode.0, self.resource);
        self.begin(CMD_TRANSFER_TO_HOST_2D);
        self.put_rect(HDR, 0, y, width, rows);
        self.put64(HDR + 16, u64::from(y) * u64::from(width) * 4);
        self.put(HDR + 24, id);
        self.run_plain(HDR + 32)?;
        self.begin(CMD_RESOURCE_FLUSH);
        self.put_rect(HDR, 0, y, width, rows);
        self.put(HDR + 16, id);
        self.run_plain(HDR + 24)
    }
}
