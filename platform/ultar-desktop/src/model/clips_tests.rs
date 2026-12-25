use super::*;

fn text(s: &str) -> Content {
    Content::of(CLIP_TEXT_MIME, s.as_bytes().to_vec()).unwrap()
}

fn png(w: u32, h: u32, len: usize) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend(w.to_be_bytes());
    data.extend(h.to_be_bytes());
    data.resize(data.len() + len, 7);
    data
}

fn shown(clips: &Clips) -> Vec<String> {
    let line = |c: &Clip| c.content.preview().unwrap_or("picture".into());
    clips.list().map(line).collect()
}

#[test]
fn the_newest_copy_is_first_and_the_same_text_is_there_once() {
    let mut clips = Clips::default();
    for (at, s) in ["one", "two", "three", "one"].iter().enumerate() {
        clips.add(text(s), at as u64);
    }
    assert_eq!(shown(&clips), ["one", "three", "two"]);
    let one = clips.list().next().unwrap().clone();
    assert_eq!(
        (one.id, one.at_ms),
        (1, 3),
        "the same entry, with its new time"
    );
    // a pinned one stands above, and copying it again does not take the pin
    assert!(clips.pin(2, true));
    clips.add(text("two"), 9);
    assert_eq!(shown(&clips), ["two", "one", "three"]);
    assert!(clips.get(2).unwrap().pinned);
    clips.clear();
    assert_eq!(shown(&clips), ["two"]);
    assert!(!clips.clearable() && !clips.is_empty());
    clips.remove(2);
    assert!(clips.is_empty() && !clips.pin(2, true));
}

#[test]
fn the_oldest_go_first_and_pinned_ones_stay() {
    let mut clips = Clips::default();
    clips.add(text("kept"), 0);
    clips.pin(1, true);
    for n in 0..60 {
        clips.add(text(&format!("copy {n}")), n);
    }
    let all = shown(&clips);
    assert_eq!(all.len(), MAX_CLIPS);
    assert_eq!((all[0].as_str(), all[1].as_str()), ("kept", "copy 59"));
    // big ones push out by their size
    let mut clips = Clips::default();
    for n in 1..=6u32 {
        let data = png(n, 1, 4 * 1024 * 1024 - 64);
        clips.add(Content::of(CLIP_IMAGE_MIME, data).unwrap(), 0);
    }
    assert_eq!(clips.list().count(), 4);
    // no more than so many pins
    let mut clips = Clips::default();
    for n in 0..=MAX_PINNED {
        clips.add(text(&n.to_string()), 0);
    }
    let pinned: Vec<bool> = (1..=11).map(|id| clips.pin(id, true)).collect();
    assert_eq!(pinned.iter().filter(|p| **p).count(), MAX_PINNED);
    assert!(clips.pin(1, false) && clips.pin(11, true));
}

#[test]
fn what_is_no_text_and_no_picture_is_not_taken() {
    assert_eq!(Content::of(CLIP_TEXT_MIME, b" \n\t ".to_vec()), None);
    assert_eq!(Content::of(CLIP_TEXT_MIME, vec![0xff, 0xfe]), None);
    assert_eq!(Content::of("text/html", b"<p>".to_vec()), None);
    assert_eq!(Content::of(CLIP_IMAGE_MIME, b"GIF89a".to_vec()), None);
    assert_eq!(Content::of(CLIP_IMAGE_MIME, png(0, 5, 0)), None);
    let picture = Content::of(CLIP_IMAGE_MIME, png(1920, 1080, 10)).unwrap();
    assert!(matches!(picture, Content::Picture(_, (1920, 1080))));
    let (mime, data) = picture.offer();
    assert_eq!((mime, data.len()), (CLIP_IMAGE_MIME, 34));
    let lines = text("  first line\n\n\tsecond   line \u{633}\u{637}\u{631}\n");
    let line = "first line second line \u{633}\u{637}\u{631}";
    assert_eq!(lines.preview().as_deref(), Some(line));
    let long = text(&"a".repeat(5000));
    assert_eq!(long.preview().unwrap().len(), PREVIEW);
}

#[test]
fn only_pinned_texts_are_kept_and_off_forgets_everything() {
    let dir = std::env::temp_dir().join(format!("udesk-clips-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut clips = Clips::default();
    clips.add(text("address"), 1);
    clips.add(text("account"), 2);
    clips.add(text("passing"), 3);
    let picture = Content::of(CLIP_IMAGE_MIME, png(4, 4, 0)).unwrap();
    clips.add(picture, 4);
    for id in [1, 2, 4] {
        assert!(clips.pin(id, true));
    }
    assert!(save(&clips, Some(&dir), "amal"));
    let again = load(Some(&dir), "amal");
    assert_eq!(shown(&again), ["account", "address"]);
    assert!(again.list().all(|c| c.pinned));
    let on_disk = std::fs::read_to_string(dir.join("amal/clips.json")).unwrap();
    assert!(!on_disk.contains("passing"));
    assert!(load(Some(&dir), "sami").is_empty(), "each person their own");
    assert!(load(Some(&dir), "../amal").is_empty());

    clips.switch(false);
    clips.add(text("not taken"), 5);
    assert!(clips.is_empty());
    assert!(save(&clips, Some(&dir), "amal"));
    assert!(!dir.join("amal/clips.json").exists());
    assert!(
        save(&clips, Some(&dir), "amal"),
        "nothing to remove is fine"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_entry_on_the_clipboard_is_the_last_copy_and_no_other() {
    let mut c = Clips::default();
    assert_eq!(c.on_clipboard(), None);
    c.add(text("one"), 1);
    c.add(text("two"), 2);
    let on = |c: &Clips| c.on_clipboard().map(|c| c.content.clone());
    assert_eq!(on(&c), Some(text("two")));
    // a password, or something that is not kept
    c.copied_anew();
    assert_eq!(on(&c), None);
    c.add(text("one"), 3);
    assert_eq!(on(&c), Some(text("one")), "chosen or copied again");
    let id = c.on_clipboard().unwrap().id;
    c.remove(id);
    assert_eq!(on(&c), None, "forgotten");
    c.add(text("three"), 4);
    c.switch(false);
    assert_eq!(on(&c), None, "the history is off");
}
