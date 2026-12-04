//! Values the service derives itself instead of storing them: `appearance.theme.effective`,
//! the theme in effect (`dark` | `light`). It follows `appearance.theme` and, for `auto`, the
//! time of day in the zone of `datetime.timezone.name` (the rule is `ultar_look::auto`). It is
//! read like a setting (`get`), announced like one (`settings.changed`) and never stored, listed
//! or set: it has no declaration in the schema (a declared key would be shown in Settings,
//! written to the store and could be set by anyone with the right to set appearance).

use super::{Core, Event};
use crate::clock::WallClock;
use crate::value::Value;
use std::sync::Arc;
use std::time::Duration;
use ultar_look::{auto, keys, Choice, Theme};

/// The setting of the zone the time of day is read in.
const ZONE: &str = "datetime.timezone.name";
/// How often `auto` looks at the time of day again.
pub const RECHECK: Duration = Duration::from_secs(60);

/// The derived values as last announced.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Derived {
    /// The theme in effect.
    theme: Theme,
    /// When `auto` looks at the time again (`None`: not `auto`).
    due: Option<Duration>,
}

impl Core {
    /// The value of a derived key (`None`: not a derived key).
    pub(super) fn derived_value(&self, key: &str) -> Option<Value> {
        (key == keys::THEME_EFFECTIVE).then(|| Value::text(self.derived.theme.word()))
    }

    /// The theme in effect now and whether it depends on the time.
    fn theme_now(&self) -> (Theme, bool) {
        let text = |key: &str| match self.get(key) {
            Ok(Value::Str(t)) => t,
            _ => String::new(),
        };
        let choice = Choice::parse(&text(keys::THEME)).unwrap_or_default();
        let unix = self.wall.unix();
        let offset = ultar_i18n::tz::offset(&text(ZONE), unix);
        let minute = auto::minute_of_day(unix, offset);
        (auto::resolve(choice, minute), choice == Choice::Auto)
    }

    /// Derives the values again and announces the ones that changed.
    pub(super) fn refresh_derived(&mut self) {
        let before = self.derived.theme;
        self.derive_quietly();
        let theme = self.derived.theme;
        if theme != before {
            self.events.push(Event::Changed {
                key: keys::THEME_EFFECTIVE.to_owned(),
                value: Value::text(theme.word()),
            });
        }
    }

    /// Derives the values without announcing them (at the start: nothing changed yet).
    pub(super) fn derive_quietly(&mut self) {
        let (theme, timed) = self.theme_now();
        self.derived.theme = theme;
        self.derived.due = timed.then(|| self.clock.now().saturating_add(RECHECK));
    }

    /// When the derived values have to be looked at again (`auto`: every minute).
    pub(super) fn derived_due(&self) -> Option<Duration> {
        self.derived.due
    }

    /// Replaces the calendar time (tests, simulations) and derives again.
    pub fn set_wall_clock(&mut self, wall: Arc<dyn WallClock>) {
        self.wall = wall;
        self.refresh_derived();
    }
}
