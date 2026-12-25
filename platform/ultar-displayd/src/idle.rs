//! What the settings say about time and windows, as the compositor is told it: when an
//! untouched device dims, goes dark and is locked (`power.screen_dim_after`,
//! `power.screen_off_after`, `privacy.lock.after` → `Request::ConfigureIdle`), how windows and
//! workspaces behave (`windows.*`, `workspaces.*`, [`REMEMBER_DISPLAYS`] →
//! `Request::ConfigureWindows`) and whether a resting pointer clicks (`accessibility.dwell_click`
//! → `Request::ConfigureDwell`). A change in Settings takes effect at once.

use ultar_bus::messages::settings::SettingValue;
use ultar_surface::proto::{IdleTimes, Request, WindowRules, MAX_IDLE_S, MAX_WORKSPACES};

/// Setting: seconds without input before the screens are switched off.
pub const SCREEN_OFF_AFTER: &str = "power.screen_off_after";
/// Setting: seconds without input before the picture is dimmed.
pub const DIM_AFTER: &str = "power.screen_dim_after";
/// Setting: seconds without input before the session is locked.
pub const LOCK_AFTER: &str = "privacy.lock.after";
/// The settings panels that hold them (read when the compositor comes).
pub const PANELS: [&str; 4] = ["power", "windows", "privacy", "display"];
/// Setting: a window dragged to an edge of the screen docks there.
pub const EDGE_SNAP: &str = "windows.edge_snap";
/// Setting: after docking a window the other half is offered to the other windows.
pub const SNAP_SUGGEST: &str = "windows.snap_suggest";
/// Setting: how a window gets the keys (`click`, `pointer`).
pub const FOCUS_MODE: &str = "windows.focus_mode";
/// Setting: the top corner at the start side opens the overview.
pub const HOT_CORNER: &str = "windows.hot_corner";
/// Setting: Alt+Tab keeps to the shown workspace.
pub const CYCLE_HERE: &str = "windows.switch_current_workspace_only";
/// Setting: as many workspaces as needed, or a fixed number (`dynamic`, `fixed`).
pub const WORKSPACES_MODE: &str = "workspaces.mode";
/// Setting: the fixed number.
pub const WORKSPACES_COUNT: &str = "workspaces.count";
/// Setting: windows on other displays stay when the workspace changes.
pub const PRIMARY_ONLY: &str = "workspaces.primary_display_only";
/// Setting: the windows of a display go back to it when it comes again.
pub const REMEMBER_DISPLAYS: &str = "display.remember_window_positions";
/// Setting: the pointer clicks when it rests.
pub const DWELL: &str = "accessibility.dwell_click";
/// How long it rests, in milliseconds.
pub const DWELL_MS: u16 = 800;

/// What the compositor was last told (or should be). Nothing is sent about a part before the
/// settings service said a value of it: the compositor then keeps its own defaults, which are
/// the schema's, and its screens on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleSettings {
    times: Option<IdleTimes>,
    rules: Option<WindowRules>,
    /// The number of workspaces when it is fixed, and whether it is.
    count: u8,
    fixed: bool,
    dwell: Option<bool>,
}

/// A number of seconds; outside the range it falls to its nearest end.
fn seconds(value: &SettingValue) -> Option<u32> {
    let SettingValue::Integer(v) = value else {
        return None;
    };
    u32::try_from((*v).clamp(0, i64::from(MAX_IDLE_S))).ok()
}

