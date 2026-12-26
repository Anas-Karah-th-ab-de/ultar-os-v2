//! What a frame is painted with: language, theme and scale, and the look of a text.

use crate::color::Color;
use crate::text::{FontRole, Overflow, TextStyle, Weight};
use crate::tokens::{typography, ColorRole, Palette, ThemeKind, TypeSize};
use ultar_i18n::{Direction, Lang};

/// What a text looks like, in token terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextSpec {
    /// Size step.
    pub size: TypeSize,
    /// Weight.
    pub weight: Weight,
    /// Font role.
    pub role: FontRole,
    /// Overflow rule.
    pub overflow: Overflow,
    /// The bytes from … to of the text that stand out in semibold.
    pub strong: Option<(u32, u32)>,
}

impl TextSpec {
    /// Regular text of the given size that is clipped when too long.
    pub const fn new(size: TypeSize) -> TextSpec {
        TextSpec {
            size,
            weight: Weight::Regular,
            role: FontRole::Text,
            overflow: Overflow::Clip,
            strong: None,
        }
    }

    /// The same spec with the bytes `from..to` of the text in semibold: the word it is about.
    pub const fn strong(mut self, from: u32, to: u32) -> TextSpec {
        self.strong = Some((from, to));
        self
    }

    /// The same spec with another weight.
    pub const fn weight(mut self, weight: Weight) -> TextSpec {
        self.weight = weight;
        self
    }

    /// The same spec with another overflow rule.
    pub const fn overflow(mut self, overflow: Overflow) -> TextSpec {
        self.overflow = overflow;
        self
    }

    /// The same spec with another font role.
    pub const fn role(mut self, role: FontRole) -> TextSpec {
        self.role = role;
        self
    }

    /// A title: bold, in the title family (`family_arabic_title` for Arabic).
    pub const fn title(size: TypeSize) -> TextSpec {
        TextSpec::new(size)
            .weight(Weight::Bold)
            .role(FontRole::Title)
    }
}

/// Language, direction, theme and scale a frame is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaintEnv {
    /// Language (decides line height and default direction).
    pub lang: Lang,
    /// Layout direction.
    pub direction: Direction,
    /// Active theme.
    pub theme: ThemeKind,
    /// Device pixels per logical point.
    pub scale: f32,
    /// accessibility.high_contrast: [`crate::tokens::HIGH_CONTRAST`] instead of the theme's palette.
    pub high_contrast: bool,
    /// accessibility.large_text: every text (and its line box) this many times larger (1 = off).
    pub text_scale: f32,
    /// appearance.accent_color: the accent roles of the theme (gold: the palette's own).
    pub accent: crate::tokens::Accent,
}

impl PaintEnv {
    /// The environment for a language at scale 1.
    pub fn new(lang: Lang, theme: ThemeKind) -> PaintEnv {
        PaintEnv {
            lang,
            direction: lang.direction(),
            theme,
            scale: 1.0,
            high_contrast: false,
            text_scale: 1.0,
            accent: crate::tokens::Accent::Gold,
        }
    }

    /// The colour of a role: the palette's, with the chosen accent (not in high contrast).
    pub fn color(&self, role: ColorRole) -> Color {
        if self.high_contrast {
            return self.palette().get(role);
        }
        self.accent.apply(self.theme, self.palette(), role)
    }

    /// The palette of the active theme.
    pub fn palette(&self) -> &'static Palette {
        if self.high_contrast {
            return &crate::tokens::HIGH_CONTRAST;
        }
        crate::pack::palette(self.theme)
    }

    /// The size of `size` text in logical points for this language: Arabic-script text is
    /// set `type.arabic_offset` points larger (design plan §3.2 "Arabisch je +1": Naskh has a
    /// smaller x-height than Latin and would look one step smaller at the same size).
    /// Large text (`text_scale`) applies on top; the device scale does not.
    pub fn type_points(&self, size: crate::tokens::TypeSize) -> f32 {
        let offset = if self.lang.is_arabic_script() {
            f32::from(typography::ARABIC_OFFSET)
        } else {
            0.0
        };
        (size.points() + offset) * self.text_scale
    }

    /// The pixel text style for a spec.
    /// Arabic smaller than the body size is drawn one weight step heavier (token
    /// `type.small_weight_arabic`): Naskh at 13 points has 30 % less ink than Latin.
    pub fn text_style(&self, spec: TextSpec) -> TextStyle {
        let small_arabic = self.lang.is_arabic_script() && spec.size < typography::BODY;
        let weight = if small_arabic && spec.weight == Weight::Regular {
            Weight::from_value(typography::SMALL_WEIGHT_ARABIC)
        } else {
            spec.weight
        };
        let mut style = TextStyle::new(self.type_points(spec.size) * self.scale, self.lang)
            .with_weight(weight)
            .with_role(spec.role)
            .with_overflow(spec.overflow);
        style.direction = self.direction;
        style.strong = spec.strong;
        style
    }
}
