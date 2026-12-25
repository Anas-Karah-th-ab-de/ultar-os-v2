//! What a field lacks when a form is not sent (OFFEN-PLAN 2.26), with the real WebKit and without
//! a screen. WebKit says it in the page, in English, and a page can read the words; the engine
//! host reports it instead, and the window says it in the person's language. A test page has one
//! form after the other, and this program clicks "next": every field that holds a form back is
//! reported once, with the reason and with the page's own words where it has some; nothing is
//! reported when the page only looks (`checkValidity`), says it itself (`preventDefault`), or
//! makes the event up. WebKit's bubble does not show: below the field the picture stays white.
//! (In an element the page made up WebKit goes on speaking itself: there the bubble shows, which
//! is also the proof that this program sees one.) For the page all is as before: the words are
//! English, the keyboard is in the field, and there is no `window.webkit`.
//!
//! `form_faults <ultar-web-engine>` – prints every step and `WPE-FORM: OK`, or ends with exit
//! code 1 naming the step that failed.

use std::time::{Duration, Instant};
use ultar_web::engine::page_ui::{FormFault, FormKind};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::{EngineEvent, PointerInput, TabId, WebEngine};

type Failure = Box<dyn std::error::Error>;

/// Size of the page in pixels.
const SIZE: (u32, u32) = (640, 360);
/// How long one step may take.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long something that must not come is waited for.
const AFTER: Duration = Duration::from_millis(900);
/// The page's button "next".
const NEXT: (f32, f32) = (60.0, 20.0);
/// Where WebKit's bubble would show: below the field.
const BELOW: [u32; 4] = [200, 100, 500, 200];
/// What a page does with a form the person sends.
const SEND: &str = "form.requestSubmit()";

