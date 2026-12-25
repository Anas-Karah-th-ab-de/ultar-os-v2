//! Every setting of the new pages that takes effect, changed through its page: the value
//! reaches the settings service, the service that follows it is told (`settings.changed`,
//! received with that service's own identity) and its own code turns the change into the
//! effect – the display service into the compositor request, the shell into what its search
//! looks through and how its surfaces look; the Settings window follows the accessibility
//! switches itself. The Storage page shows what the volume service measured.

#[path = "wired_helpers.rs"]
mod wired_helpers;
#[path = "wired_osk.rs"]
mod wired_osk;
#[path = "wired_store.rs"]
mod wired_store;

use super::{click, open, setup::Run};
use std::time::Duration;
use ultar_bus::messages::settings::{Changed, Get, Set, SettingValue};
use ultar_bus::{Client, TypedSubscription};
use ultar_desktop::app::desktop::link::apply_setting;
use ultar_desktop::model::history::Record;
use ultar_desktop::model::search::{search_in, search_in_with_history, Hit};
use ultar_desktop::model::Desktop;
use ultar_displayd::input::InputSettings;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::App;
use ultar_surface::proto::{ComposeKey, PointerSize, Request, SwitchShortcut};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::Size;
use ultar_update::policy::Policy;
use ultar_update::settings::{Ceiling, UpdateSettings};

#[path = "storage.rs"]
mod storage;

pub(super) const WAIT: Duration = Duration::from_secs(20);

/// A service that follows the settings: its connection and what it was told.
pub(crate) struct Follower {
    name: &'static str,
    changes: TypedSubscription<Changed>,
    _client: Client,
}

impl Follower {
    pub(crate) fn connect(run: &Run, name: &'static str, socket: &str) -> Result<Follower, String> {
        let client = run.client_at(socket)?;
        let changes = client
            .subscribe::<Changed>()
            .map_err(|e| format!("{name}: subscribe {e}"))?;
        Ok(Follower {
            name,
            changes,
            _client: client,
        })
    }

    /// Waits until this service is told that `key` is now `value`.
    pub(crate) fn told(&self, key: &str, value: &SettingValue) -> Result<(), String> {
        loop {
            let change = self
                .changes
                .recv_timeout(WAIT)
                .map_err(|e| format!("{} was not told about {key}: {e}", self.name))?;
            if change.key == key {
                return (change.value == *value)
                    .then_some(())
                    .ok_or(format!("{} was told {key}={:?}", self.name, change.value));
            }
        }
    }
}

/// The node of the row of `key` on the open page, which must be usable.
pub(super) fn control(
    app: &mut App,
    panel: &str,
    key: &str,
) -> Result<ultar_ui::ui::NodeId, String> {
    let items = &app
        .state
        .panel(panel)
        .ok_or(format!("panel {panel}"))?
        .items;
    let row = items
        .iter()
        .position(|i| i.key == key)
        .ok_or(format!("{key}: no row"))?;
    let node = app
        .view
        .node(Act::PanelItem(row))
        .ok_or(format!("{key}: no control"))?;
    if app.ui.is_disabled(node) {
        return Err(format!("{key}: the control is disabled"));
    }
    // A row below the fold is scrolled to first, as a person would; a click outside the
    // window reaches nothing.
    app.ui
        .scroll_into_view(node)
        .map_err(|e| format!("{key}: {e:?}"))?;
    let size = app.ui.size();
    let at = app.ui.rect(node).ok_or(format!("{key}: no rect"))?.center();
    if at.x < 0.0 || at.y < 0.0 || at.x > size.w || at.y > size.h {
        return Err(format!(
            "{key}: the control is outside the window at {at:?}"
        ));
    }
    Ok(node)
}

/// Clicks the switch of `key`, or its slider at `at` of its width; the value the settings
/// service holds afterwards.
pub(crate) fn change(
    (app, admin): (&mut App, &Client),
    (panel, key): (&str, &str),
    at: Option<f32>,
) -> Result<SettingValue, String> {
    let node = control(app, panel, key)?;
    match at {
        None => click(app, node)?,
        Some(share) => {
            app.ui.layout();
            let rect = app.ui.rect(node).ok_or("no rect")?;
            let mut pos = rect.center();
            pos.x = rect.x + rect.w * share;
            let button = PointerButton::Primary;
            for event in [
                Event::PointerMove { pos },
                Event::PointerDown { pos, button },
                Event::PointerUp { pos, button },
            ] {
                app.handle(event).map_err(|e| format!("{e:?}"))?;
            }
        }
    }
    let get = Get { key: key.into() };
    let reply = admin.call(&get, WAIT).map_err(|e| format!("get {e}"))?;
    reply.value.ok_or(format!("{key}: no value"))
}

