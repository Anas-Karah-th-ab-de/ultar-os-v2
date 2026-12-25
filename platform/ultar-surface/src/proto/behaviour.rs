//! What the display service tells the compositor about time and windows: what happens on a
//! device nobody touches ([`Request::ConfigureIdle`]), how windows and workspaces behave
//! ([`Request::ConfigureWindows`]), the click of a resting pointer
//! ([`Request::ConfigureDwell`]) – and the app's word that what it shows is being watched
//! ([`Request::KeepAwake`]).

use super::{Request, SurfaceId, MAX_WORKSPACES};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::KeepAwake`].
pub const KEEP_AWAKE: u16 = 90;
/// Opcode of [`Request::ConfigureDwell`].
pub const CONFIGURE_DWELL: u16 = 91;
/// Longest time of [`IdleTimes`], in seconds.
pub const MAX_IDLE_S: u32 = 86_400;
/// Shortest rest of the pointer that clicks ([`Request::ConfigureDwell`]), in milliseconds.
pub const MIN_DWELL_MS: u16 = 300;
/// Longest rest of the pointer that clicks, in milliseconds.
pub const MAX_DWELL_MS: u16 = 5000;

/// Seconds without key, pointer or touch input until something happens; 0: never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleTimes {
    /// Every screen is switched off (`power.screen_off_after`). The next input lights them
    /// again and is not passed to any program.
    pub screen_off_s: u32,
    /// The picture is dimmed (`power.screen_dim_after`); the next input ends it.
    pub dim_s: u32,
    /// The session is locked (`privacy.lock.after`), as with Super+L.
    pub lock_s: u32,
}

/// How windows and workspaces behave. The default is the settings schema's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowRules {
    /// A window dragged to an edge or corner of the screen docks there (`windows.edge_snap`).
    pub edge_snap: bool,
    /// Docked to one half, a window leaves the other one to be offered to the other windows
    /// (`windows.snap_suggest`).
    pub snap_suggest: bool,
    /// The window under the pointer gets the keys (`windows.focus_mode` = pointer).
    pub focus_follows: bool,
    /// The pointer in the top corner at the start side opens the overview
    /// (`windows.hot_corner`).
    pub hot_corner: bool,
    /// Alt+Tab walks the windows of the shown workspace only
    /// (`windows.switch_current_workspace_only`).
    pub cycle_here: bool,
    /// There are always this many workspaces (`workspaces.mode` = fixed, `workspaces.count`);
    /// 0: as many as needed.
    pub workspaces: u8,
    /// Windows on other displays than the primary one stay when the workspace changes
    /// (`workspaces.primary_display_only`).
    pub primary_only: bool,
    /// The windows of a display that was gone go back to it when it comes again
    /// (`display.remember_window_positions`).
    pub remember_displays: bool,
}

impl Default for WindowRules {
    fn default() -> WindowRules {
        WindowRules {
            edge_snap: true,
            snap_suggest: true,
            focus_follows: false,
            hot_corner: false,
            cycle_here: false,
            workspaces: 0,
            primary_only: true,
            remember_displays: true,
        }
    }
}

pub(super) fn encode(request: &Request, w: &mut Writer) {
    match request {
        Request::ConfigureIdle(t) => {
            w.u32(t.screen_off_s).u32(t.dim_s).u32(t.lock_s);
        }
        Request::ConfigureWindows(r) => {
            w.bool(r.edge_snap)
                .bool(r.snap_suggest)
                .bool(r.focus_follows)
                .bool(r.hot_corner)
                .bool(r.cycle_here)
                .u8(r.workspaces)
                .bool(r.primary_only)
                .bool(r.remember_displays);
        }
        Request::ConfigureDwell { ms } => {
            w.u16(*ms);
        }
        Request::KeepAwake { surface, on } => {
            w.u32(surface.0).bool(*on);
        }
        _ => {}
    }
}

/// The requests 62, 63, [`KEEP_AWAKE`] and [`CONFIGURE_DWELL`].
pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(match opcode {
        62 => {
            let mut seconds = || match r.u32()? {
                s if s <= MAX_IDLE_S => Ok(s),
                _ => Err(WireError::BadValue),
            };
            Request::ConfigureIdle(IdleTimes {
                screen_off_s: seconds()?,
                dim_s: seconds()?,
                lock_s: seconds()?,
            })
        }
        63 => {
            let (edge_snap, snap_suggest) = (r.bool()?, r.bool()?);
            let focus_follows = r.bool()?;
            let (hot_corner, cycle_here) = (r.bool()?, r.bool()?);
            let workspaces = r.u8()?;
            if usize::from(workspaces) > MAX_WORKSPACES {
                return Err(WireError::BadValue);
            }
            Request::ConfigureWindows(WindowRules {
                edge_snap,
                snap_suggest,
                focus_follows,
                hot_corner,
                cycle_here,
                workspaces,
                primary_only: r.bool()?,
                remember_displays: r.bool()?,
            })
        }
        KEEP_AWAKE => Request::KeepAwake {
            surface: SurfaceId(r.u32()?),
            on: r.bool()?,
        },
        _ => match r.u16()? {
            ms if ms == 0 || (MIN_DWELL_MS..=MAX_DWELL_MS).contains(&ms) => {
                Request::ConfigureDwell { ms }
            }
            _ => return Err(WireError::BadValue),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(request: &Request) -> Result<Request, WireError> {
        let frame = request.encode().unwrap();
        Request::decode(request.opcode(), &frame[8..])
    }

    #[test]
    fn times_rules_and_the_watched_surface_round_trip() {
        let rules = WindowRules {
            workspaces: 4,
            hot_corner: true,
            remember_displays: false,
            ..WindowRules::default()
        };
        let times = IdleTimes {
            screen_off_s: 300,
            dim_s: 120,
            lock_s: MAX_IDLE_S,
        };
        for request in [
            Request::ConfigureIdle(times),
            Request::ConfigureIdle(IdleTimes::default()),
            Request::ConfigureWindows(rules),
            Request::ConfigureDwell { ms: 0 },
            Request::ConfigureDwell { ms: MIN_DWELL_MS },
            Request::KeepAwake {
                surface: SurfaceId(7),
                on: true,
            },
        ] {
            assert_eq!(round(&request).as_ref(), Ok(&request));
        }
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let times = IdleTimes {
            lock_s: MAX_IDLE_S + 1,
            ..IdleTimes::default()
        };
        let rules = WindowRules {
            workspaces: MAX_WORKSPACES as u8 + 1,
            ..WindowRules::default()
        };
        for request in [
            Request::ConfigureIdle(times),
            Request::ConfigureWindows(rules),
            Request::ConfigureDwell { ms: 1 },
            Request::ConfigureDwell {
                ms: MAX_DWELL_MS + 1,
            },
        ] {
            assert_eq!(round(&request), Err(WireError::BadValue), "{request:?}");
        }
    }
}
