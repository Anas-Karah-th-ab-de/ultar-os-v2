//! The host against a stand-in for WebKit, with the browser's own engine end
//! (`ultar_web::engine::remote::RemoteEngine`) on the other side of the socket: what the
//! browser sends reaches the engine, what the engine reports and paints reaches the browser.

pub(crate) mod fake;
mod page;

use crate::engine::Happened;
use crate::host::Host;
use fake::{Fake, Script, Shot};
use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_web::engine::remote::RemoteEngine;
use ultar_web::engine::{
    DownloadId, EngineEvent, Filter, FrameDamage, KeyInput, PermissionKind, PointerInput,
    RequestId, TabId, WebEngine, MAX_TABS,
};
use ultar_web::ipc::{Command, HostLink, LinkError};

/// A host over the stand-in and the browser's engine end, both in this thread.
struct Bench {
    host: Host<Fake>,
    browser: RemoteEngine,
    /// The browser's socket once more, for commands its engine end would not send.
    raw: UnixStream,
    script: Arc<Mutex<Script>>,
}

impl Bench {
    fn new(downloads: Option<PathBuf>) -> Bench {
        let (host_end, browser_end) = UnixStream::pair().unwrap();
        let raw = browser_end.try_clone().unwrap();
        let script = Arc::new(Mutex::new(Script::default()));
        let link = HostLink::from_socket(host_end).unwrap();
        let mut host = Host::new(Fake::new(script.clone(), false), link, downloads);
        let mut browser = RemoteEngine::with_socket(OwnedFd::from(browser_end));
        // as in the browser: nothing is asked of a host before it said what it speaks
        host.greet().unwrap();
        browser.wait_ready(Duration::from_secs(5)).unwrap();
        Bench {
            host,
            browser,
            raw,
            script,
        }
    }

    /// The host handles what the engine reported and what the browser sent. Gives what it
    /// asked of the engine.
    fn turn(&mut self) -> Vec<String> {
        self.script
            .lock()
            .unwrap()
            .happened
            .push_back(Happened::Socket);
        assert!(!self.host.turn().unwrap(), "the browser did not say Quit");
        std::mem::take(&mut self.script.lock().unwrap().calls)
    }

    /// The engine reports something.
    fn happens(&mut self, happened: Happened) -> Vec<String> {
        self.script.lock().unwrap().happened.push_back(happened);
        self.turn()
    }

    /// The engine has rendered `shot` for `tab`.
    fn paint(&mut self, tab: TabId, shot: Shot) -> Vec<String> {
        self.script.lock().unwrap().pictures.insert(tab.0, shot);
        self.happens(Happened::Frame { tab })
    }

    /// What reached the browser. As in the real browser, a picture is read and answered with
    /// `FrameDone` here.
    fn seen(&mut self) -> Vec<EngineEvent> {
        self.browser.poll(Some(Duration::ZERO)).unwrap()
    }

    fn send_raw(&mut self, command: &Command) {
        self.raw.write_all(&command.encode()).unwrap();
    }

    /// A tab the browser shows.
    fn shown_tab(&mut self) -> TabId {
        let tab = self.browser.create_tab(false).unwrap();
        self.browser.set_visible(tab, true).unwrap();
        self.turn();
        tab
    }

    /// The bytes of the browser's copy of the page.
    fn pixels(&self, tab: TabId) -> Vec<u8> {
        self.browser.frame(tab).unwrap().pixels.to_vec()
    }
}

#[test]
fn a_new_tab_is_hidden_until_the_browser_shows_it() {
    let mut b = Bench::new(None);
    let tab = b.browser.create_tab(true).unwrap();
    assert_eq!(b.turn(), ["create 1 true", "visible 1 false"]);
    b.browser.set_visible(tab, true).unwrap();
    assert_eq!(b.turn(), ["visible 1 true"]);
    b.browser.close_tab(tab).unwrap();
    assert_eq!(b.turn(), ["close 1"]);
    // an engine that refuses a tab: the host keeps none, and what follows for it is dropped
    b.script.lock().unwrap().refuse_tabs = true;
    b.send_raw(&Command::CreateTab(TabId(9), false));
    b.send_raw(&Command::Reload(TabId(9)));
    assert_eq!(b.turn(), ["create 9 false"]);
}

