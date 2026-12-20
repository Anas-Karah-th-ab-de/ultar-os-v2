//! The system image's own keys (`[paths] image_keys`, `image_apps`): a release build signs the
//! image's system apps with a key made for that build only (tools/vm/make-vmware.sh). That key is
//! no trust anchor of the device – it counts only for a package lying directly in the image's
//! read-only app directory, which the image's verity signature already covers (DEMO-1, 20.12.2026).

use std::path::Path;

/// The image's own keys, for a package lying directly in the image's app directory and
/// nowhere else ([`crate::config::AppPaths::image_keys`]). `package` is normalised and
/// absolute (checked before), so no `..` leads out of the directory.
pub fn image_keys_for<'a>(apps: &'a crate::config::AppPaths, package: &Path) -> Option<&'a Path> {
    let (keys, dir) = (apps.image_keys.as_deref()?, apps.image_apps.as_deref()?);
    (package.parent() == Some(dir)).then_some(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_keys_count_only_in_the_image_app_directory() {
        let apps = crate::config::AppPaths {
            image_keys: Some("/usr/lib/ultar/image-keys".into()),
            image_apps: Some("/usr/lib/ultar/apps".into()),
            ..Default::default()
        };
        let keys = Some(Path::new("/usr/lib/ultar/image-keys"));
        assert_eq!(
            image_keys_for(&apps, Path::new("/usr/lib/ultar/apps/files.uap")),
            keys
        );
        // a store download, a stick, a sub-directory: never the image's keys
        for other in [
            "/data/ultar/store/office-suite.uap",
            "/media/stick/usr/lib/ultar/apps/x.uap",
            "/usr/lib/ultar/apps/sub/x.uap",
            "/usr/lib/ultar/appsx/x.uap",
        ] {
            assert_eq!(image_keys_for(&apps, Path::new(other)), None, "{other}");
        }
        let none = crate::config::AppPaths::default();
        assert_eq!(
            image_keys_for(&none, Path::new("/usr/lib/ultar/apps/files.uap")),
            None
        );
    }

}
