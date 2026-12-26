//! The accessibility view of the output: the magnifier and colour filter the
//! display service configures (`Request::ConfigureVisual`, right
//! `ui.output-config`), and the visual-alert flash the shell asks for
//! (`Request::VisualAlert`, right `ui.shell`). The render path applies them to a
//! copy of the composed frame (`crate::effects`); this module keeps the values
//! and the flash deadline and damages the outputs when they change.

use super::{ClientId, State};
use ultar_i18n::Lang;
use ultar_surface::proto::{
    AppEase, AppLook, ColourFilter, ErrorCode, Event, LookLang, Request, Rights,
    DEFAULT_ZOOM_PERCENT,
};
use ultar_ui::tokens::ThemeKind;

/// Fingers under the magnifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finger {
    /// The middle the picture keeps while one is down.
    middle: (i32, i32),
    /// The point touched last.
    at: (i32, i32),
}

/// The accessibility view configuration and the flash deadline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visual {
    /// The magnifier is on (`accessibility.zoom`).
    pub zoom: bool,
    /// Magnification in percent (`accessibility.zoom_percent`).
    pub zoom_percent: u16,
    /// The colour filter (`accessibility.colour_filter`).
    pub filter: ColourFilter,
    /// The visual-alert flash shows until this time (ms; 0 = none).
    pub flash_until: u64,
    /// Nobody touched the device for a while (`idle.rs`): the picture is dimmed.
    pub dim: bool,
    /// Fingers that are down under the magnifier.
    pub finger: Option<Finger>,
}

impl Default for Visual {
    /// The settings schema's defaults: no magnifier, no filter, no flash.
    fn default() -> Self {
        Visual {
            zoom: false,
            zoom_percent: DEFAULT_ZOOM_PERCENT,
            filter: ColourFilter::None,
            flash_until: 0,
            dim: false,
            finger: None,
        }
    }
}

impl Visual {
    /// The magnifier scales the output (on and above 100 %).
    pub fn zoom_active(&self) -> bool {
        self.zoom && self.zoom_percent > 100
    }

    /// Anything that changes the frame presented at `now` (magnifier, filter, flash or
    /// dimming): the render path then transforms the whole frame.
    pub fn active(&self, now: u64) -> bool {
        let filtered = self.dim || self.filter != ColourFilter::None;
        self.zoom_active() || filtered || now < self.flash_until
    }
}

impl State {
    /// The middle of the magnified picture (logical points): the pointer; while a finger is down
    /// the place it was at before.
    pub fn magnifier_middle(&self) -> (i32, i32) {
        let pointer = (self.pointer.x.floor() as i32, self.pointer.y.floor() as i32);
        self.session.visual.finger.map_or(pointer, |f| f.middle)
    }

    /// The logical point a finger at (`x`, `y`) of the screen touches: under the magnifier the one
    /// that is drawn there. The picture stands still until the last finger is up.
    pub(super) fn touched(&mut self, (x, y): (f64, f64)) -> (f64, f64) {
        let screen = self.layout.primary().map(|o| o.logical_rect());
        let Some(screen) = screen.filter(|_| self.session.visual.zoom_active()) else {
            return (x, y);
        };
        // (as `render::pointer_center` clamps it)
        let (mx, my) = self.magnifier_middle();
        let mx = mx.clamp(screen.x, (screen.max_x() - 1).max(screen.x));
        let my = my.clamp(screen.y, (screen.max_y() - 1).max(screen.y));
        let part = 100.0 / f64::from(self.session.visual.zoom_percent);
        let x = f64::from(mx) + (x - f64::from(mx)) * part;
        let y = f64::from(my) + (y - f64::from(my)) * part;
        self.session.visual.finger = Some(Finger {
            middle: (mx, my),
            at: (x.floor() as i32, y.floor() as i32),
        });
        (x, y)
    }

    /// A finger is up. After the last one the magnifier goes on where it touched: without a mouse
    /// that is the way to the rest of the screen.
    pub(super) fn finger_up(&mut self) {
        if !self.pointer.touches.is_empty() {
            return;
        }
        if let Some(Finger { at: (x, y), .. }) = self.session.visual.finger.take() {
            (self.pointer.x, self.pointer.y) = (f64::from(x), f64::from(y));
            self.damage_all();
        }
    }

    /// One of the accessibility view requests, checked against the client's right.
    pub(super) fn visual_request(&mut self, client: ClientId, r: Request) -> Result<(), ErrorCode> {
        match r {
            Request::ConfigureVisual {
                zoom,
                zoom_percent,
                filter,
            } => {
                self.require_visual_permission(client, Rights::OUTPUT_CONFIG)?;
                let v = &mut self.session.visual;
                (v.zoom, v.zoom_percent, v.filter) = (zoom, zoom_percent, filter);
                self.damage_all();
                Ok(())
            }
            Request::VisualAlert { ms } => {
                self.require_visual_permission(client, Rights::SHELL)?;
                self.session.visual.flash_until = self.now.saturating_add(u64::from(ms));
                self.damage_all();
                Ok(())
            }
            Request::ConfigureLook { lang, light } => {
                self.require_visual_permission(client, Rights::OUTPUT_CONFIG)?;
                self.set_look(lang, light);
                Ok(())
            }
            Request::ConfigureAppLook(look) => {
                self.require_visual_permission(client, Rights::OUTPUT_CONFIG)?;
                self.set_app_look(look);
                Ok(())
            }
            Request::ConfigureAppEase(ease) => {
                self.require_visual_permission(client, Rights::OUTPUT_CONFIG)?;
                self.set_app_ease(ease);
                Ok(())
            }
            // the signs of the system (`marks.rs`): the shell's alone
            r => self.marks_request(client, r),
        }
    }