/// A tab for an address in the home network is one like the others, but for the way it was made.
#[test]
fn a_tab_of_the_home_network_is_made_with_its_gate() {
    let mut b = Bench::new(None);
    assert!(b.browser.homes());
    let tab = b.browser.create_home_tab(8123).unwrap().unwrap();
    assert_eq!(b.turn(), ["home 1 8123", "visible 1 false"]);
    b.browser.load(tab, "http://192.168.0.1/").unwrap();
    b.browser.close_tab(tab).unwrap();
    assert_eq!(b.turn(), ["load 1 http://192.168.0.1/", "close 1"]);
    // a number in use, and an engine that refuses
    let first = b.browser.create_tab(false).unwrap();
    b.send_raw(&Command::HomeTab(first, 8123));
    assert_eq!(b.turn(), ["create 2 false", "visible 2 false"]);
    b.script.lock().unwrap().refuse_tabs = true;
    b.send_raw(&Command::HomeTab(TabId(9), 8123));
    b.send_raw(&Command::Reload(TabId(9)));
    assert_eq!(b.turn(), ["home 9 8123"]);
}

/// The browser knows before its first tab whether ads and trackers are blocked, and hears of it
/// when the engine has translated its list or cannot use it.
#[test]
fn the_browser_hears_whether_the_filter_list_is_at_work() {
    let mut b = Bench::new(None);
    assert_eq!(b.browser.filter(), Filter::Missing);
    for state in [Filter::Preparing, Filter::Active, Filter::Missing] {
        b.happens(Happened::Filter(state));
        assert_eq!(b.seen(), [EngineEvent::Filter(state)]);
        assert_eq!(b.browser.filter(), state);
    }
    // and right at the start, from an engine whose list was compiled already
    let (host_end, browser_end) = UnixStream::pair().unwrap();
    let script = Arc::new(Mutex::new(Script {
        filter: Filter::Active,
        ..Script::default()
    }));
    let link = HostLink::from_socket(host_end).unwrap();
    let mut host = Host::new(Fake::new(script, false), link, None);
    host.greet().unwrap();
    let mut browser = RemoteEngine::with_socket(OwnedFd::from(browser_end));
    browser.wait_ready(Duration::from_secs(5)).unwrap();
    assert_eq!(browser.filter(), Filter::Active);
}

#[test]
fn a_picture_reaches_the_browser_as_its_changed_rows() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    // rows of 20 bytes: 4 pixels and 4 bytes the browser must never see
    let mut shot = Shot::plain(4, 3, 20, 0x40);
    assert_eq!(
        b.paint(tab, shot.clone()),
        ["picture_done 1"],
        "copied: the engine paints on while the browser reads"
    );
    let whole = FrameDamage {
        x0: 0,
        y0: 0,
        x1: 4,
        y1: 3,
    };
    assert_eq!(b.seen(), [EngineEvent::Frame { tab, damage: whole }]);
    let view = b.browser.frame(tab).unwrap();
    assert_eq!((view.width, view.height, view.stride), (4, 3, 16));
    assert_eq!(b.pixels(tab), [0x40; 48]);
    assert!(
        b.turn().is_empty(),
        "the engine was told when it was copied"
    );
    // one row changes: only that row is reported and read
    shot.pixels[20..24].copy_from_slice(&[1, 2, 3, 255]);
    assert_eq!(b.paint(tab, shot.clone()), ["picture_done 1"]);
    let row = FrameDamage {
        x0: 0,
        y0: 1,
        x1: 4,
        y1: 2,
    };
    assert_eq!(b.seen(), [EngineEvent::Frame { tab, damage: row }]);
    assert_eq!(b.pixels(tab)[16..20], [1, 2, 3, 255]);
    assert!(b.turn().is_empty());
    // the same picture again: nothing for the browser, the engine goes on at once
    assert_eq!(b.paint(tab, shot), ["picture_done 1"]);
    assert!(b.seen().is_empty());
    // another size: a new buffer, reported whole
    assert_eq!(b.paint(tab, Shot::plain(2, 2, 8, 0)), ["picture_done 1"]);
    let small = FrameDamage {
        x0: 0,
        y0: 0,
        x1: 2,
        y1: 2,
    };
    assert_eq!(b.seen(), [EngineEvent::Frame { tab, damage: small }]);
    assert_eq!(b.pixels(tab), [0; 16]);
}

