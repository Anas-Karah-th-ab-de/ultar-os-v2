//! Opening an existing file, making a new one and receiving a file: the part file in the
//! downloads, the whole file under its name in the folder the person chose for received
//! files (`mesh.set_inbox`) or in the downloads.

use super::*;
use ultar_bus::messages::mesh_received::inbox_folders;

/// The folder `folder` names for a received file: `None` for the downloads (empty).
fn received_into(folder: &str) -> Result<Option<(String, Vec<String>)>, Refusal> {
    if folder.is_empty() {
        return Ok(None);
    }
    inbox_folders(folder).map(Some).ok_or(Refusal::Invalid)
}

/// The `files://` URI of `name` in `folders` of `area` (each part percent-encoded).
pub(super) fn uri_of(area: &str, folders: &[String], name: &str) -> String {
    let mut uri = format!("files://{area}/");
    for part in folders
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(name))
    {
        uri.push_str(&percent_encode(part));
        uri.push('/');
    }
    uri.pop();
    uri
}

impl Handover {
    /// Opens the regular file at `place` – it must exist – with `access`: `RDONLY`, or
    /// `RDWR` for the file the person chose to edit. No link is followed.
    pub(super) fn existing(&self, place: &Place, access: OFlags) -> Result<(File, u64), Refusal> {
        let dir = self.folder_of(place)?;
        // non-blocking: a pipe planted under the name must not hold the launcher
        let flags = access | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = openat(&dir, place.name.as_str(), flags, Mode::empty())
            .map_err(|_| Refusal::Invalid)?;
        let stat = fstat(&fd).map_err(|_| Refusal::Storage)?;
        let size = u64::try_from(stat.st_size).unwrap_or(u64::MAX);
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || size > MAX_FILE_BYTES {
            return Err(Refusal::Invalid);
        }
        Ok((File::from(fd), size))
    }

    /// Makes `name` in `dir` – it must not exist – for writing only, for the person's
    /// files group.
    pub(super) fn make(&self, dir: &OwnedFd, name: &str) -> Result<File, Errno> {
        let fd = openat(dir, name, new_file_flags(), Mode::from_raw_mode(0o660))?;
        let _ = fchmod(&fd, Mode::from_raw_mode(0o660));
        let _ = fchown(&fd, None, self.group.map(Gid::from_raw));
        Ok(File::from(fd))
    }

    pub(super) fn create(&self, place: &Place) -> Result<File, Refusal> {
        let visible = !place.name.starts_with('.') && !place.name.chars().any(char::is_control);
        if !visible {
            return Err(Refusal::Invalid);
        }
        let dir = self.folder_of(place)?;
        self.make(&dir, &place.name).map_err(|error| match error {
            Errno::EXIST | Errno::LOOP | Errno::ISDIR => Refusal::Invalid,
            _ => Refusal::Storage,
        })
    }

    /// Makes the part file of a file `caller` receives; when whole it shall lie in `folder`
    /// (a folder of the person's areas as a `files://` place, empty: the downloads).
    pub fn receive(
        &self,
        caller: &str,
        name: &str,
        size: u64,
        folder: &str,
    ) -> Result<(File, FileReceiveReply), Refusal> {
        if !file_name_ok(name) || size > MAX_FILE_BYTES {
            return Err(Refusal::Invalid);
        }
        let into = received_into(folder)?;
        let dir = self.folder(RECEIVE_AREA, &[])?;
        let mut receiving = lock(&self.receiving);
        let now = Instant::now();
        receiving.open.retain(|part| {
            let fresh = now.duration_since(part.since) < STALE;
            if !fresh {
                let _ = unlinkat(&dir, part_name(part.ticket), AtFlags::empty());
            }
            fresh
        });
        if receiving.open.iter().filter(|p| p.caller == caller).count() >= MAX_RECEIVING {
            return Err(Refusal::Limit);
        }
        receiving.last_ticket += 1;
        let ticket = receiving.last_ticket;
        let file = self
            .make(&dir, &part_name(ticket))
            .map_err(|_| Refusal::Storage)?;
        receiving.open.push(Part {
            caller: caller.to_owned(),
            ticket,
            name: name.to_owned(),
            size,
            since: now,
            into,
        });
        Ok((file, FileReceiveReply { ticket }))
    }

    /// Ends the receiving of `ticket`: the whole file gets its name, anything else goes.
    pub fn keep(&self, caller: &str, ticket: u64, keep: bool) -> Result<FileKeepReply, Refusal> {
        if ticket == FILE_KEEP_ALL {
            return self.drop_all(caller, keep);
        }
        let part = {
            let mut receiving = lock(&self.receiving);
            let found = receiving
                .open
                .iter()
                .position(|p| p.ticket == ticket && p.caller == caller);
            receiving.open.swap_remove(found.ok_or(Refusal::Invalid)?)
        };
        let dir = self.folder(RECEIVE_AREA, &[])?;
        let hidden = part_name(ticket);
        let kept = if keep {
            self.name_chosen(&dir, &hidden, &part)
        } else {
            Ok(None)
        };
        if !matches!(kept, Ok(Some(_))) {
            let _ = unlinkat(&dir, hidden.as_str(), AtFlags::empty());
        }
        kept.map(|uri| FileKeepReply { uri })
    }

