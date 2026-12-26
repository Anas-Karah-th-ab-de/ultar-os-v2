//! What a page asks (OFFEN-PLAN 2.10b) with the real WebKit, without a screen: the browser's side
//! (`RemoteEngine`) starts the engine host as the browser does and plays the person. A test page
//! asks `alert`, `confirm`, `prompt`, has a `<select>`, a file field that takes several files, a
//! link, a picture and a text field; the program clicks them with the engine's own pointer input,
//! answers every question over the protocol and reads what the page saw from its title. The
//! context menu is asked for with a secondary click on the link, the picture and the field; "cut"
//! in the field and "save picture" (a download of the picture) go back to WebKit; what WebKit cut
//! comes back as the text for the system's clipboard. A text of another program is put into a
//! field of several lines, an editable part of the page and a field of one line of a form: the
//! lines stay where there are several, and the form is not sent. A link to an attachment, served
//! by a small server of this program, becomes a download with the server's name and content.
//!
//! `page_questions <ultar-web-engine>` – prints every step and `WPE-PAGE: OK`, or ends with exit
//! code 1 naming the step that failed.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_web::engine::page_ui::{DialogKind, EditCommand, PageAnswer, PageAsk, PageContext};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::{EngineEvent, PointerInput, RequestId, TabId, WebEngine};

type Failure = Box<dyn std::error::Error>;

/// Size of the page in pixels.
const SIZE: (u32, u32) = (640, 360);
/// How long one step may take.
const PATIENCE: Duration = Duration::from_secs(60);
/// A red picture of 1 × 1 pixel.
const PICTURE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
/// Where the elements of the page are (device pixels, scale 1).
const SELECT: (f32, f32) = (100.0, 25.0);
const FILES: (f32, f32) = (60.0, 75.0);
const LINK: (f32, f32) = (30.0, 125.0);
const IMAGE: (f32, f32) = (40.0, 190.0);
const FIELD: (f32, f32) = (350.0, 175.0);
const LINES: (f32, f32) = (350.0, 230.0);
const LINE: (f32, f32) = (350.0, 305.0);
const EDITABLE: (f32, f32) = (60.0, 270.0);
/// A text of another program: two directions, a tab, a line break at its end.
const PASTED: &str = "Zeile 1\n\u{633}\u{637}\u{631} 2\tEnde\n";
/// The size of the attachment the link leads to.
const ATTACHMENT: usize = 300_000;