    /// The language and theme of the title bars, dialog frames and the ground
    /// (`region.language`, `appearance.theme`): every title bar is drawn again, on the side
    /// the language reads from.
    /// A language without an installed pack falls back to English (`Lang::parse` reads the
    /// pack folders again for a tag it does not know yet).
    pub(super) fn set_look(&mut self, lang: LookLang, light: bool) {
        let lang = look_lang(lang);
        let theme = if light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        if self.config.lang == lang && self.config.theme == theme && self.decor.is_some() {
            return;
        }
        self.config.lang = lang;
        self.config.theme = theme;
        self.decor = crate::decor::DecorRenderer::new(lang, theme);
        for w in &mut self.windows {
            w.title.cache = None;
        }
        self.damage_all();
    }

    /// The person's look for every app window: every client is told at once (an app window
    /// takes it without a new start, `ultar_surface::ui::UiWindow`), a client that comes later
    /// with its welcome. Nothing is sent when nothing changed.
    pub(super) fn set_app_look(&mut self, look: AppLook) {
        if self.session.manage.app_look.as_ref() == Some(&look) {
            return;
        }
        self.tell_apps(&Event::AppLook(look.clone()));
        self.session.manage.app_look = Some(look);
    }

    /// The accessibility settings of every app window, told as the look is.
    fn set_app_ease(&mut self, ease: AppEase) {
        if self.session.manage.app_ease.replace(ease) != Some(ease) {
            self.tell_apps(&Event::AppEase(ease));
        }
    }

    /// Tells every client that said hello.
    fn tell_apps(&mut self, event: &Event) {
        let greeted = self.clients.iter().filter(|(_, c)| c.hello);
        let clients: Vec<ClientId> = greeted.map(|(&id, _)| id).collect();
        for client in clients {
            self.send(client, event.clone());
        }
    }

    /// Tells a new client the look and the accessibility settings of the app windows, if the
    /// display service told them.
    pub(super) fn welcome_app_look(&mut self, client: ClientId) {
        if let Some(look) = self.session.manage.app_look.clone() {
            self.send(client, Event::AppLook(look));
        }
        if let Some(ease) = self.session.manage.app_ease {
            self.send(client, Event::AppEase(ease));
        }
    }

    fn require_visual_permission(&self, client: ClientId, needed: Rights) -> Result<(), ErrorCode> {
        match self.clients.get(&client) {
            Some(c) if c.rights.contains(needed) => Ok(()),
            Some(_) => Err(ErrorCode::Permission),
            None => Err(ErrorCode::UnknownObject),
        }
    }

    /// Ends the visual-alert flash when its time is over (from `tick_outputs`).
    pub(super) fn tick_visual(&mut self) {
        let until = self.session.visual.flash_until;
        if until > 0 && self.now >= until {
            self.session.visual.flash_until = 0;
            self.damage_all();
        }
    }
}

/// The language of a look tag: an installed language, otherwise English.
pub(crate) fn look_lang(tag: LookLang) -> Lang {
    Lang::parse(tag.as_str()).map_or(Lang::En, Lang::or_fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_tag_becomes_the_installed_language_or_english() {
        assert_eq!(look_lang(LookLang::AR), Lang::Ar);
        assert_eq!(look_lang(LookLang::EN), Lang::En);
        // German is a pack (debug builds read the one of the source tree)
        let de = look_lang(LookLang::parse("de").unwrap());
        assert_eq!(de.code(), "de");
        assert!(!de.is_rtl());
        // a well-formed tag of a language that is not installed
        assert_eq!(look_lang(LookLang::parse("zz-none").unwrap()), Lang::En);
    }

    #[test]
    fn the_magnifier_needs_more_than_full_size() {
        let mut v = Visual::default();
        assert!(!v.active(0), "defaults change nothing");
        v.zoom = true;
        v.zoom_percent = 100;
        assert!(!v.zoom_active(), "100 % is the output as it is");
        v.zoom_percent = 200;
        assert!(v.zoom_active() && v.active(0));
        v.zoom = false;
        assert!(!v.zoom_active());
        v.filter = ColourFilter::Greyscale;
        assert!(v.active(0), "a filter alone changes the frame");
        v.filter = ColourFilter::None;
        v.flash_until = 100;
        assert!(
            v.active(99) && !v.active(100),
            "the flash shows until its deadline"
        );
    }
}
