//! `volumes.disk_change` (OFFEN-PLAN 9.9a, 9.9c, 9.13): partitions are made, deleted, named and
//! enlarged, or a whole disk is erased. The wish is checked against the disk as it is
//! ([`crate::disk_plan`]); an administrator confirms exactly this change in the system dialog
//! (`sysdialog.authenticate`, the grant is bound to the text they saw); the disk is looked at again
//! – it must be the same one with the same partitions; all of it is unmounted (a file that is still
//! open ends it, and nothing was changed); then the change is written in an order no power cut
//! turns into a loss ([`crate::table`], [`crate::growth`]), and the kernel reads the table again.
//!
//! Never the disk the system runs from or the one with `/data`: the kernel opens it for nobody.

use std::fs::File;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::sysdialog::grant::{now_ms, Ledger};
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult, Authenticate, CALL_TIMEOUT_MS};
use ultar_bus::messages::volumes::{FileSystem, Formatting};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_bus::messages::volumes_disks::{
    ChangeDisk, ChangeOutcome, DiskChange, DiskWork, EraseWay, WorkState,
};
use ultar_bus::Client;
use ultar_hal::HalError;
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::care::{self, Ask, SelfErase};
use ultar_hal_linux::disks::KernelDisks;
use ultar_luks::{Key, Params};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Poster};

use crate::crypt::{self, Sealed};
use crate::disk_plan::{part_name, planned, subject};
use crate::disks::Look;
use crate::format::{self, erase_and_format, FormatError};
use crate::growth::{self, Place};
use crate::health::{sanitizing, Sanitizing};
use crate::jobs;
use crate::present::kind;
use crate::service::{VolumeService, CALL_TIME};
use crate::table::{apply, Gpt, Table};
use crate::window::Window;

/// How often a disk that erases itself is asked how far it is.
const LOOK: Duration = Duration::from_secs(1);
/// Blocks looked at before and after a disk erased itself.
const SAMPLES: u64 = 64;

/// What is being done with a drive or a disk: one thing at a time.
#[derive(Default)]
pub(crate) struct Doing {
    /// The drive being erased and formatted and how far it is.
    pub(crate) formatting: Option<Formatting>,
    /// The change of a disk that goes on, or the last one.
    pub(crate) change: Option<DiskWork>,
    /// The confirmations that were used.
    ledger: Arc<Ledger>,
}

/// The place of a new encrypted partition that was opened at once, and its label.
type Opened = Option<(String, String)>;

/// One change on its way.
struct Job {
    drives: Drives,
    look: Look,
    /// The table afterwards.
    table: Gpt,
    what: DiskChange,
    subject: ActionSubject,
    /// The password of a new partition that gets one.
    password: Option<Secret>,
}

/// Asks an administrator to confirm `subject` for `caller`; whether one did, for exactly it.
fn confirmed(client: &Client, ledger: &Ledger, caller: &str, subject: &ActionSubject) -> bool {
    let question = Authenticate {
        app_id: caller.to_owned(),
        app_name: caller.to_owned(),
        action: subject.text(),
        subject: Some(subject.clone()),
    };
    let asked = now_ms();
    let reply = client.call(&question, Duration::from_millis(CALL_TIMEOUT_MS));
    let yes = reply.ok().filter(|r| r.result == AuthResult::Authorized);
    let grant = yes.and_then(|r| r.grant);
    let spent = ledger.spend(grant.as_ref(), subject, asked, now_ms());
    spent.is_ok()
}

fn io<E>(_: E) -> FormatError {
    FormatError::Io
}

/// Blocks spread over the disk, and its first ones.
fn samples(disk: &File, size: u64) -> Result<Vec<Vec<u8>>, FormatError> {
    use std::os::unix::fs::FileExt;
    let spread = (0..SAMPLES).map(|i| (size / SAMPLES * i) & !4095);
    let mut blocks = Vec::new();
    for at in spread.chain((1..8).map(|i| i * 4096)) {
        let mut block = vec![0; 4096];
        disk.read_exact_at(&mut block, at).map_err(io)?;
        blocks.push(block);
    }
    Ok(blocks)
}

