//! The model store on the device: parts are staged with resume, each checked by its SHA-256
//! before it counts; then every file is assembled part by part (each part removed as soon as
//! it is in the file, so the pack never takes twice its space), checked as a whole, synced and
//! renamed into place. A crash at any point leaves either the old state or a state the next
//! run continues from.
//!
//! ```text
//! <root>/.staging/<pack-id>/<part-sha>            checked part
//! <root>/.staging/<pack-id>/<part-sha>.partial    part being received (resume point = its length)
//! <root>/<folder>/.<name>.tmp                     file being assembled
//! <root>/<folder>/<name>                          installed file (0644; llm/ for ultar-llm, voice/ for ultar-voiced)
//! <root>/installed.toml                           the installed packs (see [`Installed`], files)
//! ```

use crate::manifest::{plain_name, Manifest};
use crate::source::Source;
use crate::Error;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Name of the record of installed packs.
pub const RECORD: &str = "installed.toml";
/// Read/write buffer.
const BUF: usize = 1 << 20;

/// One part still to receive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRef {
    /// Index of the file in the manifest.
    pub file: usize,
    /// Index of the part in the file.
    pub part: usize,
    /// Its SHA-256 (also its name in the source).
    pub sha256: String,
    /// Its length.
    pub len: u64,
    /// Bytes of it already received (resume from here).
    pub have: u64,
}

/// An installed pack as the record keeps it: its manifest went with the drive. What a version
/// before 26 December 2026 installed has only id, version, tier and files there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Installed {
    /// Its id.
    pub id: String,
    /// Its version.
    pub version: String,
    /// Its tier (`klein`).
    pub tier: String,
    /// Its names by language.
    pub names: BTreeMap<String, String>,
    /// The licences of its files.
    pub licence: String,
    /// Memory it needs in megabytes.
    pub ram_mb: u64,
    /// Bytes of its files on this device.
    pub size: u64,
}

/// Progress: bytes of the pack present so far, bytes in total.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

/// The model store below `root` (by default `/data/ultar/models`).
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

fn hash_file(path: &Path) -> Result<(u64, String), Error> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BUF];
    let mut n = 0u64;
    loop {
        let r = f.read(&mut buf)?;
        if r == 0 {
            break;
        }
        h.update(&buf[..r]);
        n += r as u64;
    }
    Ok((n, hex::encode(h.finalize())))
}

