//! Texte des Startbilds und des Bilds ohne Sitzung in den drei Systemsprachen (das Meldungsmodul von
//! `startseite.rs`, wie `msg.rs` des Kerns). Je Schlüssel eine Zeile `[Deutsch, Arabisch, Englisch]` –
//! dieselbe Reihenfolge wie die Sprachnummern in `sprache.rs` (`DE` = 0, `AR` = 1, `EN` = 2).

use super::Lang;

/// Texte, die der Systemsprache folgen (`s`): Startschritte, Bild ohne Sitzung.
const SYSTEM: &[(&str, [&str; 3])] = &[
    ("starte", [concat!(ultar_brand::product!(), " startet"), concat!("جارٍ تشغيل ", ultar_brand::product!()), concat!("Starting ", ultar_brand::product!())]),
    ("p_kern", ["Kern wird vorbereitet", "تهيئة النواة", "Preparing the kernel"]),
    ("p_hw", ["Geräte werden erkannt", "التعرف على الأجهزة", "Detecting devices"]),
    ("p_net", ["Netzwerk wird verbunden", "الاتصال بالشبكة", "Connecting to the network"]),
    ("p_disk", ["Laufwerke werden eingebunden", "تجهيز الأقراص", "Mounting drives"]),
    ("p_fertig", ["Bereit", "جاهز", "Ready"]),
    ("neustart", ["Neu starten", "إعادة التشغيل", "Restart"]),
    ("aus", ["Ausschalten", "إيقاف التشغيل", "Shut down"]),
    ("ende_titel", ["Die Sitzung läuft nicht", "الجلسة لا تعمل", "The session is not running"]),
    (
        "ende_hinweis",
        [
            "Bitte den Computer neu starten oder ausschalten.",
            "يرجى إعادة تشغيل الجهاز أو إيقاف تشغيله.",
            "Please restart or shut down the computer.",
        ],
    ),
];

/// Spalte einer Sprache in den Tabellen.
fn spalte(l: Lang) -> usize {
    match l {
        Lang::De => 0,
        Lang::Ar => 1,
        Lang::En => 2,
    }
}

/// Text zum Schlüssel in der Systemsprache; unbekannte Schlüssel ergeben "".
pub(super) fn s(k: &str) -> &'static str {
    if k == "unter" {
        return crate::sprache::marke("brand.boot.subline");
    }
    SYSTEM.iter().find(|(key, _)| *key == k).map_or("", |(_, texte)| texte[spalte(super::lang())])
}