#[test]
fn the_engine_renders_ahead_by_one_picture_at_most() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    // copied into the shared memory: the engine may render the next one at once
    assert_eq!(b.paint(tab, Shot::plain(2, 2, 8, 1)), ["picture_done 1"]);
    // a second picture before the browser read the first: held back, no go for the engine
    assert!(b.paint(tab, Shot::plain(2, 2, 8, 2)).is_empty());
    let seen = b.seen();
    assert_eq!(seen.len(), 1, "one picture on the way: {seen:?}");
    assert_eq!(b.pixels(tab), [1; 16]);
    // the browser's FrameDone lets the newer one out, and the engine on
    assert_eq!(b.turn(), ["picture_done 1"]);
    assert_eq!(b.seen().len(), 1);
    assert_eq!(b.pixels(tab), [2; 16]);
    assert!(b.turn().is_empty());
    // a FrameDone nobody waits for changes nothing
    b.send_raw(&Command::FrameDone(tab));
    assert!(b.turn().is_empty());
}

#[test]
fn a_picture_nobody_needs_does_not_hold_the_engine_back() {
    let mut b = Bench::new(None);
    let tab = b.browser.create_tab(false).unwrap();
    b.turn();
    // a hidden tab
    assert_eq!(b.paint(tab, Shot::plain(2, 2, 8, 9)), ["picture_done 1"]);
    // a tab the browser never made
    assert_eq!(
        b.happens(Happened::Frame { tab: TabId(77) }),
        ["picture_done 77"]
    );
    b.browser.set_visible(tab, true).unwrap();
    assert_eq!(b.turn(), ["visible 1 true"]);
    // no size at all, and rows that are too short for the size
    assert_eq!(b.paint(tab, Shot::plain(0, 0, 0, 0)), ["picture_done 1"]);
    let mut short = Shot::plain(2, 2, 8, 9);
    short.pixels.truncate(15);
    assert_eq!(b.paint(tab, short), ["picture_done 1"]);
    assert!(b.seen().is_empty(), "none of them reached the browser");
}

#[test]
fn commands_reach_the_engine_only_for_tabs_the_host_knows() {
    let mut b = Bench::new(None);
    let ghost = TabId(40);
    let key = KeyInput {
        code: 28,
        character: 0,
        modifiers: 0,
        pressed: true,
    };
    for command in [
        Command::Load(ghost, "https://ultar.example/".into()),
        Command::Back(ghost),
        Command::Forward(ghost),
        Command::Reload(ghost),
        Command::Stop(ghost),
        Command::Resize(ghost, 800, 600, 1.0),
        Command::Visible(ghost, true),
        Command::Pointer(ghost, PointerInput::Move { x: 1.0, y: 1.0 }),
        Command::Key(ghost, key),
        Command::Protection(ghost, false),
        Command::Zoom(ghost, 120),
        Command::FrameDone(ghost),
        Command::CloseTab(ghost),
    ] {
        b.send_raw(&command);
    }
    assert!(b.turn().is_empty());
    let tab = b.shown_tab();
    b.browser.resize(tab, 0, 0, 1.0).unwrap(); // a hidden window: the page keeps its size
    b.browser.resize(tab, 1280, 720, 1.0).unwrap();
    b.browser.load(tab, "https://ultar.example/").unwrap();
    b.browser.back(tab).unwrap();
    b.browser.forward(tab).unwrap();
    b.browser.reload(tab).unwrap();
    b.browser.stop(tab).unwrap();
    b.browser.set_protection(tab, false).unwrap();
    b.browser.set_zoom(tab, 120).unwrap();
    b.browser.key(tab, key).unwrap();
    assert_eq!(
        b.turn(),
        [
            "resize 1 1280x720 1",
            "load 1 https://ultar.example/",
            "back 1",
            "forward 1",
            "reload 1",
            "stop 1",
            "protection 1 false",
            "zoom 1 120",
            // evdev 28 is Return: keycode 36 for the page, the named key 0xff0d
            "key 1 36 ff0d true",
        ]
    );
}

