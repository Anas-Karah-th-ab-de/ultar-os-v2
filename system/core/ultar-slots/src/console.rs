//! What loader and kernel write on the firmware's console before the system has a screen of its own.

/// Gives `write` the lines of `text` the console can show: ASCII always, any other line only when `can` says that
/// the font has all its letters (`EFI_SIMPLE_TEXT_OUTPUT_PROTOCOL.TestString`). A text without any line it can show
/// is written as it is: a box in it is better than no message.
pub fn drawable(text: &str, can: &dyn Fn(&str) -> bool, write: &mut dyn FnMut(&str)) {
    let shows = |line: &str| line.is_ascii() || can(line);
    let none = !text.lines().any(|l| !l.is_empty() && shows(l));
    for line in text.split_inclusive('\n') {
        if none || shows(line) {
            write(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\nUltar OS: يبدأ التثبيت خلال 3 ثوانٍ\nUltar OS installer starts in 3 s.\nInstallation startet in 3 s.\n";

    #[test]
    fn a_line_the_font_does_not_have_is_left_out() {
        let shown = |can: &dyn Fn(&str) -> bool| {
            let mut out = String::new();
            drawable(TEXT, can, &mut |l| out.push_str(l));
            out
        };
        // a font with Arabic letters: everything, unchanged
        assert_eq!(shown(&|_| true), TEXT);
        // without: the English and German lines whole, nothing the font cannot draw
        let plain = shown(&|_| false);
        assert!(plain.is_ascii());
        assert_eq!(plain.lines().filter(|l| !l.is_empty()).count(), 2);
        assert!(plain.contains("starts in 3 s") && plain.ends_with("in 3 s.\n"));
        // one line for all languages (`msg/seal.rs`, `msg/anker.rs`): never left out
        for only in [
            "\r\nUltar – PIN: ",
            "Ultar: kein TPM – Schlüssel nicht versiegelt / no TPM – key not sealed\r\n",
        ] {
            let mut out = String::new();
            drawable(only, &|_| false, &mut |l| out.push_str(l));
            assert_eq!(out, only);
        }
        // only lines with letters beyond ASCII are asked about
        drawable("PIN: ", &|_| panic!("asked"), &mut |l| {
            assert_eq!(l, "PIN: ")
        });
    }
}
