//! `formatieren <fat32|exfat|ext4> <name> <node>`: the service's new file system on a drive's node, without
//! the bus (tools/kern-test/stick-formatieren.sh runs it on the Ultar kernel as the service's user).
#![allow(clippy::unwrap_used)]

use std::io::{Seek, SeekFrom};
use ultar_bus::messages::volumes::FileSystem;
use ultar_volumed::format::erase_and_format;

fn main() {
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
    let mut drive = open.unwrap();
    let size = drive.seek(SeekFrom::End(0)).unwrap();
    erase_and_format(&mut drive, size, name, false, fs, &mut |_| {}).unwrap();
    drive.sync_all().unwrap();
    println!("FORMATIERT {node} {size}");
}