/// Chooses an option of the select of `key`: a click opens the list, `steps` times
/// ArrowDown moves the highlight, Enter takes it; the value the service holds afterwards.
pub(crate) fn choose(
    (app, admin): (&mut App, &Client),
    (panel, key): (&str, &str),
    steps: usize,
) -> Result<SettingValue, String> {
    let node = control(app, panel, key)?;
    click(app, node)?;
    if !app.ui.is_open(node) {
        return Err(format!("{key}: the list did not open"));
    }
    for _ in 0..steps {
        super::press(app, Key::ArrowDown)?;
    }
    super::press(app, Key::Enter)?;
    let get = Get { key: key.into() };
    let reply = admin.call(&get, WAIT).map_err(|e| format!("get {e}"))?;
    reply.value.ok_or(format!("{key}: no value"))
}

pub(crate) fn page(bus: &Client, run: &Run, area: &str) -> Result<App, String> {
    let area = index_of(area).ok_or(format!("area {area}"))?;
    open(bus, run, Lang::En, Size::new(1280.0, 800.0), area)
}

/// What the display service does with a change it is told about.
struct Display<'a> {
    told: &'a Follower,
    service: InputSettings,
}

impl Display<'_> {
    fn follow(&mut self, key: &str, value: SettingValue) -> Result<(), String> {
        self.told.told(key, &value)?;
        self.service
            .on_changed(key, &value)
            .then_some(())
            .ok_or(format!("the display service ignores {key}={value:?}"))
    }
}

pub(crate) fn whole(key: &str, value: &SettingValue) -> Result<i64, String> {
    match value {
        SettingValue::Integer(n) => Ok(*n),
        other => Err(format!("{key} is {other:?}")),
    }
}

/// Mouse page: faster pointer, natural scrolling, the right button primary, no
/// acceleration, a larger cursor. Returns the speed set.
fn pointer(bus: &Client, admin: &Client, run: &Run, d: &mut Display<'_>) -> Result<i64, String> {
    let mut app = page(bus, run, "mouse")?;
    let natural = change(
        (&mut app, admin),
        ("pointer", "pointer.natural_scroll"),
        None,
    )?;
    d.follow("pointer.natural_scroll", natural)?;
    let speed = change((&mut app, admin), ("pointer", "pointer.speed"), Some(0.9))?;
    let fast = whole("pointer.speed", &speed)?;
    d.follow("pointer.speed", speed)?;
    // The choices: left -> right, normal -> large -> larger (the list starts at the
    // selected option, one ArrowDown per step).
    let primary = choose((&mut app, admin), ("pointer", "pointer.primary_button"), 1)?;
    d.follow("pointer.primary_button", primary)?;
    let accel = change((&mut app, admin), ("pointer", "pointer.acceleration"), None)?;
    d.follow("pointer.acceleration", accel)?;
    let size = choose((&mut app, admin), ("pointer", "pointer.size"), 2)?;
    d.follow("pointer.size", size)?;
    Ok(fast)
}

/// Keyboard page: longer delay, slower repeats, then no repeats. Returns delay and rate.
fn repeat(
    bus: &Client,
    admin: &Client,
    run: &Run,
    d: &mut Display<'_>,
) -> Result<(i64, i64), String> {
    let mut app = page(bus, run, "keyboard")?;
    let mut slide = |key: &str, share: f32| {
        let value = change((&mut app, admin), ("keyboard", key), Some(share))?;
        let n = whole(key, &value)?;
        d.follow(key, value)?;
        Ok::<i64, String>(n)
    };
    let delay_ms = slide("keyboard.repeat.delay_ms", 0.9)?;
    let per_second = slide("keyboard.repeat.per_second", 0.1)?;
    let key = "keyboard.repeat.enabled";
    let off = change((&mut app, admin), ("keyboard", key), None)?;
    d.follow(key, off)?;
    Ok((delay_ms, per_second))
}