/// Waits until the disk has erased itself.
fn wait(disk: &File, how: SelfErase, progress: &mut dyn FnMut(u8)) -> Result<(), FormatError> {
    let sanitize = matches!(how, SelfErase::SanitizeBlocks | SelfErase::SanitizeKey);
    loop {
        let running = match sanitize {
            true => match sanitizing(&care::ask(disk, Ask::Sanitize).map_err(io)?) {
                Sanitizing::Running(percent) => Some(percent),
                Sanitizing::Done => None,
                Sanitizing::Failed => return Err(FormatError::NotErased),
            },
            false => care::erasing(disk).map_err(io)?.then_some(0),
        };
        let Some(percent) = running else {
            return Ok(());
        };
        progress(percent);
        std::thread::sleep(LOOK);
    }
}

impl Job {
    /// What `wish` comes to; `Err`: it is not begun.
    fn of(drives: &Drives, wish: &ChangeDisk) -> Result<Job, ChangeOutcome> {
        let all = drives.kernel_disks();
        let disk = all.disk(&wish.disk).ok_or(ChangeOutcome::Unknown)?;
        if disk.system {
            return Err(ChangeOutcome::System);
        }
        let look = Look::at(drives, disk);
        let slices = look.slices(drives, &all);
        Ok(Job {
            table: planned(&look, &slices, &wish.what)?,
            subject: subject(&look, &slices, &wish.what),
            what: wish.what.clone(),
            drives: drives.clone(),
            password: None,
            look,
        })
    }

    /// From the question to the end; `tell` gets every step in between, and what is open at last.
    fn run(
        mut self,
        client: &Client,
        (caller, ledger): (&str, &Ledger),
        tell: &mut dyn FnMut(WorkState),
    ) -> Result<Opened, WorkState> {
        if !confirmed(client, ledger, caller, &self.subject) {
            return Err(WorkState::Refused);
        }
        if let DiskChange::Create {
            encrypt: true,
            name,
            size_bytes,
            ..
        } = &self.what
        {
            let question = AskDrivePassword {
                drive: part_name(name).to_owned(),
                kind: kind(self.look.disk.medium()),
                size_bytes: *size_bytes,
                purpose: DriveSecret::New,
            };
            self.password = crate::unlock::ask(client, &question);
            if self.password.is_none() {
                return Err(WorkState::Refused);
            }
        }
        tell(WorkState::Running(0));
        self.change(&mut |percent| tell(WorkState::Running(percent)))
    }

    fn change(&self, progress: &mut dyn FnMut(u8)) -> Result<Opened, WorkState> {
        let all = self.drives.kernel_disks();
        let name = &self.look.disk.name;
        let now = all.disk(name).map(|d| Look::at(&self.drives, d));
        // (another disk may have that name by now)
        if now.as_ref() != Some(&self.look) {
            return Err(WorkState::Failed);
        }
        let ready = unmount(&self.drives, &all, name);
        let done = ready.and_then(|()| self.write(progress));
        // what is there now is mounted, whether something was changed or not
        read_again(&self.drives, name);
        let (Some(key), DiskChange::Create { start, .. }) = (done?, &self.what) else {
            return Ok(None);
        };
        let place = format!("{name}-{}", start / self.look.sector());
        let label = crypt::open_new(&self.drives, &place, &key).ok();
        Ok(label.map(|label| (place, label)))
    }

    fn write(&self, progress: &mut dyn FnMut(u8)) -> Result<Option<Key>, WorkState> {
        let node = self.drives.disk_node(&self.look.disk.name);
        let open = File::options().read(true).write(true).open(node);
        let mut disk = open.map_err(|_| WorkState::Failed)?;
        let done = self.work(&mut disk, progress);
        done.map_err(|_| WorkState::Failed)
    }

    /// Does the change; the key of a new partition that is encrypted.
    fn work(
        &self,
        disk: &mut File,
        progress: &mut dyn FnMut(u8),
    ) -> Result<Option<Key>, FormatError> {
        match &self.what {
            DiskChange::NewTable => {
                self.destroy_keys(disk, None)?;
                self.put(disk, true)?;
            }
            DiskChange::Erase { way } => {
                self.erase(disk, *way, progress)?;
                self.put(disk, true)?;
            }
            DiskChange::Create {
                start,
                size_bytes,
                name,
                fs,
                ..
            } => {
                let place = (*start, *size_bytes);
                let key = self.fill(disk, place, (part_name(name), *fs), progress)?;
                self.put(disk, false)?;
                return Ok(key);
            }
            DiskChange::Delete { start } => {
                self.destroy_keys(disk, Some(*start))?;
                self.put(disk, false)?;
            }
            DiskChange::Rename { .. } => self.put(disk, false)?,
            DiskChange::Grow { start, size_bytes } => {
                // (looked at first: the partition must not grow around a file system that cannot)
                if !growth::ready(disk, *start).map_err(io)? {
                    return Err(FormatError::Format);
                }
                self.put(disk, false)?;
                let place = Place {
                    start: *start,
                    size: *size_bytes,
                };
                let grown = growth::grow(disk, place).map_err(io)?;
                return grown.then_some(None).ok_or(FormatError::Format);
            }
        }
        Ok(None)
    }

