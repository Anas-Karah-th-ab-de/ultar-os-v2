//! `formatieren <fat32|exfat|ext4> <name> <node>`: the service's new file system on a drive's node, without
//! the bus (tools/kern-test/stick-formatieren.sh runs it on the Ultar kernel as the service's user).

use std::io::{Seek, SeekFrom};
use ultar_bus::messages::volumes::FileSystem;
use ultar_volumed::format::erase_and_format;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, fs, name, node] = &args[..] else {
        eprintln!("usage: formatieren <fat32|exfat|ext4> <name> <node>");
        std::process::exit(2);
    };
    let fs = match fs.as_str() {
        "exfat" => FileSystem::ExFat,
        "ext4" => FileSystem::Ext4,
        _ => FileSystem::Fat32,
    };
    let open = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(node);
    let mut drive = open?;
    let size = drive.seek(SeekFrom::End(0))?;
    erase_and_format(&mut drive, size, name, false, fs, &mut |_| {})
        .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    drive.sync_all()?;
    println!("FORMATIERT {node} {size}");
    Ok(())
}
