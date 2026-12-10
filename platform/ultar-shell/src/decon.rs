//! DECON-Anzeigeweg für Samsung-Exynos-Geräte (z. B. Galaxy A30).
//!
//! Der klassische fbdev-Weg (`write` + `FBIOPAN_DISPLAY`) schiebt auf diesen Geräten kein Bild aufs
//! Panel – Android nutzt stattdessen DECONs eigenen Befehl `S3CFB_WIN_CONFIG` mit einem ION-Puffer
//! (dmabuf), den die Anzeige-Hardware per IOMMU liest. Genau das macht dieses Modul:
//!   1. ION-Puffer anlegen (`/dev/ion`, System-Heap), als dmabuf teilen und in den Speicher abbilden.
//!   2. In den Puffer zeichnen.
//!   3. Puffer per `S3CFB_WIN_CONFIG` als Vollbild-Fenster anzeigen (Standardfenster 3, Kanal IDMA_G0).
//!
//! Die Kernelaufrufe und Strukturen (bytegenau wie im A30-Kernel, CONFIG_DPU_20=y,
//! CONFIG_SUPPORT_MASK_LAYER=y) liegen in `ultar_hal_gfx::decon`; hier bleibt der Doppelpuffer.

use std::fs::{File, OpenOptions};
use ultar_hal_gfx::decon::{self, IonBuffer};

/// Ein geöffneter DECON-Ausgang mit eigenem ION-Bildpuffer.
pub struct Decon {
    fb: File,
    _ion: File,
    /// zwei Puffer: in einen wird gezeichnet, der andere wird gerade angezeigt
    /// (gelang der zweite nicht, bleibt es beim Einzelpuffer)
    bufs: [Option<IonBuffer>; 2],
    back: usize,
    pub w: u32,
    pub h: u32,
    line: usize, // Bytes pro Zeile im Puffer
}

impl Decon {
    /// DECON öffnen: Framebuffer-Gerät (für den Befehl) + ION-Puffer in Bildschirmgröße.
    pub fn open(fb_path: &str) -> Result<Self, String> {
        let fb = OpenOptions::new()
            .read(true)
            .write(true)
            .open(fb_path)
            .map_err(|e| format!("{fb_path}: {e}"))?;
        // Größe aus dem fbdev-Var-Screeninfo lesen (FBIOGET_VSCREENINFO)
        let var = ultar_hal_gfx::fbdev::get_var(&fb)
            .map_err(|_| "FBIOGET_VSCREENINFO fehlgeschlagen".to_string())?;
        let (w, h) = (var[0], var[1]);
        if w == 0 || h == 0 {
            return Err("Bildschirmgröße 0".into());
        }
        let line = (w * 4) as usize;
        let size = line * h as usize;

        let ion = OpenOptions::new()
            .read(true)
            .write(true)
            .open(decon::ION_PATH)
            .map_err(|e| format!("{}: {e}", decon::ION_PATH))?;
        let b0 = IonBuffer::alloc(&ion, size)
            .map_err(|e| format!("ION-Puffer fehlgeschlagen ({e:?})"))?;
        // zweiter Puffer optional: ohne ihn bleibt es beim Einzelpuffer
        let b1 = IonBuffer::alloc(&ion, size).ok();
        Ok(Self {
            fb,
            _ion: ion,
            bufs: [Some(b0), b1],
            back: 0,
            w,
            h,
            line,
        })
    }

    /// Zugriff auf den Bildpuffer als Bytes (Pixel 0x00RRGGBB, Little-Endian).
    pub fn buffer(&mut self) -> &mut [u8] {
        let i = if self.bufs[self.back].is_some() {
            self.back
        } else {
            0
        };
        match &mut self.bufs[i] {
            Some(b) => b.bytes_mut(),
            None => &mut [],
        }
    }

    pub fn line_bytes(&self) -> usize {
        self.line
    }

    /// Den aktuellen Pufferinhalt anzeigen (ein Vollbild-Fenster über S3CFB_WIN_CONFIG) und danach in den
    /// anderen Puffer zeichnen (Doppelpuffer: kein Reißen, Zeichnen läuft nicht in das angezeigte Bild).
    pub fn flip(&mut self) {
        if let Some(b) = &self.bufs[self.back] {
            // Der Kernel legt je Bild Sync-Dateien an; die HAL schließt sie (sonst läuft die
            // Dateitabelle voll). Ein Fehler zeigt nur dieses Bild nicht.
            let _ = decon::show(&self.fb, b, self.w, self.h);
        }
        if self.bufs[1].is_some() {
            self.back ^= 1;
        }
    }
}
