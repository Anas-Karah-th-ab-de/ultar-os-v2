//! The lines of a running Android app on their way to the service for apps from other
//! systems (`foreign.android_line`): whose are passed on, which ones, and the launcher's
//! own word at the end.

use crate::instances::Key;
use ultar_bus::messages::launcher::{Exit, Role};

/// Whether the lines of the app `key` are passed on: the UI of an Android app, which the
/// service for apps from other systems registered under `foreign.apk-…`.
pub(crate) fn relays(key: &Key) -> bool {
    key.1 == Role::Ui && key.0.as_str().starts_with("foreign.apk-")
}

/// Whether a line of an app is passed on.
pub(crate) fn line_ok(line: &str) -> bool {
    line.len() <= ultar_bus::messages::foreign::MAX_ANDROID_LINE
        && line.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        // `ended` is the launcher's own word, never an app's
        && line.split(' ').next() != Some("ended")
}

/// Whether an output line is the Android runtime's word that the app's memory is used up.
pub(crate) fn memory_out(line: &str) -> bool {
    line.contains("java.lang.OutOfMemoryError")
}

/// What the service is told of an app whose memory was used up. It tells the person.
pub(crate) const ENDED_MEMORY: &str = "ended memory";

/// The line that tells the service that an Android app ended; `memory_out`: its runtime had
/// no memory for it any more. Only for one that ended by itself – not one that went on and
/// was closed or stopped later.
pub(crate) fn ended_line(memory_out: bool, exit: Exit) -> &'static str {
    const STOPPED: [i32; 2] = [9, 15]; // SIGKILL, SIGTERM
    let by_itself = match exit {
        Exit::Code(code) => code != 0,
        Exit::Signal(signal) => !STOPPED.contains(&signal),
        Exit::Setup(_) => false,
    };
    if memory_out && by_itself {
        ENDED_MEMORY
    } else {
        "ended"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appid::AppId;

    #[test]
    fn only_the_ui_of_an_android_app_is_passed_on() {
        let key = |id: &str, role| (AppId::new(id).unwrap(), role);
        assert!(relays(&key("foreign.apk-chat", Role::Ui)));
        assert!(!relays(&key("foreign.apk-chat", Role::Service)));
        assert!(!relays(&key("foreign.deb-mousepad", Role::Ui)));
        assert!(!relays(&key("foreign.exe-apk-tool", Role::Ui)));
        assert!(!relays(&key("files", Role::Ui)));
    }

    #[test]
    fn a_passed_on_line_is_short_printable_and_never_the_launchers_own_word() {
        assert!(line_ok("ask android.permission.CAMERA"));
        assert!(line_ok("notify 3 61 -"));
        assert!(!line_ok("ended"));
        assert!(!line_ok("ended memory"));
        assert!(!line_ok("ask android.permission.CAMERA\u{1b}[2J"));
        assert!(!line_ok("ask \u{0645}"));
        assert!(!line_ok(
            &"a".repeat(ultar_bus::messages::foreign::MAX_ANDROID_LINE + 1)
        ));
    }

    #[test]
    fn an_app_that_ended_for_want_of_memory_is_told_apart_from_one_that_was_closed() {
        let trace = "Exception in thread \"main\" java.lang.OutOfMemoryError: Failed to allocate \
                     a 1048592 byte allocation with 524288 free bytes";
        assert!(memory_out(trace));
        assert!(!memory_out("java.lang.IllegalStateException: no memory"));
        for ended in [Exit::Code(1), Exit::Signal(6), Exit::Signal(11)] {
            assert_eq!(ended_line(true, ended), "ended memory");
            assert_eq!(ended_line(false, ended), "ended");
        }
        // it went on, and the person closed it or the system stopped it
        for closed in [Exit::Code(0), Exit::Signal(15), Exit::Signal(9)] {
            assert_eq!(ended_line(true, closed), "ended");
        }
    }
}
