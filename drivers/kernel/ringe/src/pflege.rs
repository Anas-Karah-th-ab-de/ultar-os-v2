//! Die wenigen Befehle, mit denen ein Laufwerk über sich Auskunft gibt und sich selbst löscht (OFFEN-PLAN 9.9a,
//! 9.9c): NVMe-Verwaltungsbefehle (NVM Express Base 2.0, NVM Command Set 1.0) und die ATA-Register dazu (ACS-4).
//! Reine Bitfelder, damit sie auf dem Entwicklungsrechner geprüft sind, bevor eine Platte sie bekommt. Den
//! Puffer (`PRP1`) und die Befehlskennung trägt der Treiber ein.

/// Wie ein NVMe-Laufwerk sich löscht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NvmeArt {
    /// Format NVM: alle Benutzerdaten löschen.
    FormatDaten,
    /// Format NVM: den Schlüssel des Laufwerks vernichten.
    FormatSchluessel,
    /// Sanitize: alle Blöcke löschen, auch die in Reserve.
    BloeckeLoeschen,
    /// Sanitize: den Schlüssel des Laufwerks vernichten.
    SchluesselVernichten,
}

/// Identify (Opcode 06h): `cns` 1 = Controller, 0 = Namensraum `nsid`; Antwort 4096 Byte.
pub fn nvme_identify(cns: u8, nsid: u32) -> [u32; 16] {
    let mut c = [0; 16];
    c[0] = 0x06;
    c[1] = nsid;
    c[10] = u32::from(cns);
    c
}

/// Get Log Page (02h) für den ganzen Controller: Seite `lid`, `bytes` (Vielfaches von 4).
pub fn nvme_protokoll(lid: u8, bytes: u32) -> [u32; 16] {
    let mut c = [0; 16];
    c[0] = 0x02;
    c[1] = u32::MAX;
    c[10] = u32::from(lid) | (bytes / 4 - 1) << 16;
    c
}

/// Das Laufwerk löscht sich: Format NVM (80h) des Namensraums `nsid` im Format `flbas`, das er hat, oder
/// Sanitize (84h). Ein unterbrochenes Sanitize setzt das Laufwerk beim nächsten Einschalten selbst fort.
pub fn nvme_loeschen(art: NvmeArt, nsid: u32, flbas: u8) -> [u32; 16] {
    let mut c = [0; 16];
    match art {
        NvmeArt::FormatDaten | NvmeArt::FormatSchluessel => {
            let ses = if art == NvmeArt::FormatDaten { 1 } else { 2 };
            c[0] = 0x80;
            c[1] = nsid;
            // LBAF 3:0, Metadaten am Blockende (FLBAS Bit 4), SES 11:9, LBAF 5:4 in 13:12
            c[10] = u32::from(flbas & 0x1f) | ses << 9 | u32::from(flbas >> 5 & 3) << 12;
        }
        NvmeArt::BloeckeLoeschen => {
            c[0] = 0x84;
            c[10] = 2;
        }
        NvmeArt::SchluesselVernichten => {
            c[0] = 0x84;
            c[10] = 4;
        }
    }
    c
}

/// ATA: Befehl im niederen, Merkmal (Features) im höheren Byte.
pub const ATA_SMART_DATEN: u16 = 0xd0b0;
/// SMART RETURN STATUS: die Antwort steht in den Registern LBA-Mitte und LBA-Hoch.
pub const ATA_SMART_URTEIL: u16 = 0xdab0;
/// SMART-Befehle gelten nur mit diesen Werten in LBA-Mitte (4Fh) und LBA-Hoch (C2h).
pub const ATA_SMART_LBA: u64 = 0xc2_4f00;
/// SECURITY SET PASSWORD (512 Byte zum Laufwerk).
pub const ATA_KENNWORT_SETZEN: u16 = 0xf1;
/// SECURITY ERASE PREPARE: muss unmittelbar vor dem Löschen kommen.
pub const ATA_LOESCHEN_VORBEREITEN: u16 = 0xf3;
/// SECURITY ERASE UNIT (512 Byte zum Laufwerk); dauert Minuten bis Stunden.
pub const ATA_LOESCHEN: u16 = 0xf4;
/// SECURITY DISABLE PASSWORD (512 Byte zum Laufwerk).
pub const ATA_KENNWORT_AUFHEBEN: u16 = 0xf6;

