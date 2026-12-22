//! Language packs that come or go while the shell runs (`launcher.locales`, OFFEN-PLAN 1.10).

/// The language to show after a language pack came or went: the packs are read again, and a
/// language whose pack is gone falls back to English (Arabic and English are built in).
pub fn lang_after_packs_changed(lang: ultar_i18n::Lang) -> ultar_i18n::Lang {
    ultar_i18n::registry::rescan();
    lang.or_fallback()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    /// A removed pack of the language in use: the shell falls back to English at once; a
    /// pack that is still there keeps its language (counter-check).
    #[test]
    fn a_removed_language_pack_falls_back_at_once() {
        let root = std::env::temp_dir().join(format!("ultar-desk-pack-{}", std::process::id()));
        let dir = root.join("ps");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("lang.toml"),
            "tag = \"ps\"\nname = \"پښتو\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"en\"\n",
        )
        .unwrap();
        let pashto = ultar_i18n::registry::register_dir(&dir).unwrap();
        assert_eq!(lang_after_packs_changed(pashto), pashto);
        assert_eq!(lang_after_packs_changed(Lang::Ar), Lang::Ar);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(lang_after_packs_changed(pashto), Lang::En);
    }
}
