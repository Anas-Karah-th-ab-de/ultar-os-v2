//! The first run with WebKit, without a screen: the browser's side (`RemoteEngine`) starts this
//! host the way the browser of the TV box does (straight to the internet, no cell), loads a
//! page, waits until its script has run and its picture has arrived, and saves what the
//! browser would show as a PPM picture.
//!
//! `shot <ultar-web-engine> <out.ppm> [address]`
//!
//! Without an address the page is built in: a blue page with a gold rectangle whose script
//! sets the title to `js-42`. For it the program checks the title and both colours and prints
//! `WPE-SHOT: OK`; if they do not come it ends with exit code 1. For another address it saves
//! the first picture after the page has loaded. Every event of the engine is printed.
//!
//! `ULTAR_SHOT_FILTER=<filter.json>` gives the engine the content filter the browser gives it;
//! after the page the program then waits until WebKit has compiled it into the profile
//! (`WPE-SHOT: filter ready`). `ULTAR_SHOT_FOLDER=<dir>` keeps profile and downloads there
//! instead of a new folder, so a second run finds what the first compiled.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::{EngineEvent, FrameView, TabId, WebEngine};
use ultar_web::privacy::gate::{pages::Pages, Gate};

type Failure = Box<dyn std::error::Error>;

/// Size of the page in pixels.
const SIZE: (u32, u32) = (640, 360);
/// The built-in page: `#204080` everywhere, `#e0a020` in the upper left quarter, a script.
const PAGE: &str = "data:text/html,<body style=\"margin:0;background:%23204080\">\
<div style=\"width:320px;height:180px;background:%23e0a020\"></div>\
<script>document.title=\"js-\"+6*7</script>";
/// The title the script of the built-in page sets.
const TITLE: &str = "js-42";
/// How long a page may take (WebKit under an emulator is slow).
const PATIENCE: Duration = Duration::from_secs(240);
/// How long compiling the full filter lists may take under an emulator.
const FILTER_PATIENCE: Duration = Duration::from_secs(1200);
/// The file WebKit's store keeps a compiled filter in: `ContentRuleList-<identifier>`
/// (`APIContentRuleListStore.cpp`), the identifier as the engine's C layer names it – the hash
/// in `<list>.id`, else size and time of change of the list (`filter_identifier` in
/// `system/hal/ultar-hal-wpe/shim/uw.c`). While compiling, WebKit writes a temporary
/// `ContentRuleList-XXXXXX` beside it, so only the exact name says that the list is complete.
fn compiled_name(list: &Path) -> std::io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let mut id_path = list.as_os_str().to_owned();
    id_path.push(".id");
    let hash = std::fs::read_to_string(&id_path).unwrap_or_default();
    let hash = hash.trim();
    let hex = (8..=64).contains(&hash.len())
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if hex {
        return Ok(format!("ContentRuleList-ultar-{hash}"));
    }
    let meta = std::fs::metadata(list)?;
    Ok(format!(
        "ContentRuleList-ultar-{}-{}",
        meta.size(),
        meta.mtime()
    ))
}

/// The colour at `(x, y)` as red, green, blue.
fn colour(view: &FrameView<'_>, x: u32, y: u32) -> Option<[u8; 3]> {
    let at = y as usize * view.stride + x as usize * 4;
    let bgra = view.pixels.get(at..at + 4)?;
    Some([bgra[2], bgra[1], bgra[0]])
}

fn near(colour: Option<[u8; 3]>, wanted: [u8; 3]) -> bool {
    colour.is_some_and(|c| c.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 3))
}

/// Whether the picture shows the built-in page.
fn shows_the_page(view: &FrameView<'_>) -> bool {
    (view.width, view.height) == SIZE
        && near(colour(view, 10, 10), [0xe0, 0xa0, 0x20])
        && near(colour(view, 600, 300), [0x20, 0x40, 0x80])
}

fn save(view: &FrameView<'_>, out: &Path) -> Result<(), Failure> {
    let mut picture = format!("P6\n{} {}\n255\n", view.width, view.height).into_bytes();
    for y in 0..view.height {
        for x in 0..view.width {
            picture.extend(colour(view, x, y).unwrap_or_default());
        }
    }
    std::fs::File::create(out)?.write_all(&picture)?;
    Ok(())
}

