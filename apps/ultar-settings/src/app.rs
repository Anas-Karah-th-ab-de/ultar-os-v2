//! The app: state, services and the widget tree, glued together. Free of compositor and bus
//! types, so tests drive it with toolkit events and fake services.

use crate::error::AppError;
use crate::service::Ports;
use crate::state::{State, SubPage};
use crate::update::{self, Ctl, Outcome};
use crate::view::{self, View};
use std::time::{Duration, Instant};
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::session::{self, Reading};
use ultar_look::keys;
use ultar_ui::event::{Action, Event, Response};
use ultar_ui::tokens::SizeClass;
use ultar_ui::ui::Ui;
use ultar_ui::widgets::Toast;

mod address;

/// The window speaks the system language (`region.language`) and changes it at once.
const LANG_KEY: &str = "region.language";
/// How often the services are asked what changed, however often the window turns.
const ASK: Duration = Duration::from_millis(500);
/// How often the microphone's level is looked at while its page is open.
const LEVEL: Duration = Duration::from_millis(100);

/// The Settings app.
pub struct App {
    /// The widget tree.
    pub ui: Ui,
    /// Handles of the tree.
    pub view: View,
    /// State.
    pub state: State,
    ports: Ports,
    toast_id: u32,
    toasts: u32,
    /// The width the page was built for.
    built_width: f32,
    /// The look the window shows (`ultar-look`: theme in effect, accent, text size, pack).
    look: ultar_look::Look,
    /// The theme in effect as settingsd last told (read again when settings changed).
    effective: Option<SettingValue>,
    /// Where theme packs are found (`ultar_ui::pack::DIRS`; tests use their own).
    pack_dirs: Vec<String>,
    /// The value of `region.language` the window last followed (at start the one stored then:
    /// the window keeps the language it was started in, `--lang` or the session's, until the
    /// setting changes - not at the first click or key, which rebuilt it and lost the focus).
    seen_lang: Option<String>,
    /// The look's text size as a factor (with `large_text` it sets the text size).
    font: f32,
    /// `accessibility.large_text` as last read.
    large: bool,
    /// The page shown (area, sub-page): another page starts at its top.
    shown: (usize, SubPage),
    /// When the services were asked last ([`App::turn`]).
    asked: Option<Instant>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").field("state", &self.state).finish()
    }
}

impl App {
    /// Loads the first page (area `area`) and builds the window.
    pub fn new(ui: Ui, ports: Ports, area: usize) -> Result<App, AppError> {
        // The look the launcher handed over (ULTAR_THEME, _ACCENT, _FONT_SIZE), until settingsd tells.
        let font = ui.env().text_scale;
        let env = ui.env();
        let percent = (font * 100.0).round() as u16;
        let look = ultar_look::Look::from_kinds(env.theme, env.accent, percent);
        let mut app = App {
            ui,
            view: View::default(),
            state: State::default(),
            ports,
            toast_id: 0,
            toasts: 0,
            built_width: 0.0,
            look,
            effective: None,
            pack_dirs: ultar_ui::pack::DIRS.map(str::to_owned).to_vec(),
            seen_lang: None,
            font,
            large: false,
            shown: (usize::MAX, SubPage::None),
        };
        app.built_width = app.ui.size().w;
        app.state.area = area.min(crate::areas::AREAS.len() - 1);
        app.state.compact = app.ui.size_class() == SizeClass::Compact;
        update::load_page(&mut app.state, &mut app.ports);
        app.follow_access();
        app.follow_reading();
        view::build(&mut app.ui, &app.state, &mut app.view)?;
        // this page is the one shown: the first change on it does not send it back to its top
        app.shown = (app.state.area, app.state.sub);
        app.read_effective();
        app.seen_lang = app.stored_text(LANG_KEY);
        Ok(app)
    }

    /// This image has no device mesh: its page is offered nowhere (sidebar, search).
    pub fn leave_out_mesh(&mut self) -> Result<(), AppError> {
        self.state.more.without_mesh = true;
        self.apply(Outcome {
            rebuild_all: true,
            ..Outcome::default()
        })
    }

    /// Asks settingsd for the theme in effect (derived there, listed in no panel).
    fn read_effective(&mut self) {
        if let Ok(Some(value)) = self.ports.settings.get(keys::THEME_EFFECTIVE) {
            self.effective = Some(value);
        }
    }

