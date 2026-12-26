//! `laufwerk <befehl> <abbild> …`: the drive side of ultar-luks on image files, for the
//! counter-check with cryptsetup (tools/kern-test/luks-laufwerke.sh). The passphrase is one line on
//! standard input.
//!
//! * `oeffnen <abbild>`: prints `<version> <offset> <block> <key in hex>`;
//! * `lesen <abbild> <ziel> <bytes>`: the first bytes of the data, decrypted;
//! * `anlegen <abbild>`: makes an encrypted drive with a cheap key derivation;
//! * `vernichten <abbild>`: overwrites its keys;
//! * `wachsen <abbild>`: the file system in a data partition with checksums per block
//!   (`ultar-luks format --pruefsumme`) grows to it, as the installer does after its copy
//!   (tools/kern-test/gebraucht.sh); prints its size in bytes.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::FileExt;
use ultar_integritaet::{platz_schreiben, Fehler, Integritaet, Platte, Plattenfehler, Stand};
use ultar_luks::pruefsumme::{self, Xts};
use ultar_luks::{Error, Params, Sectors};

type Said = Result<(), Box<dyn std::error::Error>>;

fn main() -> Said {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let open = |name: &str| OpenOptions::new().read(true).write(true).open(name);
    match words[..] {
        ["oeffnen", image] => {
            let file = File::open(image)?;
            let v = volume(&file)?;
            let mut head = [0u8; 8];
            file.read_exact_at(&mut head, 0)?;
            let version = ultar_luks::version(&head).unwrap_or(0);
            let key: String = v.key.iter().map(|b| format!("{b:02x}")).collect();
            println!("{version} {} {} {key}", v.offset, v.block);
        }
        ["lesen", image, to, bytes] => {
            let file = File::open(image)?;
            let v = volume(&file)?;
            let mut data = vec![0u8; bytes.parse()?];
            file.read_exact_at(&mut data, v.offset)?;
            let sectors = Sectors::of(&v.key).ok_or("key")?;
            sectors.decrypt_blocks(0, u64::from(v.block), &mut data);
            File::create(to)?.write_all(&data)?;
        }
        ["anlegen", image] => {
            let made = ultar_luks::format(pass()?.as_bytes(), &Params::TEST)?;
            open(image)?.write_all_at(&made.metadata, 0)?;
        }
        ["vernichten", image] => {
            let mut file = open(image)?;
            let size = file.metadata()?.len();
            println!("{}", ultar_luks::destroy_keys(&mut file, size)?);
        }
        ["wachsen", image] => println!("{}", grown(&open(image)?)?),
        _ => return Err("laufwerk oeffnen|lesen|anlegen|vernichten|wachsen <abbild> …".into()),
    }
    Ok(())
}

fn pass() -> std::io::Result<String> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches('\n').to_owned())
}

fn volume(file: &File) -> Result<ultar_luks::Volume, Box<dyn std::error::Error>> {
    let pass = pass()?;
    let mut read =
        |at: u64, buf: &mut [u8]| file.read_exact_at(buf, at).map_err(|e| Error::Io(e.kind()));
    Ok(ultar_luks::open_drive(&mut read, pass.as_bytes())?)
}

/// The data segment of an image file, from byte `.1` on.
struct Segment<'a>(&'a File, u64);

impl Platte for Segment<'_> {
    fn lesen(&mut self, sector: u64, buf: &mut [u8]) -> Result<(), Plattenfehler> {
        let at = self.1 + sector * 512;
        self.0.read_exact_at(buf, at).map_err(|_| Plattenfehler)
    }
    fn schreiben(&mut self, sector: u64, buf: &[u8]) -> Result<(), Plattenfehler> {
        let at = self.1 + sector * 512;
        self.0.write_all_at(buf, at).map_err(|_| Plattenfehler)
    }
    fn sichern(&mut self) -> Result<(), Plattenfehler> {
        Ok(())
    }
}

/// The segment as its file system sees it: every sector through its mark, as in the installer.
struct Checked<'a> {
    segment: Segment<'a>,
    marks: Integritaet,
    sectors: Sectors,
}

fn refused(e: Fehler) -> std::io::Error {
    std::io::Error::other(format!("{e:?}"))
}

impl ultar_ext4grow::Disk for Checked<'_> {
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let xts = Xts(&self.sectors);
        self.marks
            .lesen(&mut self.segment, &xts, off / 512, buf, &mut [])
            .map_err(refused)
    }
    fn write_at(&mut self, off: u64, buf: &[u8]) -> std::io::Result<()> {
        let xts = Xts(&self.sectors);
        let mut room = vec![0u8; platz_schreiben(off / 512, buf.len() as u64 / 512)];
        let mut stand = Stand::neu([]);
        self.marks
            .schreiben(
                &mut self.segment,
                &xts,
                off / 512,
                buf,
                &mut room,
                &mut stand,
            )
            .map_err(refused)
    }
}

/// The file system behind the checksums of `file` grows to the partition; its size in bytes.
fn grown(file: &File) -> Result<u64, Box<dyn std::error::Error>> {
    let mut read =
        |at: u64, buf: &mut [u8]| file.read_exact_at(buf, at).map_err(|e| Error::Io(e.kind()));
    let v = ultar_luks::open(&mut read, pass()?.as_bytes())?;
    let mut head = [0u8; 512];
    file.read_exact_at(&mut head, v.offset)?;
    let marks = pruefsumme::oeffnen(&v.key, &head).ok_or("no checksums per block")?;
    let bytes = marks.sektoren() * 512;
    let mut disk = Checked {
        segment: Segment(file, v.offset),
        marks,
        sectors: Sectors::from_key(&v.key),
    };
    match ultar_ext4grow::grow(&mut disk, bytes)? {
        ultar_ext4grow::Outcome::Grown { .. } => {}
        other => return Err(format!("{other:?}").into()),
    }
    let mut sb = [0u8; 1024];
    ultar_ext4grow::Disk::read_at(&mut disk, 1024, &mut sb)?;
    let word = |at: usize| {
        let bytes = sb[at..at + 4].iter().rev();
        bytes.fold(0, |n, b| n << 8 | u64::from(*b))
    };
    Ok(word(4) << (10 + word(24)))
}