/// One form.
struct Case {
    /// Its fields; the first one is `f` in `does`.
    fields: &'static str,
    /// What the page does with it.
    does: &'static str,
    /// What the person types into the first field before.
    typed: &'static str,
    /// What is reported.
    said: Option<(FormKind, &'static str)>,
    /// What the page sees then: whether it was sent, and `validationMessage`.
    seen: &'static str,
}

const fn case(
    fields: &'static str,
    said: Option<(FormKind, &'static str)>,
    seen: &'static str,
) -> Case {
    Case {
        fields,
        does: SEND,
        typed: "",
        said,
        seen,
    }
}

impl Case {
    const fn does(mut self, does: &'static str) -> Case {
        self.does = does;
        self
    }

    const fn typed(mut self, typed: &'static str) -> Case {
        self.typed = typed;
        self
    }
}

const FILL: &str = "held, Fill out this field";

/// The forms, each with what has to come of it.
const CASES: [Case; 24] = [
    case("<input required>", Some((FormKind::Empty, "")), FILL),
    case(
        "<textarea required></textarea>",
        Some((FormKind::Empty, "")),
        FILL,
    ),
    case(
        "<input type=checkbox required>",
        Some((FormKind::Tick, "")),
        "held, Select this checkbox",
    ),
    case(
        "<input type=radio name=r required>",
        Some((FormKind::Choose, "")),
        "held, Select one of these options",
    ),
    case(
        "<select required><option value=''>-</option><option>a</option></select>",
        Some((FormKind::List, "")),
        "held, Select an item in the list",
    ),
    case(
        "<input type=file required>",
        Some((FormKind::File, "")),
        "held, Select a file",
    ),
    case(
        "<input type=email value=abc>",
        Some((FormKind::Email, "")),
        "held, Enter an email address",
    ),
    case(
        "<input type=url value=abc>",
        Some((FormKind::Address, "")),
        "held, Enter a URL",
    ),
    case(
        "<input pattern='[0-9]{3}' value=abc title='Drei Ziffern'>",
        Some((FormKind::Pattern, "Drei Ziffern")),
        "held, Match the requested format: Drei Ziffern",
    ),
    case(
        "<input pattern='[0-9]{3}' value=abc>",
        Some((FormKind::Pattern, "")),
        "held, Match the requested format",
    ),
    case(
        "<input type=number min=5 value=3>",
        Some((FormKind::Low, "5")),
        "held, Value must be greater than or equal to 5",
    ),
    case(
        "<input type=number max=5 value=9>",
        Some((FormKind::High, "5")),
        "held, Value must be less than or equal to 5",
    ),
    case(
        "<input type=number min=0 value=3.5>",
        Some((FormKind::Value, "")),
        "held, Enter a valid value",
    ),
    case("<input minlength=8>", Some((FormKind::Short, "8")), "held").typed("abc"),
    case("<input type=number>", Some((FormKind::Number, "")), "held").typed("-"),
    case(
        "<input>",
        Some((FormKind::Page, "Nur montags")),
        "held, Nur montags",
    )
    .does("f.setCustomValidity('Nur montags');form.requestSubmit()"),
    case("<input required>", Some((FormKind::Empty, "")), FILL).does("f.reportValidity()"),
    // a form in a frame of the page
    case(
        "<iframe srcdoc='<form><input required></form>'></iframe>",
        Some((FormKind::Empty, "")),
        "held",
    )
    .does("f.contentDocument.forms[0].requestSubmit()"),
    // nothing to say
    case("<input required value=x>", None, "sent"),
    case("<input required formnovalidate>", None, "sent")
        .does("form.noValidate=true;form.requestSubmit()"),
    case("<input required>", None, FILL).does("form.checkValidity();f.checkValidity()"),
    case(
        "<input required oninvalid='event.preventDefault()'>",
        None,
        FILL,
    ),
    case("<input required>", None, FILL).does("f.dispatchEvent(new Event('invalid'))"),
    // the field of an element the page made up: WebKit's own bubble
    case("<div></div>", None, "held").does(
        "const own=document.createElement('div');document.body.append(own);\
         own.style.cssText='position:absolute;left:200px;top:60px';\
         own.attachShadow({mode:'open'}).innerHTML='<form><input required></form>';\
         own.shadowRoot.querySelector('form').requestSubmit()",
    ),
];

/// The page: "next" shows the next form and does with it what the case says – at the second click
/// if the person types into it first. What it sees then becomes its title, after the number.
fn page() -> String {
    let forms = CASES.iter().map(|c| {
        let typed = !c.typed.is_empty();
        format!("[{:?},(form,f)=>{{{}}},{typed}]", c.fields, c.does)
    });
    let forms = forms.collect::<Vec<_>>().join(",\n");
    let html = format!(
        "<!doctype html><title>start</title><style>\
*{{margin:0;box-sizing:border-box}} body{{background:#fff}}\
button{{position:fixed;left:0;top:0;width:120px;height:40px}}\
form{{position:absolute;left:200px;top:60px}} form>*{{display:block;width:300px;height:30px}}\
iframe,div{{border:0;outline:0}}</style>\
<button>weiter</button><form onsubmit='sent=true;return false'></form><script>
const forms=[{forms}],form=document.querySelector('form');
let n=0,sent=false,waits=false;
document.querySelector('button').onclick=()=>{{
 const [fields,does,typed]=forms[n];
 if(!waits){{form.reset();form.noValidate=sent=false;form.innerHTML=fields}}
 const f=form.firstElementChild;
 if(typed&&!waits){{waits=true;f.focus();document.title=(n+1)+' waits';return}}
 waits=false;n++;
 setTimeout(()=>{{does(form,f);setTimeout(()=>{{
  const words=sent||!f.validationMessage?'':', '+f.validationMessage;
  const held=document.activeElement===f?' in it':'';
  const trace=typeof window.webkit==='undefined'?'':' webkit';
  document.title=n+' '+(sent?'sent':'held')+words+held+trace;
 }},100)}},f.localName==='iframe'?300:0);
}};
</script>"
    );
    // (an address has at most 8 KiB on its way to the host: only what has to be is coded)
    let coded = html.bytes().map(|b| match b {
        b' ' | b'"' | b'#' | b'%' | b'<' | b'>' | b'\\' | b'\n' => format!("%{b:02X}"),
        b => char::from(b).to_string(),
    });
    format!("data:text/html;charset=utf-8,{}", coded.collect::<String>())
}

struct Run {
    engine: RemoteEngine,
    tab: TabId,
    title: String,
    faults: Vec<FormFault>,
}

impl Run {
    fn turn(&mut self) -> Result<(), Failure> {
        for event in self.engine.poll(Some(Duration::from_millis(50)))? {
            match event {
                EngineEvent::Title { title, .. } => self.title = title,
                EngineEvent::FormFault { tab, fault } if tab == self.tab => self.faults.push(fault),
                EngineEvent::Crashed { .. } => return Err("the page ended".into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// The title once it begins with `start`.
    fn title(&mut self, start: &str) -> Result<String, Failure> {
        let end = Instant::now() + PATIENCE;
        while !self.title.starts_with(start) {
            self.turn()?;
            if Instant::now() > end {
                return Err(format!("waited for {start:?}: title {:?}", self.title).into());
            }
        }
        Ok(self.title[start.len()..].to_owned())
    }

    fn next(&mut self) -> Result<(), Failure> {
        let ((x, y), button) = (NEXT, 1);
        for input in [
            PointerInput::Move { x, y },
            PointerInput::Down { x, y, button },
            PointerInput::Up { x, y, button },
        ] {
            self.engine.pointer(self.tab, input)?;
        }
        Ok(())
    }

    /// Whether anything but white shows below the field.
    fn bubble(&self) -> Result<bool, Failure> {
        let view = self.engine.frame(self.tab).ok_or("no picture")?;
        let [x0, y0, x1, y1] = BELOW;
        Ok((y0..y1).any(|y| {
            let row = y as usize * view.stride;
            let part = view.pixels.get(row + x0 as usize * 4..row + x1 as usize * 4);
            part.is_none_or(|part| part.chunks_exact(4).any(|p| p[..3] != [255; 3]))
        }))
    }

    /// The form of number `n` (from 1); `true` when what came of it is right.
    fn case(&mut self, n: usize, case: &Case) -> Result<bool, Failure> {
        self.faults.clear();
        self.next()?;
        if !case.typed.is_empty() {
            self.title(&format!("{n} waits"))?;
            if !self.engine.insert_text(self.tab, case.typed)? {
                return Err("the host cannot take a text".into());
            }
            self.next()?;
        }
        // (behind the number is a blank, so 1 is not 10)
        let seen = match case.typed.is_empty() {
            true => self.title(&format!("{n} "))?,
            false => {
                let done = [format!("{n} held"), format!("{n} sent")];
                let end = Instant::now() + PATIENCE;
                while !done.iter().any(|d| self.title.starts_with(d)) && Instant::now() < end {
                    self.turn()?;
                }
                self.title[self.title.find(' ').map_or(0, |at| at + 1)..].to_owned()
            }
        };
        let end = Instant::now() + AFTER;
        while Instant::now() < end {
            self.turn()?;
        }
        let said: Vec<(FormKind, &str)> = self
            .faults
            .iter()
            .map(|f| (f.kind, f.detail.as_str()))
            .collect();
        let bubble = self.bubble()?;
        println!("form {n} {}: {said:?}, page: {seen:?}, bubble: {bubble}", case.fields);
        let wanted: Vec<(FormKind, &str)> = case.said.into_iter().collect();
        let own = case.fields.starts_with("<div>");
        let right = said == wanted && bubble == own && seen.starts_with(case.seen);
        // a field that is reported has the keyboard (that of a frame inside the frame)
        let there = case.said.is_none() || seen.contains(" in it");
        let right = right && there && !seen.ends_with("webkit");
        if !right {
            println!("WRONG form {n}: wanted {wanted:?}, {:?}", case.seen);
        }
        Ok(right)
    }
}

fn start(program: &str) -> Result<Run, Failure> {
    let folder = std::env::temp_dir().join(format!("ultar-wpe-form-{}", std::process::id()));
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    let mut engine = RemoteEngine::start(&HostConfig {
        program: program.into(),
        cell: None,
        profile,
        downloads,
        user_agent: "UltarWeb/form".into(),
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
    Ok(Run {
        engine,
        tab,
        title: String::new(),
        faults: Vec::new(),
    })
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program] = args.as_slice() else {
        return Err("usage: form_faults <ultar-web-engine>".into());
    };
    let mut run = start(program)?;
    run.title("start")?;
    let mut wrong = 0;
    for (n, case) in (1..).zip(&CASES) {
        if !run.case(n, case)? {
            wrong += 1;
        }
    }
    if wrong > 0 {
        return Err(format!("{wrong} of {} forms are wrong", CASES.len()).into());
    }
    println!("WPE-FORM: OK");
    Ok(())
}
