//! How much memory Android apps get on this device (`docs/archiv/integration/ultar-foreign.md`
//! § Android runtime on the Ultar kernel; OFFEN-PLAN 3.22).
//!
//! The Android runtime keeps an app's heap twice below 2 GiB of its address space. With
//! 4 GB of usable memory or more the kernel has room there for the usual heap of 256 MiB,
//! with less only for 64 MiB (`ultar-apk-run` chooses by the same number): small apps run,
//! large ones run out of memory. Android asks for 4 GB, and the person is told so: before
//! an app is installed, and when one ended because its memory was used up.

use std::path::Path;
use ultar_bus::messages::notify::{Body, Category, Post, Urgency};
use ultar_bus::{Text, TextArg};

/// Where the kernel says how many MiB of a process fit below 2 GiB (below `/`). A kernel
/// without this file has no such limit.
pub const ROOM: &str = "proc/ultar_low_mb";
/// From here on an app gets the usual heap (the number in `ultar-apk-run`).
const USUAL_FROM_MB: u64 = 1024;

/// The most memory of an Android app's cell, in MiB. The runtime, the toolkit and their libraries
/// take 870 MiB before the app's first line, and GTK's picture readers start only while 200 MiB
/// are free: with the 1024 MiB of other programs an app got none of its pictures and ended.
pub const APP_MB: i64 = 2048;

/// Whether Android apps get only the small heap on this device (`room`: [`ROOM`]).
pub fn small_heap(room: &Path) -> bool {
    std::fs::read_to_string(room)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .is_some_and(|mb| mb < USUAL_FROM_MB)
}

/// The question to the administrator about Android apps; on a device with the small heap
/// it says what that means.
pub fn asked(mut question: Text, small: bool) -> Text {
    if small {
        question.key.push_str(".small");
    }
    question
}

/// What the person is told when the app `id` ended because its memory was used up.
pub fn used_up(id: &str, name: &str, small: bool) -> Post {
    let why = if small {
        "foreign.android.memory.small"
    } else {
        "foreign.android.memory.usual"
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: id.to_owned(),
        title: Text::key("foreign.android.memory").with(TextArg::name(name)),
        body: Body::Localized(Text::key(why)),
        actions: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heap_is_small_only_where_the_kernel_says_that_there_is_little_room() {
        let dir = std::env::temp_dir().join(format!("ufm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("room");
        assert!(!small_heap(&file), "another kernel: no such file");
        for (text, small) in [
            ("252\n", true),
            ("1023\n", true),
            ("1024\n", false),
            ("1276\n", false),
            ("", false),
            ("viel\n", false),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(small_heap(&file), small, "{text:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_text_exists_in_every_language() {
        let install = asked(Text::key("foreign.confirm.install"), true);
        let runtime = asked(Text::key("foreign.confirm.runtime.android"), true);
        assert_eq!(install.key, "foreign.confirm.install.small");
        assert_eq!(asked(Text::key("x"), false).key, "x");
        let mut keys = vec![install.key, runtime.key];
        for small in [true, false] {
            let post = used_up("foreign.apk-game", "Game", small);
            keys.push(post.title.key);
            match post.body {
                Body::Localized(t) => keys.push(t.key),
                other => panic!("{other:?}"),
            }
        }
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ultar-bus/locales/foreign");
        for language in ["ar", "de", "en"] {
            let texts = std::fs::read_to_string(here.join(format!("{language}.ftl"))).unwrap();
            for key in &keys {
                let line = texts.lines().find(|l| l.starts_with(&format!("{key} = ")));
                assert!(line.is_some(), "{key} in {language}");
            }
        }
    }
}
