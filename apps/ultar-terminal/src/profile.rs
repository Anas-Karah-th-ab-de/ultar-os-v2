//! Profiles: how the output looks – the colours (the person's theme, dark, light, high
//! contrast) and the text size. The choice is kept in the app's data folder
//! (`terminal.conf`, two lines `profile=` and `size=`), so the next window starts with it.

use std::path::Path;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::ThemeKind;

/// File name in the app's data folder.
pub const FILE: &str = "terminal.conf";

/// Text sizes in percent (Ctrl+= larger, Ctrl+- smaller, Ctrl+0 back to 100).
pub const SIZES: [u16; 8] = [80, 90, 100, 115, 130, 150, 175, 200];

/// The colours of the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scheme {
    /// The person's theme (as the system hands it to the app).
    #[default]
    System,
    Dark,
    Light,
    /// High contrast (the accessibility palette).
    Contrast,
}

impl Scheme {
    /// All profiles in the order of the menu.
    pub const ALL: [Scheme; 4] = [
        Scheme::System,
        Scheme::Dark,
        Scheme::Light,
        Scheme::Contrast,
    ];

    /// Catalog key of the profile's name.
    pub const fn key(self) -> &'static str {
        match self {
            Scheme::System => "term.profile.system",
            Scheme::Dark => "term.profile.dark",
            Scheme::Light => "term.profile.light",
            Scheme::Contrast => "term.profile.contrast",
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Scheme::System => "system",
            Scheme::Dark => "dark",
            Scheme::Light => "light",
            Scheme::Contrast => "contrast",
        }
    }

    fn parse(w: &str) -> Option<Scheme> {
        Scheme::ALL.into_iter().find(|s| s.word() == w)
    }
}

/// The profile in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub scheme: Scheme,
    /// Text size in percent, one of [`SIZES`].
    pub size: u16,
}

impl Default for Profile {
    fn default() -> Profile {
        Profile {
            scheme: Scheme::System,
            size: 100,
        }
    }
}

impl Profile {
    /// The paint environment of the output for the window's `env`.
    pub fn env(self, env: PaintEnv) -> PaintEnv {
        let mut out = env;
        match self.scheme {
            Scheme::System => {}
            Scheme::Dark => {
                out.theme = ThemeKind::Dark;
                out.high_contrast = false;
            }
            Scheme::Light => {
                out.theme = ThemeKind::Light;
                out.high_contrast = false;
            }
            Scheme::Contrast => out.high_contrast = true,
        }
        out.text_scale = env.text_scale * f32::from(self.size) / 100.0;
        out
    }

    /// One size step larger (`up`) or smaller; `false` at the end of the scale.
    pub fn step(&mut self, up: bool) -> bool {
        let i = SIZES.iter().position(|s| *s == self.size).unwrap_or(2);
        let next = if up { i + 1 } else { i.wrapping_sub(1) };
        match SIZES.get(next) {
            Some(s) => {
                self.size = *s;
                true
            }
            None => false,
        }
    }

    /// The saved profile in `data` (the default when there is none or it is unreadable).
    pub fn load(data: &Path) -> Profile {
        let mut p = Profile::default();
        let Ok(text) = std::fs::read_to_string(data.join(FILE)) else {
            return p;
        };
        for line in text.lines().take(16) {
            match line.split_once('=') {
                Some(("profile", v)) => p.scheme = Scheme::parse(v.trim()).unwrap_or_default(),
                Some(("size", v)) => {
                    if let Some(s) = v.trim().parse::<u16>().ok().filter(|s| SIZES.contains(s)) {
                        p.size = s;
                    }
                }
                _ => {}
            }
        }
        p
    }

    /// Keeps the profile in `data` (replaced at once: written beside it, then renamed).
    pub fn save(self, data: &Path) -> std::io::Result<()> {
        let text = format!("profile={}\nsize={}\n", self.scheme.word(), self.size);
        let tmp = data.join(format!("{FILE}.new"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, data.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn a_profile_survives_save_and_load_and_garbage_gives_the_default() {
        let dir = std::env::temp_dir().join(format!("ultar-term-prof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Profile::load(&dir), Profile::default());
        let p = Profile {
            scheme: Scheme::Contrast,
            size: 130,
        };
        p.save(&dir).unwrap();
        assert_eq!(Profile::load(&dir), p);
        std::fs::write(dir.join(FILE), "profile=rainbow\nsize=9999\n").unwrap();
        assert_eq!(Profile::load(&dir), Profile::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sizes_step_within_the_scale_and_the_env_follows_the_profile() {
        let mut p = Profile::default();
        while p.step(true) {}
        assert_eq!(p.size, 200);
        while p.step(false) {}
        assert_eq!(p.size, 80);
        let env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let light = Profile {
            scheme: Scheme::Light,
            size: 150,
        }
        .env(env);
        assert_eq!(light.theme, ThemeKind::Light);
        assert!((light.text_scale - 1.5).abs() < 1e-6);
        assert!(
            Profile {
                scheme: Scheme::Contrast,
                size: 100
            }
            .env(env)
            .high_contrast
        );
        assert_eq!(Profile::default().env(env).theme, ThemeKind::Dark);
    }
}
