//! What the helper's model card calls a pack, on the desktop and on the phone (boards
//! HelperModelSheet and CompactHelperModel): its size class in words ("Standard"). Where two
//! packs of the card are of one class, or the class has no word, its own name stands there.

use ultar_bus::messages::model::Pack;
use ultar_i18n::Lang;
use ultar_ui::text::plain_name;
use ultar_ui::widgets::Label;

/// The size classes with a word in the catalogs (`<words>.<class>`).
const CLASSES: [&str; 4] = ["klein", "standard", "gross", "extra"];
/// Longest name of its own that is shown, in characters.
const MOST: usize = 48;

/// Where the words come from: the packs of the card, the prefix of the size classes in the
/// shell's catalog (`desk.helper.model.tier`) and the language of the person.
#[derive(Debug, Clone, Copy)]
pub struct Words<'a> {
    /// All packs the service lists.
    pub packs: &'a [Pack],
    /// The prefix.
    pub prefix: &'a str,
    /// The language.
    pub lang: Lang,
}

/// The text `key` with `args` and, as its argument `name`, what `pack` is called.
pub fn label(key: &str, args: &[(&str, &str)], pack: &Pack, words: Words<'_>) -> Label {
    let class = pack.tier.as_str();
    let others = words.packs.iter().filter(|p| p.id != pack.id);
    if CLASSES.contains(&class) && !others.clone().any(|p| p.tier == class) {
        let word = format!("{}.{class}", words.prefix);
        return Label::key_with(key, args).word("name", &word);
    }
    let own = cut(&plain_name(pack.name_in(words.lang.code())));
    let mut args = args.to_vec();
    args.push(("name", &own));
    Label::key_with(key, &args)
}

/// `name` as far as it is shown; a longer one ends with "…".
fn cut(name: &str) -> String {
    let shown: String = name.chars().take(MOST).collect();
    if shown.len() == name.len() {
        return shown;
    }
    format!("{}…", shown.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Translator;

    fn pack(id: &str, tier: &str, name: &str) -> Pack {
        Pack {
            id: id.into(),
            tier: tier.into(),
            names: [("de".to_owned(), name.to_owned())].into(),
            ..Pack::default()
        }
    }

    fn said(p: &Pack, packs: &[Pack]) -> String {
        let mut tr = Translator::empty(Lang::De);
        let source = "add = { $name } installieren\ntier.standard = Standard\n";
        tr.add_source(Lang::De, source).unwrap();
        let words = Words {
            packs,
            prefix: "tier",
            lang: Lang::De,
        };
        let text = label("add", &[], p, words).resolve(&tr).into_owned();
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn a_pack_goes_by_its_size_class_and_two_of_one_class_by_their_names() {
        let long = "Lokaler Helfer: Ministral 3 3B mit Spracherkennung";
        let ours = pack("a", "standard", long);
        let other = pack("b", "standard", "Lokaler Helfer: Qwen3 4B");
        let alone = std::slice::from_ref(&ours);
        assert_eq!(said(&ours, alone), "Standard installieren");
        let both = [ours.clone(), other.clone()];
        let cut = "Lokaler Helfer: Ministral 3 3B mit Spracherkennu… installieren";
        assert_eq!(said(&ours, &both), cut);
        assert_eq!(said(&other, &both), "Lokaler Helfer: Qwen3 4B installieren");
        let new = pack("c", "riesig", "Riese");
        assert_eq!(said(&new, std::slice::from_ref(&new)), "Riese installieren");
    }
}