/// The test page: every answer it sees becomes its title.
fn page() -> String {
    let html = format!(
        r#"<!doctype html><html><head><title>start</title><style>
body{{margin:0}} *{{position:absolute;box-sizing:border-box}} #c *{{position:static}}
</style></head><body>
<select id=s style="left:10px;top:10px;width:200px;height:30px" onchange="document.title='s:'+this.value">
<option>Apfel</option><option>Birne</option><option disabled>Kirsche</option>
<optgroup label="Gruppe"><option>Pflaume</option></optgroup></select>
<input id=f type=file multiple style="left:10px;top:60px;width:300px;height:30px"
 onchange="document.title='f:'+Array.from(this.files).map(x=>x.name+'='+x.size).join(',')">
<a id=l href="https://ultar.example/ziel" style="left:10px;top:110px;font-size:30px;line-height:30px">Link</a>
<img id=i src="{PICTURE}" style="left:10px;top:160px;width:60px;height:60px">
<input id=t value="Text" style="left:300px;top:160px;width:200px;height:30px"
 oninput="document.title='t:'+this.value">
<textarea id=a style="left:300px;top:200px;width:200px;height:70px"
 onfocus="document.title='at a:'"
 oninput="document.title='a:'+JSON.stringify(this.value)"></textarea>
<form onsubmit="document.title='sent';return false">
<input id=b style="left:300px;top:290px;width:200px;height:30px"
 onfocus="document.title='at b:'"
 oninput="document.title='b:'+JSON.stringify(this.value)"></form>
<div id=c contenteditable style="left:10px;top:240px;width:250px;height:100px"
 onfocus="document.title='at c:'"
 oninput="document.title='c:'+JSON.stringify(this.innerText)"></div>
<script>
window.onload=function(){{setTimeout(function(){{
 alert('A1'); var c=confirm('C1'); var p=prompt('P1','vor');
 document.title='d:'+c+':'+p;
}},200)}};
</script></body></html>"#
    );
    format!("data:text/html;base64,{}", base64(html.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ABC[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

struct Run {
    engine: RemoteEngine,
    tab: TabId,
    title: String,
    /// What the engine said and no step has looked at yet.
    rest: VecDeque<EngineEvent>,
    folder: PathBuf,
}

impl Run {
    /// Serves the engine until `wanted` gives something, printing every event.
    fn until<T>(
        &mut self,
        step: &str,
        mut wanted: impl FnMut(&EngineEvent, &str) -> Option<T>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            // (a step ends in the middle of what came at once: the next one goes on there)
            if self.rest.is_empty() {
                let wait = Some(Duration::from_millis(100));
                self.rest.extend(self.engine.poll(wait)?);
            }
            while let Some(event) = self.rest.pop_front() {
                match &event {
                    EngineEvent::Frame { .. } | EngineEvent::Progress { .. } => {}
                    EngineEvent::Title { title, .. } => {
                        println!("title: {title}");
                        self.title = title.clone();
                    }
                    other => println!("{other:?}"),
                }
                if let Some(found) = wanted(&event, &self.title) {
                    return Ok(found);
                }
            }
            if let Some(found) = wanted(&EngineEvent::Crashed { tab: TabId(0) }, &self.title) {
                return Ok(found);
            }
        }
        Err(format!("step {step}: nothing came (title {:?})", self.title).into())
    }

    fn title_is(&mut self, step: &str, wanted: &str) -> Result<(), Failure> {
        self.until(step, |_, title| (title == wanted).then_some(()))?;
        println!("step {step}: ok");
        Ok(())
    }

    /// The next question of the page.
    fn asked(&mut self, step: &str) -> Result<(RequestId, PageAsk), Failure> {
        let tab = self.tab;
        self.until(step, |e, _| match e {
            EngineEvent::PageAsk {
                tab: t,
                request,
                ask,
            } if *t == tab => Some((*request, ask.clone())),
            _ => None,
        })
    }

    fn click(&mut self, (x, y): (f32, f32), button: u8) -> Result<(), Failure> {
        self.engine.pointer(self.tab, PointerInput::Move { x, y })?;
        self.engine
            .pointer(self.tab, PointerInput::Down { x, y, button })?;
        self.engine
            .pointer(self.tab, PointerInput::Up { x, y, button })?;
        Ok(())
    }

    fn context(&mut self, step: &str, at: (f32, f32)) -> Result<PageContext, Failure> {
        self.click(at, 3)?;
        self.until(step, |e, _| match e {
            EngineEvent::PageContext(c) => Some(c.clone()),
            _ => None,
        })
    }
}

fn dialogs(r: &mut Run) -> Result<(), Failure> {
    let answers = [
        (DialogKind::Alert, "A1", "", true, ""),
        (DialogKind::Confirm, "C1", "", true, ""),
        (DialogKind::Prompt, "P1", "vor", true, "nach"),
    ];
    for (kind, message, default, ok, text) in answers {
        let (request, ask) = r.asked(message)?;
        let expected = PageAsk::Dialog {
            kind,
            message: message.into(),
            default: default.into(),
        };
        if ask != expected {
            return Err(format!("step {message}: {ask:?}").into());
        }
        let answer = PageAnswer::Dialog {
            ok,
            text: text.into(),
        };
        r.engine.answer_page(request, answer)?;
        println!("step {message}: ok");
    }
    r.title_is("dialogs", "d:true:nach")
}

fn select(r: &mut Run) -> Result<(), Failure> {
    r.click(SELECT, 1)?;
    let (request, ask) = r.asked("select")?;
    let PageAsk::Choose { options, .. } = &ask else {
        return Err(format!("step select: {ask:?}").into());
    };
    let seen: Vec<(&str, bool, bool)> = options
        .iter()
        .map(|o| (o.label.as_str(), o.enabled, o.group))
        .collect();
    println!("options: {seen:?}");
    let birne = options.iter().position(|o| o.label == "Birne");
    let kirsche = options.iter().find(|o| o.label == "Kirsche");
    let group = options.iter().any(|o| o.group && o.label == "Gruppe");
    let (Some(birne), Some(kirsche)) = (birne, kirsche) else {
        return Err("step select: options missing".into());
    };
    if kirsche.enabled || !group || !options[0].selected {
        return Err("step select: disabled option, group or the chosen one wrong".into());
    }
    r.engine
        .answer_page(request, PageAnswer::Choose(Some(birne as u32)))?;
    r.title_is("select", "s:Birne")
}

fn files(r: &mut Run) -> Result<(), Failure> {
    let dir = r.folder.join("uploads");
    std::fs::create_dir_all(&dir)?;
    let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
    std::fs::write(&a, b"eins")?;
    std::fs::write(&b, b"zwei!")?;
    r.click(FILES, 1)?;
    let (request, ask) = r.asked("files")?;
    if !matches!(ask, PageAsk::Files { multiple: true, .. }) {
        return Err(format!("step files: {ask:?}").into());
    }
    let paths = [&a, &b].map(|p| p.to_string_lossy().into_owned());
    r.engine
        .answer_page(request, PageAnswer::Files(paths.to_vec()))?;
    r.title_is("files", "f:a.txt=4,b.txt=5")?;
    // a cancelled choice leaves the field as it was
    r.click(FILES, 1)?;
    let (request, _) = r.asked("files cancelled")?;
    r.engine
        .answer_page(request, PageAnswer::Files(Vec::new()))?;
    std::thread::sleep(Duration::from_millis(500));
    r.title_is("files cancelled", "f:a.txt=4,b.txt=5")
}

fn context(r: &mut Run) -> Result<(), Failure> {
    let c = r.context("context link", LINK)?;
    if c.link.as_deref() != Some("https://ultar.example/ziel") {
        return Err(format!("step context link: {c:?}").into());
    }
    println!("step context link: ok");
    let c = r.context("context image", IMAGE)?;
    if c.image.as_deref() != Some(PICTURE) {
        return Err(format!("step context image: {c:?}").into());
    }
    println!("step context image: ok");
    // the field has the keyboard first, as after a click of the person
    r.click(FIELD, 1)?;
    let c = r.context("context field", FIELD)?;
    if !c.editable {
        return Err(format!("step context field: {c:?}").into());
    }
    println!("step context field: ok");
    r.engine.edit(r.tab, EditCommand::SelectAll)?;
    r.engine.edit(r.tab, EditCommand::Cut)?;
    // what WebKit cut goes to the browser for the system's clipboard
    let copied = r.until("cut copied", |e, _| match e {
        EngineEvent::Copied { text } => Some(text.clone()),
        _ => None,
    })?;
    if copied != "Text" {
        return Err(format!("step cut copied: {copied:?}").into());
    }
    println!("step cut copied: ok");
    r.title_is("cut", "t:")
}

fn save_picture(r: &mut Run) -> Result<(), Failure> {
    if !r.engine.download(r.tab, PICTURE)? {
        return Err("step save picture: the engine cannot download".into());
    }
    let download = r.until("save picture", |e, _| match e {
        EngineEvent::DownloadStarted { download, url, .. } if url == PICTURE => Some(*download),
        _ => None,
    })?;
    let ok = r.until("save picture", |e, _| match e {
        EngineEvent::DownloadFinished { download: d, ok } if *d == download => Some(*ok),
        _ => None,
    })?;
    let files: Vec<_> = std::fs::read_dir(r.folder.join("downloads"))?
        .flatten()
        .map(|e| (e.file_name(), e.metadata().map(|m| m.len()).unwrap_or(0)))
        .collect();
    println!("downloads: {files:?}");
    if !ok || !files.iter().any(|(_, len)| *len > 60) {
        return Err("step save picture: no picture arrived".into());
    }
    println!("step save picture: ok");
    Ok(())
}

/// Puts [`PASTED`] into the element at `at` and gives the title the page sets then.
fn paste(r: &mut Run, step: &str, at: (f32, f32), mark: &str) -> Result<String, Failure> {
    r.click(at, 1)?;
    // from one field to another of its kind the engine reports nothing: the page says it
    r.until(step, |_, title| (title == format!("at {mark}")).then_some(()))?;
    if !r.engine.insert_text(r.tab, PASTED)? {
        return Err(format!("step {step}: the host cannot take a text as a whole").into());
    }
    let seen = r.until(step, |_, title| {
        let ours = title.starts_with(mark) && title.contains("Ende");
        ours.then(|| title[mark.len()..].to_owned())
    })?;
    println!("step {step}: {seen}");
    Ok(seen)
}

fn pasted(r: &mut Run) -> Result<(), Failure> {
    for (step, at, mark, wanted) in [
        ("paste lines", LINES, "a:", "\"Zeile 1\\n\u{633}\u{637}\u{631} 2\\tEnde\\n\""),
        ("paste one line", LINE, "b:", "\"Zeile 1 \u{633}\u{637}\u{631} 2\\tEnde\""),
    ] {
        let seen = paste(r, step, at, mark)?;
        if seen != wanted {
            return Err(format!("step {step}: {seen} instead of {wanted}").into());
        }
        println!("step {step}: ok");
    }
    let seen = paste(r, "paste editable", EDITABLE, "c:")?;
    if !seen.starts_with("\"Zeile 1\\n\u{633}\u{637}\u{631} 2") {
        return Err(format!("step paste editable: {seen}").into());
    }
    println!("step paste editable: ok");
    Ok(())
}

/// Serves one attachment to every request; gives the address of the page that links to it. Every
/// connection has a thread of its own: WebKit opens one in store and asks nothing on it.
fn serve() -> Result<String, Failure> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/", listener.local_addr()?);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    Ok(address)
}

/// The page is called "server" once it is drawn: a click before that would hit nothing.
fn answer(mut stream: std::net::TcpStream) {
    use std::io::{Read, Write};
    let mut asked = [0u8; 4096];
    let n = stream.read(&mut asked).unwrap_or(0);
    let page = asked[..n].starts_with(b"GET / ");
    let (kind, body) = if page {
        let html = "<!doctype html><title>-</title><body style=\"margin:0\">\
<a href=\"/datei\" style=\"font-size:60px\">Laden</a><script>let twice=f=>\
requestAnimationFrame(()=>requestAnimationFrame(f));\
onload=()=>twice(()=>document.title='server')</script>";
        ("text/html".to_owned(), html.as_bytes().to_vec())
    } else {
        let kind = "application/octet-stream\r\nContent-Disposition: attachment; \
filename=\"bericht.bin\"";
        (kind.to_owned(), content())
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn content() -> Vec<u8> {
    (0..ATTACHMENT).map(|i| (i * 7 % 251) as u8).collect()
}

/// A click on a link to an attachment (OFFEN-PLAN 11.18): the file arrives whole, under the
/// name the server gave, and the page stays.
fn attachment(r: &mut Run) -> Result<(), Failure> {
    let address = serve()?;
    r.engine.load(r.tab, &address)?;
    r.title_is("server page", "server")?;
    std::thread::sleep(Duration::from_millis(500));
    r.click((60.0, 35.0), 1)?;
    let (download, name) = r.until("attachment", |e, _| match e {
        EngineEvent::DownloadStarted { download, name, .. } => Some((*download, name.clone())),
        _ => None,
    })?;
    let ok = r.until("attachment", |e, _| match e {
        EngineEvent::DownloadFinished { download: d, ok } if *d == download => Some(*ok),
        _ => None,
    })?;
    let file = r.folder.join("downloads").join("bericht.bin");
    let whole = std::fs::read(&file).is_ok_and(|bytes| bytes == content());
    if !ok || !whole || name != "bericht.bin" {
        return Err(format!("step attachment: {name:?}, finished {ok}, whole {whole}").into());
    }
    println!("step attachment: ok ({ATTACHMENT} bytes as {})", file.display());
    Ok(())
}

fn start(program: &str) -> Result<Run, Failure> {
    let folder = std::env::temp_dir().join(format!("ultar-wpe-page-{}", std::process::id()));
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    let config = HostConfig {
        program: program.into(),
        cell: None,
        profile,
        downloads,
        user_agent: "UltarWeb/page".into(),
        filter: None,
        proxy: None,
        proxy_socket: None,
        audio_socket: None,
        direct: true,
        spatial: false,
    };
    let mut engine = RemoteEngine::start(&config)?;
    let tab = engine.create_tab(false)?;
    engine.resize(tab, SIZE.0, SIZE.1, 1.0)?;
    engine.set_visible(tab, true)?;
    engine.load(tab, &page())?;
    Ok(Run {
        engine,
        tab,
        title: String::new(),
        rest: VecDeque::new(),
        folder,
    })
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program] = args.as_slice() else {
        return Err("usage: page_questions <ultar-web-engine>".into());
    };
    let mut r = start(program)?;
    println!("engine ready");
    dialogs(&mut r)?;
    select(&mut r)?;
    files(&mut r)?;
    context(&mut r)?;
    pasted(&mut r)?;
    save_picture(&mut r)?;
    attachment(&mut r)?;
    let _ = std::fs::remove_dir_all(Path::new(&r.folder));
    println!("WPE-PAGE: OK");
    Ok(())
}
