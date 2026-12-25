//! Shared test helpers: the shell in the board's state (22 Nov 2026 16:52, files and
//! terminal running), a harness that clicks targets of the bar and its popup exactly like
//! the compositor would, and rendering.
#![allow(dead_code)]

pub mod shots;

use std::sync::Arc;
use ultar_desktop::model::apps::{AppInfo, AppName, Category};
use ultar_desktop::model::quick::Presence;
use ultar_desktop::model::state::Layouts;
use ultar_desktop::model::time::Clock;
use ultar_desktop::model::{Desktop, Open, Shape};
use ultar_desktop::shell::{build_bar, build_popup, build_second, Effect, Outcome, Popup, Shell};
use ultar_desktop::view::{Look, Target, View};
use ultar_i18n::Lang;
use ultar_surface::proto::{OutputId, OutputInfo, ShellWindow, WindowState};
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::geom::{Point, Size};
use ultar_ui::tokens::ThemeKind;

/// 22 November 2026, 16:52 UTC – the moment of the boards.
pub const BOARD_MS: u64 = 1_795_366_320_000;
/// The boards' size.
pub const SCREEN: Size = Size::new(1440.0, 900.0);

pub struct FixedClock(pub std::sync::atomic::AtomicU64);
impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

pub fn window(id: u32, app: &str, title: &str, focused: bool) -> ShellWindow {
    ShellWindow {
        id,
        app_id: app.into(),
        title: title.into(),
        state: WindowState::Normal,
        focused,
        unresponsive: false,
        output: OutputId(0),
        workspace: 0,
        waiting: false,
        on_top: false,
        closing: false,
    }
}

pub fn output(id: u32, name: &str, primary: bool) -> OutputInfo {
    OutputInfo {
        id: OutputId(id),
        x: 0,
        y: 0,
        width: 1440,
        height: 900,
        scale_milli: 1000,
        refresh_millihertz: 60_000,
        primary,
        name: name.into(),
    }
}

/// The state of board Main: files focused, terminal running, Arabic and English layouts,
/// the settings service and the launcher answer.
pub fn board_desktop(lang: Lang, theme: ThemeKind) -> Desktop {
    let mut d = Desktop::new(lang);
    d.theme = theme;
    d.values.dark = theme == ThemeKind::Dark;
    d.windows = vec![
        window(1, "org.ultar.terminal", "الطرفية", false),
        window(2, "org.ultar.files", "الملفات – المستندات", true),
    ];
    d.layouts = Layouts {
        names: vec!["ar".into(), "en".into()],
        active: if lang == Lang::Ar { 0 } else { 1 },
    };
    // The board's machine has Wi-Fi and Bluetooth (the capabilities name them); their
    // services do not run, so their tiles carry that hint (B10).
    d.presence = Presence {
        settings: true,
        launcher: true,
        wifi: Some(true),
        bluetooth: Some(true),
        ..Presence::default()
    };
    // The installed apps of the AppGrid board: the base system plus Firefox from the Store.
    for id in ["org.ultar.assistant", "org.ultar.phone"] {
        d.catalog.push(ultar_desktop::model::apps::installed(id));
    }
    d.catalog.push(AppInfo {
        id: "org.mozilla.firefox".into(),
        name: AppName::Data("Firefox".into()),
        icon: ultar_ui::icon::IconId::Firefox,
        category: Some(Category::Internet),
        base: false,
    });
    d.outputs = vec![output(0, "eDP-1", true), output(1, "HDMI-A-1", false)];
    d.svc.main_display = Some("edp-1".into());
    d.values.brightness = Some(78);
    // Board Overview: two workspaces, the first shown.
    d.overview.workspaces = Some((0, 2));
    d
}

