//! A chosen place – a file or a folder, stored as its path – as the person reads it: the name of
//! the area or of the drive and the folders below it ("Documents › Contracts"), with everything in
//! their names to be seen.

use crate::service::system::Drive;
use ultar_bus::messages::settings::{PanelInfo, SettingValue};
use ultar_bus::messages::volumes::{Mounted, VolumesState};
use ultar_bus::messages::volumes_names::some_drive;
use ultar_i18n::units::drive_name;
use ultar_i18n::{plain_name, Translator};

/// Where the person's areas are on the device.
const AREAS: &str = "/data/ultar/areas/";
/// Where the Ultar kernel mounts the drives, under names of its own (`usb0-2048`).
const DRIVES: &str = "/media/";
/// Where the drive service mounts them on Linux: below the person, each under its label.
const LABELLED: &str = "/run/ultar/media/";

fn parts(rest: &str) -> Vec<String> {
    let parts = rest.split('/').filter(|p| !p.is_empty());
    parts.map(|p| plain_name(p).into_owned()).collect()
}

/// `path` in words; one from elsewhere is shown as it is.
pub fn place_text(path: &str, drives: &[Drive], tr: &Translator) -> String {
    let mut named = Vec::new();
    if let Some(rest) = path.strip_prefix(AREAS) {
        named = parts(rest);
        if let Some(area) = named.first_mut() {
            let key = format!("app.settings.place.{area}");
            if tr.has(&key) {
                *area = tr.t(&key).into_owned();
            }
        }
    } else if let Some(rest) = path.strip_prefix(DRIVES) {
        named = parts(rest);
        if let Some(folder) = named.first_mut() {
            let drive = drives.iter().find(|d| d.folder == *folder);
            *folder = match drive {
                Some(d) => drive_name(d.kind.word(), &d.name, d.total_bytes, tr),
                // (pulled out: it is just a drive)
                None => some_drive(folder, tr),
            };
        }
    } else if let Some(rest) = path.strip_prefix(LABELLED) {
        named = parts(rest).into_iter().skip(1).collect();
    }
    match named.is_empty() {
        true => path.to_owned(),
        false => named.join(" › "),
    }
}

/// The mounted ones of `drives` as the drive service tells of them, for words that are made
/// elsewhere.
pub fn as_told(drives: &[Drive]) -> VolumesState {
    let mounted = drives.iter().filter(|d| !d.folder.is_empty());
    let one = |d: &Drive| Mounted {
        id: format!("kern:{}", d.folder),
        uri: format!("file://{DRIVES}{}", d.folder),
        kind: d.kind,
        label: d.name.clone(),
        size_bytes: d.total_bytes,
        ..Mounted::default()
    };
    VolumesState {
        mounted: mounted.map(one).collect(),
        ..VolumesState::default()
    }
}

/// Whether a setting names a place on a drive that is not among `drives`.
pub fn on_another_drive(panels: &[PanelInfo], drives: &[Drive]) -> bool {
    let another = |path: &String| {
        let folder = path.strip_prefix(DRIVES).and_then(|p| p.split('/').next());
        folder.is_some_and(|folder| !drives.iter().any(|d| d.folder == folder))
    };
    let mut items = panels.iter().flat_map(|p| &p.items);
    items.any(|item| match &item.value {
        SettingValue::Text(path) => another(path),
        SettingValue::List(paths) => paths.iter().any(another),
        _ => false,
    })
}
