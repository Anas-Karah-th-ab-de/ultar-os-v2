//! The periodic work of the volume service and the notifications it posts: the low-space
//! warning (once per drop, re-armed only after the free space rose again), that nothing can be
//! stored on this device any more (once, until something can be again) and the drive offer of
//! automount-off. The decisions here are pure so they can be tested without a
//! bus; the service posts the notifications they ask for. The daily downloads clean-up is
//! the launcher's (it owns the person's file areas).

use serde::{Deserialize, Serialize};
use ultar_bus::messages::notify::{Action, Body, Category, Post, Urgency};
use ultar_bus::messages::volumes_disks::WorkState;
use ultar_bus::{Text, TextArg};

use crate::crypt::UnlockError;

/// The sender identity of the volume service's notifications (the shell names it).
pub const APP_ID: &str = "org.ultar.volumed";

/// The button of a drive offer that mounts the drive.
pub const MOUNT_ACTION: &str = "mount";

/// The state of the periodic work between ticks.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Jobs {
    /// A low-space warning is out (not posted again until the space rose).
    low_warned: bool,
    /// The person was told that the data partition is only read.
    shut_told: bool,
}

impl Jobs {
    /// The low-space warning: `Some(percent)` when the free percentage has just dropped
    /// below `threshold` and no warning is out; the warning is re-armed only once the free
    /// percentage reached `threshold` again. `None` while nothing new is to say.
    pub fn low_space(&mut self, total: u64, free: u64, threshold: u8) -> Option<u8> {
        if total == 0 {
            return None;
        }
        let percent = (free.saturating_mul(100) / total).min(100) as u8;
        if percent < threshold {
            if self.low_warned {
                None
            } else {
                self.low_warned = true;
                Some(percent)
            }
        } else {
            self.low_warned = false;
            None
        }
    }

    /// Whether to say now that nothing can be stored on the data partition (`only_read`): when it
    /// has just become so, and again only after something could be stored in between.
    pub fn shut(&mut self, only_read: bool) -> bool {
        !std::mem::replace(&mut self.shut_told, only_read) && only_read
    }

    /// The low-space warning reached nobody: it is due again.
    pub fn low_unsaid(&mut self) {
        self.low_warned = false;
    }

    /// That nothing can be stored was said to nobody: it is due again.
    pub fn shut_unsaid(&mut self) {
        self.shut_told = false;
    }
}

/// The notification that the data partition is almost full (`percent` free).
pub fn low_space_post(percent: u8) -> Post {
    Post {
        urgency: Urgency::Normal,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: Text::key("volumed.low_space.title"),
        body: Body::Localized(
            Text::key("volumed.low_space.body").with(TextArg::Number(i64::from(percent))),
        ),
        actions: Vec::new(),
    }
}

/// The notification that nothing can be stored on this device: its file system is damaged or of a
/// kind this system does not know, or its journal cannot be written. What is there can be read.
pub fn shut_post() -> Post {
    Post {
        urgency: Urgency::High,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: Text::key("volumed.only_read.title"),
        body: Body::Localized(Text::key("volumed.only_read.body")),
        actions: Vec::new(),
    }
}

/// `key` with the drive's label; for a drive without one the text that names none.
fn named(key: &str, label: &str) -> Text {
    match label.trim() {
        "" => Text::key(&format!("{key}_plain")),
        label => Text::key(key).with(TextArg::name(label)),
    }
}

/// The notification that offers a removable drive (its label: `name`) instead of mounting it:
/// one button ([`MOUNT_ACTION`]) mounts it for the person in front.
pub fn drive_post(name: &str) -> Post {
    Post {
        urgency: Urgency::Normal,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: named("volumed.drive.title", name),
        body: Body::Localized(Text::key("volumed.drive.body")),
        actions: vec![Action {
            id: MOUNT_ACTION.to_owned(),
            label: Text::key("volumed.drive.mount"),
        }],
    }
}

/// The notification that says why an encrypted drive did not open.
pub fn unlock_post(why: UnlockError) -> Post {
    let body = match why {
        UnlockError::Password => "volumed.unlock.password",
        UnlockError::Unsupported => "volumed.unlock.unsupported",
        UnlockError::Memory => "volumed.unlock.memory",
        UnlockError::NoFiles => "volumed.unlock.no_files",
        UnlockError::Gone => "volumed.unlock.gone",
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: Text::key("volumed.unlock.title"),
        body: Body::Localized(Text::key(body)),
        actions: Vec::new(),
    }
}

