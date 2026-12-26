//! The person's shares (D4, OFFEN-PLAN 9.5): one item of the person's areas for an app or a
//! paired device, read-only.
//!
//! * For an **app** the broker copies the item into `Freigegeben/` of the app's data
//!   ([`super::copy`]); ending the share removes the copy at once. A folder for an app from
//!   another system needs an administrator in the system dialog
//!   (`launcher.confirm.share_folder`); a single file does not (decision E2). Sharing the same
//!   item with the same app again makes the copy anew, under the name the app knows.
//! * For a **paired device** nothing is copied: the device's mesh asks
//!   ([`Launcher::peer_list`], [`Launcher::peer_ticket`]) and gets what is shared with exactly
//!   that device – listed one folder at a time, a file under a ticket that the mesh redeems
//!   once (`launcher.file_send`). When the pairing ends, the mesh says so and everybody's shares
//!   for that device end ([`Launcher::peer_gone`]): paired again, it begins with nothing.
//!
//! The table is kept in the launcher's state (`shares`, one line per share, written
//! atomically, `0600`).

use super::copy::{self, Budget};
use super::walk::{self, Rule};
use crate::appid::AppId;
use crate::handover::{Place, Refusal};
use crate::launcher::{lock, Launcher};
use rustix::fs::{open, openat, renameat, statat, AtFlags, FileType, Mode, OFlags};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use ultar_bus::messages::launcher::{
    target_ok, ItemKind, Listed, PeerList, PeerTicket, Share, Ticket, MAX_FOLDERS, MAX_SHARES,
    TARGET_APP, TARGET_DEVICE,
};

/// The file of the table below the launcher's state directory.
pub(crate) const FILE: &str = "shares";
/// Largest table file read.
const MAX_FILE: u64 = 1024 * 1024;

/// One share as kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// As the bus shows it.
    pub share: Share,
    /// The copy's name in the app's `Freigegeben` (empty for a device).
    pub copy: String,
}

/// All shares and where they are kept.
#[derive(Debug, Default)]
pub(crate) struct Table {
    file: Option<PathBuf>,
    pub(crate) kept: Vec<Kept>,
    /// The shares of a device ended here, but the file still has them ([`Table::forget`]).
    behind: bool,
}

fn line_of(k: &Kept) -> String {
    let s = &k.share;
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        s.id,
        s.target,
        s.since,
        u8::from(s.folder),
        k.copy,
        s.place
    )
}

fn parse_line(line: &str) -> Option<Kept> {
    let mut parts = line.splitn(6, '\t');
    let id = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let since = parts.next()?.parse().ok()?;
    let folder = parts.next()? == "1";
    let copy = parts.next()?.to_owned();
    let place = parts.next()?.to_owned();
    let ok = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) && target_ok(&target);
    ok.then_some(Kept {
        share: Share {
            id,
            place,
            folder,
            target,
            since,
        },
        copy,
    })
}

impl Table {
    /// The table in `file` (missing or unreadable lines: left out; `None`: kept in memory).
    pub(crate) fn load(file: Option<PathBuf>) -> Self {
        let text = file
            .as_ref()
            .and_then(|f| crate::atomic::read(f, MAX_FILE).ok())
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let kept = text
            .lines()
            .filter_map(parse_line)
            .take(MAX_SHARES)
            .collect();
        Self {
            file,
            kept,
            behind: false,
        }
    }

    fn save(&self) -> bool {
        let Some(file) = &self.file else {
            return true;
        };
        let mut text: String = self.kept.iter().map(|k| line_of(k) + "\n").collect();
        if text.is_empty() {
            text.push('\n');
        }
        crate::atomic::write(file, text.as_bytes(), 0o600).is_ok()
    }

    /// Ends the shares for `devices` at once: how many there were, or `None` when that could not
    /// be written. Asked again, it writes it down even though none is left here.
    fn forget(&mut self, devices: &[String]) -> Option<usize> {
        let theirs = |k: &Kept| {
            let device = k.share.target.strip_prefix(TARGET_DEVICE);
            device.is_some_and(|d| devices.iter().any(|gone| gone == d))
        };
        let before = self.kept.len();
        self.kept.retain(|k| !theirs(k));
        let ended = before - self.kept.len();
        if ended > 0 || self.behind {
            self.behind = !self.save();
        }
        (!self.behind).then_some(ended)
    }
}

