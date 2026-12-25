//! What the browser tells the device mesh (`mesh.set_activity`, OFFEN-PLAN 6.4): the page in
//! front, so that the person can go on with it on another of their devices – nothing leaves this
//! one before they ask for that. A private tab, the browser's own pages and an address with a
//! name or password in it are never told; with one of them in front the mesh knows nothing.

use crate::model::tabs::Tabs;
use crate::url::host_of;

/// The page in front: address and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Its http(s) address.
    pub url: String,
    /// Its title (the site's name while it has none).
    pub title: String,
}

/// Longest title told (characters) and longest address (bytes).
const MAX_TITLE: usize = 120;
const MAX_ADDRESS: usize = 2000;

/// The page that may be continued elsewhere (`None`: none).
pub fn in_front(tabs: &Tabs) -> Option<Page> {
    let tab = tabs.active().filter(|t| !t.private && !t.loading)?;
    if tab.refused.is_some() {
        return None;
    }
    let rest = ["https://", "http://"]
        .iter()
        .find_map(|s| tab.url.strip_prefix(s))?;
    let secret = rest.split(['/', '?', '#']).next()?.contains('@');
    if secret || tab.url.len() > MAX_ADDRESS {
        return None;
    }
    let host = host_of(&tab.url)?;
    let title = tab.title.trim();
    let title = if title.is_empty() { &host } else { title };
    let title = title.replace(|c: char| c.is_control(), " ");
    Some(Page {
        url: tab.url.clone(),
        title: title.chars().take(MAX_TITLE).collect(),
    })
}

/// Who is told; every call names what is in front from now on.
pub trait Reporter {
    /// The page in front changed (`None`: none that may be told).
    fn tell(&mut self, page: Option<Page>);
}

/// Nobody is told (no bus).
#[derive(Debug, Default)]
pub struct NoMesh;

impl Reporter for NoMesh {
    fn tell(&mut self, _: Option<Page>) {}
}

#[cfg(feature = "bus")]
pub use bus::{activity, BusReporter};

#[cfg(feature = "bus")]
mod bus {
    use super::{Page, Reporter};
    use std::path::PathBuf;
    use std::sync::mpsc::{channel, Sender};
    use std::time::Duration;
    use ultar_bus::messages::mesh::{Activity, SetActivity};
    use ultar_bus::{Client, ClientOptions};

    /// The browser as the mesh and the launcher of the other device know it.
    const APP_ID: &str = "org.ultar.browser";
    const TIMEOUT: Duration = Duration::from_millis(500);

    /// The message for `page`.
    pub fn activity(page: Option<Page>) -> SetActivity {
        SetActivity {
            activity: page.map(|p| Activity {
                app: APP_ID.to_owned(),
                title: p.title,
                uri: Some(p.url),
                file: None,
            }),
            window: Some(std::process::id()),
        }
    }

    /// Tells the mesh over the system bus on a thread of its own (the window never waits;
    /// without the mesh nothing happens).
    #[derive(Debug)]
    pub struct BusReporter {
        tell: Option<Sender<Option<Page>>>,
    }

    impl BusReporter {
        /// Reports through the bus socket `socket`.
        pub fn new(socket: PathBuf) -> BusReporter {
            let (tell, told) = channel::<Option<Page>>();
            let work = move || {
                let mut client = None;
                while let Ok(mut page) = told.recv() {
                    // only the latest counts
                    while let Ok(newer) = told.try_recv() {
                        page = newer;
                    }
                    if client.is_none() {
                        client = Client::connect(&socket, ClientOptions::named("browser")).ok();
                    }
                    let set = activity(page);
                    let sent = client.as_ref().map(|c: &Client| c.call(&set, TIMEOUT));
                    if matches!(sent, Some(Err(_))) {
                        client = None;
                    }
                }
            };
            let started = std::thread::Builder::new()
                .name("web-mesh".into())
                .spawn(work);
            BusReporter {
                tell: started.is_ok().then_some(tell),
            }
        }
    }

    impl Reporter for BusReporter {
        fn tell(&mut self, page: Option<Page>) {
            if let Some(tell) = &self.tell {
                let _ = tell.send(page);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::TabId;
    use crate::model::tabs::Tab;

    fn with(private: bool, url: &str, title: &str) -> Option<Page> {
        let mut tabs = Tabs::default();
        let mut tab = Tab::new(TabId(1), private);
        tab.url = url.to_owned();
        tab.title = title.to_owned();
        tabs.open(tab);
        in_front(&tabs)
    }

    #[test]
    fn only_an_ordinary_page_of_the_web_is_told() {
        let page = with(false, "https://example.org/a?b#c", " News\n today ").unwrap();
        assert_eq!(page.url, "https://example.org/a?b#c");
        assert_eq!(page.title, "News  today");
        assert_eq!(
            with(false, "http://example.org/", "").unwrap().title,
            "example.org"
        );
        assert_eq!(with(true, "https://example.org/", "x"), None, "private");
        for none in [
            "",
            "about:blank",
            "file:///data/x",
            "https://amal:secret@example.org/",
            &format!("https://example.org/{}", "x".repeat(3000)),
        ] {
            assert_eq!(with(false, none, "x"), None, "{none}");
        }
        assert_eq!(in_front(&Tabs::default()), None);
    }

    #[cfg(feature = "bus")]
    #[test]
    fn the_mesh_gets_the_address_and_a_private_tab_clears_it() {
        let page = with(false, "https://example.org/", "T");
        let told = activity(page).activity.unwrap();
        assert_eq!(told.app, "org.ultar.browser");
        assert_eq!(told.uri.as_deref(), Some("https://example.org/"));
        assert_eq!(told.file, None);
        assert_eq!(activity(None).activity, None);
    }
}
