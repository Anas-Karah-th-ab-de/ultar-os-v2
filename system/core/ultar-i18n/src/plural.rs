//! CLDR plural rules for whole numbers.

use crate::lang::Lang;

/// A CLDR plural category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PluralCategory {
    /// Zero items (used by Arabic).
    Zero,
    /// Exactly one item.
    One,
    /// Exactly two items (Arabic dual).
    Two,
    /// A few items (Arabic: last two digits 03–10).
    Few,
    /// Many items (Arabic: last two digits 11–99).
    Many,
    /// Everything else; every language has this category.
    Other,
}

impl PluralCategory {
    /// All categories in CLDR order.
    pub const ALL: [PluralCategory; 6] = [
        PluralCategory::Zero,
        PluralCategory::One,
        PluralCategory::Two,
        PluralCategory::Few,
        PluralCategory::Many,
        PluralCategory::Other,
    ];

    /// The keyword used in catalogs (`zero`, `one`, `two`, `few`, `many`, `other`).
    pub const fn keyword(self) -> &'static str {
        match self {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        }
    }

    /// Parses a catalog keyword; `None` if it is not a plural category.
    pub fn from_keyword(keyword: &str) -> Option<PluralCategory> {
        PluralCategory::ALL
            .iter()
            .copied()
            .find(|category| category.keyword() == keyword)
    }
}

/// The number a condition looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// The absolute value `n`.
    N,
    /// `n % 10`.
    Mod10,
    /// `n % 100`.
    Mod100,
    /// `n % 1000000`.
    Mod1000000,
}

impl Operand {
    const fn of(self, n: u64) -> u64 {
        match self {
            Operand::N => n,
            Operand::Mod10 => n % 10,
            Operand::Mod100 => n % 100,
            Operand::Mod1000000 => n % 1_000_000,
        }
    }
}

/// One condition of a CLDR rule: `operand in min..=max` (or `not in` when `negate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cond {
    /// What is compared.
    pub operand: Operand,
    /// Smallest matching value.
    pub min: u64,
    /// Largest matching value.
    pub max: u64,
    /// `true` for `not in`.
    pub negate: bool,
}

/// A category with the conditions that must all hold. Several clauses of one category are
/// alternatives (`or`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clause {
    /// The category the clause selects.
    pub category: PluralCategory,
    /// Conditions joined by `and`.
    pub all: &'static [Cond],
}

/// A CLDR plural rule set for whole numbers, referenced by `plural = "<id>"` in `lang.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PluralRule {
    /// Identifier used in `lang.toml` (named after the CLDR example language).
    pub id: &'static str,
    /// Clauses in order; the first that matches wins, `other` if none does.
    pub clauses: &'static [Clause],
    /// The categories a message of this rule must offer, in CLDR order.
    pub categories: &'static [PluralCategory],
}

const fn is(operand: Operand, min: u64, max: u64) -> Cond {
    Cond {
        operand,
        min,
        max,
        negate: false,
    }
}

const fn not(operand: Operand, min: u64, max: u64) -> Cond {
    Cond {
        operand,
        min,
        max,
        negate: true,
    }
}

const fn clause(category: PluralCategory, all: &'static [Cond]) -> Clause {
    Clause { category, all }
}

use Operand::{Mod10, Mod100, Mod1000000, N};
use PluralCategory as C;