impl IdleSettings {
    /// Takes a setting that changed; `true` when it was one of these and differs from what is
    /// known.
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = *self;
        if let Some(s) = seconds(value) {
            self.time(key, s);
        }
        self.rule(key, value);
        if let (DWELL, SettingValue::Flag(on)) = (key, value) {
            self.dwell = Some(*on);
        }
        *self != before
    }

    fn time(&mut self, key: &str, seconds: u32) {
        let mut times = self.times.unwrap_or_default();
        match key {
            SCREEN_OFF_AFTER => times.screen_off_s = seconds,
            DIM_AFTER => times.dim_s = seconds,
            LOCK_AFTER => times.lock_s = seconds,
            _ => return,
        }
        self.times = Some(times);
    }

    fn rule(&mut self, key: &str, value: &SettingValue) {
        let mut rules = self.rules.unwrap_or_default();
        match (key, value) {
            (EDGE_SNAP, SettingValue::Flag(on)) => rules.edge_snap = *on,
            (SNAP_SUGGEST, SettingValue::Flag(on)) => rules.snap_suggest = *on,
            (HOT_CORNER, SettingValue::Flag(on)) => rules.hot_corner = *on,
            (CYCLE_HERE, SettingValue::Flag(on)) => rules.cycle_here = *on,
            (PRIMARY_ONLY, SettingValue::Flag(on)) => rules.primary_only = *on,
            (REMEMBER_DISPLAYS, SettingValue::Flag(on)) => rules.remember_displays = *on,
            (FOCUS_MODE, SettingValue::Text(mode)) => rules.focus_follows = mode == "pointer",
            (WORKSPACES_MODE, SettingValue::Text(mode)) => self.fixed = mode == "fixed",
            (WORKSPACES_COUNT, SettingValue::Integer(n)) => {
                let most = MAX_WORKSPACES as i64;
                self.count = u8::try_from((*n).clamp(1, most)).unwrap_or(1);
            }
            _ => return,
        }
        rules.workspaces = if self.fixed { self.count.max(1) } else { 0 };
        self.rules = Some(rules);
    }

    /// The requests that put the values into effect.
    pub fn requests(&self) -> Vec<Request> {
        let dwell = self.dwell.map(|on| Request::ConfigureDwell {
            ms: if on { DWELL_MS } else { 0 },
        });
        let idle = self.times.map(Request::ConfigureIdle);
        let windows = self.rules.map(Request::ConfigureWindows);
        idle.into_iter().chain(windows).chain(dwell).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SettingValue::{Flag, Integer, Text};

    #[test]
    fn the_times_become_one_request_once_they_are_known() {
        let mut idle = IdleSettings::default();
        assert!(
            idle.requests().is_empty(),
            "nothing before the service said"
        );
        assert!(!idle.on_changed("power.mode", &Integer(5)));
        assert!(!idle.on_changed(SCREEN_OFF_AFTER, &Flag(true)));
        assert!(idle.on_changed(SCREEN_OFF_AFTER, &Integer(300)));
        let times = |screen_off_s, dim_s, lock_s| {
            vec![Request::ConfigureIdle(IdleTimes {
                screen_off_s,
                dim_s,
                lock_s,
            })]
        };
        assert_eq!(idle.requests(), times(300, 0, 0));
        assert!(!idle.on_changed(SCREEN_OFF_AFTER, &Integer(300)));
        assert!(idle.on_changed(DIM_AFTER, &Integer(120)));
        assert!(idle.on_changed(LOCK_AFTER, &Integer(9_999_999)));
        assert_eq!(idle.requests(), times(300, 120, MAX_IDLE_S));
        assert!(idle.on_changed(SCREEN_OFF_AFTER, &Integer(-4)));
        assert_eq!(idle.requests(), times(0, 120, MAX_IDLE_S));
    }

    #[test]
    fn windows_workspaces_and_the_resting_pointer_follow_their_settings() {
        let mut idle = IdleSettings::default();
        let rules = |idle: &IdleSettings| match idle.requests()[..] {
            [Request::ConfigureWindows(rules)] => rules,
            ref other => panic!("{other:?}"),
        };
        assert!(idle.on_changed(EDGE_SNAP, &Flag(false)));
        assert!(idle.on_changed(SNAP_SUGGEST, &Flag(false)));
        let mut want = WindowRules {
            edge_snap: false,
            snap_suggest: false,
            ..WindowRules::default()
        };
        assert_eq!(rules(&idle), want);
        // the number alone changes nothing; fixed, it holds
        idle.on_changed(WORKSPACES_COUNT, &Integer(4));
        assert_eq!(rules(&idle), want);
        idle.on_changed(WORKSPACES_MODE, &Text("fixed".into()));
        idle.on_changed(FOCUS_MODE, &Text("pointer".into()));
        for key in [HOT_CORNER, CYCLE_HERE] {
            idle.on_changed(key, &Flag(true));
        }
        idle.on_changed(PRIMARY_ONLY, &Flag(false));
        idle.on_changed(REMEMBER_DISPLAYS, &Flag(false));
        want = WindowRules {
            edge_snap: false,
            snap_suggest: false,
            focus_follows: true,
            hot_corner: true,
            cycle_here: true,
            workspaces: 4,
            primary_only: false,
            remember_displays: false,
        };
        assert_eq!(rules(&idle), want);
        idle.on_changed(WORKSPACES_COUNT, &Integer(99));
        assert_eq!(usize::from(rules(&idle).workspaces), MAX_WORKSPACES);
        idle.on_changed(WORKSPACES_MODE, &Text("dynamic".into()));
        assert_eq!(rules(&idle).workspaces, 0);
        idle.on_changed(DWELL, &Flag(true));
        let click = Request::ConfigureDwell { ms: DWELL_MS };
        assert_eq!(idle.requests().last(), Some(&click));
    }
}