    /// Writes the table; `anew`: whatever began the disk goes.
    fn put(&self, disk: &mut File, anew: bool) -> Result<(), FormatError> {
        apply(disk, &self.table.steps(anew)).map_err(io)
    }

    /// Destroys the keys of the encrypted partitions: of the one at `start`, or of all.
    fn destroy_keys(&self, disk: &mut File, start: Option<u64>) -> Result<(), FormatError> {
        let sector = self.look.sector();
        let parts = self.look.table.parts().into_iter();
        let places = parts.map(|p| (p.first * sector, p.sectors * sector));
        let whole = matches!(self.look.table, Table::None).then_some((0, self.look.disk.bytes));
        for (at, size) in places.chain(whole) {
            // (a table may name more than the disk has)
            let size = size.min(self.look.disk.bytes.saturating_sub(at));
            if size >= 4096 && start.is_none_or(|start| start == at) {
                crypt::destroy_at(disk, at, size).map_err(io)?;
            }
        }
        Ok(())
    }

    /// The empty file system of a new partition, before the table names it.
    fn fill(
        &self,
        disk: &mut File,
        (start, size): (u64, u64),
        (name, fs): (&str, FileSystem),
        progress: &mut dyn FnMut(u8),
    ) -> Result<Option<Key>, FormatError> {
        let Some(password) = &self.password else {
            let mut part = Window::new(disk, start, size);
            erase_and_format(&mut part, size, name, false, fs, progress)?;
            return disk.sync_all().map(|()| None).map_err(io);
        };
        let words = password.expose();
        let sealed = Sealed::at(disk, (start, size), words, &Params::INSTALL);
        let mut sealed = sealed.map_err(io)?;
        let size = sealed.size();
        erase_and_format(&mut sealed, size, name, false, fs, &mut |_| {})?;
        sealed.finish().map(Some).map_err(io)
    }

    /// Erases the whole disk, and looks whether that happened.
    fn erase(
        &self,
        disk: &mut File,
        way: EraseWay,
        progress: &mut dyn FnMut(u8),
    ) -> Result<(), FormatError> {
        let size = self.look.disk.bytes;
        let mut own = self.look.who.erase.iter();
        let Some((_, how)) = own.find(|(w, _)| *w == way) else {
            let mut whole = Window::new(disk, 0, size);
            return format::erase(&mut whole, size, progress);
        };
        let before = samples(disk, size)?;
        care::erase(disk, *how).map_err(io)?;
        wait(disk, *how, progress)?;
        // a disk that says "done" and did nothing still shows what it had
        let after = samples(disk, size)?;
        let kept = |(b, a): (&Vec<u8>, &Vec<u8>)| b == a && b.iter().any(|x| *x != b[0]);
        match before.iter().zip(&after).any(kept) {
            true => Err(FormatError::NotErased),
            false => Ok(()),
        }
    }
}

/// Does a change at once, without the question the service asks before (`examples/platten.rs`: the
/// tests on the Ultar kernel).
pub fn change_now(
    drives: &Drives,
    wish: &ChangeDisk,
    password: Option<Secret>,
    progress: &mut dyn FnMut(u8),
) -> Result<WorkState, ChangeOutcome> {
    let mut job = Job::of(drives, wish)?;
    job.password = password;
    let done = job.change(progress);
    Ok(done.map_or_else(|state| state, |_| WorkState::Done))
}

/// Unmounts everything that lies on the disk `name`.
fn unmount(drives: &Drives, all: &KernelDisks, name: &str) -> Result<(), WorkState> {
    for place in all.places_on(name) {
        match drives.unmount(&drives.root().join("media").join(place)) {
            Ok(()) => {}
            Err(HalError::Busy) => return Err(WorkState::InUse),
            Err(_) => return Err(WorkState::Failed),
        }
    }
    Ok(())
}

/// Lets the kernel read the table of the disk `name` again.
fn read_again(drives: &Drives, name: &str) {
    if let Ok(node) = File::open(drives.disk_node(name)) {
        let _ = care::read_table_again(&node);
    }
}

