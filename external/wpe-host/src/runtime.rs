//! What the host reads from the device before WebKit starts, and what it leaves in the
//! environment for WebKit and the processes WebKit starts.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::args::Args;

/// The variable the sound output of the page processes reads its socket from
/// (`system/hal/ultar-hal-wpe/gst/ultaraudiosink.c`).
pub const AUDIO_SOCKET_VARIABLE: &str = "ULTAR_AUDIO_SOCKET";

/// The environment of WebKit, as (name, value); `None` takes the variable away. Pages are
/// painted by the CPU into shared memory (tools/ultar-web-br, patch 0002), the caches of
/// WebKit and GStreamer stay in the profile, and the sound of pages goes to the socket the
/// browser named – without one the variable is removed, so nothing inherited is played to.
/// Run from a bundle (`bundle`, its root), the libraries WebKit loads by name at run time
/// come from the bundle only (see [`bundle_root`]).
pub fn environment(args: &Args, bundle: Option<&Path>) -> Vec<(&'static str, Option<OsString>)> {
    // WebKit keeps its layer compositor and draws with Skia on the CPU into shared memory. With
    // compositing switched off (tools/ultar-web-br patch 0002, the first way) a page with video,
    // which needs a layer of its own, ended its page process as soon as the video began (seen
    // on the TV box, 12.12.2026). ULTAR_WEB_COMPOSITING=0 goes back to that way for a test.
    let off = std::env::var_os("ULTAR_WEB_COMPOSITING").is_some_and(|v| v == "0");
    let mut env = if off {
        vec![(
            "WEBKIT_DISABLE_HARDWARE_ACCELERATION",
            Some(OsString::from("1")),
        )]
    } else {
        vec![
            ("WEBKIT_DISABLE_HARDWARE_ACCELERATION", None),
            (
                "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
                Some(OsString::from("1")),
            ),
        ]
    };
    if let Some(profile) = &args.profile {
        // the user of the engine need not be in the user database (an app's own id on the
        // box is not): without HOME, GLib asks that database for the home folder and falls
        // back to `/`; so the profile is the home and every XDG folder lies inside it
        env.push(("HOME", Some(profile.clone().into())));
        env.push(("XDG_CONFIG_HOME", Some(profile.join("xdg-config").into())));
        env.push(("XDG_CACHE_HOME", Some(profile.join("xdg-cache").into())));
        env.push(("XDG_DATA_HOME", Some(profile.join("xdg-data").into())));
    }
    let sound = args.audio_socket.clone().map(OsString::from);
    env.push((AUDIO_SOCKET_VARIABLE, sound));
    if let Some(root) = bundle {
        env.extend(bundle_environment(root, args.profile.as_deref()));
        let probe = |p: &Path| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(p)
                .is_ok()
        };
        let choice = std::env::var_os("ULTAR_WEB_GPU").or_else(|| {
            let file = args.profile.as_ref()?.join("gpu");
            std::fs::read_to_string(file).ok().map(|s| s.trim().into())
        });
        if gpu_mode(root, choice.as_deref(), &|p| p.is_file(), &probe) {
            env.extend(gpu_environment(root));
        } else {
            env.push(("ULTAR_WEB_GPU", None));
        }
    }
    env
}

/// Whether pages are rendered by the graphics processor – the Mali-400 of the TV box through
/// Ultar's own driver (`system/hal/ultar-hal-mali`, preloaded into WebKit's processes) and Mesa's
/// lima driver of the bundle. `choice` ("1"/"0", from `ULTAR_WEB_GPU` or the file `gpu` in the
/// profile) decides; without one, whenever the bundle carries the driver and the chip's device
/// opens (`/dev/mali`).
pub fn gpu_mode(
    root: &Path,
    choice: Option<&std::ffi::OsStr>,
    is_file: &dyn Fn(&Path) -> bool,
    opens: &dyn Fn(&Path) -> bool,
) -> bool {
    match choice.map(|c| c.to_string_lossy().into_owned()).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => {
            is_file(&root.join("lib/libultar_hal_mali.so"))
                && opens(Path::new(ultar_hal_gfx::MALI_DEVICE))
        }
    }
}

/// Skia on the graphics processor, the driver preloaded, Mesa's loader pointed into the bundle.
fn gpu_environment(root: &Path) -> Vec<(&'static str, Option<OsString>)> {
    let at = |rel: &str| Some(root.join(rel).into_os_string());
    vec![
        ("ULTAR_WEB_GPU", Some(OsString::from("1"))),
        ("WEBKIT_SKIA_ENABLE_CPU_RENDERING", None),
        ("LD_PRELOAD", at("lib/libultar_hal_mali.so")),
        ("GBM_BACKENDS_PATH", at("lib/gbm")),
        ("LIBGL_DRIVERS_PATH", at("lib/dri")),
        ("MESA_LOADER_DRIVER_OVERRIDE", Some(OsString::from("lima"))),
    ]
}

