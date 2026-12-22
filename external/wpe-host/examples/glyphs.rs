//! Which scripts the engine's fonts can show (OFFEN-PLAN 2.10b), with the real WebKit and only
//! the fonts of the bundle: a test page draws sample characters of Chinese, Japanese, Korean and
//! Thai on a canvas and compares each with the box drawn for a character no font has (U+E000,
//! private use). A character that looks like that box is missing. The page puts the result in its
//! title, `glyphs la=n/m zh=n/m ja=n/m ko=n/m th=n/m` (characters drawn of those sampled), and the
//! picture of the page is saved for a look.
//!
//! `glyphs <ultar-web-engine> <out.ppm>` – prints the result and `WPE-GLYPHS: OK` when every
//! sample is drawn, else ends with exit code 1.

use std::io::Write;
use std::time::{Duration, Instant};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::{EngineEvent, WebEngine};

type Failure = Box<dyn std::error::Error>;

/// Size of the page in pixels.
const SIZE: (u32, u32) = (640, 360);
/// How long the page may take.
const PATIENCE: Duration = Duration::from_secs(90);

/// The sample characters of each script.
const SAMPLES: [(&str, &str); 5] = [
    // the counter-check: Latin is in every bundle
    ("la", "Abcxyz"),
    ("zh", "中文字体汉语简繁體"),
    ("ja", "あいうアイウ日本語"),
    ("ko", "한국어글자가나다"),
    ("th", "ภาษาไทยกขค"),
];

fn page() -> String {
    let samples: Vec<String> = SAMPLES
        .iter()
        .map(|(tag, text)| format!("['{tag}','{text}']"))
        .collect();
    let lines: Vec<String> = SAMPLES
        .iter()
        .map(|(tag, text)| format!("<p lang={tag}>{tag}: {text}</p>"))
        .collect();
    let html = format!(
        r#"<!doctype html><html><head><meta charset=utf-8><title>start</title>
<style>body{{margin:8px;font:28px sans-serif;background:#fff;color:#000}} p{{margin:4px 0}}</style>
</head><body>{lines}<canvas id=c width=64 height=64 style="display:none"></canvas><script>
function shape(ch){{
  var c=document.getElementById('c'), x=c.getContext('2d');
  x.clearRect(0,0,64,64); x.fillStyle='#000'; x.font='48px sans-serif'; x.textBaseline='top';
  x.fillText(ch,4,4); return x.getImageData(0,0,64,64).data.join(',');
}}
window.onload=function(){{ setTimeout(function(){{
  var none=shape('\ue000'), out=[];
  [{samples}].forEach(function(s){{
    var chars=Array.from(s[1]), drawn=chars.filter(function(ch){{return shape(ch)!==none}}).length;
    out.push(s[0]+'='+drawn+'/'+chars.length);
  }});
  document.title='glyphs '+out.join(' ');
}},300) }};
</script></body></html>"#,
        lines = lines.join(""),
        samples = samples.join(",")
    );
    let encoded: String = html
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("data:text/html;charset=utf-8,{encoded}")
}

fn save(engine: &RemoteEngine, tab: ultar_web::engine::TabId, out: &str) -> Result<(), Failure> {
    let Some(view) = engine.frame(tab) else {
        return Ok(());
    };
    let mut picture = format!("P6\n{} {}\n255\n", view.width, view.height).into_bytes();
    for y in 0..view.height as usize {
        for x in 0..view.width as usize {
            let at = y * view.stride + x * 4;
            let bgra = view.pixels.get(at..at + 4).unwrap_or(&[0; 4]);
            picture.extend([bgra[2], bgra[1], bgra[0]]);
        }
    }
    std::fs::File::create(out)?.write_all(&picture)?;
    println!("saved {out}");
    Ok(())
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program, out] = args.as_slice() else {
        return Err("usage: glyphs <ultar-web-engine> <out.ppm>".into());
    };
    let folder = std::env::temp_dir().join(format!("ultar-wpe-glyphs-{}", std::process::id()));
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    let mut engine = RemoteEngine::start(&HostConfig {
        program: program.into(),
        cell: None,
        profile,
        downloads,
        user_agent: "UltarWeb/glyphs".into(),
        filter: None,
        proxy: None,
        proxy_socket: None,
        audio_socket: None,
        direct: true,
        spatial: false,
    })?;
    let tab = engine.create_tab(false)?;
    engine.resize(tab, SIZE.0, SIZE.1, 1.0)?;
    engine.set_visible(tab, true)?;
    engine.load(tab, &page())?;
    let deadline = Instant::now() + PATIENCE;
    let mut result = None;
    while result.is_none() && Instant::now() < deadline {
        for event in engine.poll(Some(Duration::from_millis(100)))? {
            if let EngineEvent::Title { title, .. } = event {
                if title.starts_with("glyphs ") {
                    result = Some(title);
                }
            }
        }
    }
    // a moment for the last picture of the page
    let until = Instant::now() + Duration::from_millis(800);
    while Instant::now() < until {
        engine.poll(Some(Duration::from_millis(100)))?;
    }
    save(&engine, tab, out)?;
    let _ = std::fs::remove_dir_all(&folder);
    let Some(result) = result else {
        return Err("the page gave no result".into());
    };
    println!("{result}");
    let complete = result.split(' ').skip(1).all(|part| {
        let counts = part.split_once('=').map_or("", |(_, c)| c);
        counts
            .split_once('/')
            .is_some_and(|(drawn, all)| drawn == all)
    });
    if !complete {
        return Err(format!("missing glyphs: {result}").into());
    }
    println!("WPE-GLYPHS: OK");
    Ok(())
}
