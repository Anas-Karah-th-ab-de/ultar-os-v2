//! Which scripts the engine's fonts can show (OFFEN-PLAN 2.10b), with the real WebKit and only
//! the fonts of the bundle: a test page draws sample characters of Chinese, Japanese, Korean and
//! Thai on a canvas and compares each with the box drawn for a character no font has (U+E000,
//! private use). A character that looks like that box is missing. Emoji (1.5) count when they are
//! drawn in colour, and a joined one (a flag, a skin tone) only as one picture. The page puts the
//! result in its title, `glyphs la=n/m zh=n/m ja=n/m ko=n/m th=n/m em=n/m` (characters drawn of
//! those sampled), and the picture of the page is saved for a look.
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
/// A face, a cat, a flag, a thumb with a skin tone, an astronaut, a red heart.
const EMOJI: [&str; 6] = [
    "\u{1f600}",
    "\u{1f408}",
    "\u{1f1f8}\u{1f1fe}",
    "\u{1f44d}\u{1f3fd}",
    "\u{1f469}\u{200d}\u{1f680}",
    "\u{2764}\u{fe0f}",
];

fn page() -> String {
    let samples: Vec<String> = SAMPLES
        .iter()
        .map(|(tag, text)| format!("['{tag}','{text}']"))
        .collect();
    let emoji: Vec<String> = EMOJI.iter().map(|e| format!("'{e}'")).collect();
    let mut lines: Vec<String> = SAMPLES
        .iter()
        .map(|(tag, text)| format!("<p lang={tag}>{tag}: {text}</p>"))
        .collect();
    lines.push(format!("<p>em: {}</p>", EMOJI.join(" ")));
    let html = format!(
        r#"<!doctype html><html><head><meta charset=utf-8><title>start</title>
<style>body{{margin:8px;font:28px sans-serif;background:#fff;color:#000}} p{{margin:4px 0}}</style>
</head><body>{lines}<canvas id=c width=64 height=64 style="display:none"></canvas><script>
function pixels(ch){{
  var c=document.getElementById('c'), x=c.getContext('2d');
  x.clearRect(0,0,64,64); x.fillStyle='#000'; x.font='48px sans-serif'; x.textBaseline='top';
  x.fillText(ch,4,4); return x.getImageData(0,0,64,64).data;
}}
function shape(ch){{ return pixels(ch).join(','); }}
function wide(ch){{
  var x=document.getElementById('c').getContext('2d'); x.font='48px sans-serif';
  return x.measureText(ch).width;
}}
function coloured(ch){{
  for(var d=pixels(ch), i=0; i<d.length; i+=4)
    if(d[i+3]>200 && Math.max(d[i],d[i+1],d[i+2])-Math.min(d[i],d[i+1],d[i+2])>60) return true;
  return false;
}}
window.onload=function(){{ setTimeout(function(){{
  var none=shape('\ue000'), out=[];
  [{samples}].forEach(function(s){{
    var chars=Array.from(s[1]), drawn=chars.filter(function(ch){{return shape(ch)!==none}}).length;
    out.push(s[0]+'='+drawn+'/'+chars.length);
  }});
  var emoji=[{emoji}], one=1.5*wide(emoji[0]);
  var good=emoji.filter(function(e){{return coloured(e)&&wide(e)<one}});
  out.push('em='+good.length+'/'+emoji.length);
  document.title='glyphs '+out.join(' ');
}},300) }};
</script></body></html>"#,
        lines = lines.join(""),
        samples = samples.join(","),
        emoji = emoji.join(",")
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
