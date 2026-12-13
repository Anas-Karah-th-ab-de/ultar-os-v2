//! The loader's lines about the TPM anchor of the rollback floor ([`crate::anchor`]), the rescue
//! floor ([`crate::rescue`]) and a full TPM event log ([`crate::measure`]): Arabic first, then
//! English and German, as in [`crate::msg`].

/// Which line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// No TPM 2.0: the floor is only in the UEFI variable (no value).
    NoTpm,
    /// A TPM command failed; the value names the step.
    TpmError,
    /// The variable was written from the TPM's floor (value).
    Restored,
    /// The TPM indices were created or repaired with this floor (value).
    Anchored,
    /// TPM indices damaged and the variable missing (no value).
    Damaged,
    /// The TPM counter has not yet reached the floor (value); the next start goes on.
    Behind,
    /// The rescue floor was raised (value).
    RescueRaised,
    /// PCR 9 was extended but the TPM event log is full (value: the event's name); the start goes
    /// on. A failed measurement is a refusal (`crate::msg::Why::Measurement`), not this line.
    MeasureLogFull,
}

impl Line {
    fn phrases(self) -> [&'static str; 3] {
        match self {
            Line::NoTpm => [
                ": لا توجد شريحة TPM – الحد الأدنى للنسخة محفوظ في متغير UEFI فقط",
                ": no TPM - the rollback floor is only in the UEFI variable",
                ": kein TPM - Untergrenze nur in der UEFI-Variable",
            ],
            Line::TpmError => [
                ": تعذّر استخدام مرساة TPM للحد الأدنى، يُعتمد متغير UEFI: ",
                ": TPM anchor of the rollback floor not usable, the UEFI variable decides: ",
                ": TPM-Anker der Untergrenze nicht nutzbar, es gilt die UEFI-Variable: ",
            ],
            Line::Restored => [
                ": استُعيد الحد الأدنى للنسخة من TPM: ",
                ": rollback floor restored from the TPM: ",
                ": Untergrenze aus dem TPM wiederhergestellt: ",
            ],
            Line::Anchored => [
                ": ثُبّت الحد الأدنى للنسخة في TPM: ",
                ": rollback floor anchored in the TPM: ",
                ": Untergrenze im TPM verankert: ",
            ],
            Line::Damaged => [
                ": مرساة TPM للحد الأدنى تالفة ومتغير UEFI مفقود – لن تبدأ أي نواة",
                ": TPM anchor of the rollback floor damaged and the UEFI variable missing - no kernel starts",
                ": TPM-Anker der Untergrenze beschaedigt und UEFI-Variable fehlt - kein Kern startet",
            ],
            Line::Behind => [
                ": عدّاد TPM للحد الأدنى لم يكتمل بعد، يُستكمل في الإقلاع التالي: ",
                ": TPM counter of the rollback floor behind, the next start goes on: ",
                ": TPM-Zaehler der Untergrenze noch zurueck, weiter beim naechsten Start: ",
            ],
            Line::RescueRaised => [
                ": رُفع الحد الأدنى لنسخة الإنقاذ إلى ",
                ": rescue floor raised to ",
                ": Untergrenze fuer RESCUE.EFI jetzt ",
            ],
            Line::MeasureLogFull => [
                ": سجل أحداث TPM ممتلئ، قيس PCR 9 ويستمر الإقلاع: ",
                ": TPM event log full, PCR 9 extended, the start goes on: ",
                ": TPM-Ereignisprotokoll voll, PCR 9 erweitert, der Start geht weiter: ",
            ],
        }
    }
}

/// The line `line` with `value` (empty for lines without one) in `out`.
pub fn line<'a>(line: Line, value: &str, out: &'a mut [u8; 512]) -> &'a str {
    let [ar, en, de] = line.phrases();
    let parts: [&str; 13] = [
        "\r\n",
        ultar_brand::PRODUCT,
        ar,
        value,
        "\r\n",
        ultar_brand::PRODUCT,
        en,
        value,
        "\r\n",
        ultar_brand::PRODUCT,
        de,
        value,
        "\r\n",
    ];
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
    fn every_line_has_three_languages_and_fits() {
        for (l, v) in [
            (Line::NoTpm, ""),
            (Line::TpmError, "nv-define 0x00000985"),
            (Line::Restored, "18446744073709551615"),
            (Line::Anchored, "7"),
            (Line::Damaged, ""),
            (Line::Behind, "18446744073709551615"),
            (Line::RescueRaised, "7"),
            (Line::MeasureLogFull, "ultar:options"),
        ] {
            let mut buf = [0u8; 512];
            let text = line(l, v, &mut buf);
            let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
            assert_eq!(lines.len(), 3, "{l:?}");
            for x in &lines {
                assert!(x.starts_with(ultar_brand::PRODUCT), "{x}");
                assert!(x.ends_with(v), "{x}");
            }
            assert!(text.ends_with("\r\n"), "{l:?}: cut");
        }
        let mut buf = [0u8; 512];
        assert!(line(Line::NoTpm, "", &mut buf)
            .contains("no TPM - the rollback floor is only in the UEFI variable"));
        let mut buf = [0u8; 512];
        assert!(
            line(Line::Restored, "7", &mut buf).contains("rollback floor restored from the TPM: 7")
        );
    }
}