    /// The look stored in settingsd: the theme in effect and the accent, text size and theme
    /// pack of the loaded panels, read by `ultar-look`.
    fn stored_look(&self) -> ultar_look::Look {
        let mut look = self.look.clone();
        if let Some(value) = &self.effective {
            look.apply(keys::THEME_EFFECTIVE, value);
        }
        for key in [keys::ACCENT, keys::FONT_SIZE, keys::THEME_PACK] {
            if let Some(value) = self.stored(key) {
                look.apply(key, value);
            }
        }
        look
    }

    /// The stored text of a setting, if settingsd was read.
    fn stored_text(&self, key: &str) -> Option<String> {
        match self.stored(key) {
            Some(SettingValue::Text(t)) => Some(t.clone()),
            _ => None,
        }
    }

    /// The stored value of a setting of the loaded panels.
    fn stored(&self, key: &str) -> Option<&SettingValue> {
        let mut items = self.state.panels.iter().flat_map(|p| p.items.iter());
        items.find(|i| i.key == key).map(|i| &i.value)
    }

    /// The window follows the language and the look of the settings at once (changed on its
    /// own pages or elsewhere); `true` when the language changed (every text and the reading
    /// direction: the whole window is built again). A new theme, accent or pack is drawn on
    /// the tree as it is: the page, the sub-page, the focus and the scroll stay (rule R4).
    fn follow_look(&mut self) -> bool {
        self.follow_reading();
        self.follow_appearance(false);
        let stored = self.stored_text(LANG_KEY);
        if stored == self.seen_lang {
            return false;
        }
        let lang = stored.as_deref().and_then(ultar_i18n::Lang::parse);
        self.seen_lang = stored;
        match lang {
            Some(lang) if lang != self.ui.env().lang => {
                self.ui.set_lang(lang);
                true
            }
            _ => false,
        }
    }

    /// The window writes dates, times and numbers as the settings say from now on
    /// (`ultar_i18n::session`).
    fn follow_reading(&self) {
        let mut reading = session::reading();
        for key in Reading::KEYS {
            if let Some(SettingValue::Text(word)) = self.stored(key) {
                reading.apply(key, word);
            }
        }
        session::read_as(reading);
    }

    /// A language pack came or went (`launcher.locales`, OFFEN-PLAN 1.10): the window speaks
    /// the stored language as soon as its pack is there and English once it is gone, as the
    /// shell does. `true` when the language changed.
    fn follow_packs(&mut self) -> bool {
        let now = self.ui.env().lang;
        let stored = self.stored_text(LANG_KEY);
        let stored = stored.as_deref().and_then(ultar_i18n::Lang::parse);
        let lang = stored.unwrap_or_else(|| now.or_fallback());
        if lang == now {
            return false;
        }
        self.ui.set_lang(lang);
        true
    }

    /// Takes the window's look from settingsd (the theme in effect – `auto` is resolved there
    /// –, accent, text size, theme pack): the app's start calls it once, so the window opens
    /// in the stored look.
    pub fn apply_stored_theme(&mut self) {
        self.follow_appearance(true);
    }

    /// The look stored in settingsd takes effect in this window (always, or only when it
    /// differs from what the window shows).
    fn follow_appearance(&mut self, always: bool) {
        let look = self.stored_look();
        if always || look != self.look {
            let dirs: Vec<&str> = self.pack_dirs.iter().map(String::as_str).collect();
            look.apply_to(&mut self.ui, &dirs);
            self.font = look.text_factor();
            self.look = look;
            self.follow_access();
        }
    }

    /// Looks for theme packs below `dirs` from now on (tests).
    pub fn set_pack_dirs(&mut self, dirs: &[&str]) {
        self.pack_dirs = dirs.iter().map(|d| (*d).to_owned()).collect();
    }

    /// The look the window shows (tests, diagnosis).
    pub fn look(&self) -> &ultar_look::Look {
        &self.look
    }

