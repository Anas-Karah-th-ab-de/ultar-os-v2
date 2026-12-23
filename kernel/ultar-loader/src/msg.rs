//! The loader's messages (firmware console, Arabic first). The firmware console may not have Arabic letters – it then
//! shows a box for each (device G1, AMI Aptio, 2026-12-23); [`drawable`] leaves such a line out, the English and
//! German lines carry the same text.

/// Gives `write` the lines of `text` the console can show: ASCII always, any other line only when `can` says that
/// the font has all its letters (`EFI_SIMPLE_TEXT_OUTPUT_PROTOCOL.TestString`). A text without any line it can show
/// is written as it is: a box in it is better than no message.
pub fn drawable(text: &str, can: &dyn Fn(&str) -> bool, write: &mut dyn FnMut(&str)) {
    let shows = |line: &str| line.is_ascii() || can(line);
    let none = !text.lines().any(|l| !l.is_empty() && shows(l));
    for line in text.split_inclusive('\n') {
        if none || shows(line) {
            write(line);
        }
    }
}

/// No slot can be started (both damaged, or the table is unreadable).
pub const NO_SLOT: &str = concat!(
    "\r\n",
    ultar_brand::product!(),
    ": لا يمكن بدء أي نسخة من النظام – صِل وسيط التثبيت.\r\n",
    ultar_brand::product!(),
    ": no system slot can be started - connect the installation medium.\r\n",
    ultar_brand::product!(),
    ": kein Systembereich startbar - bitte das Installationsmedium anschliessen.\r\n"
);
/// The start partition is not on a disk with the A/B layout.
pub const NO_LAYOUT: &str = concat!(
    "\r\n",
    ultar_brand::product!(),
    ": لم يُعثر على بيانات الإقلاع (ULTAR-BOOTCTL).\r\n",
    ultar_brand::product!(),
    ": boot control data (ULTAR-BOOTCTL) not found.\r\n",
    ultar_brand::product!(),
    ": Startdaten (ULTAR-BOOTCTL) nicht gefunden.\r\n"
);
/// The rescue program is started.
pub const RESCUE: &str = concat!(
    "\r\n",
    ultar_brand::product!(),
    ": بدء وضع الإنقاذ\r\n",
    ultar_brand::product!(),
    ": starting rescue mode\r\n",
    ultar_brand::product!(),
    ": Rettungsmodus startet\r\n"
);

/// A laboratory loader announces itself at every start (it trusts the open development key).
pub const LAB: &str = concat!(
    "\r\n",
    ultar_brand::product!(),
    ": محمِّل مختبر – يثق بمفتاح التطوير المفتوح، ليس للإصدار.\r\n",
    ultar_brand::product!(),
    ": LABORATORY LOADER - trusts the open development key, not for a release.\r\n",
    ultar_brand::product!(),
    ": LABOR-LADER - vertraut dem offenen Entwicklungsschluessel, nicht fuer ein Release.\r\n"
);

/// Why an image is not started: the middle of its line in Arabic, English and German.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Its start-image signature is not valid.
    Signature,
    /// Its version is below the rollback floor (OFFEN-PLAN P3.3).
    Older,
    /// The firmware refused to load it (Secure Boot: no valid Authenticode signature in `db`).
    Firmware,
    /// With a TPM, one of its measurements into PCR 9 failed (B-09, `crate::measure`).
    Measurement,
}

impl Why {
    fn phrases(self) -> [&'static str; 3] {
        match self {
            Why::Signature => [
                " – التوقيع غير صالح (",
                " not started - signature not valid (",
                " nicht gestartet - Signatur ungueltig (",
            ],
            Why::Older => [
                " – نسخة أقدم من آخر نسخة مؤكدة (",
                " not started - older than the confirmed release (",
                " nicht gestartet - aelter als die bestaetigte Fassung (",
            ],
            Why::Firmware => [
                " – رفضته البرمجيات الثابتة (",
                " not started - refused by the firmware (",
                " nicht gestartet - von der Firmware abgelehnt (",
            ],
            Why::Measurement => [
                " – تعذّر قياسه في TPM (",
                " not started - TPM measurement failed (",
                " nicht gestartet - TPM-Messung fehlgeschlagen (",
            ],
        }
    }
}

/// The line for an image that is not started: `what` (`kernel-a`, `kernel-b`, `RESCUE.EFI`) and the
/// reason (`ultar_verity::kernsig::KernSigError::text`), written into `out`. ASCII `what` and
/// `reason` keep the text readable on a console without Arabic letters.
pub fn refused<'a>(what: &str, reason: &str, out: &'a mut [u8; 512]) -> &'a str {
    not_started(what, Why::Signature, reason, out)
}

/// The line for an image that is not started for `why`, with `what` and `reason` as in [`refused`].
pub fn not_started<'a>(what: &str, why: Why, reason: &str, out: &'a mut [u8; 512]) -> &'a str {
    let [ar, en, de] = why.phrases();
    let parts: [&str; 19] = [
        "\r\n",
        ultar_brand::PRODUCT,
        ": لم يُشغَّل ",
        what,
        ar,
        reason,
        ")\r\n",
        ultar_brand::PRODUCT,
        ": ",
        what,
        en,
        reason,
        ")\r\n",
        ultar_brand::PRODUCT,
        ": ",
        what,
        de,
        reason,
        ")\r\n",
    ];
    join(&parts, out)
}

