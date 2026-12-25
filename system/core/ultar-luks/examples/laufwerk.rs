//! `laufwerk <befehl> <abbild> …`: the drive side of ultar-luks on image files, for the
//! counter-check with cryptsetup (tools/kern-test/luks-laufwerke.sh). The passphrase is one line on
//! standard input.
//!
//! * `oeffnen <abbild>`: prints `<version> <offset> <block> <key in hex>`;
//! * `lesen <abbild> <ziel> <bytes>`: the first bytes of the data, decrypted;
//! * `anlegen <abbild>`: makes an encrypted drive with a cheap key derivation;
//! * `vernichten <abbild>`: overwrites its keys.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::FileExt;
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
        _ => return Err("laufwerk oeffnen|lesen|anlegen|vernichten <abbild> …".into()),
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
