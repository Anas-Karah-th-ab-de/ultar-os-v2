use super::*;

#[test]
fn blocks_links_title_and_hidden_parts() {
    let html = r#"<html><head><title> سوريا &amp; العالم </title><style>p{}</style>
        <script>alert("x<p>")</script></head><body>
        <h1>عنوان</h1><p>نص <a href="/wiki/دمشق">دمشق</a> هنا.</p>
        <ul><li>one</li><li><a href='https://example.org/x'>two</a></li></ul>
        <pre>a  b
c</pre><!-- <p>no</p> --><img src=x alt="صورة"></body></html>"#;
    let d = read(html, "https://ar.wikipedia.org/wiki/سوريا");
    assert_eq!(d.title, "سوريا & العالم");
    let texts: Vec<&str> = d.blocks.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(
        texts,
        ["عنوان", "نص دمشق هنا.", "one", "two", "a  b\nc", "صورة"]
    );
    assert_eq!(
        d.blocks[5].image_src(),
        Some("https://ar.wikipedia.org/wiki/x")
    );
    assert_eq!(d.blocks[0].kind, Kind::Heading(1));
    assert_eq!(d.blocks[2].kind, Kind::Item);
    assert_eq!(d.blocks[4].kind, Kind::Pre);
    let link = &d.blocks[1].links[0];
    assert_eq!(&d.blocks[1].text[link.start..link.end], "دمشق");
    assert_eq!(link.href, "https://ar.wikipedia.org/wiki/دمشق");
    assert_eq!(d.blocks[3].links[0].href, "https://example.org/x");
}

#[test]
fn video_and_audio_become_media_blocks() {
    let html = r#"<p>قبل</p><video controls poster="p.jpg"><source src="clip.webm" type="video/webm">
        <source src="/v/clip.mp4" type="video/mp4">متصفحك لا يدعم الفيديو</video>
        <audio src="https://cdn.org/song%20one.mp3" title="أغنية"></audio><p>بعد</p>"#;
    let d = read(html, "https://h.org/page/");
    let kinds: Vec<Kind> = d.blocks.iter().map(|b| b.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Para,
            Kind::Media(MediaKind::Video),
            Kind::Media(MediaKind::Audio),
            Kind::Para
        ]
    );
    assert_eq!(d.blocks[1].media_src(), Some("https://h.org/v/clip.mp4"));
    assert_eq!(d.blocks[1].text, "clip.mp4");
    assert_eq!(d.blocks[2].text, "أغنية");
    assert_eq!(
        d.blocks[2].media_src(),
        Some("https://cdn.org/song%20one.mp3")
    );
    assert_eq!(d.blocks[3].text, "بعد");
}

#[test]
fn broken_markup_does_not_panic() {
    for html in [
        "<",
        "<a href='x",
        "<p>a<b",
        "&#xFFFFFFF;",
        "<!--",
        "<a href=>x</a>",
        "&",
    ] {
        let _ = read(html, "http://h/");
    }
    assert_eq!(entities("&lt;&#1587;&#x0645;&bogus;"), "<سم&bogus;");
}

#[test]
fn relative_links() {
    let b = "https://h.org/a/b/c.html?q=1";
    assert_eq!(
        join(b, "d.html").as_deref(),
        Some("https://h.org/a/b/d.html")
    );
    assert_eq!(join(b, "../d").as_deref(), Some("https://h.org/a/d"));
    assert_eq!(join(b, "/x?y").as_deref(), Some("https://h.org/x?y"));
    assert_eq!(join(b, "//cdn.org/z").as_deref(), Some("https://cdn.org/z"));
    assert_eq!(
        join(b, "?p=2").as_deref(),
        Some("https://h.org/a/b/c.html?p=2")
    );
    assert_eq!(join(b, "javascript:alert(1)"), None);
    assert_eq!(join(b, "mailto:a@b"), None);
    assert_eq!(join(b, "#top"), None);
}

#[test]
fn pictures_become_blocks_between_the_text() {
    let html = r#"<p>قبل <a href="/article"><img src="/a.jpg" alt=" صورة " width="640"
        height="360"> العنوان</a> بعد</p>
        <img data-src="//cdn.org/lazy.webp" src="data:image/gif;base64,R0lGOD" alt="lazy">
        <img srcset="s.jpg 320w, m.jpg 800w, l.jpg 1600w">
        <img src="/pixel.gif" width="1" height="1" alt="">
        <img src="/icon.png" width=16 height=16 alt="رمز"><img src="/logo.svg" alt="logo">
        <video src="/v.mp4" poster="/still.jpg"><img src="/inside.png"></video>"#;
    let d = read(html, "https://h.org/news/");
    let kinds: Vec<Kind> = d.blocks.iter().map(|b| b.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Para,
            Kind::Image(640, 360),
            Kind::Para,
            Kind::Image(0, 0),
            Kind::Image(0, 0),
            Kind::Para,
            Kind::Media(MediaKind::Video),
        ],
        "{:?}",
        d.blocks
    );
    assert_eq!(d.blocks[0].text, "قبل");
    // the picture inside a link leads where the link leads, and the link goes on after it
    assert_eq!(d.blocks[1].text, "صورة");
    assert_eq!(d.blocks[1].image_src(), Some("https://h.org/a.jpg"));
    assert_eq!(d.blocks[1].image_target(), Some("https://h.org/article"));
    assert_eq!(d.blocks[2].text, "العنوان بعد");
    let link = &d.blocks[2].links[0];
    assert_eq!(&d.blocks[2].text[link.start..link.end], "العنوان");
    assert_eq!(link.href, "https://h.org/article");
    // a picture loaded late by a script is taken from where the page keeps it
    assert_eq!(d.blocks[3].image_src(), Some("https://cdn.org/lazy.webp"));
    assert_eq!(d.blocks[3].image_target(), None);
    // of several sizes the first that is wide enough
    assert_eq!(d.blocks[4].image_src(), Some("https://h.org/news/m.jpg"));
    // a counting pixel is nothing, an icon and a drawing are named
    assert_eq!(d.blocks[5].text, "[رمز] [logo]");
    // a video keeps its still picture; what stands inside it is not shown
    assert_eq!(d.blocks[6].media_src(), Some("https://h.org/v.mp4"));
    assert_eq!(d.blocks[6].poster(), Some("https://h.org/still.jpg"));
    assert_eq!(d.blocks[1].poster(), None);
    assert_eq!(d.blocks[6].image_src(), None);
}

#[test]
fn a_page_of_pictures_only_keeps_a_bounded_number() {
    let html: String = (0..200)
        .map(|i| format!("<img src='/{i}.png' alt='p{i}'>"))
        .collect();
    let d = read(&html, "https://h.org/");
    let pictures = d.blocks.iter().filter(|b| b.image_src().is_some()).count();
    assert_eq!(pictures, MAX_IMAGES);
    // the others are named in the text
    assert!(d.blocks.last().unwrap().text.ends_with("[p199]"));
}