#[cfg(unix)]
fn readable(path: &Path, dir: bool) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if dir { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[cfg(not(unix))]
fn readable(_path: &Path, _dir: bool) -> Result<(), Error> {
    Ok(())
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

impl Store {
    /// The store below `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn staging(&self, m: &Manifest) -> PathBuf {
        self.root.join(".staging").join(&m.id)
    }

    /// Where a file of the pack is installed.
    pub fn target(&self, m: &Manifest, file: usize) -> PathBuf {
        let f = &m.files[file];
        self.root.join(f.role.folder()).join(&f.name)
    }

    fn tmp(&self, m: &Manifest, file: usize) -> PathBuf {
        let f = &m.files[file];
        self.root
            .join(f.role.folder())
            .join(format!(".{}.tmp", f.name))
    }

    /// Whether the record says this pack in this version is installed.
    pub fn installed(&self, m: &Manifest) -> bool {
        let same = |p: &Installed| p.id == m.id && p.version == m.version;
        self.record().iter().any(same)
    }

    /// The installed packs, from the record.
    pub fn record(&self) -> Vec<Installed> {
        let table = self.read_table();
        let packs = table.iter().filter(|(id, _)| plain_name(id));
        packs.filter_map(|(id, e)| self.entry(id, e)).collect()
    }

    fn entry(&self, id: &str, entry: &toml::Value) -> Option<Installed> {
        let text = |name: &str| entry.get(name).and_then(toml::Value::as_str);
        let names = entry.get("names").and_then(toml::Value::as_table);
        let names = names.into_iter().flatten();
        let ram = entry.get("ram_mb").and_then(toml::Value::as_integer);
        Some(Installed {
            id: id.to_owned(),
            version: text("version")?.to_owned(),
            tier: text("tier").unwrap_or_default().to_owned(),
            names: names
                .filter_map(|(lang, name)| Some((lang.clone(), name.as_str()?.to_owned())))
                .collect(),
            licence: text("licence").unwrap_or_default().to_owned(),
            ram_mb: ram.and_then(|mb| u64::try_from(mb).ok()).unwrap_or(0),
            size: self.installed_bytes(id),
        })
    }

    /// How many leading parts of file `i` are already in its assembly file (they need not be
    /// received again; the whole-file check at the end covers them).
    fn assembled_parts(&self, m: &Manifest, i: usize) -> usize {
        let len = fs::metadata(self.tmp(m, i)).map(|x| x.len()).unwrap_or(0);
        let f = &m.files[i];
        let mut sum = 0;
        for p in 0..f.parts.len() {
            if sum == len {
                return p;
            }
            sum += f.part_len(p, m.part_size);
        }
        if sum == len {
            f.parts.len()
        } else {
            0
        }
    }

    /// The parts still to receive (in order), each with what of it is already there.
    pub fn missing(&self, m: &Manifest) -> Vec<PartRef> {
        if self.installed(m) {
            return Vec::new();
        }
        let dir = self.staging(m);
        let mut out = Vec::new();
        for (i, f) in m.files.iter().enumerate() {
            if self.file_done(m, i) {
                continue;
            }
            let skip = self.assembled_parts(m, i);
            for (p, sha) in f.parts.iter().enumerate().skip(skip) {
                if dir.join(sha).is_file() {
                    continue;
                }
                let have = fs::metadata(dir.join(format!("{sha}.partial")))
                    .map(|x| x.len())
                    .unwrap_or(0);
                let len = f.part_len(p, m.part_size);
                out.push(PartRef {
                    file: i,
                    part: p,
                    sha256: sha.clone(),
                    len,
                    have: have.min(len),
                });
            }
        }
        out
    }

    fn mark(&self, m: &Manifest, file: usize) -> PathBuf {
        let f = &m.files[file];
        self.root
            .join(f.role.folder())
            .join(format!(".{}.sha256", f.name))
    }

    /// A file counts as done when it is in place with its size and its mark names the pinned
    /// hash (written only after the whole-file check and the rename), and no assembly is pending.
    fn file_done(&self, m: &Manifest, i: usize) -> bool {
        let f = &m.files[i];
        fs::metadata(self.target(m, i)).is_ok_and(|x| x.len() == f.size)
            && fs::read_to_string(self.mark(m, i)).is_ok_and(|t| t.trim() == f.sha256)
            && !self.tmp(m, i).exists()
    }

    /// Bytes of the pack still to receive.
    pub fn remaining(&self, m: &Manifest) -> u64 {
        self.missing(m).iter().map(|p| p.len - p.have).sum()
    }

    /// Receives one part from `from` (which yields the bytes from `part.have` on), appends them
    /// to its `.partial`, then checks the whole part; a part that does not hash right is deleted.
    pub fn receive(
        &self,
        m: &Manifest,
        part: &PartRef,
        from: &mut dyn Read,
        prog: Progress,
    ) -> Result<(), Error> {
        let dir = self.staging(m);
        fs::create_dir_all(&dir)?;
        let partial = dir.join(format!("{}.partial", part.sha256));
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)?;
        let mut have = f.metadata()?.len();
        if have != part.have {
            return Err(Error::SizeMismatch(format!("{} resume point", part.sha256)));
        }
        let total = m.total_size();
        let base = total - self.remaining(m);
        let mut buf = vec![0u8; BUF];
        while have < part.len {
            let want = ((part.len - have) as usize).min(BUF);
            let r = from.read(&mut buf[..want])?;
            if r == 0 {
                break;
            }
            f.write_all(&buf[..r])?;
            have += r as u64;
            prog(base + (have - part.have), total);
        }
        f.sync_all()?;
        drop(f);
        if have != part.len {
            return Err(Error::Missing(format!("{} ended early", part.sha256)));
        }
        let (n, sha) = hash_file(&partial)?;
        if n != part.len || sha != part.sha256 {
            let _ = fs::remove_file(&partial);
            return Err(Error::HashMismatch(format!("part {}", part.sha256)));
        }
        fs::rename(&partial, dir.join(&part.sha256))?;
        sync_dir(&dir);
        Ok(())
    }

    /// Receives every missing part from `source`.
    pub fn fetch(&self, m: &Manifest, source: &dyn Source, prog: Progress) -> Result<(), Error> {
        for part in self.missing(m) {
            let mut r = source.open(&part.sha256, part.have)?;
            self.receive(m, &part, &mut r, prog)?;
        }
        Ok(())
    }

    /// Assembles every file from its checked parts, checks it whole, syncs and renames it into
    /// place, and records the pack. Each part is removed once it is in the file.
    pub fn assemble(&self, m: &Manifest) -> Result<(), Error> {
        if !self.missing(m).is_empty() {
            return Err(Error::Missing("parts not all received".into()));
        }
        let dir = self.staging(m);
        for (i, f) in m.files.iter().enumerate() {
            if self.file_done(m, i) {
                continue;
            }
            let folder = self.root.join(f.role.folder());
            fs::create_dir_all(&folder)?;
            readable(&folder, true)?;
            let tmp = self.tmp(m, i);
            let skip = self.assembled_parts(m, i);
            let mut out = OpenOptions::new().create(true).append(true).open(&tmp)?;
            let mut buf = vec![0u8; BUF];
            for sha in f.parts.iter().skip(skip) {
                let p = dir.join(sha);
                let mut src = File::open(&p)?;
                loop {
                    let r = src.read(&mut buf)?;
                    if r == 0 {
                        break;
                    }
                    out.write_all(&buf[..r])?;
                }
                out.sync_data()?;
                fs::remove_file(&p)?;
            }
            out.sync_all()?;
            drop(out);
            let (n, sha) = hash_file(&tmp)?;
            if n != f.size || sha != f.sha256 {
                let _ = fs::remove_file(&tmp);
                return Err(Error::HashMismatch(format!("file {}", f.name)));
            }
            readable(&tmp, false)?;
            let _ = fs::remove_file(self.mark(m, i));
            fs::rename(&tmp, self.target(m, i))?;
            fs::write(self.mark(m, i), format!("{}\n", f.sha256))?;
            sync_dir(&folder);
        }
        self.write_record(m)?;
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    fn read_table(&self) -> toml::Table {
        fs::read_to_string(self.root.join(RECORD))
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or_default()
    }

    /// The files the record lists for the pack `id` (`<folder>/<name>`, as written).
    fn files_of(table: &toml::Table, id: &str) -> Vec<String> {
        let files = table.get(id).and_then(|e| e.get("files"));
        let files = files
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default();
        files
            .iter()
            .filter_map(|f| f.as_str().map(str::to_owned))
            .collect()
    }

    /// The installed file `listed` (`<folder>/<name>` from the record) below the root – only a
    /// folder a role writes to and a plain file name; anything else is never touched.
    fn listed_file(&self, listed: &str) -> Option<PathBuf> {
        let (folder, name) = listed.rsplit_once('/')?;
        let folders = ["llm", "voice", "voice/npu"];
        (folders.contains(&folder) && plain_name(name)).then(|| self.root.join(folder).join(name))
    }

    /// Bytes of the files the record lists for the installed pack `id` (0: not installed).
    pub fn installed_bytes(&self, id: &str) -> u64 {
        let table = self.read_table();
        Self::files_of(&table, id)
            .iter()
            .filter_map(|listed| self.listed_file(listed))
            .filter_map(|file| fs::metadata(file).ok())
            .map(|meta| meta.len())
            .sum()
    }

    /// Removes the installed pack `id`: its files (with their marks) that no other installed
    /// pack lists, then its line in the record. `Ok(false)`: it is not installed. Files a pack
    /// shares with another installed pack stay.
    pub fn remove(&self, id: &str) -> Result<bool, Error> {
        let mut table = self.read_table();
        if !plain_name(id) || !table.contains_key(id) {
            return Ok(false);
        }
        let others: std::collections::BTreeSet<String> = table
            .keys()
            .filter(|other| *other != id)
            .flat_map(|other| Self::files_of(&table, other))
            .collect();
        for listed in Self::files_of(&table, id) {
            if others.contains(&listed) {
                continue;
            }
            let Some(file) = self.listed_file(&listed) else {
                continue;
            };
            // the record line goes only after every file is gone: a crash in between leaves
            // the pack listed, and removing it again finishes the work
            match fs::remove_file(&file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            if let (Some(folder), Some(name)) = (file.parent(), file.file_name()) {
                let mark = folder.join(format!(".{}.sha256", name.to_string_lossy()));
                let _ = fs::remove_file(mark);
                sync_dir(folder);
            }
        }
        table.remove(id);
        self.write_table(&table)?;
        Ok(true)
    }

    fn write_record(&self, m: &Manifest) -> Result<(), Error> {
        let mut table = self.read_table();
        let mut entry = toml::Table::new();
        entry.insert("version".into(), m.version.clone().into());
        entry.insert("tier".into(), m.tier.id().into());
        // (the manifest goes with the drive: what the person is shown of the pack stays here)
        entry.insert("licence".into(), m.licences().into());
        let ram = i64::try_from(m.needs.ram_mb).unwrap_or(i64::MAX);
        entry.insert("ram_mb".into(), ram.into());
        let names = m.name.iter().map(|(l, n)| (l.clone(), n.clone().into()));
        entry.insert("names".into(), names.collect::<toml::Table>().into());
        let files: Vec<toml::Value> = (0..m.files.len())
            .map(|i| {
                let f = &m.files[i];
                format!("{}/{}", f.role.folder(), f.name).into()
            })
            .collect();
        entry.insert("files".into(), files.into());
        table.insert(m.id.clone(), entry.into());
        self.write_table(&table)
    }

    fn write_table(&self, table: &toml::Table) -> Result<(), Error> {
        let path = self.root.join(RECORD);
        let tmp = self.root.join(format!(".{RECORD}.tmp"));
        let mut f = File::create(&tmp)?;
        f.write_all(toml::to_string(table).unwrap_or_default().as_bytes())?;
        f.sync_all()?;
        drop(f);
        readable(&tmp, false)?;
        fs::rename(&tmp, &path)?;
        sync_dir(&self.root);
        Ok(())
    }
}

/// Seeks a freshly opened file to `offset` (helper for sources).
pub fn open_at(path: &Path, offset: u64) -> Result<File, Error> {
    let mut f = File::open(path).map_err(|_| Error::Missing(path.display().to_string()))?;
    f.seek(SeekFrom::Start(offset))?;
    Ok(f)
}