/// A sound card with two outputs, something recording (its level known) and a few
/// opened apps and files – what the start surface and the sound page show in the pictures.
pub fn with_sound_and_recent(d: &mut Desktop) {
    use ultar_desktop::model::history::Record;
    d.svc.audio = Some(ultar_bus::messages::audio::AudioState {
        present: true,
        volume_percent: 60,
        muted: false,
        output: ultar_bus::messages::audio::DeviceKind::Speakers.into(),
        output_id: Some("hw0".into()),
        has_volume: true,
    });
    d.svc.set_outputs(vec![
        ("hw0".into(), "Speakers".into(), true),
        ("hdmi".into(), "HDMI Display".into(), false),
    ]);
    d.svc.signs.mic = ultar_bus::messages::audio::MicState {
        in_use: true,
        users: vec!["system.calld".into()],
    };
    d.svc.more.mic_level = Some(45);
    d.overview.history.record(Record::File(
        "files://desktop/plan.txt".into(),
        "plan.txt".into(),
    ));
    d.overview
        .history
        .record(Record::App("org.ultar.editor".into()));
    d.overview.history.record(Record::Setting("display".into()));
}

/// Sender, urgency, title and body (ar, en), buttons (id, ar, en).
type BoardNote<'a> = (
    &'a str,
    ultar_bus::messages::notify::Urgency,
    [&'a str; 2],
    [&'a str; 2],
    &'a [(&'a str, [&'a str; 2])],
);

/// The notifications of board Toasts with their buttons (note.action).
fn board_note_data() -> [BoardNote<'static>; 3] {
    use ultar_bus::messages::notify::Urgency;
    [
        (
            "org.ultar.files",
            Urgency::Normal,
            ["تم توصيل ذاكرة USB", "USB drive connected"],
            ["جاهزة للاستخدام.", "Ready to use."],
            &[("open", ["فتح", "Open"]), ("eject", ["إخراج", "Eject"])],
        ),
        (
            "org.ultar.phone",
            Urgency::Normal,
            ["مكالمة فائتة من ليلى حداد", "Missed call from Layla Haddad"],
            ["عبر رقم Ultar", "via Ultar number"],
            &[
                ("call_back", ["معاودة الاتصال", "Call back"]),
                ("message", ["رسالة", "Message"]),
            ],
        ),
        (
            "org.ultar.power",
            Urgency::High,
            ["البطارية منخفضة: 9%", "Battery low: 9%"],
            [
                "صِل الشاحن، أو شغّل وضع التوفير ليدوم الجهاز أكثر.",
                "Plug in the charger or turn on the saver mode to last longer.",
            ],
            &[("saver", ["تشغيل وضع التوفير", "Turn on saver mode"])],
        ),
    ]
}

/// The notifications of board Toasts (oldest first), shown as banners at `BOARD_MS`.
pub fn board_notes(d: &mut Desktop, lang: Lang) {
    use ultar_bus::messages::notify::{Body, Category as Kind, Post, Posted};
    use ultar_bus::{Text, TextArg};
    let i = usize::from(lang != Lang::Ar);
    let notes = board_note_data();
    for (n, (app, urgency, title, body, buttons)) in notes.into_iter().enumerate() {
        let id = 100 + n as u64;
        let title = Text::key("desk.note.verbatim").with(TextArg::Verbatim(title[i].into()));
        let body = Body::Verbatim(body[i].into());
        let post = Post {
            urgency,
            category: Kind::App,
            app_id: app.into(),
            title,
            body,
            actions: buttons
                .iter()
                .map(|(id, label)| ultar_bus::messages::notify::Action {
                    id: (*id).into(),
                    label: Text::key("desk.note.verbatim").with(TextArg::Verbatim(label[i].into())),
                })
                .collect(),
        };
        d.notes.add(Posted {
            id,
            timestamp_ms: BOARD_MS - 10_000,
            sender: format!("app.{app}"),
            post,
            show: Default::default(),
        });
        d.notes.show_banner(id, BOARD_MS);
    }
}

/// The shell's own notice of a plugged-in drive (board Toasts "USB drive: Open"); its id.
pub fn drive_notice(d: &mut Desktop, uri: &str) -> u64 {
    d.notes.post_media("USB", uri, BOARD_MS);
    let mut notes = d.notes.list().iter();
    let drive = notes.find(|n| n.actions.iter().any(|a| a.id == uri));
    drive.expect("the drive notice is listed").id
}

/// The one effect of opening `uri` in `app`.
pub fn launch_at(app: &str, uri: &str) -> Vec<Effect> {
    let open = ultar_desktop::shell::Opening::uri(uri);
    let app = app.into();
    vec![Effect::Launch { app, open }]
}

pub struct Harness {
    pub shell: Shell,
    pub look: Look,
    pub bar: View,
    pub popup: Option<Popup>,
    pub effects: Vec<Effect>,
    pub clock: Arc<FixedClock>,
    /// The dock.
    pub second: Option<View>,
    pub screen: Size,
}

impl Harness {
    pub fn new(lang: Lang, theme: ThemeKind) -> Harness {
        Harness::with(board_desktop(lang, theme), lang, theme)
    }

    pub fn with(d: Desktop, lang: Lang, theme: ThemeKind) -> Harness {
        Harness::shaped(d, lang, theme, Shape::default(), SCREEN)
    }

    /// The desktop with the top bar and the dock (board DesktopTop).
    pub fn top(lang: Lang, theme: ThemeKind) -> Harness {
        let d = board_desktop(lang, theme);
        Harness::shaped(d, lang, theme, Shape::TOP, SCREEN)
    }

    pub fn shaped(d: Desktop, lang: Lang, theme: ThemeKind, shape: Shape, screen: Size) -> Harness {
        let clock = Arc::new(FixedClock(std::sync::atomic::AtomicU64::new(BOARD_MS)));
        let mut shell = Shell::new(d, clock.clone(), "أنس");
        shell.shape = shape;
        let look = Look::new(lang, theme);
        let bar = build_bar(&shell, look, screen.w).unwrap();
        let mut h = Harness {
            shell,
            look,
            bar,
            popup: None,
            effects: Vec::new(),
            clock,
            second: None,
            screen,
        };
        h.apply(Outcome::surfaces());
        h
    }

    fn layout(&mut self) {
        let _ = self.bar.ui.content_size();
        for v in [
            self.popup.as_mut().map(|p| &mut p.view),
            self.second.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            let _ = v.ui.content_size();
        }
    }

    pub fn apply(&mut self, out: Outcome) {
        self.effects.extend(out.effects.clone());
        if out.bar {
            self.bar = build_bar(&self.shell, self.look, self.screen.w).unwrap();
            self.second = build_second(&self.shell, self.look, self.screen.w).unwrap();
        }
        if out.popup {
            self.popup = build_popup(&self.shell, self.look, self.screen).unwrap();
        }
        self.layout();
    }

    pub fn take(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    fn press(view: &mut View, target: &Target, button: PointerButton) -> Vec<Action> {
        let node = view
            .node(target)
            .unwrap_or_else(|| panic!("no node for {target:?}"));
        let r = view
            .ui
            .rect(node)
            .unwrap_or_else(|| panic!("{target:?} not laid out"));
        // The status button: beside its icons (the network icon has its own page, see
        // `click_status_icon`).
        let x = if *target == Target::Status {
            r.x + 2.0
        } else {
            r.x + r.w / 2.0
        };
        let pos = Point::new(x, r.y + r.h / 2.0);
        Harness::press_at(view, pos, button)
    }

    /// A press and release at `pos` of `view`.
    fn press_at(view: &mut View, pos: Point, button: PointerButton) -> Vec<Action> {
        view.ui.handle(Event::PointerMove { pos });
        let mut a = view.ui.handle(Event::PointerDown { pos, button }).actions;
        a.extend(view.ui.handle(Event::PointerUp { pos, button }).actions);
        a
    }

    /// The middle of a node of `view` lying at `origin` (screen points from the left), as
    /// the host gives it to the shell for a menu the click opens.
    fn middle(view: &View, origin: f32, node: ultar_ui::ui::NodeId) -> Option<f32> {
        view.ui.rect(node).map(|r| origin + r.x + r.w / 2.0)
    }

    fn dispatch_bar(&mut self, actions: Vec<Action>) {
        for a in actions {
            let t = self.bar.target(a.node).cloned();
            if let Some(t) = t {
                let (before, x) = (self.shell.d.open, Harness::middle(&self.bar, 0.0, a.node));
                let out = self.shell.on_bar(&t, &a.kind);
                self.shell.opened_at(before, x);
                self.apply(out);
            }
        }
    }

    pub fn dispatch_popup(&mut self, actions: Vec<Action>) {
        let shown = self.shell.d.open;
        for a in actions {
            // Another popup is another surface (the host's `same_surface`): what is left
            // of the old tree's actions finds no tree there, so it ends here too.
            let stepped = matches!(
                (shown, self.shell.d.open),
                (Open::Projection(_), Open::Projection(_)) | (Open::Start(_), Open::Start(_))
            );
            if self.shell.d.open != shown && !stepped {
                return;
            }
            let Some(p) = &self.popup else { return };
            let t = p.view.target(a.node).cloned();
            let before = self.shell.d.open;
            let x = Harness::middle(&p.view, p.offset.0 as f32, a.node);
            let out = match (t, &a.kind) {
                (
                    Some(t @ (Target::AppItem(_) | Target::StartPin(_))),
                    k @ ActionKind::MenuChosen(_),
                ) => self.shell.on_popup(&t, k),
                (Some(Target::HiddenName), ActionKind::TextChanged) => {
                    let text = p.view.ui.text(a.node).unwrap().to_owned();
                    self.shell.on_hidden_name(&text)
                }
                (_, ActionKind::MenuChosen(id)) => self.shell.on_menu(*id),
                (Some(Target::Menu), ActionKind::Closed) => self.shell.close(),
                (Some(Target::SearchField), ActionKind::TextChanged) => {
                    let text = p.view.ui.text(a.node).unwrap().to_owned();
                    self.shell.on_query(&text)
                }
                (Some(Target::RenameField), ActionKind::TextChanged) => {
                    let text = p.view.ui.text(a.node).unwrap().to_owned();
                    self.shell.on_rename_text(&text)
                }
                (Some(t), k) => self.shell.on_popup(&t, k),
                (None, _) => continue,
            };
            self.shell.opened_at(before, x);
            self.apply(out);
        }
    }

    pub fn click_bar(&mut self, target: Target) {
        let a = Harness::press(&mut self.bar, &target, PointerButton::Primary);
        self.dispatch_bar(a);
    }

    /// A click on the middle of the bar's status button (the network icon when it is the
    /// only one) – or, with `icon`, on that status icon (reading order, `icons` of the
    /// status brick).
    pub fn click_status_icon(&mut self, icon: usize, count: usize) {
        let node = self.bar.node(&Target::Status).expect("the status button");
        let r = self.bar.ui.rect(node).expect("laid out");
        // the icon row of the brick: 16-point icons, 12 apart, centred; mirrored in Arabic
        let icon_w = ultar_ui::tokens::size::ICON_SMALL;
        let gap = ultar_ui::tokens::Space::S12.points();
        let width = count as f32 * icon_w + (count as f32 - 1.0) * gap;
        let slot = if self.bar.ui.env().direction.is_rtl() {
            count - 1 - icon
        } else {
            icon
        };
        let x = r.x + (r.w - width) / 2.0 + slot as f32 * (icon_w + gap) + icon_w / 2.0;
        let a = Harness::press_at(
            &mut self.bar,
            Point::new(x, r.y + r.h / 2.0),
            PointerButton::Primary,
        );
        self.dispatch_bar(a);
    }

    /// A click on the second panel (the dock).
    pub fn click_side(&mut self, target: Target) {
        let view = self
            .second
            .as_mut()
            .filter(|v| v.node(&target).is_some())
            .unwrap_or_else(|| panic!("no side panel shows {target:?}"));
        let actions = Harness::press(view, &target, PointerButton::Primary);
        let x = view
            .node(&target)
            .and_then(|n| Harness::middle(view, 0.0, n));
        for a in actions {
            let before = self.shell.d.open;
            let out = self.shell.on_surface(&target, &a.kind);
            self.shell.opened_at(before, x);
            self.apply(out);
        }
    }

    /// A right click on the second panel (the dock): the host sends it as the bar's menu.
    pub fn right_side(&mut self, target: Target) {
        let view = self
            .second
            .as_ref()
            .filter(|v| v.node(&target).is_some())
            .unwrap_or_else(|| panic!("no side panel shows {target:?}"));
        let x = view
            .node(&target)
            .and_then(|n| Harness::middle(view, 0.0, n));
        let before = self.shell.d.open;
        let out = self.shell.on_bar_menu(&target);
        self.shell.opened_at(before, x);
        self.apply(out);
    }

    /// The app grid, as the desktop's "New shortcut" or a test opens it (the bar opens the
    /// start surface instead, UI plan §3.4).
    pub fn open_grid(&mut self) {
        self.shell.d.open = Open::Apps(None);
        self.shell.d.overview.query.clear();
        self.apply(Outcome::surfaces());
    }

    /// A drag on the open popup from `from` dropped onto `onto` (the host finds the drop
    /// node's target the same way).
    pub fn drop_popup(&mut self, from: Target, onto: Target) {
        let out = self.shell.on_drop(&from, &onto);
        self.apply(out);
    }

    /// The text of a field of the open popup.
    pub fn popup_text(&self, target: &Target) -> String {
        let p = self.popup.as_ref().expect("a popup is open");
        let node = p.view.node(target).expect("the field");
        p.view.ui.text(node).unwrap_or_default().to_owned()
    }

    /// An action of a node given directly (drags, menu items).
    pub fn act(&mut self, target: Target, kind: ActionKind) {
        let out = self.shell.on_surface(&target, &kind);
        self.apply(out);
    }

    pub fn middle_bar(&mut self, target: Target) {
        let a = Harness::press(&mut self.bar, &target, PointerButton::Middle);
        self.dispatch_bar(a);
    }

    pub fn right_bar(&mut self, target: Target) {
        let node = self.bar.node(&target);
        let x = node.and_then(|n| Harness::middle(&self.bar, 0.0, n));
        let before = self.shell.d.open;
        let out = self.shell.on_bar_menu(&target);
        self.shell.opened_at(before, x);
        self.apply(out);
    }

    pub fn click_popup(&mut self, target: Target) {
        let p = self.popup.as_mut().expect("a popup is open");
        let a = Harness::press(&mut p.view, &target, PointerButton::Primary);
        self.dispatch_popup(a);
    }

    /// A secondary click on a popup node (the toolkit opens its context menu).
    pub fn right_popup(&mut self, target: Target) {
        let p = self.popup.as_mut().expect("a popup is open");
        let a = Harness::press(&mut p.view, &target, PointerButton::Secondary);
        self.dispatch_popup(a);
    }

    pub fn key_popup(&mut self, key: Key) {
        let p = self.popup.as_mut().expect("a popup is open");
        let r = p.view.ui.handle(Event::Key {
            key,
            modifiers: Modifiers::default(),
        });
        let consumed = r.consumed;
        let focused = p.view.ui.focused();
        let focused = focused.and_then(|n| p.view.target(n).cloned());
        self.dispatch_popup(r.actions);
        if !consumed {
            let out = self.shell.on_popup_key(&key, focused.as_ref());
            self.apply(out);
        }
    }

    pub fn type_popup(&mut self, text: &str) {
        for ch in text.chars() {
            self.key_popup(Key::Char(ch));
        }
    }

    /// The desktop background as the shell shows it now (laid out).
    pub fn background(&self) -> View {
        let mut v = ultar_desktop::view::wallpaper::build(
            &self.shell.d,
            self.look,
            self.screen,
            self.shell.shape,
            &self.shell.tr,
        )
        .unwrap();
        let _ = v.ui.content_size();
        v
    }

    /// `clicks` presses of the primary button on a node of `view` (the background), each
    /// action handled by the shell; the same tree takes every press (the shell changes the
    /// selection in place), so two quick ones are a double click.
    pub fn click_background(&mut self, view: &mut View, target: Target, clicks: usize) {
        for _ in 0..clicks {
            for a in Harness::press(view, &target, PointerButton::Primary) {
                if let Some(t) = view.target(a.node).cloned() {
                    let out = self.shell.on_desk(&t, &a.kind);
                    self.apply(out);
                }
            }
        }
    }

    /// The secondary button on the background over `target` (a shortcut), or at `at` on
    /// the empty background.
    pub fn right_background(&mut self, target: Option<Target>, at: (i32, i32)) {
        let out = self.shell.on_desk_menu(target.as_ref(), at);
        self.apply(out);
    }

    pub fn popup_target(&self, target: &Target) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|p| p.view.node(target).is_some())
    }
}

/// Paints a view into a canvas (translucent views on RGBA over black like the compositor
/// composes them over the ground colour – the snapshot shows the card and its shadow).
pub fn render(view: &mut View, size: Size) -> Canvas {
    let mut c = Canvas::new(
        size.w.round() as u32,
        size.h.round() as u32,
        PixelFormat::Rgba8,
    )
    .unwrap();
    view.ui.paint_all(&mut c);
    c
}
