//! Following the Storage page settings: read at start (`settings.get`, again until the
//! settings service answered) and at runtime (`settings.changed`), and the periodic work
//! they drive – the low-space warning, and the word that nothing can be stored – plus the
//! "Mount" button of a drive offer. The downloads clean-up is the launcher's (it owns the
//! person's file areas).

use ultar_bus::messages::notify::{Post, TakeInvoked};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::Client;
use ultar_svckit::Bus;

use crate::jobs::{self, Jobs, MOUNT_ACTION};
use crate::service::{only_read, space_of, VolumeService, CALL_TIME};
use crate::settings::{AUTOMOUNT, KEYS};

/// The Storage settings that have a value; `None` when the settings service did not answer.
pub(crate) fn settings_of(client: &Client) -> Option<Vec<(String, SettingValue)>> {
    let mut values = Vec::new();
    for key in KEYS {
        let get = Get {
            key: key.to_owned(),
        };
        let reply = client.call(&get, CALL_TIME).ok()?;
        values.extend(reply.value.map(|value| (key.to_owned(), value)));
    }
    Some(values)
}

/// Tells the person, beside the loop. When it reached nobody (the notification service starts
/// with the system, as this one does), `unsaid` makes it be said again at the next look.
fn post(bus: &Bus<'_, VolumeService>, note: Post, unsaid: fn(&mut Jobs)) {
    let _ = bus.later(move |client| {
        let told = client.call(&note, CALL_TIME).is_ok();
        Box::new(
            move |service: &mut VolumeService, _: &Bus<'_, VolumeService>| {
                if !told {
                    unsaid(&mut service.memory.jobs);
                }
            },
        )
    });
}

impl VolumeService {
    /// Reads the Storage settings again until the settings service answered (the first try is
    /// at the start). Until then the schema defaults are used. It is asked ever more seldom:
    /// where there is none, this service would never go to rest.
    pub(crate) fn read_settings(&mut self, bus: &Bus<'_, Self>) {
        let Some(looks) = self.unanswered.as_mut() else {
            return;
        };
        *looks = looks.saturating_add(1);
        if !looks.is_power_of_two() {
            return;
        }
        let _ = bus.later(|client| {
            let values = settings_of(client);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if let Some(values) = values {
                    service.take_settings(&values, bus);
                }
            })
        });
    }

    /// The settings service answered with these.
    pub(crate) fn take_settings(&mut self, values: &[(String, SettingValue)], bus: &Bus<'_, Self>) {
        self.unanswered = None;
        for (key, value) in values {
            self.apply_setting(key, value, bus);
        }
    }

    /// One Storage setting has this value now.
    pub(crate) fn apply_setting(&mut self, key: &str, value: &SettingValue, bus: &Bus<'_, Self>) {
        let automount_was = self.settings.automount;
        if !self.settings.on_changed(key, value) {
            return;
        }
        if key == AUTOMOUNT && self.settings.automount && !automount_was {
            // Switched on: the offered drives mount by themselves again.
            self.clear_offers(bus);
            self.scan(bus);
        }
    }

    /// The periodic work: warn once when the data partition runs low, and say when nothing can be
    /// stored on it (its room does not matter then).
    pub(crate) fn run_jobs(&mut self, bus: &Bus<'_, Self>) {
        let own = self.internal();
        let shut = only_read(&own);
        if self.memory.jobs.shut(shut) {
            post(bus, jobs::shut_post(), Jobs::shut_unsaid);
        }
        if let Some((total, free)) = space_of(&own).filter(|_| !shut) {
            let threshold = self.settings.low_space_percent;
            if let Some(percent) = self.memory.jobs.low_space(total, free, threshold) {
                post(bus, jobs::low_space_post(percent), Jobs::low_unsaid);
            }
        }
    }

    /// A notification button was pressed: mount the offered drive it names.
    pub(crate) fn invoked(&mut self, bus: &Bus<'_, Self>) {
        let _ = bus.later(|client| {
            let invoked = client
                .call(&TakeInvoked {}, CALL_TIME)
                .map(|r| r.invoked)
                .unwrap_or_default();
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                for action in invoked {
                    if action.action != MOUNT_ACTION {
                        continue;
                    }
                    let Some(offer) = service
                        .offered
                        .values()
                        .find(|o| o.note == action.id)
                        .cloned()
                    else {
                        continue;
                    };
                    service.offered.remove(&offer.volume.device);
                    service.mount_one(&offer.volume, bus);
                    service.publish(bus);
                }
            })
        });
    }
}
