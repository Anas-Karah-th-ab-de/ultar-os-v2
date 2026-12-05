//! Opening an existing file, making a new one and receiving a file into the downloads (moved unchanged out of `handover.rs`).

use super::*;

impl Handover {
    /// Opens the regular file at `place` – it must exist – with `access`: `RDONLY`, or
    /// `RDWR` for the file the person chose to edit. No link is followed.
    pub(super) fn existing(&self, place: &Place, access: OFlags) -> Result<(File, u64), Refusal> {
        let dir = self.folder(&place.area, &place.folders)?;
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
        let dir = self.folder(&place.area, &place.folders)?;
        self.make(&dir, &place.name).map_err(|error| match error {
            Errno::EXIST | Errno::LOOP | Errno::ISDIR => Refusal::Invalid,
            _ => Refusal::Storage,
        })
    }

    /// Makes the part file of a file `caller` receives.
    pub fn receive(
        &self,
        caller: &str,
        name: &str,
        size: u64,
    ) -> Result<(File, FileReceiveReply), Refusal> {
        if !file_name_ok(name) || size > MAX_FILE_BYTES {
            return Err(Refusal::Invalid);
        }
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
        });
        Ok((file, FileReceiveReply { ticket }))
    }

    /// Ends the receiving of `ticket`: the whole file gets its name, anything else goes.
    pub fn keep(&self, caller: &str, ticket: u64, keep: bool) -> Result<FileKeepReply, Refusal> {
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
            self.name_part(&dir, &hidden, &part)
        } else {
            Ok(None)
        };
        if !matches!(kept, Ok(Some(_))) {
            let _ = unlinkat(&dir, hidden.as_str(), AtFlags::empty());
        }
        kept.map(|name| FileKeepReply {
            uri: name.map(|n| format!("files://{RECEIVE_AREA}/{}", percent_encode(&n))),
        })
    }

    /// Gives the whole part file a free name. The name is taken first by making it
    /// (`O_EXCL`), then the part file moves onto that empty file of ours.
    pub(super) fn name_part(
        &self,
        dir: &OwnedFd,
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
            match self.make(dir, &name) {
                Ok(_) => {
                    return match renameat(dir, hidden, dir, name.as_str()) {
                        Ok(()) => Ok(Some(name)),
                        Err(_) => {
                            let _ = unlinkat(dir, name.as_str(), AtFlags::empty());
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

    /// What the person's choice at `place` gives an app that asked with `purpose`.
    pub(super) fn open_for(&self, purpose: Purpose, place: &Place) -> Result<File, Refusal> {
        match purpose {
            Purpose::File => self.existing(place, OFlags::RDONLY).map(|(file, _)| file),
            Purpose::Edit => self.existing(place, OFlags::RDWR).map(|(file, _)| file),
            Purpose::Save => self.create(place),
            Purpose::Folder => Err(Refusal::Invalid),
        }
    }
}