/// Das Kennwort, das ein Laufwerk nur für die Zeit des Löschens bekommt. Fest und bekannt: bleibt der Strom
/// dabei weg, ist das Laufwerk gesperrt und wird mit genau diesem Wort noch einmal gelöscht.
const LOESCHWORT: &[u8; 16] = b"ultar-loeschwort";

/// Der Block der Kennwortbefehle (ACS-4 7.47): Benutzerkennwort, Stufe „hoch“; `gruendlich`: das erweiterte
/// Löschen (nur bei [`ATA_LOESCHEN`]).
pub fn ata_kennwort(gruendlich: bool) -> [u8; 512] {
    let mut b = [0; 512];
    b[0] = if gruendlich { 2 } else { 0 };
    b[2..18].copy_from_slice(LOESCHWORT);
    b
}

/// Ob die Register nach [`ATA_SMART_URTEIL`] sagen, dass ein Grenzwert überschritten ist: 4Fh/C2h gut,
/// F4h/2Ch schlecht; alles andere ist keine Antwort.
pub fn ata_urteil(mitte: u8, hoch: u8) -> Option<bool> {
    match (mitte, hoch) {
        (0x4f, 0xc2) => Some(false),
        (0xf4, 0x2c) => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvme_befehle_stehen_wie_in_der_norm() {
        let c = nvme_identify(1, 0);
        assert_eq!((c[0], c[1], c[10]), (0x06, 0, 1));
        // SMART/Health: Seite 02h, 512 Byte = 128 Doppelwörter, NUMDL zählt ab null
        let c = nvme_protokoll(2, 512);
        assert_eq!((c[0], c[1], c[10]), (0x02, 0xffff_ffff, 0x007f_0002));
        // Format NVM: SES in Bit 11:9, das Format des Namensraums bleibt
        let c = nvme_loeschen(NvmeArt::FormatDaten, 1, 0);
        assert_eq!((c[0], c[1], c[10]), (0x80, 1, 0x200));
        let c = nvme_loeschen(NvmeArt::FormatSchluessel, 1, 0x31);
        assert_eq!((c[0], c[10]), (0x80, 0x1411));
        // Sanitize: SANACT in Bit 2:0, ohne „Unrestricted Exit“, kein Namensraum
        let c = nvme_loeschen(NvmeArt::BloeckeLoeschen, 1, 0);
        assert_eq!((c[0], c[1], c[10]), (0x84, 0, 2));
        assert_eq!(nvme_loeschen(NvmeArt::SchluesselVernichten, 1, 3)[10], 4);
        for art in [
            NvmeArt::FormatDaten,
            NvmeArt::FormatSchluessel,
            NvmeArt::BloeckeLoeschen,
            NvmeArt::SchluesselVernichten,
        ] {
            let c = nvme_loeschen(art, 1, 0);
            assert!(c[2..10].iter().chain(&c[11..]).all(|w| *w == 0), "{art:?}");
        }
    }

    #[test]
    fn der_ata_block_traegt_kennung_und_kennwort() {
        let normal = ata_kennwort(false);
        // Wort 0: Bit 0 Benutzerkennwort (0), Bit 1 erweitertes Löschen, Bit 8 Stufe (0 = hoch)
        assert_eq!((normal[0], normal[1]), (0, 0));
        assert_eq!(&normal[2..18], b"ultar-loeschwort");
        assert!(normal[18..].iter().all(|b| *b == 0));
        // das Kennwort hat 32 Byte (Wörter 1 bis 16)
        let gruendlich = ata_kennwort(true);
        assert_eq!((gruendlich[0], &gruendlich[1..]), (2, &normal[1..]));
        assert_eq!(ata_urteil(0x4f, 0xc2), Some(false));
        assert_eq!(ata_urteil(0xf4, 0x2c), Some(true));
        assert_eq!(ata_urteil(0, 0), None);
        assert_eq!(ATA_SMART_LBA.to_le_bytes()[1..3], [0x4f, 0xc2]);
    }
}
