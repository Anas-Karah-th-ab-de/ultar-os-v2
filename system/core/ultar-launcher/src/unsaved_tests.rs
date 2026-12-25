//! Tests of the notification about what an app from another system could not save: a launcher
//! without processes, the shipped rules of the bus and a stand-in for the notification service.

use super::*;
use crate::config::Config;
use crate::instances::tests::ended;
use crate::platform::Platform;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;
use ultar_bus::messages::launcher::Role;
use ultar_bus::messages::notify::{PostReply, SERVICE};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_service::log::Logger;

pub(crate) const OFFICE: &str = "foreign.deb-office";
const MANIFEST: &str = "id = \"foreign.deb-office\"\nversion = \"1.0-1\"\nkind = \"compat-deb\"\n\
    exec = \"/usr/bin/office\"\nargs = []\nname = \"Büro\"\npackage = \"office\"\n\
    [permissions]\nnetwork = \"none\"\nfiles = []\n[foreign]\nlan = false\n";
const SOON: Duration = Duration::from_secs(10);

pub(crate) struct Device {
    dir: PathBuf,
    pub(crate) launcher: Arc<Launcher>,
    _broker: Broker,
    /// What the notification service was asked to show.
    pub(crate) posts: mpsc::Receiver<Post>,
}

fn connect(dir: &Path, who: &str) -> Client {
    Client::connect(&dir.join(who), ClientOptions::named(who)).unwrap()
}

impl Device {
    /// With the program installed; `heard`: the notification service is there.
    pub(crate) fn new(tag: &str, heard: bool) -> Self {
        let dir = format!("ulaunch-unsaved-{tag}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data").join(OFFICE)).unwrap();
        let d = dir.display();
        let config = Config::parse(&format!(
            "uid_first = 20000\nuid_last = 20063\n\
             accept_missing = [\"ids\", \"cell\", \"groups\", \"net\"]\n[paths]\n\
             state_dir = \"{d}/state\"\ndata_root = \"{d}/data\"\ncell_root = \"{d}/cells\"\n\
             system_keys = \"{d}/keys\"\nstore_keys = \"{d}/keys\"\n"
        ));
        let platform = Platform::from_probe(None, None, 1000, false);
        let launcher = Launcher::open(config.unwrap(), platform, "/x".into(), Logger::discard());
        let launcher = launcher.unwrap();
        launcher.install_foreign(MANIFEST).unwrap();
        let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar");
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::load(&rules.join("bus-policy.toml")).unwrap())
            .listen(&dir.join("launcher"), fixed("system.launcher"))
            .listen(&dir.join("notifyd"), fixed("system.notifyd"))
            .start()
            .unwrap();
        *lock(&launcher.bus) = Some(connect(&dir, "launcher"));
        let (shown, posts) = mpsc::channel();
        if heard {
            Self::notifications(&dir, shown);
        }
        Self {
            dir,
            launcher,
            _broker: broker,
            posts,
        }
    }

    fn notifications(dir: &Path, shown: mpsc::Sender<Post>) {
        let client = connect(dir, "notifyd");
        let endpoint = client.register(SERVICE).unwrap();
        std::thread::spawn(move || {
            let _keep = client;
            while let Ok(request) = endpoint.recv() {
                let _ = shown.send(request.decode::<Post>().unwrap());
                let _ = request.reply(&PostReply { id: 1 });
            }
        });
    }

    fn list(&self) -> PathBuf {
        self.dir.join("data").join(OFFICE).join(UNSAVED_LIST)
    }

    /// The next notification: the title with its words, the body with its.
    fn told(&self) -> [(String, Vec<String>); 2] {
        let post = self.posts.recv_timeout(SOON).unwrap();
        assert_eq!((&*post.app_id, &*post.actions[0].id), ("files", OPEN_APP));
        let Body::Localized(body) = post.body else {
            panic!("no text");
        };
        [post.title, body].map(|text| {
            let words = text.args.into_iter().map(|a| match a {
                TextArg::Verbatim(word) => word,
                other => panic!("{other:?}"),
            });
            (text.key, words.collect())
        })
    }

    fn silent(&self) {
        assert!(self.posts.try_recv().is_err());
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn said(key: &str, words: &[&str]) -> (String, Vec<String>) {
    let words = words.iter().map(|w| (*w).to_owned()).collect();
    (format!("launcher.unsaved.{key}"), words)
}

#[test]
fn the_person_hears_once_which_file_lies_in_which_folder_when_the_program_has_ended() {
    let d = Device::new("ended", true);
    std::fs::write(d.list(), "Brief an Oma.txt\n").unwrap();
    let key = (AppId::new(OFFICE).unwrap(), Role::Ui);
    ended(&d.launcher, &key);
    let one = said("one", &["Brief an Oma.txt"]);
    assert_eq!(d.told(), [one, said("where", &["Büro", UNSAVED])]);
    // (the end is heard on a thread of its own)
    let until = Instant::now() + SOON;
    while d.list().exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!d.list().exists());
    d.launcher.tell_unsaved(&key.0);
    d.silent();
    // several at once are one notification; what is no name is left out
    std::fs::write(d.list(), "a.txt\n\nb.txt\na.txt\n \n").unwrap();
    ended(&d.launcher, &key);
    let all = said("where_all", &["Büro", UNSAVED, "a.txt · b.txt"]);
    assert_eq!(d.told(), [said("several", &[]), all]);
}

