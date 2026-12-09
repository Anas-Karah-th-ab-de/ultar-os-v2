//! Codec-Seite der Audio-Aktivierung für das Samsung A30.
//!
//! WICHTIG – Topologie (aus dem Kernel verifiziert, /home/claude/a30k):
//!   * **Lautsprecher** = eigener Class-D-Verstärker **SMA1301** (Silicon Mitus) am ABOX-UAIF3.
//!     Er wird NICHT über den COD3035 angesteuert, sondern bekommt sein I2S direkt von ABOX.
//!     Schlüssel-Control: **"Power Up(1:Up_0:Down)"** – löst `sma1301_startup()` aus (Amp an).
//!     Dieses Control fehlte in den bisherigen Versuchen → darum kam kein Ton.
//!   * **Kopfhörer/Ohrhörer + Mikrofon** = Codec **COD3035** (DAC→HPDRV/EPDRV, ADC←MIC_PGA).
//!
//! Dieses Modul setzt die ALSA-Mixer-Controls in der richtigen Reihenfolge über
//! /dev/snd/controlC0 (SNDRV_CTL_ELEM ioctls, wie tools/audctl.c). Die DAPM-Stromsequenzen
//! (VMID/Bias/DAC/ADC/MICBIAS) laufen dann automatisch, SOBALD ein aktiver Stream + Takt
//! anliegt – das liefert Subpaket Audio-1 (ABOX/DPCM). Ohne aktiven Stream bleiben die
//! Codec-DAPM-Widgets aus (das ist kein Fehler dieses Moduls).

use std::fs::{File, OpenOptions};
use ultar_hal_linux::sound::ioctl as ctl;

// Kanonisches Codec-Trait aus codec.rs (zusammengeführt).
pub use crate::codec::Codec;

/// Standard-Codec des A30 (COD3035 + SMA1301-Lautsprecher).
pub struct Cod3035Codec {
    ctl: &'static str,
}

impl Default for Cod3035Codec {
    fn default() -> Self {
        Cod3035Codec {
            ctl: "/dev/snd/controlC0",
        }
    }
}

impl Cod3035Codec {
    pub fn new() -> Self {
        Self::default()
    }

    fn open(&self) -> Option<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.ctl)
            .ok()
    }

    /// Ein int/bool-Control per Name (Teilstring exakt gleich) auf `val` setzen.
    /// Liefert true bei Erfolg. Robust: fehlende Controls werden still übersprungen.
    pub fn set(&self, name: &str, val: i64) -> bool {
        let Some(f) = self.open() else { return false };
        // SNDRV_CTL-ioctls über die HAL (ultar_hal_linux::sound::ioctl)
        let mut ids = vec![0u8; 64 * 1024];
        let Ok(used) = ctl::elem_list(&f, &mut ids) else {
            return false;
        };
        let used = (used as usize).min(1024);
        for i in 0..used {
            let id = &ids[i * 64..i * 64 + 64];
            let nm = cstr(&id[16..60]);
            if nm != name {
                continue;
            }
            // INFO für Typ/Count
            let mut info = [0u8; 272];
            info[..64].copy_from_slice(id);
            if ctl::elem_info(&f, &mut info).is_err() {
                return false;
            }
            let ty = u32r(&info, 64);
            let count = (u32r(&info, 72) as usize).min(8);
            if ty != 1 && ty != 2 && ty != 3 {
                return false; // nur bool/int/enum
            }
            let mut v = [0u8; ctl::VALUE_SIZE];
            v[..64].copy_from_slice(id);
            fill_value(&mut v, ty, count.max(1), val);
            return ctl::elem_write(&f, &mut v).is_ok();
        }
        false
    }
}

impl Codec for Cod3035Codec {
    fn enable_speaker(&self) {
        // SMA1301-Class-D-Amp (UAIF3). Reihenfolge laut sma1301.c:
        // 1) nicht zwangs-abgeschaltet  2) Lautstärke  3) entstummen  4) Power Up -> startup()
        self.set("Force AMP Power Down", 0);
        self.set("Speaker Volume", 0x38); // ~mittel (Bereich 0..167)
        self.set("Speaker Mute Switch(1:muted_0:un)", 0);
        // Das entscheidende Control – startet sma1301_startup() (fehlte bisher!):
        self.set("Power Up(1:Up_0:Down)", 1);
        // Codec-Seite (für den Fall, dass der Pfad auch über COD3035-HP läuft, dev-speaker):
        self.set("DAC Soft Mute", 0);
        self.set("HP HP On", 1);
    }

    fn enable_mic(&self) {
        // COD3035 Aufnahmepfad: MIC1 -> MIC1_PGA -> ADCL/ADCR Mixer -> ADC.
        // DAPM schaltet MIC_PGA/VMID/MICBIAS automatisch, sobald der Capture-Stream läuft.
        self.set("MIC1 MIC1 On", 1);
        self.set("MIC1 On", 1); // je nach Control-Benennung
        self.set("ADCL Mixer MIC1L Switch", 1);
        self.set("ADCR Mixer MIC1R Switch", 1);
    }

    fn set_speaker_volume(&self, v: f32) {
        let x = (v.clamp(0.0, 1.0) * 167.0).round() as i64;
        self.set("Speaker Volume", x);
    }
}

/// Ab Offset 72 liegen value.integer.value[] (je 8 Byte) bzw. value.enumerated.item[] (je 4 Byte).
/// (Vorher wurden auch Auswahl-Werte mit 8 Byte geschrieben: ab dem zweiten Kanal falsch.)
fn fill_value(v: &mut [u8; ctl::VALUE_SIZE], ty: u32, count: usize, val: i64) {
    for c in 0..count.min(8) {
        if ty == 3 {
            u32w(v, 72 + c * 4, val as u32);
        } else {
            i64w(v, 72 + c * 8, val);
        }
    }
}

// ---------- kleine Byte-Helfer ----------
fn u32r(b: &[u8], o: usize) -> u32 {
    u32::from_ne_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u32w(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_ne_bytes());
}
fn i64w(b: &mut [u8], o: usize, v: i64) {
    b[o..o + 8].copy_from_slice(&v.to_ne_bytes());
}
fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_have_the_layout_of_their_type() {
        assert_eq!(ctl::VALUE_SIZE, 1224);
        // Ganzzahl: je Kanal 8 Byte ab 72
        let mut v = [0u8; ctl::VALUE_SIZE];
        fill_value(&mut v, 2, 2, -3);
        assert_eq!(&v[72..80], &(-3i64).to_ne_bytes());
        assert_eq!(&v[80..88], &(-3i64).to_ne_bytes());
        // Auswahl: je Kanal 4 Byte ab 72
        let mut e = [0u8; ctl::VALUE_SIZE];
        fill_value(&mut e, 3, 2, 5);
        assert_eq!(u32r(&e, 72), 5);
        assert_eq!(u32r(&e, 76), 5);
        assert_eq!(u32r(&e, 80), 0);
    }
    #[test]
    fn volume_scale() {
        // reiner Rechencheck, kein Gerät
        let x = (0.5f32 * 167.0).round() as i64;
        assert_eq!(x, 84);
    }
}
