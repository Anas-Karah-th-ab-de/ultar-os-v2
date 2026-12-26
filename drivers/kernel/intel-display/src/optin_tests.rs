use super::*;

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn take(s: &str) -> (Vec<u16>, Option<bool>) {
    let mut u = utf16(s);
    u.extend_from_slice(&[0x7777; 3]); // garbage after the terminator is ignored
    let (n, on) = take_option(&mut u);
    assert!(u[n..].iter().all(|x| *x == 0), "zeroed after the rest");
    (u[..n].to_vec(), on)
}

fn plain(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn both_words_are_taken_out_of_the_load_options() {
    let (rest, on) = take("ultar.slot=a ultar.intel_display=on ultar.trial=1");
    assert_eq!(on, Some(true));
    assert_eq!(rest, plain("ultar.slot=a ultar.trial=1"));
    assert_eq!(take("ultar.intel_display=on"), (Vec::new(), Some(true)));
    assert_eq!(take("ultar.intel_display=on  x"), (plain("x"), Some(true)));
    assert_eq!(take("ultar.slot=b"), (plain("ultar.slot=b"), None));
    assert_eq!(take("a ultar.intel_display=off"), (plain("a"), Some(false)));
    // the last one counts
    assert_eq!(
        take("ultar.intel_display=off ultar.intel_display=on"),
        (Vec::new(), Some(true))
    );
    // a similar word is not ours (and stays for the strict parser to refuse)
    let other = "ultar.intel_display=1";
    assert_eq!(take(other), (plain(other), None));
    assert_eq!(take_option(&mut []), (0, None));
    let mut full = plain("a ultar.intel_display=on"); // no terminator
    assert_eq!(take_option(&mut full), (1, Some(true)));
    assert_eq!(&full[..2], &[u16::from(b'a'), 0]);
}

#[test]
fn the_first_word_of_the_file_counts() {
    assert_eq!(word(b"on\n"), Word::On);
    assert_eq!(word(b"  off "), Word::Off);
    assert_eq!(word(b"trying \n"), Word::Trying);
    assert_eq!(word(b"failed \ngarbage"), Word::Failed);
    assert_eq!(word(b""), Word::Auto);
    assert_eq!(word(b"onx"), Word::Auto);
    assert_eq!(word(b"auto   \n"), Word::Auto);
    // a longer old content behind a word written over it does not change it
    assert_eq!(word(b"trying \nfailed  \n"), Word::Trying);
}

#[test]
fn every_word_reads_back_as_itself_and_has_the_fixed_length() {
    for w in [Word::Auto, Word::On, Word::Off, Word::Trying, Word::Failed] {
        let b = w.bytes();
        assert_eq!(b.len(), WORD_LEN);
        assert_eq!(b[WORD_LEN - 1], b'\n');
        assert_eq!(word(&b), w, "{}", w.name());
    }
    assert_eq!(&Word::Trying.bytes(), b"trying \n");
}

#[test]
fn the_default_is_on_with_the_guard() {
    let p = plan(None, None);
    assert_eq!(p.mode, Mode::Guarded);
    assert_eq!(p.write, Some(Word::Trying));
    assert_eq!(plan(None, Some(Word::Auto)), p);
}

#[test]
fn an_unfinished_start_falls_back_to_the_firmware_picture() {
    // the start with `trying` left behind: read only, and stays so (failed)
    let p = plan(None, Some(Word::Trying));
    assert_eq!(p.mode, Mode::ReadOnly(Why::LastStartFailed));
    assert_eq!(p.write, Some(Word::Failed));
    let p = plan(None, Some(Word::Failed));
    assert_eq!(p.mode, Mode::ReadOnly(Why::FailedBefore));
    assert_eq!(p.write, None);
    assert_eq!(allowed(0x7d51, p.mode, true), Err(Why::FailedBefore));
}

#[test]
fn the_boot_option_wins_for_one_start_without_touching_the_file() {
    for f in [
        None,
        Some(Word::Failed),
        Some(Word::Trying),
        Some(Word::Off),
    ] {
        assert_eq!(
            plan(Some(true), f),
            Plan {
                mode: Mode::Drive,
                write: None
            }
        );
        assert_eq!(plan(Some(false), f).mode, Mode::ReadOnly(Why::Off));
        assert_eq!(plan(Some(false), f).write, None);
    }
    assert_eq!(plan(None, Some(Word::On)).mode, Mode::Drive);
    assert_eq!(plan(None, Some(Word::Off)).mode, Mode::ReadOnly(Why::Off));
}

#[test]
fn without_a_guard_only_recorded_machines_are_driven() {
    assert_eq!(allowed(0x7d51, Mode::Guarded, false), Ok(()));
    assert_eq!(allowed(0x9bc4, Mode::Guarded, false), Err(Why::NoGuard));
    assert_eq!(allowed(0x9bc4, Mode::Guarded, true), Ok(()));
    assert_eq!(allowed(0x9bc4, Mode::Drive, false), Ok(()));
    assert_eq!(
        allowed(0x7d51, Mode::ReadOnly(Why::Off), true),
        Err(Why::Off)
    );
}

#[test]
fn only_the_three_settings_can_be_chosen() {
    assert_eq!(Word::choice("auto"), Some(Word::Auto));
    assert_eq!(Word::choice("on"), Some(Word::On));
    assert_eq!(Word::choice("off"), Some(Word::Off));
    assert_eq!(Word::choice("trying"), None);
    assert_eq!(Word::choice("failed"), None);
}

#[test]
fn only_buffers_nothing_shows_are_released() {
    assert_eq!(
        releasable(&[0x100_0000, 0x200_0000, 0x300_0000], &[0x200_0000]),
        [0x100_0000, 0x300_0000]
    );
    // old console buffer still shown/drawn into: kept until the console switched
    assert_eq!(
        releasable(&[0x100_0000, 0x200_0000], &[0x100_0000, 0x200_0000]),
        [0u32; 0]
    );
}

#[test]
fn what_a_machine_has_proven_is_on_without_a_word() {
    let on = |bytes: &[u8]| -> Vec<&str> {
        let more = More::read(bytes);
        let named = More::WORDS.iter().filter(|w| more.has(w.1));
        named.map(|w| w.0).collect()
    };
    assert_eq!(on(b""), ["ton"]);
    assert_eq!(on(b"  grafik\r\n fliegen"), ["ton", "grafik"]);
    assert_eq!(on(b"ton sparen"), ["ton", "sparen"], "a file from before");
    // off for every start; the last word counts
    assert_eq!(on(b"-ton"), [""; 0]);
    assert_eq!(on(b"licht -ton\n"), ["licht"]);
    assert_eq!(on(b"-ton +ton"), ["ton"]);
    assert_eq!(on(b"-licht -fliegen --ton - \xff"), ["ton"]);
}

#[test]
fn a_word_with_a_sign_switches_at_run_time() {
    let some = More::read(b"grafik");
    let less = some.after("-ton").unwrap();
    assert!(!less.has(More::SOUND) && less.has(More::GROUND));
    assert_eq!(less.after("+ton"), Some(some));
    for bad in ["ton", "+fliegen", "+", "-", "", "*ton", "+-ton", "--ton"] {
        assert_eq!(some.after(bad), None, "{bad}");
    }
    assert_eq!(More::from_bits(some.bits() | 0xe0), some);
    for (word, what) in More::WORDS {
        assert_eq!(
            More::from_bits(what.bits()),
            what,
            "{word} survives the kernel's variable"
        );
    }
}