#[test]
fn the_host_keeps_no_more_tabs_than_the_browser_may_have() {
    let mut b = Bench::new(None);
    for n in 1..=MAX_TABS as u32 + 3 {
        b.send_raw(&Command::CreateTab(TabId(n), false));
    }
    b.send_raw(&Command::CreateTab(TabId(1), false)); // a number in use
    let calls = b.turn();
    let made = calls.iter().filter(|c| c.starts_with("create ")).count();
    assert_eq!(made, MAX_TABS);
}

#[test]
fn a_download_goes_into_the_downloads_folder_under_a_safe_name() {
    let folder = std::env::temp_dir().join(format!("ultar-wpe-host-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let url = "https://ultar.example/file";
    let asked = Happened::DownloadAsked {
        id: 7,
        url: url.into(),
        name: "../../etc/passwd".into(),
    };
    let mut b = Bench::new(Some(folder.clone()));
    let file = folder.join("passwd");
    assert_eq!(
        b.happens(asked.clone()),
        [format!("download 7 {}", file.display())]
    );
    b.happens(Happened::DownloadProgress {
        id: 7,
        received: 10,
        total: 40,
    });
    b.happens(Happened::DownloadFinished { id: 7, ok: true });
    let download = DownloadId(7);
    assert_eq!(
        b.seen(),
        [
            EngineEvent::DownloadStarted {
                download,
                url: url.into(),
                name: "passwd".into()
            },
            EngineEvent::DownloadProgress {
                download,
                received: 10,
                total: 40
            },
            EngineEvent::DownloadFinished { download, ok: true },
        ]
    );
    b.browser.cancel_download(download).unwrap();
    assert_eq!(b.turn(), ["cancel 7"]);
    // without a downloads folder every download is refused, and the browser hears nothing
    let mut b = Bench::new(None);
    assert_eq!(b.happens(asked), ["download 7 -"]);
    assert!(b.seen().is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_permission_is_asked_of_the_browser_or_refused() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let ask = |tab, request, kind| Happened::Permission {
        tab,
        request,
        kind,
        host: "ultar.example".into(),
    };
    assert!(b.happens(ask(tab, 5, 1)).is_empty(), "the browser decides");
    let request = RequestId(5);
    let (host, kind) = ("ultar.example".to_string(), PermissionKind::Camera);
    assert_eq!(
        b.seen(),
        [EngineEvent::Permission {
            tab,
            request,
            host,
            kind
        }]
    );
    b.browser.answer_permission(request, true).unwrap();
    assert_eq!(b.turn(), ["answer 5 true"]);
    // a right the browser does not know, a tab that is gone: refused without asking
    assert_eq!(b.happens(ask(tab, 6, 200)), ["answer 6 false"]);
    assert_eq!(b.happens(ask(TabId(9), 7, 1)), ["answer 7 false"]);
    assert!(b.seen().is_empty());
}

#[test]
fn reports_reach_the_browser() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let url = "https://ultar.example/".to_string();
    b.happens(Happened::Navigated {
        tab,
        url: url.clone(),
        can_back: true,
        can_forward: false,
    });
    b.happens(Happened::Title {
        tab,
        title: "عنوان".into(),
    });
    b.happens(Happened::Security { tab, secure: true });
    b.happens(Happened::NewTab {
        opener: tab,
        url: url.clone(),
    });
    b.happens(Happened::Crashed { tab });
    let title = "عنوان".to_string();
    assert_eq!(
        b.seen(),
        [
            EngineEvent::Navigated {
                tab,
                url: url.clone(),
                can_back: true,
                can_forward: false
            },
            EngineEvent::Title { tab, title },
            EngineEvent::Security { tab, secure: true },
            EngineEvent::NewTab { opener: tab, url },
            EngineEvent::Crashed { tab },
        ]
    );
}

#[test]
fn the_browser_hears_which_text_field_of_the_page_has_the_keyboard() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let field = |tab, field| Happened::TextField { tab, field };
    b.happens(field(tab, Some(8)));
    b.happens(field(tab, None));
    // a tab the browser closed has no field to type in
    b.happens(field(TabId(50), Some(0)));
    let said = |field| EngineEvent::TextField { tab, field };
    assert_eq!(b.seen(), [said(Some(8)), said(None)]);
}

#[test]
fn a_report_is_dropped_when_its_tab_is_gone_and_a_share_stays_a_share() {
    let mut b = Bench::new(None);
    let tab = b.shown_tab();
    let gone = TabId(50);
    b.happens(Happened::Title {
        tab: gone,
        title: "gone".into(),
    });
    b.happens(Happened::NewTab {
        opener: gone,
        url: "https://ultar.example/".into(),
    });
    assert!(b.seen().is_empty());
    let progress = |loading, progress| Happened::Progress {
        tab,
        loading,
        progress,
    };
    b.happens(progress(true, f32::NAN));
    b.happens(progress(false, 7.0));
    let share = |loading, progress| EngineEvent::Progress {
        tab,
        loading,
        progress,
    };
    assert_eq!(b.seen(), [share(true, 0.0), share(false, 1.0)]);
}

#[test]
fn quit_ends_the_host_and_a_browser_that_went_away_is_noticed() {
    let mut b = Bench::new(None);
    b.send_raw(&Command::CreateTab(TabId(1), false));
    b.send_raw(&Command::Quit);
    b.send_raw(&Command::CreateTab(TabId(2), false));
    b.script
        .lock()
        .unwrap()
        .happened
        .push_back(Happened::Socket);
    assert!(b.host.turn().unwrap(), "Quit");
    let calls = std::mem::take(&mut b.script.lock().unwrap().calls);
    assert_eq!(
        calls,
        ["create 1 false", "visible 1 false"],
        "nothing after Quit"
    );
    // a browser that closes its end without a word
    let (host_end, browser_end) = UnixStream::pair().unwrap();
    let script = Arc::new(Mutex::new(Script::default()));
    let link = HostLink::from_socket(host_end).unwrap();
    let mut host = Host::new(Fake::new(script.clone(), false), link, None);
    drop(browser_end);
    script.lock().unwrap().happened.push_back(Happened::Socket);
    assert!(matches!(host.turn(), Err(LinkError::Closed)));
}

#[test]
fn the_browser_drives_a_running_host_from_ready_to_quit() {
    let (host_end, browser_end) = UnixStream::pair().unwrap();
    let script = Arc::new(Mutex::new(Script {
        pages: true,
        ..Script::default()
    }));
    let fake = Fake::new(script.clone(), true);
    let link = HostLink::from_socket(host_end).unwrap();
    let host = std::thread::spawn(move || Host::new(fake, link, None).run());
    let mut browser = RemoteEngine::with_socket(OwnedFd::from(browser_end));
    browser.wait_ready(Duration::from_secs(20)).unwrap();
    let tab = browser.create_tab(false).unwrap();
    browser.resize(tab, 3, 2, 1.0).unwrap();
    browser.set_visible(tab, true).unwrap();
    browser.load(tab, "https://ultar.example/").unwrap();
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !events
        .iter()
        .any(|e| matches!(e, EngineEvent::Frame { .. }))
    {
        assert!(Instant::now() < deadline, "no picture: {events:?}");
        events.extend(browser.poll(Some(Duration::from_millis(50))).unwrap());
    }
    let title = "Page https://ultar.example/".to_string();
    assert!(
        events.contains(&EngineEvent::Title { tab, title }),
        "{events:?}"
    );
    let view = browser.frame(tab).unwrap();
    assert_eq!((view.width, view.height, view.stride), (3, 2, 12));
    assert_eq!(view.pixels, [0x5a; 24]);
    drop(browser); // says Quit
    let ended: Result<(), LinkError> = host.join().unwrap();
    assert!(ended.is_ok(), "{ended:?}");
    let calls = std::mem::take(&mut script.lock().unwrap().calls);
    assert_eq!(
        calls,
        [
            "create 1 false",
            "visible 1 false",
            "resize 1 3x2 1",
            "visible 1 true",
            "load 1 https://ultar.example/",
            "picture_done 1",
        ]
    );
}