fn new_id() -> Option<String> {
    let mut bytes = [0u8; 8];
    let n = rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::empty()).ok()?;
    (n == bytes.len()).then(|| bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The person's areas: no owner rule (the files group), no hidden item.
const PERSON: Rule = Rule {
    owner: None,
    hidden: false,
};

impl Launcher {
    /// The shared item at `place`: its folder, open, and its name and kind.
    fn shared_source(&self, place: &str) -> Result<(OwnedFd, Place, ItemKind), Refusal> {
        let root = self.places.areas_root.as_ref().ok_or(Refusal::Invalid)?;
        let place = Place::parse(place, root).ok_or(Refusal::Invalid)?;
        if place.name().starts_with('.') {
            return Err(Refusal::Invalid);
        }
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let top = open(root, flags, Mode::empty()).map_err(|_| Refusal::Storage)?;
        let area = openat(&top, place.area(), walk::dir_flags(), Mode::empty())
            .map_err(|_| Refusal::Invalid)?;
        let dir = walk::descend(area, place.folders(), PERSON)?;
        let kind = walk::kind_at(&dir, place.name(), PERSON).ok_or(Refusal::Invalid)?;
        if !matches!(kind, ItemKind::File | ItemKind::Folder) {
            return Err(Refusal::Invalid);
        }
        Ok((dir, place, kind))
    }

    /// Whether sharing `kind` with `target` needs an administrator: a folder for an app from
    /// another system (B34, plan §4).
    pub(crate) fn share_needs_admin(target: &str, folder: bool) -> bool {
        folder
            && target
                .strip_prefix(TARGET_APP)
                .and_then(|a| AppId::new(a).ok())
                .is_some_and(|id| crate::foreign::is_foreign_id(&id))
    }

    /// Whether `place` is a shareable folder (`None`: not shareable at all).
    pub(crate) fn share_is_folder(&self, place: &str) -> Option<bool> {
        let (_, _, kind) = self.shared_source(place).ok()?;
        Some(kind == ItemKind::Folder)
    }

    /// Shares `place` with `target` (the question, where one is needed, was asked before).
    pub fn share_add(&self, caller: &str, place: &str, target: &str) -> Result<String, Refusal> {
        let result = self.share_add_inner(place, target);
        let app = target.split_once(':').map_or("", |(_, a)| a);
        self.place_note("launcher.place.share", caller, app, false, result.is_ok());
        result
    }

    fn share_add_inner(&self, place: &str, target: &str) -> Result<String, Refusal> {
        if !target_ok(target) {
            return Err(Refusal::Invalid);
        }
        let source = self.shared_source(place)?;
        let same = |k: &&Kept| k.share.place == place && k.share.target == target;
        let known = lock(&self.places.shares).kept.iter().find(same).cloned();
        if let Some(known) = known {
            return self.share_again(known, &source);
        }
        let (dir, parsed, kind) = source;
        let id = new_id().ok_or(Refusal::Storage)?;
        let copy = match target.strip_prefix(TARGET_APP) {
            Some(app) => self.copy_into(app, &dir, parsed.name())?,
            None => String::new(),
        };
        let kept = Kept {
            share: Share {
                id: id.clone(),
                place: place.to_owned(),
                folder: kind == ItemKind::Folder,
                target: target.to_owned(),
                since: now_secs(),
            },
            copy,
        };
        let mut table = lock(&self.places.shares);
        if table.kept.len() >= MAX_SHARES {
            drop(table);
            self.remove_copy(&kept);
            return Err(Refusal::Limit);
        }
        table.kept.push(kept);
        if !table.save() {
            let kept = table.kept.pop();
            drop(table);
            if let Some(kept) = kept {
                self.remove_copy(&kept);
            }
            return Err(Refusal::Storage);
        }
        Ok(id)
    }

    /// `known` is shared once more: a paired device reads the item itself and sees no second
    /// one; an app's copy is made anew, under the name the app knows.
    fn share_again(
        &self,
        known: Kept,
        (dir, place, _): &(OwnedFd, Place, ItemKind),
    ) -> Result<String, Refusal> {
        let id = known.share.id;
        let Some(app) = known.share.target.strip_prefix(TARGET_APP) else {
            return Ok(id);
        };
        let new = self.copy_into(app, dir, place.name())?;
        if new != known.copy {
            let shared = self.shared_of(app).ok_or(Refusal::Storage)?;
            copy::remove_tree(&shared, &known.copy, 0);
            if renameat(&shared, new.as_str(), &shared, known.copy.as_str()).is_err() {
                copy::remove_tree(&shared, &new, 0);
                return Err(Refusal::Storage);
            }
        }
        let mut table = lock(&self.places.shares);
        if let Some(k) = table.kept.iter_mut().find(|k| k.share.id == id) {
            k.share.since = now_secs();
        }
        let _ = table.save();
        Ok(id)
    }

    /// Copies `name` of `from` into the app's `Freigegeben`; the copy's name.
    fn copy_into(&self, app: &str, from: &OwnedFd, name: &str) -> Result<String, Refusal> {
        let (data, owner) = self.area_root(app)?;
        let owner = (owner != ultar_sys::euid()).then_some(owner);
        let shared = copy::shared_folder(&data, owner)?;
        let as_name = copy::free_name(&shared, name).ok_or(Refusal::Limit)?;
        let mut budget = Budget::default();
        let copied = copy::copy_item(from, name, &shared, &as_name, owner, 0, &mut budget);
        let made = statat(&shared, as_name.as_str(), AtFlags::SYMLINK_NOFOLLOW).is_ok();
        match copied {
            // what did not fit is left out; the copy keeps what came before
            Ok(()) | Err(Refusal::Limit) if made => Ok(as_name),
            Ok(()) | Err(Refusal::Limit) => Err(Refusal::Limit),
            Err(e) => {
                copy::remove_tree(&shared, &as_name, 0);
                Err(e)
            }
        }
    }

    fn remove_copy(&self, kept: &Kept) {
        let Some(app) = kept.share.target.strip_prefix(TARGET_APP) else {
            return;
        };
        if kept.copy.is_empty() || !ultar_bus::messages::launcher::name_ok(&kept.copy) {
            return;
        }
        if let Some(shared) = self.shared_of(app) {
            copy::remove_tree(&shared, &kept.copy, 0);
        }
    }

    /// The folder `Freigegeben` of an app's data, open; `None` when there is none.
    fn shared_of(&self, app: &str) -> Option<OwnedFd> {
        let (data, _) = self.area_root(app).ok()?;
        let name = ultar_bus::messages::launcher::SHARED_FOLDER;
        openat(&data, name, walk::dir_flags(), Mode::empty()).ok()
    }

    /// Every share, oldest first.
    pub fn share_list(&self) -> Vec<Share> {
        lock(&self.places.shares)
            .kept
            .iter()
            .map(|k| k.share.clone())
            .collect()
    }

    /// Ends share `id`; an app's copy is removed at once.
    pub fn share_remove(&self, caller: &str, id: &str) -> bool {
        let mut table = lock(&self.places.shares);
        let Some(at) = table.kept.iter().position(|k| k.share.id == id) else {
            return false;
        };
        let kept = table.kept.remove(at);
        let saved = table.save();
        drop(table);
        self.remove_copy(&kept);
        let app = kept.share.target.split_once(':').map_or("", |(_, a)| a);
        self.place_note("launcher.place.unshare", caller, app, false, saved);
        true
    }

    /// The pairing with `devices` ended, or was made anew: what anybody here shared with them
    /// ends, in front or not. How many shares that were; an error: ask again later.
    pub fn peer_gone(&self, caller: &str, devices: &[String]) -> Result<usize, Refusal> {
        // nobody's shares change places meanwhile
        let _files = self.turns.files();
        let others = lock(&self.core).people.others_shares();
        let mut all = vec![lock(&self.places.shares).forget(devices)];
        for file in others {
            all.push(Table::load(Some(file)).forget(devices));
        }
        let ended: Option<usize> = all.into_iter().sum();
        for device in devices {
            self.place_note(
                "launcher.place.unshare",
                caller,
                device,
                false,
                ended.is_some(),
            );
        }
        ended.ok_or(Refusal::Storage)
    }

    /// The shares of `device` with the name each is shown under (unique among them).
    fn device_shares(&self, device: &str) -> Vec<(String, Share)> {
        let target = format!("{TARGET_DEVICE}{device}");
        let root = self.places.areas_root.clone();
        let mut out: Vec<(String, Share)> = Vec::new();
        for kept in lock(&self.places.shares).kept.iter() {
            if kept.share.target != target {
                continue;
            }
            let base = root
                .as_ref()
                .and_then(|r| Place::parse(&kept.share.place, r))
                .map_or_else(|| kept.share.id.clone(), |p| p.name().to_owned());
            let shown = (1..1000)
                .map(|n| copy_name(&base, n))
                .find(|n| !out.iter().any(|(s, _)| s == n))
                .unwrap_or_else(|| kept.share.id.clone());
            out.push((shown, kept.share.clone()));
        }
        out
    }

    /// What is shared with `device` (for its mesh).
    pub fn peer_list(&self, caller: &str, call: &PeerList) -> Result<Vec<Listed>, Refusal> {
        let result = self.peer_list_inner(call);
        self.place_note(
            "launcher.place.peer_list",
            caller,
            &call.device,
            false,
            result.is_ok(),
        );
        result
    }

    fn peer_list_inner(&self, call: &PeerList) -> Result<Vec<Listed>, Refusal> {
        let shares = self.device_shares(&call.device);
        let Some((first, rest)) = call.path.split_first() else {
            return Ok(shares
                .iter()
                .filter_map(|(shown, share)| self.listed_share(shown, share))
                .collect());
        };
        let (_, share) = shares
            .iter()
            .find(|(s, _)| s == first)
            .ok_or(Refusal::Invalid)?;
        let (dir, place, kind) = self.shared_source(&share.place)?;
        if kind != ItemKind::Folder || rest.len() > MAX_FOLDERS {
            return Err(Refusal::Invalid);
        }
        let mut names = vec![place.name().to_owned()];
        names.extend(rest.iter().cloned());
        let folder = walk::descend(dir, &names, PERSON)?;
        let items = walk::listing(&folder, PERSON)?;
        Ok(items
            .into_iter()
            .filter(|l| matches!(l.kind, ItemKind::File | ItemKind::Folder))
            .collect())
    }

    fn listed_share(&self, shown: &str, share: &Share) -> Option<Listed> {
        let (dir, place, kind) = self.shared_source(&share.place).ok()?;
        let stat = statat(&dir, place.name(), AtFlags::SYMLINK_NOFOLLOW).ok()?;
        let file = FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile;
        Some(Listed {
            name: shown.to_owned(),
            kind,
            size: if file {
                u64::try_from(stat.st_size).unwrap_or(0)
            } else {
                0
            },
            modified: stat.st_mtime,
        })
    }

    /// A ticket for one file shared with `device`, for `caller` (its mesh) to redeem.
    pub fn peer_ticket(&self, caller: &str, call: &PeerTicket) -> Result<Ticket, Refusal> {
        let result = self.peer_ticket_inner(caller, call);
        self.place_note(
            "launcher.place.peer_open",
            caller,
            &call.device,
            false,
            result.is_ok(),
        );
        result
    }

    fn peer_ticket_inner(&self, caller: &str, call: &PeerTicket) -> Result<Ticket, Refusal> {
        let shares = self.device_shares(&call.device);
        let (first, rest) = call.path.split_first().ok_or(Refusal::Invalid)?;
        let (_, share) = shares
            .iter()
            .find(|(s, _)| s == first)
            .ok_or(Refusal::Invalid)?;
        let (dir, place, kind) = self.shared_source(&share.place)?;
        let (file, size, name) = match (kind, rest.split_last()) {
            (ItemKind::File, None) => {
                let (f, s) = walk::open_file(&dir, place.name(), PERSON)?;
                (f, s, place.name().to_owned())
            }
            (ItemKind::Folder, Some((name, folders))) if folders.len() < MAX_FOLDERS => {
                let mut names = vec![place.name().to_owned()];
                names.extend(folders.iter().cloned());
                let folder = walk::descend(dir, &names, PERSON)?;
                let (f, s) = walk::open_file(&folder, name, PERSON)?;
                (f, s, name.clone())
            }
            _ => return Err(Refusal::Invalid),
        };
        self.handover.issue_open(caller, file, &name, size)
    }
}

fn copy_name(name: &str, n: u32) -> String {
    if n < 2 {
        name.to_owned()
    } else {
        format!("{name} ({n})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip_and_bad_lines_are_left_out() {
        let kept = Kept {
            share: Share {
                id: "0123456789abcdef".into(),
                place: "files://documents/Vertr%C3%A4ge".into(),
                folder: true,
                target: "app:foreign.deb-x".into(),
                since: 7,
            },
            copy: "Verträge".into(),
        };
        assert_eq!(parse_line(&line_of(&kept)), Some(kept));
        assert_eq!(parse_line("zz\tapp:x\t1\t0\t\tfiles://documents/a"), None);
        assert_eq!(
            parse_line("0123456789abcdef\tuser:x\t1\t0\t\tfiles://documents/a"),
            None
        );
        assert!(Launcher::share_needs_admin("app:foreign.deb-x", true));
        assert!(!Launcher::share_needs_admin("app:foreign.deb-x", false));
        assert!(!Launcher::share_needs_admin("app:org.example.app", true));
        assert!(!Launcher::share_needs_admin("mesh:abc", true));
    }
}