#[test]
fn who_is_not_there_to_hear_it_hears_it_after_the_next_sign_in() {
    let d = Device::new("away", true);
    std::fs::write(d.list(), "Brief.txt\n").unwrap();
    let app = AppId::new(OFFICE).unwrap();
    lock(&d.launcher.core).stopping = true;
    d.launcher.tell_unsaved(&app);
    d.silent();
    assert!(d.list().exists(), "it waits");
    lock(&d.launcher.core).stopping = false;
    d.launcher.tell_all_unsaved();
    assert_eq!(d.told()[0], said("one", &["Brief.txt"]));
    d.launcher.tell_all_unsaved();
    d.silent();
}

#[test]
fn without_the_notification_service_the_list_stays() {
    let d = Device::new("nobody", false);
    std::fs::write(d.list(), "Brief.txt\n").unwrap();
    d.launcher.tell_unsaved(&AppId::new(OFFICE).unwrap());
    assert!(d.list().exists());
}

#[test]
fn a_list_an_app_made_up_leads_nowhere_and_has_a_bound() {
    let d = Device::new("hostile", true);
    let secret = d.dir.join("secret");
    std::fs::write(&secret, "the bank's password\n").unwrap();
    std::os::unix::fs::symlink(&secret, d.list()).unwrap();
    let app = AppId::new(OFFICE).unwrap();
    d.launcher.tell_unsaved(&app);
    d.silent();
    std::fs::remove_file(d.list()).unwrap();
    // a long name is cut, and so is the line of many
    let long = "ä".repeat(3 * MAX_NAME);
    std::fs::write(d.list(), format!("{long}\n")).unwrap();
    d.launcher.tell_unsaved(&app);
    let cut = "ä".repeat(MAX_NAME) + "…";
    assert_eq!(d.told()[0], said("one", &[&cut]));
    // one that is meant to be read as another name shows what it hides
    std::fs::write(d.list(), "Brief\u{202E}fdp\u{200B}\u{7}.exe\n").unwrap();
    d.launcher.tell_unsaved(&app);
    let seen = "Brief\u{FFFD}fdp\u{FFFD}\u{FFFD}.exe";
    assert_eq!(d.told()[0], said("one", &[seen]));
    let many: String = (0..100_000).map(|n| format!("{n}.txt\n")).collect();
    std::fs::write(d.list(), many).unwrap();
    d.launcher.tell_unsaved(&app);
    let [title, (_, words)] = d.told();
    assert_eq!(title, said("several", &[]));
    let line = &words[2];
    assert!(line.len() <= MAX_LINE + 4 && line.ends_with(" …"), "{line}");
}
