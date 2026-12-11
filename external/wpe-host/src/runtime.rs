//! What the host reads from the device before WebKit starts, and what it leaves in the
//! environment for WebKit and the processes WebKit starts.

use std::ffi::OsString;

use crate::args::Args;

/// The variable the sound output of the page processes reads its socket from
/// (`system/hal/ultar-hal-wpe/gst/ultaraudiosink.c`).
pub const AUDIO_SOCKET_VARIABLE: &str = "ULTAR_AUDIO_SOCKET";

/// The environment of WebKit, as (name, value); `None` takes the variable away. Pages are
/// painted by the CPU into shared memory (tools/ultar-web-br, patch 0002), the caches of
/// WebKit and GStreamer stay in the profile, and the sound of pages goes to the socket the
/// browser named – without one the variable is removed, so nothing inherited is played to.
pub fn environment(args: &Args) -> Vec<(&'static str, Option<OsString>)> {
    let mut env = vec![(
        "WEBKIT_DISABLE_HARDWARE_ACCELERATION",
        Some(OsString::from("1")),
    )];
    if let Some(profile) = &args.profile {
        env.push(("XDG_CACHE_HOME", Some(profile.join("xdg-cache").into())));
        env.push(("XDG_DATA_HOME", Some(profile.join("xdg-data").into())));
    }
    let sound = args.audio_socket.clone().map(OsString::from);
    env.push((AUDIO_SOCKET_VARIABLE, sound));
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
        let env = environment(&args);
        assert_eq!(
            value(&env, AUDIO_SOCKET_VARIABLE),
            Some(Some("/run/ultar/audio/app.browser.sock".into()))
        );
        assert_eq!(
            value(&env, "XDG_CACHE_HOME"),
            Some(Some("/p/xdg-cache".into()))
        );
        assert_eq!(
            value(&env, "WEBKIT_DISABLE_HARDWARE_ACCELERATION"),
            Some(Some("1".into()))
        );
        // no socket named: the variable is taken away, never left as it was inherited
        let silent = environment(&Args::default());
        assert_eq!(value(&silent, AUDIO_SOCKET_VARIABLE), Some(None));
        assert_eq!(value(&silent, "XDG_CACHE_HOME"), None);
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
