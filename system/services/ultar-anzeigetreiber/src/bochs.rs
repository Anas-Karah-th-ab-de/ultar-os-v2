//! QEMU's standard VGA and the Bochs display (`1234:1111`): no DMA, the picture lives in BAR 0,
//! the mode in the VBE DISPI registers at BAR 2 + 0x500. The driver copies what changed from the
//! kernel's picture memory into BAR 0. A device without the register BAR (VirtualBox's `80ee:beef`
//! has only the ports 0x1CE/0x1CF, which the handle does not give out) is not driven.

use crate::Screen;
use std::io;
use ultar_hal_pci::{Device, DmaBuffer, Registers};

/// QEMU `-vga std` and `bochs-display`.
pub const BOCHS: (u16, u16) = (0x1234, 0x1111);
const ID: usize = 0;
const XRES: usize = 1;
const YRES: usize = 2;
const BPP: usize = 3;
const ENABLE: usize = 4;
const VIRT_W: usize = 6;
const VIRT_H: usize = 7;
const X_OFF: usize = 8;
const Y_OFF: usize = 9;
/// `ENABLE`: on, linear framebuffer.
const ON_LINEAR: u16 = 0x01 | 0x40;

pub struct Bochs {
    regs: Registers,
    vram: Registers,
    mode: (u32, u32),
    wish: (u32, u32),
}

impl Bochs {
    /// The device's registers and framebuffer; `None` without a mappable register BAR.
    pub fn open(dev: &Device) -> io::Result<Option<Bochs>> {
        let info = dev.info()?;
        let (fb, mmio) = (info.bars[0], info.bars[2]);
        if fb.io || !fb.mappable || fb.size == 0 || mmio.io || !mmio.mappable || mmio.size < 0x600 {
            return Ok(None);
        }
        // memory decode only: the device reads nothing by DMA
        let cmd = dev.config_read(0x04, 2)? as u16;
        dev.set_command((cmd | 1 << 1) & !(1 << 2))?;
        let regs = dev.map_bar(2, 0x500, 0x20)?;
        let id = regs.read16(ID * 2).unwrap_or(0);
        if !(0xb0c0..=0xb0cf).contains(&id) {
            return Err(io::Error::other(format!(
                "keine VBE-DISPI-Kennung ({id:#06x})"
            )));
        }
        let vram = dev.map_bar(0, 0, fb.size.min(usize::MAX as u64) as usize)?;
        let mut b = Bochs {
            regs,
            vram,
            mode: (0, 0),
            wish: ultar_anzeigetreiber::FALLBACK_MODE,
        };
        if b.rd(ENABLE) & 1 != 0 {
            let start = (u32::from(b.rd(XRES)), u32::from(b.rd(YRES)));
            if ultar_anzeigetreiber::fits(start, b.vram.len() as u64) {
                b.wish = start;
            }
        }
        Ok(Some(b))
    }

    fn wr(&self, reg: usize, v: u16) {
        self.regs.write16(reg * 2, v);
    }

    fn rd(&self, reg: usize) -> u16 {
        self.regs.read16(reg * 2).unwrap_or(0)
    }
}

impl Screen for Bochs {
    fn name(&self) -> String {
        format!(
            "bochs-vga, bildspeicher des geraets {} MB",
            self.vram.len() >> 20
        )
    }
    fn wish(&self) -> (u32, u32) {
        self.wish
    }
    fn edid(&self) -> &[u8] {
        &[]
    }
    fn limit(&self) -> u64 {
        self.vram.len() as u64
    }
    fn mode(&self) -> (u32, u32) {
        self.mode
    }
    fn set_mode(&mut self, _pic: &DmaBuffer<'_>, (w, h): (u32, u32)) -> io::Result<()> {
        if !ultar_anzeigetreiber::fits((w, h), self.limit()) {
            return Err(io::Error::other(format!(
                "{w}x{h} passt nicht in den bildspeicher des geraets"
            )));
        }
        self.wr(ENABLE, 0);
        for (reg, v) in [
            (XRES, w as u16),
            (YRES, h as u16),
            (BPP, 32),
            (VIRT_W, w as u16),
            (VIRT_H, h as u16),
            (X_OFF, 0),
            (Y_OFF, 0),
        ] {
            self.wr(reg, v);
        }
        self.wr(ENABLE, ON_LINEAR);
        if self.rd(XRES) != w as u16 || self.rd(YRES) != h as u16 {
            return Err(io::Error::other(format!("geraet lehnt {w}x{h} ab")));
        }
        self.mode = (w, h);
        Ok(())
    }
    fn present(&mut self, pic: &DmaBuffer<'_>, y: u32, rows: u32) -> io::Result<()> {
        let at = (u64::from(y) * u64::from(self.mode.0) * 4) as usize;
        let len = (u64::from(rows) * u64::from(self.mode.0) * 4) as usize;
        if pic.copy_to(&self.vram, at, len & !7) {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "zeilen {y}+{rows} liegen ausserhalb"
            )))
        }
    }
    fn changed(&mut self) -> io::Result<bool> {
        Ok(false)
    }
}