/// The loader raised the rollback floor (`version` in decimal) or could not store it.
pub fn floor_line<'a>(raised: bool, version: &str, out: &'a mut [u8; 512]) -> &'a str {
    let [ar, en, de] = if raised {
        [
            ": رُفع الحد الأدنى للنسخة إلى ",
            ": rollback floor raised to ",
            ": Untergrenze gegen aeltere Fassungen jetzt ",
        ]
    } else {
        [
            ": تعذّر حفظ الحد الأدنى للنسخة ",
            ": rollback floor could not be stored, still below ",
            ": Untergrenze nicht gespeichert, bleibt unter ",
        ]
    };
    let parts: [&str; 13] = [
        "\r\n",
        ultar_brand::PRODUCT,
        ar,
        version,
        "\r\n",
        ultar_brand::PRODUCT,
        en,
        version,
        "\r\n",
        ultar_brand::PRODUCT,
        de,
        version,
        "\r\n",
    ];
    join(&parts, out)
}

/// `parts` one after the other in `out` (as many whole parts as fit).
fn join<'a>(parts: &[&str], out: &'a mut [u8; 512]) -> &'a str {
    let mut n = 0;
    for p in parts {
        let b = p.as_bytes();
        let Some(dst) = out.get_mut(n..n + b.len()) else {
            break;
        };
        dst.copy_from_slice(b);
        n += b.len();
    }
    // whole strings were copied, so the bytes are UTF-8
    core::str::from_utf8(&out[..n]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_the_font_does_not_have_is_left_out() {
        let shown = |can: &dyn Fn(&str) -> bool| {
            let mut out = String::new();
            drawable(LAB, can, &mut |l| out.push_str(l));
            out
        };
        // a font with Arabic letters: everything, unchanged
        assert_eq!(shown(&|_| true), LAB);
        // without: the English and German lines whole, nothing the font cannot draw
        let plain = shown(&|_| false);
        assert!(plain.is_ascii());
        assert_eq!(plain.lines().filter(|l| !l.is_empty()).count(), 2);
        assert!(plain.contains(": LABORATORY LOADER") && plain.ends_with("Release.\r\n"));
        // one line for all languages (`msg/seal.rs`, `msg/anker.rs`): never left out
        for only in ["\r\nUltar – PIN: ", "Ultar: kein TPM – Schlüssel nicht versiegelt / no TPM – key not sealed\r\n"] {
            let mut out = String::new();
            drawable(only, &|_| false, &mut |l| out.push_str(l));
            assert_eq!(out, only);
        }
        // only lines with letters beyond ASCII are asked about
        drawable("PIN: ", &|_| panic!("asked"), &mut |l| assert_eq!(l, "PIN: "));
    }

    #[test]
    fn every_line_starts_with_the_product_name_of_the_brand_source() {
        let mut buf = [0u8; 512];
        let line = refused("kernel-a", "image-changed", &mut buf);
        assert!(line.contains("kernel-a not started - signature not valid (image-changed)"));
        let mut buf2 = [0u8; 512];
        let mut buf3 = [0u8; 512];
        let mut buf4 = [0u8; 512];
        let mut buf5 = [0u8; 512];
        let old = not_started("kernel-b", Why::Older, "older-than-floor", &mut buf3);
        assert!(old.contains(
            "kernel-b not started - older than the confirmed release (older-than-floor)"
        ));
        let fw = not_started("kernel-a", Why::Firmware, "security-violation", &mut buf4);
        assert!(fw.contains("kernel-a not started - refused by the firmware (security-violation)"));
        let raised = floor_line(true, "7", &mut buf5);
        let mut buf6 = [0u8; 512];
        let tpm = not_started(
            "RESCUE.EFI",
            Why::Measurement,
            "ultar:rescue:v7 0x8000000000000007",
            &mut buf6,
        );
        assert!(tpm.contains(
            "RESCUE.EFI not started - TPM measurement failed (ultar:rescue:v7 0x8000000000000007)"
        ));
        assert!(tpm.ends_with("0x8000000000000007)\r\n"), "cut: {tpm}");
        assert!(raised.contains("rollback floor raised to 7"));
        for message in [
            NO_SLOT,
            NO_LAYOUT,
            RESCUE,
            LAB,
            refused("RESCUE.EFI", "unsigned", &mut buf2),
            old,
            fw,
            raised,
            tpm,
        ] {
            let lines: Vec<&str> = message.lines().filter(|l| !l.is_empty()).collect();
            // Arabic first, then English and German
            assert_eq!(lines.len(), 3);
            for line in lines {
                let rest = line.strip_prefix(ultar_brand::PRODUCT);
                assert!(rest.is_some_and(|rest| rest.starts_with(": ")), "{line}");
            }
            assert!(message.starts_with("\r\n") && message.ends_with("\r\n"));
        }
    }
}