/// Mouse and keyboard: the display service turns the settings into compositor requests.
fn input(bus: &Client, admin: &Client, run: &Run, displayd: &Follower) -> Result<(), String> {
    let mut d = Display {
        told: displayd,
        service: InputSettings::default(),
    };
    let fast = pointer(bus, admin, run, &mut d)?;
    let (delay_ms, per_second) = repeat(bus, admin, run, &mut d)?;
    let wanted = [
        Request::ConfigurePointer {
            speed: i8::try_from(fast).map_err(|_| "speed")?,
            natural_scroll: true,
            swap_buttons: true,
            acceleration: false,
            size: PointerSize::Larger,
            double_click_ms: 500,
        },
        Request::ConfigureKeyRepeat {
            enabled: false,
            delay_ms: u16::try_from(delay_ms).map_err(|_| "delay")?,
            per_second: u8::try_from(per_second).map_err(|_| "rate")?,
        },
        Request::ConfigureKeyHelpers {
            sticky_keys: false,
            slow_keys: false,
            bounce_keys: false,
            mouse_keys: false,
            compose_key: ComposeKey::None,
        },
        Request::ConfigureKeyboard {
            switch_shortcut: SwitchShortcut::CtrlShift,
            per_window: false,
        },
    ];
    let requests = d.service.requests();
    if fast <= 0 || delay_ms <= 500 || per_second >= 25 || requests != wanted {
        return Err(format!("compositor requests {requests:?}"));
    }
    println!(
        "SETTINGS: mouse and keyboard pages -> display service -> compositor: speed {fast}, \
         natural scrolling, right button primary, no acceleration, larger cursor, \
         repeat off ({delay_ms} ms, {per_second}/s)"
    );
    Ok(())
}

/// Characters and history: the shell's own tables follow their switches. A name offers the
/// character; switching the source off removes it. A remembered search is offered; switching
/// history off clears what was kept.
fn search_tables(
    app: &mut App,
    admin: &Client,
    shell: &Follower,
    desk: &mut Desktop,
    apps: &[ultar_desktop::model::apps::AppInfo],
    tr: &ultar_i18n::Translator,
) -> Result<(), String> {
    let follow = |desk: &mut Desktop, key: &str, value: SettingValue| {
        shell.told(key, &value)?;
        apply_setting(desk, key, &value);
        Ok::<(), String>(())
    };
    // (the Arabic comma is in the built-in fonts; the test image has no font packs)
    let finds_comma = |desk: &Desktop| {
        search_in("comma", apps, tr, desk.overview.sources)
            .iter()
            .any(|hit| matches!(hit, Hit::Character(_)))
    };
    if !finds_comma(desk) {
        return Err("the shell's search does not offer characters".into());
    }
    let off = change(
        (&mut *app, admin),
        ("search", "search.source.characters"),
        None,
    )?;
    follow(desk, "search.source.characters", off)?;
    if finds_comma(desk) || desk.overview.sources.characters {
        return Err("the shell still searches characters".into());
    }
    desk.overview
        .history
        .record(Record::Search("weather".into()));
    let finds_weather = |desk: &Desktop| {
        search_in_with_history(
            "weather",
            apps,
            tr,
            desk.overview.sources,
            &desk.overview.history,
            desk.overview.store.as_ref(),
        )
        .iter()
        .any(|hit| matches!(hit, Hit::History(_)))
    };
    if !finds_weather(desk) {
        return Err("the shell's search does not offer history".into());
    }
    let off = change((&mut *app, admin), ("search", "search.history"), None)?;
    follow(desk, "search.history", off)?;
    if finds_weather(desk) || !desk.overview.history.entries.is_empty() {
        return Err("the shell still keeps history after switching it off".into());
    }
    Ok(())
}