/// Hands a step to the service's loop, which publishes it in `volumes.state`.
fn tell(poster: &Poster<VolumeService>, state: WorkState) {
    let _ = poster.post(Box::new(
        move |service: &mut VolumeService, bus: &Bus<'_, VolumeService>| {
            if let Some(work) = service.doing.change.as_mut() {
                work.state = state;
            }
            service.publish(bus);
        },
    ));
}

/// The places on the disk `look` where a growth was cut off after it was decided.
fn cut_off(drives: &Drives, look: &Look) -> Vec<Place> {
    let node = File::open(drives.disk_node(&look.disk.name));
    let (Ok(node), Table::Gpt(gpt)) = (node, &look.table) else {
        return Vec::new();
    };
    let sector = look.sector();
    let places = gpt.parts().into_iter().map(|p| Place {
        start: p.first * sector,
        size: p.sectors * sector,
    });
    places.filter(|p| growth::unfinished(&node, *p)).collect()
}

impl VolumeService {
    /// Whether a disk is being changed, or an administrator is being asked about it.
    pub(crate) fn changing(&self) -> bool {
        let state = self.doing.change.as_ref().map(|work| work.state);
        matches!(state, Some(WorkState::Asking | WorkState::Running(_)))
    }

    /// `volumes.disk_change`, asked by `caller`.
    pub(crate) fn change_disk(
        &mut self,
        wish: &ChangeDisk,
        caller: &str,
        bus: &Bus<'_, Self>,
    ) -> ChangeOutcome {
        if self.user.is_none() {
            return ChangeOutcome::Unknown;
        }
        if self.busy_with_drives() {
            return ChangeOutcome::Busy;
        }
        let job = match Job::of(&self.drives, wish) {
            Ok(job) => job,
            Err(outcome) => return outcome,
        };
        let (poster, caller) = (bus.poster(), caller.to_owned());
        let ledger = self.doing.ledger.clone();
        let erases = matches!(wish.what, DiskChange::Erase { .. });
        let started = bus.later(move |client| {
            let who = (caller.as_str(), &*ledger);
            let done = job.run(client, who, &mut |state| tell(&poster, state));
            let end = done
                .as_ref()
                .map_or_else(|state| *state, |_| WorkState::Done);
            if let Some(post) = jobs::disk_post(end, erases) {
                let _ = client.call(&post, CALL_TIME);
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if let Ok(Some((place, label))) = done {
                    service.opened(place, label);
                }
                service.changed(end, bus);
            })
        });
        if !started {
            return ChangeOutcome::Busy;
        }
        self.doing.change = Some(DiskWork {
            disk: wish.disk.clone(),
            what: wish.what.clone(),
            state: WorkState::Asking,
        });
        self.publish(bus);
        ChangeOutcome::Asked
    }

    fn changed(&mut self, end: WorkState, bus: &Bus<'_, Self>) {
        if let Some(work) = self.doing.change.as_mut() {
            work.state = end;
        }
        let (level, how) = match end {
            WorkState::Done => (Level::Info, "done"),
            WorkState::Refused => (Level::Info, "refused"),
            WorkState::InUse => (Level::Info, "in-use"),
            _ => (Level::Warn, "failed"),
        };
        bus.log(Record::new(level, "volumed.disk_changed").word("how", how));
        self.learn_places_anew();
        self.scan(bus);
    }

    /// A growth that a power cut interrupted is ended as soon as its disk is there.
    pub(crate) fn look_at_disks(&mut self, bus: &Bus<'_, Self>) {
        let all = self.drives.kernel_disks();
        let names = all.disks.iter().map(|d| d.name.clone()).collect();
        let before = std::mem::replace(&mut self.memory.disks, names);
        let new = |name: &str| !before.contains(name) && !self.changing();
        for disk in all.disks.iter().filter(|d| !d.system && new(&d.name)) {
            let look = Look::at(&self.drives, disk);
            let places = cut_off(&self.drives, &look);
            if places.is_empty() || unmount(&self.drives, &all, &disk.name).is_err() {
                continue;
            }
            let node = self.drives.disk_node(&disk.name);
            let open = File::options().read(true).write(true).open(node);
            let ended = open.is_ok_and(|mut disk| {
                let mut each = places.into_iter();
                each.all(|place| growth::finish(&mut disk, place).is_ok())
            });
            read_again(&self.drives, &disk.name);
            let ok = if ended { "yes" } else { "no" };
            bus.log(Record::new(Level::Warn, "volumed.growth_ended").word("ok", ok));
        }
    }
}
