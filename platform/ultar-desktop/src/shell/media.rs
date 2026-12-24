//! A drive with media was plugged in (`volumes.state`): what `apps.removable_media` does –
//! ask (a notice with an "Open" button), open it in Files at once, or nothing.

use super::bar::FILES;
use super::{Effect, Opening, Outcome, Shell};
use crate::model::drive_name::drive_name;
use crate::model::quick::RemovableMedia;

/// Reacts to the drives that appeared since the last look. Only a drive the service says
/// was put in while the system was running (`plugged`) counts: the ones there at the start
/// (a stick left in, the kernel's mounts) appear as icons without a notice, even when the
/// service's first report came before the person signed in and was empty. A first report
/// the shell sees is no insertion either (the shell restarted); it remembers the ids it saw.
pub(super) fn inserted(s: &mut Shell) -> Outcome {
    let Some(drives) = s.d.svc.drives.clone() else {
        return Outcome::none();
    };
    let fresh: Vec<_> = match &s.media_seen {
        None => Vec::new(),
        Some(seen) => drives
            .iter()
            .filter(|d| d.plugged && !seen.contains(&d.id))
            .cloned()
            .collect(),
    };
    s.media_seen = Some(drives.iter().map(|d| d.id.clone()).collect());
    if fresh.is_empty() {
        return Outcome::none();
    }
    let now = s.clock.now_ms();
    let mut out = Outcome::surfaces();
    for drive in fresh {
        match s.d.values.removable_media {
            RemovableMedia::Ask => {
                let name = drive_name(&drive, &s.tr);
                s.d.notes.post_media(&name, &drive.uri, now);
            }
            RemovableMedia::OpenFiles => out.effects.push(Effect::Launch {
                app: FILES.to_owned(),
                open: Opening::uri(drive.uri),
            }),
            RemovableMedia::Nothing => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::places::DeskItem;
    use crate::model::time::Clock;
    use crate::model::Desktop;
    use std::sync::Arc;
    use ultar_bus::messages::notify::Body;
    use ultar_bus::messages::volumes::{DriveKind, Mounted};
    use ultar_i18n::Lang;
    use ultar_ui::widgets::Label;

    struct FixedClock;
    impl Clock for FixedClock {
        fn now_ms(&self) -> u64 {
            1_000
        }
        fn offset_s(&self) -> i32 {
            0
        }
    }

    fn shell() -> Shell {
        Shell::new(Desktop::new(Lang::En), Arc::new(FixedClock), "amal")
    }

    fn drive(id: &str) -> Mounted {
        Mounted {
            id: id.into(),
            name: "STICK".into(),
            uri: format!("file:///media/{id}"),
            internal: false,
            kind: DriveKind::Usb,
            label: "STICK".into(),
            size_bytes: 8 << 30,
            plugged: true,
            ..Mounted::default()
        }
    }

    /// The Ultar kernel's own mount: no label, there since the start.
    fn kern(name: &str, kind: DriveKind) -> Mounted {
        Mounted {
            id: format!("kern:{name}"),
            name: name.into(),
            uri: format!("file:///media/{name}"),
            internal: true,
            kind,
            size_bytes: 32 << 30,
            ..Mounted::default()
        }
    }

    #[test]
    fn the_drives_there_at_the_start_get_an_icon_but_no_notice() {
        // befund N1: the service's first report (nobody signed in yet) is empty, then the
        // kernel's mounts of the NVMe disks and a stick left in arrive
        let mut s = shell();
        s.d.svc.set_drives(vec![]);
        assert!(inserted(&mut s).effects.is_empty());
        s.d.svc.set_drives(vec![
            kern("nvme0n1-2048", DriveKind::Disk),
            kern("nvme0n1-220364800", DriveKind::Disk),
            kern("nvme1n1-2048", DriveKind::Disk),
            kern("nvme1n1-233676800", DriveKind::Disk),
            kern("usb0-0", DriveKind::Usb),
        ]);
        assert!(inserted(&mut s).effects.is_empty());
        assert!(s.d.notes.list().is_empty(), "no notice at the start");
        let drives: Vec<_> = crate::view::desk::shown(&s.d)
            .into_iter()
            .filter(|i| matches!(i, DeskItem::Drive(_)))
            .collect();
        assert_eq!(
            drives,
            [DeskItem::Drive(0)],
            "only the stick, no NVMe partition"
        );
        let (_, label) = crate::view::desk::look_of(&s.d, DeskItem::Drive(0), &s.tr).unwrap();
        assert_eq!(
            label.resolve(&s.tr),
            Label::data("USB drive 32.0 GB").resolve(&s.tr)
        );
    }

    #[test]
    fn a_stick_put_in_while_running_gets_one_notice_with_its_name() {
        let mut s = shell();
        s.d.svc
            .set_drives(vec![kern("nvme0n1-2048", DriveKind::Disk)]);
        assert!(inserted(&mut s).effects.is_empty());
        let mut stick = kern("usb1-2048", DriveKind::Usb);
        stick.plugged = true;
        s.d.svc
            .set_drives(vec![kern("nvme0n1-2048", DriveKind::Disk), stick.clone()]);
        assert!(inserted(&mut s).effects.is_empty());
        assert_eq!(s.d.notes.list().len(), 1, "exactly one notice");
        let note = &s.d.notes.list()[0];
        assert_eq!(note.title.key, "desk.media.title");
        assert_eq!(
            note.body,
            Body::Localized(
                ultar_bus::Text::key("desk.media.body")
                    .with(ultar_bus::TextArg::Verbatim("USB drive 32.0 GB".into()))
            )
        );
        // the next report with the same drives: no second notice
        s.d.svc.set_drives(vec![stick]);
        assert!(inserted(&mut s).effects.is_empty());
        assert_eq!(s.d.notes.list().len(), 1);
    }

    #[test]
    fn open_files_launches_files_at_the_drive() {
        let mut s = shell();
        s.d.values.removable_media = RemovableMedia::OpenFiles;
        s.d.svc.set_drives(vec![]);
        assert!(inserted(&mut s).effects.is_empty());
        s.d.svc.set_drives(vec![drive("sdb1")]);
        let out = inserted(&mut s);
        assert_eq!(
            out.effects,
            vec![Effect::Launch {
                app: FILES.to_owned(),
                open: Opening::uri("file:///media/sdb1"),
            }]
        );
        // looked at again: nothing new
        assert!(inserted(&mut s).effects.is_empty());
    }

    #[test]
    fn ask_posts_a_notice_with_an_open_button() {
        let mut s = shell();
        s.d.svc.set_drives(vec![]);
        assert!(inserted(&mut s).effects.is_empty());
        s.d.svc.set_drives(vec![drive("sdb1")]);
        let out = inserted(&mut s);
        assert!(out.effects.is_empty());
        let note = s.d.notes.list().first().expect("a notice");
        assert_eq!(note.title.key, "desk.media.title");
        assert_eq!(note.actions.len(), 1);
        assert_eq!(note.actions[0].id, "file:///media/sdb1");
    }

    #[test]
    fn nothing_does_nothing_and_a_first_report_is_no_insertion() {
        let mut s = shell();
        s.d.values.removable_media = RemovableMedia::Nothing;
        // the first report after start: drives already there, nothing happens
        s.d.svc.set_drives(vec![drive("sda1")]);
        assert!(inserted(&mut s).effects.is_empty());
        assert!(s.d.notes.list().is_empty());
        // a new drive with "nothing": still nothing
        s.d.svc.set_drives(vec![drive("sda1"), drive("sdb1")]);
        let out = inserted(&mut s);
        assert!(out.effects.is_empty() && s.d.notes.list().is_empty());
    }
}