/// The rule table (CLDR 44, whole numbers). Add a rule here and name it in a `lang.toml`.
pub const RULES: [PluralRule; 7] = [
    PluralRule {
        id: "ar",
        clauses: &[
            clause(C::Zero, &[is(N, 0, 0)]),
            clause(C::One, &[is(N, 1, 1)]),
            clause(C::Two, &[is(N, 2, 2)]),
            clause(C::Few, &[is(Mod100, 3, 10)]),
            clause(C::Many, &[is(Mod100, 11, 99)]),
        ],
        categories: &PluralCategory::ALL,
    },
    // en, de, tr, ur, ku, it, nl, sv …: one = 1
    PluralRule {
        id: "en",
        clauses: &[clause(C::One, &[is(N, 1, 1)])],
        categories: &[C::One, C::Other],
    },
    // fa, hi, bn, am …: one = 0 or 1 (`i = 0 or n = 1`)
    PluralRule {
        id: "fa",
        clauses: &[clause(C::One, &[is(N, 0, 1)])],
        categories: &[C::One, C::Other],
    },
    // fr, pt: one = 0, 1; many = whole millions
    PluralRule {
        id: "fr",
        clauses: &[
            clause(C::One, &[is(N, 0, 1)]),
            clause(C::Many, &[is(Mod1000000, 0, 0), not(N, 0, 0)]),
        ],
        categories: &[C::One, C::Many, C::Other],
    },
    // ru, uk, be: one = …1 (not …11); few = …2–4 (not …12–14); many = the rest of whole numbers
    PluralRule {
        id: "ru",
        clauses: &[
            clause(C::One, &[is(Mod10, 1, 1), not(Mod100, 11, 11)]),
            clause(C::Few, &[is(Mod10, 2, 4), not(Mod100, 12, 14)]),
            clause(C::Many, &[is(N, 0, u64::MAX)]),
        ],
        categories: &[C::One, C::Few, C::Many, C::Other],
    },
    // he: one = 1, two = 2
    PluralRule {
        id: "he",
        clauses: &[
            clause(C::One, &[is(N, 1, 1)]),
            clause(C::Two, &[is(N, 2, 2)]),
        ],
        categories: &[C::One, C::Two, C::Other],
    },
    // zh, ja, ko, th …: no plural forms
    PluralRule {
        id: "none",
        clauses: &[],
        categories: &[C::Other],
    },
];

/// The default rule of a language tag after CLDR (used by `ultar-i18n new`).
pub const DEFAULT_FOR_TAG: [(&str, &str); 20] = [
    ("ar", "ar"),
    ("en", "en"),
    ("de", "en"),
    ("tr", "en"),
    ("ur", "en"),
    ("ku", "en"),
    ("ckb", "en"),
    ("it", "en"),
    ("nl", "en"),
    ("fa", "fa"),
    ("hi", "fa"),
    ("fr", "fr"),
    ("pt", "fr"),
    ("ru", "ru"),
    ("uk", "ru"),
    ("he", "he"),
    ("zh", "none"),
    ("ja", "none"),
    ("ko", "none"),
    ("es", "en"),
];

/// The rule with identifier `id`.
pub fn rule(id: &str) -> Option<&'static PluralRule> {
    RULES.iter().find(|rule| rule.id == id)
}

/// The CLDR rule for a language tag (`fa-IR` → `fa`), `en` for unknown languages.
pub fn rule_for_tag(tag: &str) -> &'static PluralRule {
    let primary = tag.split(['-', '_']).next().unwrap_or(tag);
    DEFAULT_FOR_TAG
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(primary))
        .and_then(|(_, id)| rule(id))
        .unwrap_or(&RULES[1])
}

impl Cond {
    const fn holds(&self, n: u64) -> bool {
        let value = self.operand.of(n);
        (value >= self.min && value <= self.max) != self.negate
    }
}

impl PluralRule {
    /// Plural category of a whole number. The sign is ignored.
    pub fn category(&self, number: i64) -> PluralCategory {
        let n = number.unsigned_abs();
        self.clauses
            .iter()
            .find(|clause| clause.all.iter().all(|cond| cond.holds(n)))
            .map_or(PluralCategory::Other, |clause| clause.category)
    }
}

/// Plural category of a whole number in the given language (rule from its `lang.toml`).
///
/// Arabic follows CLDR: 0 → zero, 1 → one, 2 → two, `n % 100` in 3..=10 → few,
/// `n % 100` in 11..=99 → many, otherwise other (100, 101, 102, 200 …).
pub fn category(lang: Lang, number: i64) -> PluralCategory {
    lang.info().plural.category(number)
}