fn start(program: &str, filter: Option<PathBuf>) -> Result<(RemoteEngine, PathBuf), Failure> {
    let folder = std::env::var_os("ULTAR_SHOT_FOLDER").map_or_else(
        || std::env::temp_dir().join(format!("ultar-wpe-shot-{}", std::process::id())),
        PathBuf::from,
    );
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    // `ULTAR_SHOT_GATE=1`: through the browser's gate, as the browser does (device check of the
    // gate), with what it says about an address it refuses (`LANG`)
    let words = ultar_web::catalog::translator(ultar_i18n::Lang::from_env())?;
    let gate = std::env::var("ULTAR_SHOT_GATE")
        .is_ok_and(|v| v == "1")
        .then(|| Gate::start_via(None, Pages::new(&words)))
        .transpose()?;
    let config = HostConfig {
        program: program.into(),
        cell: None,
        profile: profile.clone(),
        downloads,
        user_agent: "UltarWeb/shot".into(),
        filter,
        proxy: gate.as_ref().map(|g| g.proxy_url()),
        proxy_socket: None,
        audio_socket: None,
        direct: gate.is_none(),
        spatial: false,
    };
    Ok((RemoteEngine::start(&config)?, profile))
}

/// Waits until the compiled filter is there – in `<list>.store` beside the list (compiled into
/// the bundle) or in the profile –, serving the engine meanwhile.
fn filter_ready(engine: &mut RemoteEngine, profile: &Path, list: &Path) -> Result<bool, Failure> {
    let name = compiled_name(list)?;
    let mut bundled = list.as_os_str().to_owned();
    bundled.push(".store");
    let places = [
        PathBuf::from(bundled).join(&name),
        profile.join("filter").join(&name),
    ];
    let started = Instant::now();
    while started.elapsed() < FILTER_PATIENCE {
        if places.iter().any(|p| p.is_file()) {
            println!(
                "WPE-SHOT: filter ready after {:.1} s",
                started.elapsed().as_secs_f64()
            );
            return Ok(true);
        }
        for event in engine.poll(Some(Duration::from_millis(500)))? {
            println!("{event:?}");
        }
    }
    Ok(false)
}

/// What the run has seen so far.
#[derive(Default)]
struct Seen {
    title: String,
    loaded: bool,
    frames: u32,
}

impl Seen {
    fn note(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::Frame { .. } => self.frames += 1,
            EngineEvent::Title { title, .. } => {
                println!("title: {title}");
                self.title = title;
            }
            EngineEvent::Progress { loading, .. } => self.loaded |= !loading,
            other => println!("{other:?}"),
        }
    }
}

/// Waits for the picture of the page; `true` when it came as expected.
fn watch(engine: &mut RemoteEngine, tab: TabId, built_in: bool) -> Result<bool, Failure> {
    let mut seen = Seen::default();
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        for event in engine.poll(Some(Duration::from_millis(200)))? {
            seen.note(event);
        }
        let Some(view) = engine.frame(tab) else {
            continue;
        };
        let done = match built_in {
            true => seen.title == TITLE && shows_the_page(&view),
            false => seen.loaded && seen.frames > 0,
        };
        if done {
            println!("frames: {}", seen.frames);
            linger(engine, &mut seen)?;
            return Ok(true);
        }
    }
    println!("gave up: title {:?}, {} frames", seen.title, seen.frames);
    Ok(false)
}

/// `ULTAR_SHOT_LINGER=<s>`: keeps the page for that long after it came and prints what it still
/// does (titles a test page sets while its requests finish).
fn linger(engine: &mut RemoteEngine, seen: &mut Seen) -> Result<(), Failure> {
    let secs = std::env::var("ULTAR_SHOT_LINGER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        for event in engine.poll(Some(Duration::from_millis(200)))? {
            seen.note(event);
        }
    }
    Ok(())
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (program, out, address) = match args.as_slice() {
        [program, out] => (program, out, None),
        [program, out, address] => (program, out, Some(address.as_str())),
        _ => return Err("usage: shot <ultar-web-engine> <out.ppm> [address]".into()),
    };
    let filter = std::env::var_os("ULTAR_SHOT_FILTER").map(PathBuf::from);
    let (mut engine, profile) = start(program, filter.clone())?;
    println!("engine ready");
    let tab = engine.create_tab(false)?;
    engine.resize(tab, SIZE.0, SIZE.1, 1.0)?;
    engine.set_visible(tab, true)?;
    engine.load(tab, address.unwrap_or(PAGE))?;
    let came = watch(&mut engine, tab, address.is_none())?;
    if let Some(view) = engine.frame(tab) {
        save(&view, Path::new(out))?;
        println!("saved {out} ({} x {})", view.width, view.height);
    }
    if !came {
        return Err("the page did not come as expected".into());
    }
    println!("WPE-SHOT: OK");
    if let Some(list) = &filter {
        if !filter_ready(&mut engine, &profile, list)? {
            return Err("the content filter was not compiled".into());
        }
    }
    Ok(())
}
