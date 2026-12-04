//! The base catalogs that ship inside the crate (`locales/ar.ftl`, `en.ftl`; every other language
//! – German too – comes as the part `ultar-i18n` of its language pack), together with the brand
//! texts of `ultar-brand` (`brand.*`): every program with a translator reads the product name, the
//! company and the brand texts from that one source.

use crate::catalog::Catalog;
use crate::error::ParseError;
use crate::lang::Lang;
use crate::packs::Part;
use alloc::string::String;

/// The crate's own part: base catalogs of every program.
pub const PART: Part = crate::part!("ultar-i18n", "locales");

/// The brand texts of `ultar-brand` (`brand.*`) as a part: Arabic and English built in, every
/// other language (German too) from the part `ultar-brand` of its language pack.
pub const BRAND_PART: Part = crate::part!("ultar-brand", "../ultar-brand/locales");

/// Source text of the embedded base catalog of a language (`None` for pack languages).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// Parses the embedded base catalog of a language with the brand texts; for a pack language
/// only the brand texts (the base texts come from its pack).
///
/// The embedded sources are verified by the crate's tests, so an error here means a broken build.
pub fn catalog(lang: Lang) -> Result<Catalog, ParseError> {
    let mut catalog = match source(lang) {
        Some(source) => Catalog::parse(source)?,
        None => Catalog::new(),
    };
    if let Some(brand) = brand_source(lang) {
        catalog.merge(Catalog::parse(brand)?);
    }
    catalog.merge(Catalog::parse(&brand_facts())?);
    Ok(catalog)
}

/// Source text of the built-in brand catalog of a language (Arabic, English); a pack
/// language's brand texts come from its pack ([`BRAND_PART`]).
pub fn brand_source(lang: Lang) -> Option<&'static str> {
    BRAND_PART.built_in(lang)
}

/// The language-independent brand facts (`brand.product`, `brand.vendor`, `brand.website`,
/// `brand.contact`) as catalog source. They are never written into a translation file.
pub fn brand_facts() -> String {
    let mut source = String::new();
    for fact in ultar_brand::FACTS {
        source.push_str(fact.key);
        source.push_str(" = ");
        source.push_str(fact.value);
        source.push('\n');
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalogs_parse_and_are_seeded() {
        for lang in Lang::BUILT_IN {
            let parsed = catalog(lang).unwrap();
            assert!(parsed.len() >= 150, "{lang}: {} keys", parsed.len());
            assert!(source(lang).unwrap().starts_with("# Ultar OS"));
        }
        assert_eq!(source(Lang::De), None);
        assert_eq!(
            brand_source(Lang::De),
            None,
            "German brand texts come from the pack"
        );
        assert_eq!(brand_source(Lang::Ar), Some(ultar_brand::text::AR));
        assert_eq!(brand_source(Lang::En), Some(ultar_brand::text::EN));
    }

    #[test]
    fn brand_texts_and_facts_are_served_in_every_language() {
        for lang in Lang::BUILT_IN {
            let parsed = catalog(lang).unwrap();
            let text = |key: &str| parsed.get(key).and_then(|m| m.as_static_text());
            for fact in ultar_brand::FACTS {
                assert_eq!(text(fact.key), Some(fact.value), "{lang}");
            }
            for key in ultar_brand::text::keys() {
                assert!(parsed.contains(key), "{lang}: {key}");
            }
            // the older names of the same facts must say the same
            assert_eq!(text("system.name"), Some(ultar_brand::PRODUCT));
            assert_eq!(text("system.vendor"), Some(ultar_brand::VENDOR));
        }
        let arabic = catalog(Lang::Ar).unwrap();
        let developer = arabic
            .get("brand.developer")
            .and_then(|m| m.as_static_text());
        assert_eq!(developer, Some(ultar_brand::DEVELOPER_AR));
    }

    #[test]
    fn brand_keys_do_not_collide_with_the_base_catalog() {
        for lang in Lang::BUILT_IN {
            let base = Catalog::parse(source(lang).unwrap()).unwrap();
            assert_eq!(base.keys_with_prefix("brand.").count(), 0, "{lang}");
        }
    }
}
