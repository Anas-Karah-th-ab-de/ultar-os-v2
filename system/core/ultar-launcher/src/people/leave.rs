//! The person in front leaves: their apps end in order, and nothing of them stays in the
//! launcher's memory. What lies on the disk stays in place until somebody else signs in – most
//! often it is the same person again.

use super::Gate;
use crate::instances::{Instance, SAVING};
use crate::launcher::{lock, Core, Launcher};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::PersonEnded;
use ultar_service::log::{Level, Record};

/// How long the cells may take beyond the two times of grace a stop has (ended by force).
const FORCED: Duration = Duration::from_secs(8);
/// How often it is looked whether one of them still saves (its end is heard at once).
const LOOK: Duration = Duration::from_millis(500);

impl Launcher {
    /// `launcher.person_end`: every app is asked to end and gets its usual time to save, then
    /// its cell is ended; from now on none starts until somebody signs in.
    pub fn person_end(&self) -> PersonEnded {
        let _turn = lock(&self.turns.turn);
        let ended = self.person_leaves();
        self.logger.emit(
            Record::new(Level::Info, "launcher.person_end")
                .count("ended", u64::from(ended.ended))
                .count("left", u64::from(ended.left)),
        );
        ended
    }

    /// Ends every app and forgets the person (the turn is held).
    pub(super) fn person_leaves(&self) -> PersonEnded {
        {
            let people = &mut lock(&self.core).people;
            if people.root.is_some() && people.may_start() {
                people.gate = Gate::Leaving;
            }
        }
        let ended = self.end_all_apps();
        self.forget_person();
        let people = &mut lock(&self.core).people;
        if people.gate == Gate::Leaving {
            people.gate = Gate::Closed;
        }
        ended
    }

    /// Ends every instance of every app and waits until their cells are gone.
    fn end_all_apps(&self) -> PersonEnded {
        let mut core = lock(&self.core);
        let before = core.active();
        let (grace, now) = (core.config.stop_grace, Instant::now());
        for instance in core.instances.values_mut() {
            instance.stop(false, grace, now);
        }
        self.wake.notify_all();
        let deadline = now + grace * 2 + FORCED;
        while core.active() > 0 {
            // (the timer lets a cell that still saves go on)
            let saves = core.instances.values().any(Instance::is_waited_for);
            let deadline = if saves { deadline + SAVING } else { deadline };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            core = self
                .wake
                .wait_timeout(core, left.min(LOOK))
                .map_or_else(|e| e.into_inner().0, |(guard, _)| guard);
        }
        let running = core.active();
        // what the ended ones left behind (last end, restarts) is nobody else's to see
        core.instances.retain(|_, i| i.state.is_active());
        let groups = Self::groups_of(&core);
        drop(core);
        let left = running.max(Self::end_groups(groups));
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        PersonEnded {
            ended: count(before.saturating_sub(left)),
            left: count(left),
        }
    }

    /// The memory groups of the apps, where the kernel has them.
    fn groups_of(core: &Core) -> Option<(PathBuf, Vec<crate::appid::AppId>)> {
        let root = core.config.paths.group_root.clone();
        let root = root.filter(|_| core.platform.groups)?;
        let apps = core.store.state.apps().map(|(id, _)| id.clone());
        Some((root, apps.collect()))
    }

    /// A process of a cell whose stage 1 is gone already is found by its memory group: on the
    /// Ultar kernel a cell sees a folder by its name, so one that lives on would see the next
    /// person's. Returns how many apps still have a process.
    fn end_groups(groups: Option<(PathBuf, Vec<crate::appid::AppId>)>) -> usize {
        groups.map_or(0, |(root, apps)| {
            crate::cleanup::end_leftovers(&root, apps.iter()).len()
        })
    }

    /// Everything the launcher keeps in memory for the person who left: open files under a
    /// ticket, choices that wait, addresses for running apps, "show all data".
    fn forget_person(&self) {
        self.handover.person_left();
        self.openings.clear();
        self.forget_pickers();
        self.places.person_left();
        let mut core = lock(&self.core);
        core.people.era += 1;
        core.people.refused.forget();
    }

    /// Other files lie in place now: their sizes, shares and folders are read afresh.
    pub(super) fn person_changed(&self, core: &mut Core) {
        core.sizes.forget_all();
        core.clean = core.clean.for_another();
        let file = core.people.shares_file(&core.config.paths.state_dir);
        self.places.follow(file);
        let areas = core.config.paths.areas_root.as_ref();
        let areas = areas.filter(|_| core.people.whole());
        if let (Some(root), Some(group)) = (areas, core.config.areas_group) {
            crate::areas::ensure(root, group);
        }
        if core.write_rights_or_withdraw().is_err() {
            self.logger
                .emit(Record::new(Level::Error, "launcher.rights_withdrawn"));
        }
    }

    /// The number of persons who left so far: work that waited for an answer meanwhile compares
    /// it and gives up when somebody else is in front.
    pub(crate) fn era(&self) -> u64 {
        lock(&self.core).people.era
    }
}