/// The notification about a change of a disk that ended so; `erases`: all of it was to be erased,
/// which takes hours – then the end is said in any case, else only when it did not work.
pub fn disk_post(end: WorkState, erases: bool) -> Option<Post> {
    let (title, urgency) = match end {
        WorkState::Done if erases => ("volumed.disk.erased", Urgency::Normal),
        WorkState::InUse => ("volumed.disk.in_use", Urgency::Normal),
        WorkState::Failed => ("volumed.disk.failed", Urgency::High),
        _ => return None,
    };
    Some(Post {
        urgency,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: Text::key(&format!("{title}.title")),
        body: Body::Localized(Text::key(&format!("{title}.body"))),
        actions: Vec::new(),
    })
}

/// The notification that says how formatting the drive labelled `name` went.
pub fn format_post(name: &str, ok: bool) -> Post {
    let (title, body, urgency) = if ok {
        (
            "volumed.format.done.title",
            "volumed.format.done.body",
            Urgency::Normal,
        )
    } else {
        (
            "volumed.format.failed.title",
            "volumed.format.failed.body",
            Urgency::High,
        )
    };
    Post {
        urgency,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title: named(title, name),
        body: Body::Localized(Text::key(body)),
        actions: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_space_warns_once_and_rearms_only_above_the_threshold() {
        let mut j = Jobs::default();
        // 9% free of 100: below 10 → warn once.
        assert_eq!(j.low_space(100, 9, 10), Some(9));
        assert_eq!(j.low_space(100, 9, 10), None);
        assert_eq!(j.low_space(100, 5, 10), None);
        // Still below: quiet. At the threshold again: re-armed, but no warning.
        assert_eq!(j.low_space(100, 10, 10), None);
        // Drops below once more: a new warning.
        assert_eq!(j.low_space(100, 8, 10), Some(8));
        // Still below the (now higher) threshold: no second warning until it rises.
        assert_eq!(j.low_space(100, 25, 30), None);
        assert_eq!(j.low_space(100, 30, 30), None); // reached 30: re-armed
        assert_eq!(j.low_space(100, 29, 30), Some(29));
    }

    #[test]
    fn low_space_measures_the_percentage_and_guards_zero() {
        let mut j = Jobs::default();
        assert_eq!(j.low_space(0, 0, 10), None);
        // 1 of 8 free = 12%: not below 10.
        assert_eq!(j.low_space(8, 1, 10), None);
        // 1 of 20 free = 5%: below 10.
        assert_eq!(j.low_space(20, 1, 10), Some(5));
        // Full: re-armed.
        assert_eq!(j.low_space(20, 20, 10), None);
        assert_eq!(j.low_space(20, 0, 10), Some(0));
    }

    #[test]
    fn a_disk_that_takes_nothing_is_said_once() {
        let mut j = Jobs::default();
        assert!(!j.shut(false), "something can be stored: nothing to say");
        assert!(j.shut(true));
        assert!(!j.shut(true), "said once");
        j.shut_unsaid();
        assert!(j.shut(true), "nobody heard it: again");
        // (the next start of the system found it repaired, or it broke again while it ran)
        assert!(!j.shut(false));
        assert!(j.shut(true));
        let post = shut_post();
        assert_eq!(post.urgency, Urgency::High);
        assert_eq!(post.title.key, "volumed.only_read.title");
    }

    #[test]
    fn the_notifications_carry_keys_and_the_mount_button() {
        let low = low_space_post(7);
        assert_eq!(low.app_id, APP_ID);
        assert_eq!(low.category, Category::System);
        assert_eq!(low.title.key, "volumed.low_space.title");
        assert!(low.actions.is_empty());
        match low.body {
            Body::Localized(t) => {
                assert_eq!(t.key, "volumed.low_space.body");
                assert_eq!(t.args, vec![TextArg::Number(7)]);
            }
            other => panic!("body {other:?}"),
        }
        let drive = drive_post("STICK");
        assert_eq!(drive.title.key, "volumed.drive.title");
        assert_eq!(drive.title.args, vec![TextArg::Verbatim("STICK".into())]);
        assert_eq!(drive.actions.len(), 1);
        assert_eq!(drive.actions[0].id, MOUNT_ACTION);
        assert_eq!(drive.actions[0].label.key, "volumed.drive.mount");
        // without a label nobody reads the kernel's name of the partition
        let plain = drive_post("");
        assert_eq!(plain.title.key, "volumed.drive.title_plain");
        assert!(plain.title.args.is_empty());
        assert_eq!(
            format_post(" ", true).title.key,
            "volumed.format.done.title_plain"
        );
    }
}