/// The bundle the program runs from: `<root>/libexec/ultar-web-engine` with `lib/` and the
/// bundle's font configuration beside it (`/usr/lib/ultar/web` on the TV box). Its programs
/// and libraries find each other through their run path (set when the bundle is made); what a
/// library looks up by a path of its own is named in the environment instead. `None` for a
/// program elsewhere (a development build): then nothing is changed.
pub fn bundle_root(
    exe: &Path,
    is_dir: &dyn Fn(&Path) -> bool,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let libexec = exe.parent()?;
    if libexec.file_name()? != "libexec" {
        return None;
    }
    let root = libexec.parent()?;
    (is_dir(&root.join("lib")) && is_file(&root.join("etc/fonts/fonts.conf")))
        .then(|| root.to_path_buf())
}

/// What WebKit's libraries look up by a path of their own, all inside the bundle and never
/// from outside: GStreamer's plug-ins (only the bundle's, the sound output among them; the
/// registry in the profile, not in a folder others can write), GIO's modules (TLS for every
/// HTTPS connection), the fonts, the keyboard descriptions and the MIME database.
fn bundle_environment(
    root: &Path,
    profile: Option<&Path>,
) -> Vec<(&'static str, Option<OsString>)> {
    let at = |rel: &str| Some(root.join(rel).into_os_string());
    let mut env = vec![
        ("GST_PLUGIN_SYSTEM_PATH_1_0", at("lib/gstreamer-1.0")),
        ("GST_PLUGIN_PATH_1_0", None),
        ("GST_PLUGIN_PATH", None),
        (
            "GST_PLUGIN_SCANNER_1_0",
            at("libexec/gstreamer-1.0/gst-plugin-scanner"),
        ),
        ("GIO_MODULE_DIR", at("lib/gio/modules")),
        ("GIO_EXTRA_MODULES", None),
        ("FONTCONFIG_FILE", at("etc/fonts/fonts.conf")),
        ("FONTCONFIG_PATH", at("etc/fonts")),
        ("XKB_CONFIG_ROOT", at("share/X11/xkb")),
        // the MIME database (the type of a download) and other shared data
        ("XDG_DATA_DIRS", at("share")),
    ];
    let registry = profile.map(|p| {
        p.join("xdg-cache/gstreamer-1.0/registry.bin")
            .into_os_string()
    });
    env.push(("GST_REGISTRY_1_0", registry));
    env
}