/// Search and accessibility: the shell's own state follows, and the Settings window too;
/// the pointer parts of the page reach the compositor through the display service.
fn shell(
    bus: &Client,
    admin: &Client,
    run: &Run,
    shell: &Follower,
    displayd: &Follower,
) -> Result<(), String> {
    let mut desk = Desktop::new(Lang::En);
    search_sources(bus, admin, run, &mut desk, shell)?;
    let mut app = page(bus, run, "accessibility")?;
    for key in [
        "accessibility.large_text",
        "accessibility.high_contrast",
        "accessibility.reduce_motion",
    ] {
        let on = change((&mut app, admin), ("accessibility", key), None)?;
        shell.told(key, &on)?;
        apply_setting(&mut desk, key, &on);
    }
    let v = desk.values;
    if !(v.large_text && v.high_contrast && v.reduce_motion) {
        return Err(format!("the shell's look is {v:?}"));
    }
    let env = app.ui.env();
    if !(env.high_contrast && env.text_scale > 1.0) {
        return Err("the Settings window did not follow the accessibility switches".into());
    }
    access_pointer(&mut app, admin, &mut desk, shell, displayd)?;
    // Back to the usual look for whoever runs after this.
    for key in [
        "accessibility.large_text",
        "accessibility.high_contrast",
        "accessibility.reduce_motion",
    ] {
        change((&mut app, admin), ("accessibility", key), None)?;
    }
    println!(
        "SETTINGS: search and accessibility pages -> shell: apps, calculator and characters not \
         searched, history cleared when off, large text, high contrast, no motion (the Settings \
         window too)"
    );
    Ok(())
}

/// Search page: the shell's overview stops searching apps, the calculator, the Store and the
/// person's files.
fn search_sources(
    bus: &Client,
    admin: &Client,
    run: &Run,
    desk: &mut Desktop,
    shell: &Follower,
) -> Result<(), String> {
    let tr = ultar_desktop::i18n::translator(Lang::En).map_err(|e| format!("{e:?}"))?;
    let apps = ultar_desktop::model::apps::base_apps();
    let finds_files = |desk: &Desktop| {
        search_in("files", &apps, &tr, desk.overview.sources)
            .iter()
            .any(|hit| matches!(hit, Hit::App(_)))
    };
    if !finds_files(desk) {
        return Err("the shell's search does not find the Files app".into());
    }
    let mut app = page(bus, run, "search")?;
    for key in [
        "search.source.apps",
        "search.source.calculator",
        "search.source.store",
        "search.source.files",
    ] {
        let off = change((&mut app, admin), ("search", key), None)?;
        shell.told(key, &off)?;
        apply_setting(desk, key, &off);
    }
    let sources = desk.overview.sources;
    let off = sources.apps || sources.calculator || sources.store || sources.files;
    if finds_files(desk) || off || !sources.settings {
        return Err(format!("the shell still searches {sources:?}"));
    }
    search_tables(&mut app, admin, shell, desk, &apps, &tr)
}

/// The pointer parts of the accessibility page: a large pointer and a longer double-click
/// time reach the compositor through the display service; the shell's widgets and this
/// window follow the time. Restores both afterwards.
fn access_pointer(
    app: &mut App,
    admin: &Client,
    desk: &mut Desktop,
    shell: &Follower,
    displayd: &Follower,
) -> Result<(), String> {
    let mut d = Display {
        told: displayd,
        service: InputSettings::default(),
    };
    let large_key = "accessibility.large_pointer";
    let ms_key = "accessibility.double_click_ms";
    let large = change((app, admin), ("accessibility", large_key), None)?;
    d.follow(large_key, large)?;
    let ms_value = change((app, admin), ("accessibility", ms_key), Some(0.9))?;
    let ms = whole(ms_key, &ms_value)?;
    d.follow(ms_key, ms_value)?;
    let Request::ConfigurePointer {
        size,
        double_click_ms,
        ..
    } = d.service.requests()[0].clone()
    else {
        return Err("no pointer configuration".into());
    };
    if size != PointerSize::Large || i64::from(double_click_ms) != ms {
        return Err(format!(
            "large + {ms} ms became {size:?}, {double_click_ms} ms"
        ));
    }
    let value = SettingValue::Integer(ms);
    shell.told(ms_key, &value)?;
    apply_setting(desk, ms_key, &value);
    if desk.values.double_click_ms.map(i64::from) != Some(ms)
        || i64::from(app.ui.double_click_ms()) != ms
    {
        return Err("the shell or the Settings window kept the old double-click time".into());
    }
    change((app, admin), ("accessibility", large_key), None)?;
    change((app, admin), ("accessibility", ms_key), Some(0.25))?;
    println!(
        "SETTINGS: accessibility page -> compositor and shell: a large pointer, \
         {ms} ms double-click time (the Settings window too)"
    );
    Ok(())
}