    /// [`FILE_KEEP_ALL`]: removes every part file `caller` still has open (its receiving
    /// ended with it). Only with `keep = false`; other callers' files stay.
    fn drop_all(&self, caller: &str, keep: bool) -> Result<FileKeepReply, Refusal> {
        if keep {
            return Err(Refusal::Invalid);
        }
        let gone: Vec<u64> = {
            let mut receiving = lock(&self.receiving);
            let (gone, kept): (Vec<Part>, Vec<Part>) = std::mem::take(&mut receiving.open)
                .into_iter()
                .partition(|p| p.caller == caller);
            receiving.open = kept;
            gone.into_iter().map(|p| p.ticket).collect()
        };
        if !gone.is_empty() {
            let dir = self.folder(RECEIVE_AREA, &[])?;
            for ticket in gone {
                let _ = unlinkat(&dir, part_name(ticket).as_str(), AtFlags::empty());
            }
        }
        Ok(FileKeepReply { uri: None })
    }

    /// Names the whole part file in the folder the person chose – opened again now, one name
    /// at a time without following a link – or in the downloads when that folder is not
    /// there (any more) or the file cannot move into it. The answer is its URI.
    fn name_chosen(
        &self,
        downloads: &OwnedFd,
        hidden: &str,
        part: &Part,
    ) -> Result<Option<String>, Refusal> {
        let chosen = part.into.as_ref().and_then(|(area, folders)| {
            let to = self.folder(area, folders).ok()?;
            Some((area, folders, to))
        });
        if let Some((area, folders, to)) = chosen {
            if let Ok(Some(name)) = self.name_part(downloads, &to, hidden, part) {
                return Ok(Some(uri_of(area, folders, &name)));
            }
        }
        let named = self.name_part(downloads, downloads, hidden, part)?;
        Ok(named.map(|name| uri_of(RECEIVE_AREA, &[], &name)))
    }

    /// Gives the whole part file in `dir` a free name in `to`. The name is taken first by
    /// making it (`O_EXCL`), then the part file moves onto that empty file of ours.
    pub(super) fn name_part(
        &self,
        dir: &OwnedFd,
        to: &OwnedFd,
        hidden: &str,
        part: &Part,
    ) -> Result<Option<String>, Refusal> {
        let stat = statat(dir, hidden, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Refusal::Storage)?;
        let whole = FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
            && u64::try_from(stat.st_size) == Ok(part.size);
        if !whole {
            return Err(Refusal::Invalid);
        }
        for n in 1..=MAX_NAMES {
            let name = numbered(&part.name, n);
            match self.make(to, &name) {
                Ok(_) => {
                    return match renameat(dir, hidden, to, name.as_str()) {
                        Ok(()) => Ok(Some(name)),
                        Err(_) => {
                            let _ = unlinkat(to, name.as_str(), AtFlags::empty());
                            Err(Refusal::Storage)
                        }
                    };
                }
                Err(Errno::EXIST) => {}
                Err(_) => return Err(Refusal::Storage),
            }
        }
        Err(Refusal::Limit)
    }

    /// What the person's choice at `place` gives an app that asked with `purpose`, and whether
    /// the file was made here (then the app may discard it while it is empty). `replace`: the
    /// person said in the Files window that the file there is to be replaced; its contents stay
    /// until the app has saved whole ([`Self::save_begin`]).
    pub(super) fn open_for(
        &self,
        purpose: Purpose,
        place: &Place,
        replace: bool,
    ) -> Result<(File, bool), Refusal> {
        let existing = |access| self.existing(place, access).map(|(file, _)| (file, false));
        match purpose {
            // a drive's file is only read (9.2f): nothing is made there
            Purpose::Save if place.drive => Err(Refusal::Invalid),
            Purpose::File => existing(OFlags::RDONLY),
            // chosen to edit where nothing can be written: for reading only, the app saves
            // into a new file (`Kept::read_only`)
            Purpose::Edit | Purpose::Several if place.drive => existing(OFlags::RDONLY),
            Purpose::Edit | Purpose::Several => {
                existing(OFlags::RDWR).or_else(|_| existing(OFlags::RDONLY))
            }
            Purpose::Save => match self.create(place) {
                Err(Refusal::Invalid) if replace => existing(OFlags::WRONLY),
                made => made.map(|file| (file, true)),
            },
            Purpose::Folder => Err(Refusal::Invalid),
        }
    }
}
