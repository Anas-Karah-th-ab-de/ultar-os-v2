//! The loader's messages (firmware console, Arabic first). The firmware console may not draw
//! Arabic letters; the English and German lines carry the same text.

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

/// The line for an image that is not started: `what` (`kernel-a`, `kernel-b`, `RESCUE.EFI`) and the
/// reason (`ultar_verity::kernsig::KernSigError::text`), written into `out`. ASCII `what` and
/// `reason` keep the text readable on a console without Arabic letters.
pub fn refused<'a>(what: &str, reason: &str, out: &'a mut [u8; 512]) -> &'a str {
    let parts: [&str; 13] = [
        "\r\n",
        ultar_brand::PRODUCT,
        ": لم يُشغَّل ",
        what,
        " – التوقيع غير صالح (",
        reason,
        ")\r\n",
        ultar_brand::PRODUCT,
        ": ",
        what,
        " not started - signature not valid (",
        reason,
        ")\r\n",
    ];
    let tail: [&str; 6] = [
        ultar_brand::PRODUCT,
        ": ",
        what,
        " nicht gestartet - Signatur ungueltig (",
        reason,
        ")\r\n",
    ];
    let mut n = 0;
    for p in parts.iter().chain(tail.iter()) {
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
    fn every_line_starts_with_the_product_name_of_the_brand_source() {
        let mut buf = [0u8; 512];
        let line = refused("kernel-a", "image-changed", &mut buf);
        assert!(line.contains("kernel-a not started - signature not valid (image-changed)"));
        let mut buf2 = [0u8; 512];
        for message in [
            NO_SLOT,
            NO_LAYOUT,
            RESCUE,
            LAB,
            refused("RESCUE.EFI", "unsigned", &mut buf2),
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
