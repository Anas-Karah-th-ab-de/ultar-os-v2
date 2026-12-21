//! What a page asks (OFFEN-PLAN 2.10b) with the real WebKit, without a screen: the browser's side
//! (`RemoteEngine`) starts the engine host as the browser does and plays the person. A test page
//! asks `alert`, `confirm`, `prompt`, has a `<select>`, a file field that takes several files, a
//! link, a picture and a text field; the program clicks them with the engine's own pointer input,
//! answers every question over the protocol and reads what the page saw from its title. The
//! context menu is asked for with a secondary click on the link, the picture and the field; "cut"
//! in the field and "save picture" (a download of the picture) go back to WebKit; what WebKit cut
//! comes back as the text for the system's clipboard.
//!
//! `page_questions <ultar-web-engine>` – prints every step and `WPE-PAGE: OK`, or ends with exit
//! code 1 naming the step that failed.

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

/// The test page: every answer it sees becomes its title.
fn page() -> String {
    let html = format!(
        r#"<!doctype html><html><head><title>start</title><style>
body{{margin:0}} *{{position:absolute;box-sizing:border-box}}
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
            for event in self.engine.poll(Some(Duration::from_millis(100)))? {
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
    save_picture(&mut r)?;
    let _ = std::fs::remove_dir_all(Path::new(&r.folder));
    println!("WPE-PAGE: OK");
    Ok(())
}