    /// Feeds one input event like the window does (`UiWindow::dispatch`): the app's shortcuts
    /// ([`update::back::is_shortcut`]) go straight to [`App::key`], other keys the widget tree
    /// does not use go there after it; returns the toolkit's response.
    pub fn handle(&mut self, event: Event) -> Result<Response, AppError> {
        if update::back::is_shortcut(&event) {
            self.key(event)?;
            return Ok(Response {
                consumed: true,
                ..Response::default()
            });
        }
        let response = self.ui.handle(event);
        self.actions(response.actions.clone())?;
        if !response.consumed && matches!(event, Event::Key { .. }) {
            self.key(event)?;
        }
        Ok(response)
    }

    /// A key the widget tree did not use (or an app shortcut): back by keyboard (S15) –
    /// Escape, or Alt with the arrow to the start edge of the reading direction.
    pub fn key(&mut self, event: Event) -> Result<(), AppError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if let (Some(typed), Some(field)) = (update::starts_search(&event), self.view.search) {
            // Ctrl+F, or a letter typed outside a field: on into the search field
            if self.state.dialog.is_none() && self.ui.focus(field).is_ok() {
                // it stands above the list of areas and may have been scrolled away with it
                self.ui.scroll_into_view(field)?;
                if typed {
                    let response = self.ui.handle(event);
                    self.actions(response.actions)?;
                }
                return Ok(());
            }
        }
        let rtl = self.ui.env().lang.direction().is_rtl();
        let escape = key == ultar_ui::event::Key::Escape && modifiers == Default::default();
        if escape || update::back::is_alt_back(key, modifiers, rtl) {
            self.back()?;
        }
        Ok(())
    }

    /// One level up like the page's back button; `false` when the page has none.
    fn back(&mut self) -> Result<bool, AppError> {
        let outcome = {
            let mut c = Ctl {
                state: &mut self.state,
                ports: &mut self.ports,
                ui: &mut self.ui,
                view: &self.view,
            };
            update::back::back(&mut c)
        };
        match outcome {
            Some(outcome) => self.apply(outcome).map(|()| true),
            None => Ok(false),
        }
    }

    /// Handles actions the toolkit emitted (also clock actions from `Ui::take_actions`).
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), AppError> {
        for action in actions {
            let outcome = {
                let mut c = Ctl {
                    state: &mut self.state,
                    ports: &mut self.ports,
                    ui: &mut self.ui,
                    view: &self.view,
                };
                update::handle(&mut c, action.node, action.kind)
            };
            self.apply(outcome)?;
        }
        Ok(())
    }

    /// Opens an area as a click in the sidebar or a search result would (also areas the
    /// sidebar does not list on this size, e.g. the mobile network on a wide window).
    pub fn open_area(&mut self, area: usize) -> Result<(), AppError> {
        let outcome = update::open_area(&mut self.state, &mut self.ports, area);
        self.apply(outcome)
    }

    /// The surface changed size: a new size class rebuilds the window, a new width the page
    /// (pages choose their columns for the width they have: side by side when they fit, one
    /// below the other when not - a window made wider or narrower, or maximized, reflows).
    pub fn resized(&mut self) -> Result<(), AppError> {
        let compact = self.ui.size_class() == SizeClass::Compact;
        let width = self.ui.size().w;
        if compact != self.state.compact {
            self.state.compact = compact;
            self.state.compact_list = false;
            view::build(&mut self.ui, &self.state, &mut self.view)?;
            view::open_dialog(&mut self.ui, &self.state, &mut self.view)?;
        } else if width != self.built_width {
            self.apply(Outcome {
                rebuild: true,
                ..Outcome::default()
            })?;
        }
        self.built_width = width;
        Ok(())
    }

    /// The answers of what runs beside the page: the microphone's level, a Wi-Fi join, the
    /// question before forgetting what the helper keeps.
    fn poll_jobs(&mut self) -> Result<(), AppError> {
        let answers = {
            let mut c = Ctl {
                state: &mut self.state,
                ports: &mut self.ports,
                ui: &mut self.ui,
                view: &self.view,
            };
            update::poll_level(&mut c);
            let forgot = update::poll_forget(&mut c);
            let page = update::pages::poll(&mut c);
            let users = update::users::poll(&mut c);
            [update::poll_join(&mut c), forgot, page, users]
        };
        for out in answers.into_iter().flatten() {
            self.apply(out)?;
        }
        Ok(())
    }

    /// How long the window may wait for the person before its next [`App::turn`].
    pub fn patience(&self) -> Duration {
        match self.state.page() {
            PageKind::Status(StatusKind::Sound) => LEVEL,
            _ => ASK,
        }
    }

    /// One turn of the window at `now`. The services are asked twice a second and no more: a page that asked at every
    /// picture it drew kept the sound service so busy that music broke up (N-166).
    pub fn turn(&mut self, now: Instant) -> Result<(), AppError> {
        let since = |at: Instant| now.saturating_duration_since(at);
        if self.asked.is_none_or(|at| since(at) >= ASK) {
            self.asked = Some(now);
            return self.poll();
        }
        update::poll_level(&mut Ctl {
            state: &mut self.state,
            ports: &mut self.ports,
            ui: &mut self.ui,
            view: &self.view,
        });
        Ok(())
    }

    /// Follows the services: settings changed elsewhere (a revert after 15 s, quick
    /// settings), new displays, update progress. Rebuilds only when what is shown changed.
    pub fn poll(&mut self) -> Result<(), AppError> {
        // the person clicks on the page they see: it stays until the control is let go and the
        // open list or menu is closed
        if self.ui.is_busy() {
            return Ok(());
        }
        let before = (
            self.state.display.clone(),
            self.state.drivers.firmware.clone(),
            self.state.status.clone(),
        );
        self.follow_settings()?;
        let asked = self.state.dialog.as_ref();
        let lists = !asked.is_some_and(|d| d.purpose.names_row());
        if lists {
            update::load_page_light(&mut self.state, &mut self.ports);
        }
        if let Some(out) = update::poll_pairing(&mut self.state, std::time::Instant::now()) {
            self.apply(out)?;
        }
        if let Some(out) = update::poll_picker(&mut self.state, &mut self.ports) {
            self.apply(out)?;
        }
        if let Some(out) = update::poll_trial(&mut self.state, &mut self.ports) {
            self.apply(out)?;
        }
        self.poll_jobs()?;
        if let Some(out) = update::poll_summary(&mut self.state, &mut self.ports) {
            self.apply(out)?;
        }
        if lists {
            if let Some(out) = update::poll_account(&mut self.state, &mut self.ports) {
                if self.state.dialog.is_none() {
                    self.apply(out)?;
                }
            }
        }
        if let Some(out) = update::poll_foreign(&mut self.state, &mut self.ports) {
            if self.state.dialog.is_none() {
                self.apply(out)?;
            }
        }
        let after = (
            self.state.display.clone(),
            self.state.drivers.firmware.clone(),
            self.state.status.clone(),
        );
        if before != after && self.state.dialog.is_none() {
            self.apply(Outcome {
                rebuild: true,
                ..Outcome::default()
            })?;
        }
        if update::tick_highlight(&mut self.state) && self.state.dialog.is_none() {
            self.refresh_rows()?;
        }
        self.follow_appearance(false);
        Ok(())
    }

    /// Settings changed elsewhere (quick settings, the helper, a revert): the rows show it.
    fn follow_settings(&mut self) -> Result<(), AppError> {
        let changed = self.ports.settings.changed();
        // the list of languages follows the packs (settingsd reads them anew when asked)
        let packs = self.ports.settings.locales_changed();
        let unsaved = self.ports.settings.unsaved();
        if unsaved != self.state.unsaved {
            // every page says it as long as it is so (a dialog: once it is closed)
            self.state.unsaved = unsaved;
            if self.state.dialog.is_none() {
                self.refresh_rows()?;
            }
        }
        if packs {
            ultar_i18n::registry::rescan();
        } else if !changed {
            return Ok(());
        }
        let rows = self.state.panels.clone();
        update::load_panels(&mut self.state, &mut self.ports);
        self.read_effective();
        self.follow_access();
        self.follow_reading();
        if packs && self.follow_packs() {
            return self.apply(Outcome {
                rebuild_all: true,
                ..Outcome::default()
            });
        }
        if self.state.panels != rows && self.state.dialog.is_none() {
            self.refresh_rows()?;
        }
        Ok(())
    }

    /// The row the search led to comes into view once its page is built.
    fn reveal(&mut self) {
        let Some(h) = self.state.highlight.as_mut().filter(|h| h.reveal) else {
            return;
        };
        h.reveal = false;
        if let Some(node) = self.view.highlight {
            let _ = self.ui.scroll_into_view(node);
        }
    }

    /// Builds the page again with the values of settingsd and keeps where the person is: the
    /// focused control (by its action) and the page's scroll (rule R4).
    fn refresh_rows(&mut self) -> Result<(), AppError> {
        let focus = self.ui.focused().and_then(|n| self.view.act(n));
        let scroll = self.view.main.and_then(|m| self.ui.scroll_offset(m).ok());
        self.apply(Outcome {
            rebuild: true,
            ..Outcome::default()
        })?;
        if let Some(node) = focus.and_then(|act| self.view.node(act)) {
            let _ = self.ui.focus(node);
        }
        if let (Some(main), Some(offset)) = (self.view.main, scroll) {
            let _ = self.ui.set_scroll_offset(main, offset);
        }
        Ok(())
    }

    /// The window follows the accessibility settings like the shell does: larger text, the
    /// high-contrast palette, no motion, the double-click time. Read from the panels the
    /// service listed.
    fn follow_access(&mut self) {
        let item = |key: &str| {
            let items = &self.state.panel("accessibility")?.items;
            items.iter().find(|i| i.key == key).map(|i| &i.value)
        };
        let flag = |key: &str| match item(key) {
            Some(SettingValue::Flag(on)) => Some(*on),
            _ => None,
        };
        let large = flag("accessibility.large_text");
        let contrast = flag("accessibility.high_contrast");
        let still = flag("accessibility.reduce_motion");
        if let Some(on) = large {
            self.large = on;
        }
        let _ = (self.ui).set_text_scale(ultar_look::text_scale(self.font, self.large));
        if let Some(on) = contrast {
            self.ui.set_high_contrast(on);
        }
        if let Some(on) = still {
            self.ui.set_reduce_motion(on);
        }
        if let Some(SettingValue::Integer(ms)) = item("accessibility.double_click_ms") {
            // Out of range: the toolkit falls back to its default.
            self.ui.set_double_click_ms(u16::try_from(*ms).unwrap_or(0));
        }
    }

    fn apply(&mut self, outcome: Outcome) -> Result<(), AppError> {
        let lang_changed = self.follow_look();
        self.follow_access();
        let used = self.ui.focused().and_then(|n| self.view.act(n));
        if outcome.rebuild_all || lang_changed {
            view::build(&mut self.ui, &self.state, &mut self.view)?;
        } else if outcome.rebuild {
            if let Err(e) = view::rebuild_content(&mut self.ui, &self.state, &mut self.view) {
                // A page that cannot be built says so; the window stays (UI-UMBAU N10: the
                // content froze on the previous page and the program ended without a word).
                let area = crate::areas::AREAS
                    .get(self.state.area)
                    .map_or("?", |a| a.id);
                eprintln!("ultar-settings: page {area} not built: {e:?}");
                view::page_failed(&mut self.ui, &mut self.view)?;
            }
        }
        let other = self.top_of_a_new_page();
        if outcome.nav {
            view::refresh_nav(&mut self.ui, &self.state, &mut self.view)?;
        }
        if outcome.rebuild_all || (other && outcome.nav) {
            self.marked_area_in_view();
        }
        if !other {
            self.focus_again(used);
        }
        let reopen = (outcome.rebuild || outcome.rebuild_all) && self.state.dialog.is_some();
        if outcome.dialog || reopen {
            view::open_dialog(&mut self.ui, &self.state, &mut self.view)?;
        }
        self.reveal();
        if let Some((tone, text)) = outcome.toast {
            self.toast_id = self.toast_id.wrapping_add(1);
            self.toasts += 1;
            let label = crate::i18n::label(&text, self.ui.translator());
            self.ui.show_toast(Toast::new(self.toast_id, tone, label))?;
        }
        Ok(())
    }

    /// Another page (area or sub-page) starts at its top: the scroll of the page it was opened
    /// from stayed in the content container, and a sub-page opened from far down showed its
    /// middle (board CompactHelperMemory). `true` when it is another page.
    fn top_of_a_new_page(&mut self) -> bool {
        let page = (self.state.area, self.state.sub);
        if page == self.shown {
            return false;
        }
        self.shown = page;
        if let Some(main) = self.view.main {
            let _ = self.ui.set_scroll_offset(main, 0.0);
        }
        true
    }

    /// Number of messages shown so far (tests).
    pub fn toasts_shown(&self) -> u32 {
        self.toasts
    }
}