/// The categories a language distinguishes, in CLDR order.
pub fn categories(lang: Lang) -> &'static [PluralCategory] {
    lang.info().plural.categories
}

#[cfg(test)]
mod tests {
    use super::*;
    use PluralCategory::*;

    #[test]
    fn arabic_rules_follow_cldr() {
        let cases = [
            (0, Zero),
            (1, One),
            (2, Two),
            (3, Few),
            (10, Few),
            (11, Many),
            (99, Many),
            (100, Other),
            (101, Other),
            (102, Other),
            (103, Few),
            (110, Few),
            (111, Many),
            (199, Many),
            (200, Other),
            (1000, Other),
            (1003, Few),
            (1_000_011, Many),
        ];
        for (n, expected) in cases {
            assert_eq!(category(Lang::Ar, n), expected, "n = {n}");
        }
    }

    #[test]
    fn english_and_german_rules() {
        for lang in [Lang::En, Lang::De] {
            assert_eq!(category(lang, 0), Other);
            assert_eq!(category(lang, 1), One);
            assert_eq!(category(lang, 2), Other);
            assert_eq!(category(lang, 101), Other);
        }
    }

    #[test]
    fn sign_is_ignored_and_extremes_do_not_overflow() {
        assert_eq!(category(Lang::Ar, -1), One);
        assert_eq!(category(Lang::Ar, -2), Two);
        assert_eq!(category(Lang::En, -1), One);
        assert_eq!(category(Lang::Ar, i64::MIN), Few);
        assert_eq!(category(Lang::Ar, i64::MAX), Few);
    }

    #[test]
    fn keywords_round_trip() {
        for category in PluralCategory::ALL {
            assert_eq!(
                PluralCategory::from_keyword(category.keyword()),
                Some(category)
            );
        }
        assert_eq!(PluralCategory::from_keyword("One"), None);
        assert_eq!(PluralCategory::from_keyword("several"), None);
    }

    #[test]
    fn table_rules_follow_cldr() {
        let of = |id: &str, n: i64| rule(id).unwrap().category(n);
        // Persian: 0 and 1 are "one"
        assert_eq!((of("fa", 0), of("fa", 1), of("fa", 2)), (One, One, Other));
        // French: whole millions are "many"
        assert_eq!(
            (of("fr", 1), of("fr", 2), of("fr", 1_000_000)),
            (One, Other, Many)
        );
        assert_eq!(of("fr", 0), One);
        // Russian
        let ru = [
            (1, One),
            (21, One),
            (11, Many),
            (2, Few),
            (24, Few),
            (12, Many),
            (5, Many),
        ];
        for (n, expected) in ru {
            assert_eq!(of("ru", n), expected, "ru {n}");
        }
        assert_eq!(of("ru", 0), Many);
        // Hebrew
        assert_eq!((of("he", 1), of("he", 2), of("he", 3)), (One, Two, Other));
        assert_eq!(of("none", 1), Other);
        for tag in ["tr", "ur", "ku", "de", "en"] {
            let r = rule_for_tag(tag);
            assert_eq!((r.category(1), r.category(0)), (One, Other), "{tag}");
        }
        assert_eq!(rule_for_tag("fa-IR").id, "fa");
        assert_eq!(rule_for_tag("ru").id, "ru");
        assert_eq!(rule_for_tag("xx").id, "en");
        assert!(rule("nope").is_none());
        for r in RULES {
            assert_eq!(r.categories.last(), Some(&Other), "{}", r.id);
            for c in r.clauses {
                assert!(r.categories.contains(&c.category), "{}", r.id);
            }
        }
    }

    #[test]
    fn category_lists() {
        assert_eq!(categories(Lang::Ar).len(), 6);
        assert_eq!(categories(Lang::En), &[One, Other]);
        assert_eq!(categories(Lang::De), &[One, Other]);
    }
}
