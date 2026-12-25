//! The keys of the look (`appearance.*` of the settings schema). Programs name them only
//! through these constants (`ultar-check` rule R1).

/// The person's choice of theme: `dark`, `light` or `auto` (shown and changed in Settings, the
/// quick settings and by the helper – never followed directly).
pub const THEME: &str = "appearance.theme";
/// The theme in effect, `dark` or `light`: kept by the settings service from [`THEME`] and, for
/// `auto`, from the time of day ([`crate::auto::resolve`]). Read-only; every program follows it.
pub const THEME_EFFECTIVE: &str = "appearance.theme.effective";
/// The accent colour (`gold`, `blue`, `green`, `red`, `purple`, `teal`).
pub const ACCENT: &str = "appearance.accent_color";
/// The text size in percent (80–200).
pub const FONT_SIZE: &str = "appearance.font_size";
/// The theme pack in use (`ultar`: the system's own look).
pub const THEME_PACK: &str = "appearance.theme_pack";
/// The size of icons (`small`, `medium`, `large`).
pub const ICON_SIZE: &str = "appearance.icon_size";
/// Everything about the wallpaper begins with this.
pub const WALLPAPER: &str = "appearance.wallpaper.";
/// How the wallpaper is chosen (`picture`, `custom`, `slideshow`).
pub const WALLPAPER_MODE: &str = "appearance.wallpaper.mode";
/// The system wallpaper picture by name.
pub const WALLPAPER_PICTURE: &str = "appearance.wallpaper.picture";
/// The person's own wallpaper file.
pub const WALLPAPER_CUSTOM_PATH: &str = "appearance.wallpaper.custom_path";
/// The folder of the slideshow.
pub const WALLPAPER_SLIDESHOW_FOLDER: &str = "appearance.wallpaper.slideshow_folder";
/// Minutes between two pictures of the slideshow.
pub const WALLPAPER_SLIDESHOW_MINUTES: &str = "appearance.wallpaper.slideshow_minutes";

/// The keys a program follows to look like the rest of the system ([`crate::Look::apply`]).
pub const FOLLOWED: [&str; 4] = [THEME_EFFECTIVE, ACCENT, FONT_SIZE, THEME_PACK];

/// Whether `key` is one of [`FOLLOWED`].
pub fn is_followed(key: &str) -> bool {
    FOLLOWED.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_an_appearance_key_and_the_followed_ones_are_known() {
        let all = [
            THEME,
            THEME_EFFECTIVE,
            ACCENT,
            FONT_SIZE,
            THEME_PACK,
            ICON_SIZE,
            WALLPAPER_MODE,
            WALLPAPER_PICTURE,
            WALLPAPER_CUSTOM_PATH,
            WALLPAPER_SLIDESHOW_FOLDER,
            WALLPAPER_SLIDESHOW_MINUTES,
        ];
        assert!(all.iter().all(|k| k.starts_with("appearance.")));
        assert!(FOLLOWED.iter().all(|k| is_followed(k)));
        assert!(
            !is_followed(THEME),
            "the choice is never followed, only the effect"
        );
        assert!(!is_followed("region.language"));
    }
}