/// Types `text` into the row's field (select all, type, Enter) and returns the stored value.
fn edit(
    app: &mut App,
    admin: &Client,
    panel: &str,
    key: &str,
    text: &str,
) -> Result<SettingValue, String> {
    let node = control(app, panel, key)?;
    click(app, node)?;
    let ctrl_a = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let press = |app: &mut App, key, modifiers| {
        app.handle(Event::Key { key, modifiers })
            .map_err(|e| format!("{e:?}"))
    };
    press(app, Key::Char('a'), ctrl_a)?;
    for c in text.chars() {
        press(app, Key::Char(c), Modifiers::NONE)?;
    }
    press(app, Key::Enter, Modifiers::NONE)?;
    let reply = admin
        .call(&Get { key: key.into() }, WAIT)
        .map_err(|e| format!("get {e}"))?;
    reply.value.ok_or(format!("{key}: no value"))
}

/// What the update service does with a change it is told about: its settings follow, and its
/// own code maps them onto the policy under the administrator's ceiling.
struct Updater<'a> {
    told: &'a Follower,
    settings: UpdateSettings,
}

impl Updater<'_> {
    fn follow(&mut self, key: &str, value: SettingValue) -> Result<(), String> {
        self.told.told(key, &value)?;
        self.settings
            .take(key, &value)
            .then_some(())
            .ok_or(format!("the update service ignores {key}={value:?}"))
    }
}

/// Updates page: the switches and the window through the page, the administrator-only channel
/// as the administrator; the update service's settings follow and become its policy.
fn updates(bus: &Client, admin: &Client, run: &Run) -> Result<(), String> {
    let updated = Follower::connect(run, "the update service", "updated")?;
    let mut u = Updater {
        told: &updated,
        settings: UpdateSettings::default(),
    };
    let mut app = page(bus, run, "updates")?;
    for key in [
        "updates.auto_system",
        "updates.metered",
        "updates.offline_usb",
        "updates.notify",
    ] {
        let value = change((&mut app, admin), ("updates", key), None)?;
        u.follow(key, value)?;
    }
    let from = edit(&mut app, admin, "updates", "updates.window.from", "01:00")?;
    u.follow("updates.window.from", from)?;
    let until = edit(&mut app, admin, "updates", "updates.window.until", "04:30")?;
    u.follow("updates.window.until", until)?;
    // The channel is administrator-only (the page shows it read-only); set it as one.
    let channel = SettingValue::Text("preview".into());
    admin
        .call(
            &Set {
                key: "updates.channel".into(),
                value: channel.clone(),
            },
            WAIT,
        )
        .map_err(|e| format!("set channel {e}"))?;
    u.follow("updates.channel", channel)?;

    let p = u.settings.policy(&Policy::default(), &Ceiling::default());
    if p.automatic || !p.allow_metered || p.channel != "preview" || p.window != Some((60, 270)) {
        return Err(format!("the update policy is {p:?}"));
    }
    if u.settings.offline_usb || u.settings.notify {
        return Err("the drive offer / notifications were not switched off".into());
    }
    println!(
        "SETTINGS: updates page -> update service: automatic off, window 01:00–04:30, preview \
         channel, metered allowed, drive offer and notifications off"
    );
    Ok(())
}

/// Everything above.
pub fn wired(bus: &Client, admin: &Client, run: &Run) -> Result<(), String> {
    let displayd = Follower::connect(run, "the display service", "displayd")?;
    let desktop = Follower::connect(run, "the shell", "desktop")?;
    let volumed = Follower::connect(run, "the volume service", "volumed")?;
    input(bus, admin, run, &displayd)?;
    wired_helpers::key_helpers(bus, admin, run, &displayd)?;
    shell(bus, admin, run, &desktop, &displayd)?;
    storage::storage(bus, run)?;
    storage::storage_settings(bus, admin, run, &volumed)?;
    updates(bus, admin, run)?;
    super::apps::apps(bus, admin, run, &desktop)?;
    wired_store::auto_apps(bus, admin, run)?;
    super::access_visual::check(bus, admin, run, &desktop, &displayd)?;
    services::keyboard_layouts(bus, admin, run, &displayd, &desktop)?;
    services::assistant(bus, admin, run)?;
    wired_osk::osk(bus, admin, run)?;
    crate::wired_users::users_emergency(bus, admin, run)
}

#[path = "wired_services.rs"]
mod services;