/// The memory a page process may use, in MiB, from the text of `/proc/meminfo`: two fifths of
/// the device's memory, at least 192 and at most 2048. Above it WebKit ends the page process
/// (the tab shows that the page crashed) instead of the kernel ending something at random. On
/// the TV box with 1 GiB that is about 400 MiB. 0 (no limit) when the text names no total.
pub fn page_memory_limit_mb(meminfo: &str) -> u32 {
    let total_kb = meminfo.lines().find_map(|line| {
        let rest = line.strip_prefix("MemTotal:")?;
        rest.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()
    });
    match total_kb {
        Some(kb) if kb > 0 => (kb / 1024 * 2 / 5).clamp(192, 2048) as u32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(env: &[(&'static str, Option<OsString>)], name: &str) -> Option<Option<String>> {
        let (_, value) = env.iter().find(|(n, _)| *n == name)?;
        Some(value.as_ref().map(|v| v.to_string_lossy().into_owned()))
    }

    #[test]
    fn the_sound_socket_of_the_browser_reaches_the_page_processes() {
        let args = Args {
            profile: Some("/p".into()),
            audio_socket: Some("/run/ultar/audio/app.browser.sock".into()),
            direct: true,
            ..Args::default()
        };
        let env = environment(&args, None);
        assert_eq!(
            value(&env, AUDIO_SOCKET_VARIABLE),
            Some(Some("/run/ultar/audio/app.browser.sock".into()))
        );
        assert_eq!(
            value(&env, "XDG_CACHE_HOME"),
            Some(Some("/p/xdg-cache".into()))
        );
        assert_eq!(value(&env, "HOME"), Some(Some("/p".into())));
        assert_eq!(
            value(&env, "XDG_CONFIG_HOME"),
            Some(Some("/p/xdg-config".into()))
        );
        assert_eq!(
            value(&env, "WEBKIT_DISABLE_HARDWARE_ACCELERATION"),
            Some(None)
        );
        assert_eq!(
            value(&env, "WEBKIT_SKIA_ENABLE_CPU_RENDERING"),
            Some(Some("1".into()))
        );
        // no socket named: the variable is taken away, never left as it was inherited
        let silent = environment(&Args::default(), None);
        assert_eq!(value(&silent, AUDIO_SOCKET_VARIABLE), Some(None));
        assert_eq!(value(&silent, "XDG_CACHE_HOME"), None);
    }

    #[test]
    fn the_graphics_processor_is_used_where_the_driver_and_the_chip_are() {
        let root = Path::new("/usr/lib/ultar/web");
        let driver = |p: &Path| p == Path::new("/usr/lib/ultar/web/lib/libultar_hal_mali.so");
        let none = |_: &Path| false;
        let mali = |p: &Path| p == Path::new("/dev/mali");
        assert!(gpu_mode(root, None, &driver, &mali));
        assert!(
            !gpu_mode(root, None, &none, &mali),
            "no driver in the bundle"
        );
        assert!(!gpu_mode(root, None, &driver, &none), "no chip");
        assert!(!gpu_mode(root, Some("0".as_ref()), &driver, &mali));
        assert!(gpu_mode(root, Some("1".as_ref()), &none, &none));
    }

    #[test]
    fn the_graphics_processor_way_preloads_our_driver_from_the_bundle() {
        let env = gpu_environment(Path::new("/usr/lib/ultar/web"));
        assert_eq!(value(&env, "WEBKIT_SKIA_ENABLE_CPU_RENDERING"), Some(None));
        assert_eq!(
            value(&env, "LD_PRELOAD"),
            Some(Some("/usr/lib/ultar/web/lib/libultar_hal_mali.so".into()))
        );
        assert_eq!(
            value(&env, "MESA_LOADER_DRIVER_OVERRIDE"),
            Some(Some("lima".into()))
        );
    }

    #[test]
    fn a_program_in_libexec_with_lib_and_fonts_belongs_to_the_bundle() {
        let dirs = |p: &Path| p == Path::new("/usr/lib/ultar/web/lib");
        let files = |p: &Path| p == Path::new("/usr/lib/ultar/web/etc/fonts/fonts.conf");
        let exe = Path::new("/usr/lib/ultar/web/libexec/ultar-web-engine");
        assert_eq!(
            bundle_root(exe, &dirs, &files),
            Some(PathBuf::from("/usr/lib/ultar/web"))
        );
        // elsewhere, or without the libraries or the fonts: no bundle, nothing changed
        let none = |_: &Path| false;
        assert_eq!(bundle_root(exe, &none, &files), None);
        assert_eq!(bundle_root(exe, &dirs, &none), None);
        let elsewhere = Path::new("/home/dev/target/release/ultar-web-engine");
        assert_eq!(bundle_root(elsewhere, &|_| true, &|_| true), None);
    }

    #[test]
    fn in_a_bundle_webkits_libraries_load_only_from_the_bundle() {
        let args = Args {
            profile: Some("/p".into()),
            ..Args::default()
        };
        let env = environment(&args, Some(Path::new("/b")));
        let has = |name: &str, want: Option<&str>| {
            assert_eq!(value(&env, name), Some(want.map(String::from)), "{name}");
        };
        has("GST_PLUGIN_SYSTEM_PATH_1_0", Some("/b/lib/gstreamer-1.0"));
        has(
            "GST_PLUGIN_SCANNER_1_0",
            Some("/b/libexec/gstreamer-1.0/gst-plugin-scanner"),
        );
        has(
            "GST_REGISTRY_1_0",
            Some("/p/xdg-cache/gstreamer-1.0/registry.bin"),
        );
        has("GIO_MODULE_DIR", Some("/b/lib/gio/modules"));
        has("FONTCONFIG_FILE", Some("/b/etc/fonts/fonts.conf"));
        has("XKB_CONFIG_ROOT", Some("/b/share/X11/xkb"));
        has("XDG_DATA_DIRS", Some("/b/share"));
        // paths given from outside that would add code are taken away
        has("GST_PLUGIN_PATH_1_0", None);
        has("GST_PLUGIN_PATH", None);
        has("GIO_EXTRA_MODULES", None);
        // outside a bundle none of it is set
        let plain = environment(&args, None);
        assert_eq!(value(&plain, "GIO_MODULE_DIR"), None);
    }

    #[test]
    fn the_page_limit_follows_the_memory_of_the_device() {
        let box_1g = "MemTotal:         1018772 kB\nMemFree:          412345 kB\n";
        assert_eq!(page_memory_limit_mb(box_1g), 397);
        assert_eq!(
            page_memory_limit_mb("MemTotal: 262144 kB\n"),
            192,
            "never below 192"
        );
        assert_eq!(
            page_memory_limit_mb("MemTotal: 16384000 kB\n"),
            2048,
            "never above 2048"
        );
        assert_eq!(page_memory_limit_mb(""), 0);
        assert_eq!(page_memory_limit_mb("MemTotal: many kB\n"), 0);
        assert_eq!(page_memory_limit_mb("MemFree: 5 kB\n"), 0);
    }
}
