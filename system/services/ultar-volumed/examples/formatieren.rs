//! `formatieren <fat32|exfat|ext4> <name> <schnell|voll> <node>`: what the service does with a
//! drive's node, without the bus (tools/kern-test/stick-formatieren.sh runs it on the Ultar kernel
//! as the service's user). `voll`: the drive is asked to drop its blocks, then every block is
//! written over.

use std::path::Path;
use ultar_bus::messages::volumes::FileSystem;
use ultar_volumed::format_job::run;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, fs, name, how, node] = &args[..] else {
        eprintln!("usage: formatieren <fat32|exfat|ext4> <name> <schnell|voll> <node>");
        std::process::exit(2);
    };
    let fs = match fs.as_str() {
        "exfat" => FileSystem::ExFat,
        "ext4" => FileSystem::Ext4,
        _ => FileSystem::Fat32,
    };
    let dropped = run(Path::new(node), name, how == "voll", fs, &mut |_| {})
        .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    println!("FORMATIERT {node} {how} verworfen:{dropped:?}");
    Ok(())
}
