//! Pages of the home network (a router, a printer, a store of files; OFFEN-PLAN 2.10b). By
//! itself the browser opens the internet alone. The card that stands in place of an address in
//! the home network offers to open it; the system dialog asks once per address, and its answer
//! counts until the browser ends or from now on.
//!
//! What keeps the pages of the internet out of the home network does not change with that: such
//! a page gets an engine tab of its own, whose session shares nothing with the others and whose
//! only way out is a gate that leads to this one address ([`crate::privacy::gate::home`]). The
//! engine's tab for the internet waits behind it with its history.
//!
//! An address that a page or another app names ([`By::Page`]) is never opened by itself, also
//! not when it is allowed for good, and what stands behind the device's name in it is left out:
//! `http://192.168.0.1/reboot` in a link would else be a command to the device. The card opens
//! the device's first page then.

use super::actions::NOTHING;
use super::{AppError, Browser, SystemAnswer};
use crate::chrome::refused::Offer;
use crate::engine::{EngineError, TabId, WebEngine};
use crate::model::homes::Kept;
use crate::model::tabs::{Asked, By, Tab};
use crate::privacy::gate::home::{leads, Home, Leads, Net};
use crate::privacy::gate::sites::Why;
use crate::privacy::gate::{pages::Pages, Gate};
use crate::privacy::guard::{self, Blocked, Place};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// A page of the home network in front of a tab.
#[derive(Debug, Clone, Copy)]
struct Open {
    /// The device.
    ip: IpAddr,
    /// The engine's tab for the internet.
    behind: TabId,
    /// A page lies before the empty one it shows.
    back: bool,
}

/// An address on its way to be opened.
#[derive(Debug)]
struct Wish {
    tab: TabId,
    /// The device as the address names it.
    host: String,
    /// The person clicked on the card (else: typed an address that is allowed).
    clicked: bool,
    step: Step,
}

#[derive(Debug)]
enum Step {
    /// Where its name leads is looked up.
    Looks(Receiver<Leads>),
    /// The system dialog asks about this device.
    Asks(IpAddr),
}

/// The browser's way into the home network.
#[derive(Default)]
pub(super) struct HomeWay {
    /// `None`: no page of the home network is opened.
    net: Option<Arc<dyn Net>>,
    /// Names are looked up, too. Not through Tor: the question would go past it.
    names: bool,
    /// The gate of every address; private tabs have one of their own.
    gates: BTreeMap<(IpAddr, bool), Gate>,
    /// The engine's tabs that show such a page.
    open: BTreeMap<TabId, Open>,
    wish: Option<Wish>,
}

/// The device `url` names, as it is remembered.
fn device(url: &str) -> Option<String> {
    guard::place_of(url).map(|place| match place {
        Place::Address(ip) => ip.to_string(),
        Place::Name(name) => name,
    })
}

/// What is opened for `url`: a page's wish leads to the device's first page only, and a name
/// typed alone goes without TLS, which hardly a device at home has a certificate for.
fn opens(url: &str, by: By) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    match by {
        By::Person => url.to_owned(),
        By::PersonByName => format!("http://{rest}"),
        By::Page => {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            format!("{scheme}://{}/", &rest[..end])
        }
    }
}

impl<E: WebEngine> Browser<E> {
    /// Pages of the home network can be opened, through `net`; with `names` also by name.
    pub fn with_home(mut self, net: Arc<dyn Net>, names: bool) -> Browser<E> {
        self.outside.home = HomeWay {
            net: Some(net),
            names,
            ..HomeWay::default()
        };
        self
    }

    /// Whether the window has to look often for something that comes from another thread
    /// ([`Browser::answers`]).
    pub fn waits(&self) -> bool {
        self.outside.asking.is_some() || self.outside.home.wish.is_some()
    }

    /// Whether the system dialog asks about an address in the home network.
    pub(super) fn home_asks(&self) -> bool {
        let wish = self.outside.home.wish.as_ref();
        wish.is_some_and(|w| matches!(w.step, Step::Asks(_)))
    }

    /// The device `tab` shows a page of, if it is one in the home network.
    pub fn at_home(&self, tab: &Tab) -> Option<IpAddr> {
        self.outside.home.open.get(&tab.engine).map(|open| open.ip)
    }

    /// Whether `tab` can go back from the first page of a device to the one before it.
    pub(super) fn home_back(&self, tab: &Tab) -> bool {
        let open = self.outside.home.open.get(&tab.engine);
        !tab.can_back && open.is_some_and(|open| open.back)
    }

    /// Whether the browser can open what `url` names in the home network at all.
    fn able(&self, url: &str) -> bool {
        let home = &self.outside.home;
        let address = matches!(guard::place_of(url), Some(Place::Address(_)));
        let way = home.net.is_some() && self.engine.homes();
        way && guard::may_be_home(url) && (home.names || address)
    }

    /// Why `url`, which is not on the internet, is not opened.
    pub(super) fn why_local(&self, url: &str) -> Why {
        match self.engine.homes() && guard::is_here(url) {
            true => Why::Device,
            false => Why::Local,
        }
    }

    /// Why the gate of `tab` refused its page. The one of a device refuses whatever is not this
    /// device: an address of the internet, or a name that leads there or elsewhere by now.
    pub(super) fn why_not_reached(&self, tab: &Tab) -> Option<Why> {
        let home = &self.outside.home;
        let key = self.at_home(tab).map(|ip| (ip, tab.private));
        let gate = key.and_then(|key| home.gates.get(&key));
        let sites = gate.map_or_else(|| self.outside.sites.clone(), Gate::sites);
        let why = sites.why(&crate::url::host_of(&tab.url)?, tab.asked.at)?;
        let leads_out = guard::check(&tab.url) != Err(Blocked::Local);
        Some(match why {
            Why::Local if gate.is_some() && leads_out => Why::Outside,
            why => why,
        })
    }

    /// What the card in place of the page of `tab` offers.
    pub(super) fn offer_of(&self, tab: &Tab) -> Offer {
        match tab.refused {
            Some(Why::Local) if self.able(&tab.url) => {
                let wish = self.outside.home.wish.as_ref();
                Offer::Home {
                    first_page: tab.asked.by == By::Page,
                    waits: wish.is_some_and(|w| w.tab == tab.engine),
                }
            }
            Some(Why::Outside) => Offer::NewTab,
            Some(Why::Certificate(_)) => self.offer_back(tab),
            _ => Offer::Nothing,
        }
    }

    /// The card's button (`browser.local.open`, `browser.local.outside`).
    pub(super) fn open_refused(&mut self) -> Result<(), AppError> {
        let Some(tab) = self.state.tabs.active().cloned() else {
            return Ok(());
        };
        match self.offer_of(&tab) {
            Offer::Home { waits: false, .. } => self.look_home(tab.engine, true),
            Offer::NewTab => match self.opens_tab(tab.private)? {
                true => self.load_for(&tab.url, By::Page),
                false => Ok(()),
            },
            Offer::Home { .. } | Offer::Back(_) | Offer::Nothing => Ok(()),
        }
    }

    /// `tab` was refused because its address lies in the home network: one the person typed, and
    /// allowed before, is opened without a question.
    pub(super) fn refused_home(&mut self, tab: TabId) -> Result<(), AppError> {
        let Some(t) = self.state.tabs.by_engine(tab).cloned() else {
            return Ok(());
        };
        let known = device(&t.url).is_some_and(|d| self.state.homes.knows(&d));
        let local = t.refused == Some(Why::Local);
        match local && known && t.asked.by != By::Page && self.able(&t.url) {
            true => self.look_home(tab, false),
            false => Ok(()),
        }
    }

    /// Where the address of `tab` leads comes first; a name is looked up on a thread of its own.
    fn look_home(&mut self, tab: TabId, clicked: bool) -> Result<(), AppError> {
        let url = self.state.tabs.by_engine(tab).map(|t| t.url.clone());
        let host = url.as_deref().and_then(device);
        let (Some(host), Some(net)) = (host, self.outside.home.net.clone()) else {
            return Ok(());
        };
        if self.home_asks() {
            return Ok(());
        }
        let (tx, rx) = channel();
        let name = host.clone();
        let look = move || {
            let _ = tx.send(leads(&*net, &name));
        };
        if host.parse::<IpAddr>().is_ok() {
            look();
        } else {
            // (without a thread nobody answers: the name leads nowhere)
            let thread = std::thread::Builder::new().name("web-home".into());
            let _ = thread.spawn(look);
        }
        self.outside.home.wish = Some(Wish {
            tab,
            host,
            clicked,
            step: Step::Looks(rx),
        });
        self.home_step()
    }

    /// Goes on with the address on its way, as far as it can now.
    pub(super) fn home_step(&mut self) -> Result<(), AppError> {
        let Some(wish) = self.outside.home.wish.take() else {
            return Ok(());
        };
        match &wish.step {
            Step::Looks(rx) => match rx.try_recv() {
                Err(TryRecvError::Empty) => self.outside.home.wish = Some(wish),
                found => return self.home_found(wish, found.unwrap_or(Leads::Elsewhere)),
            },
            Step::Asks(ip) => match (*ip, self.outside.asker.poll()) {
                (_, None) => self.outside.home.wish = Some(wish),
                (ip, Some(answer)) => return self.home_answered(wish, ip, answer),
            },
        }
        self.refresh()
    }

    /// Whether the tab of `wish` still stands where it did.
    fn wanted(&mut self, wish: &Wish) -> bool {
        let tab = self.state.tabs.by_engine(wish.tab);
        tab.is_some_and(|t| t.refused.is_some() && device(&t.url).as_ref() == Some(&wish.host))
    }

    /// The address of `wish` leads to `found`.
    fn home_found(&mut self, mut wish: Wish, found: Leads) -> Result<(), AppError> {
        if !self.wanted(&wish) {
            return self.refresh();
        }
        let why = match found {
            Leads::Home(ip) if self.state.homes.get(&wish.host, ip).is_some() => {
                return self.open_home(wish.tab, ip);
            }
            Leads::Home(ip) => {
                // (typed, but the name leads to another device than the allowed one: the card's
                // button asks)
                let free = wish.clicked && self.outside.asking.is_none();
                let shown = match wish.host == ip.to_string() {
                    true => wish.host.clone(),
                    false => format!("{} ({ip})", wish.host),
                };
                if free && self.outside.asker.start_home(&shown) {
                    wish.step = Step::Asks(ip);
                    self.outside.home.wish = Some(wish);
                }
                return self.refresh();
            }
            Leads::Here => Why::Device,
            Leads::Elsewhere => Why::Unreachable,
        };
        if let Some(t) = self.state.tabs.by_engine(wish.tab) {
            t.refuse(why);
        }
        self.refresh()
    }

    /// The person answered in the system dialog.
    fn home_answered(
        &mut self,
        wish: Wish,
        ip: IpAddr,
        answer: SystemAnswer,
    ) -> Result<(), AppError> {
        if answer == SystemAnswer::Deny || !self.wanted(&wish) {
            return self.refresh();
        }
        let tab = self.state.tabs.by_engine(wish.tab);
        let private = tab.is_some_and(|t| t.private);
        let kept = match answer == SystemAnswer::Always && !private {
            true => Kept::Always,
            false => Kept::Now,
        };
        self.state.homes.allow(&wish.host, ip, kept);
        self.save()?;
        self.open_home(wish.tab, ip)
    }

    /// Opens the address of the tab `id`, which leads to the device at `ip`.
    fn open_home(&mut self, id: TabId, ip: IpAddr) -> Result<(), AppError> {
        let Some(tab) = self.state.tabs.by_engine(id).cloned() else {
            return Ok(());
        };
        let there = self.at_home(&tab) == Some(ip);
        let engine = match there {
            true => Some(id),
            false => self.home_engine(&tab, ip)?,
        };
        let Some(engine) = engine else {
            self.notify("web.crashed");
            return self.refresh();
        };
        let url = opens(&tab.url, tab.asked.by);
        if let Some(t) = self.state.tabs.by_engine(id) {
            if !there {
                (t.can_back, t.can_forward) = (false, false);
            }
            (t.engine, t.refused, t.crashed) = (engine, None, false);
            t.url.clone_from(&url);
            t.title.clear();
            t.asked = Asked {
                by: tab.asked.by,
                ..Asked::now(false)
            };
        }
        self.engine.load(engine, &url)?;
        self.refresh()?;
        let shown = self.state.tabs.active().is_some_and(|t| t.engine == engine);
        if let Some(page) = self.chrome.page.filter(|_| shown) {
            let _ = self.ui.focus(page);
        }
        Ok(())
    }

    /// An engine tab for the device at `ip`, in front of the one `tab` has for the internet
    /// (which shows an empty page since the address was refused).
    fn home_engine(&mut self, tab: &Tab, ip: IpAddr) -> Result<Option<TabId>, AppError> {
        let Some(gate) = self.home_gate(ip, tab.private) else {
            return Ok(None);
        };
        // (as many tabs as the engine keeps are open already: nothing is opened, the window stays)
        let new = match self.engine.create_home_tab(gate) {
            Err(EngineError::Limit) => None,
            made => made?,
        };
        let Some(new) = new else {
            return Ok(None);
        };
        let open = match self.outside.home.open.remove(&tab.engine) {
            Some(other) => {
                self.engine_tab_gone(tab.engine)?;
                Open { ip, ..other }
            }
            None => {
                self.engine.set_visible(tab.engine, false)?;
                let (behind, back) = (tab.engine, tab.can_back);
                Open { ip, behind, back }
            }
        };
        self.outside.home.open.insert(new, open);
        let shown = self.state.tabs.active().map(|t| t.engine);
        self.engine.set_visible(new, shown == Some(tab.engine))?;
        let host = crate::url::host_of(&tab.url).unwrap_or_default();
        let protects = self.state.settings.protects(&host);
        self.engine.set_protection(new, protects)?;
        if tab.zoom != 100 {
            self.engine.set_zoom(new, tab.zoom)?;
        }
        Ok(Some(new))
    }

    /// The port of the gate to the device at `ip`.
    fn home_gate(&mut self, ip: IpAddr, private: bool) -> Option<u16> {
        let pages = Pages::of_home(self.ui.translator());
        let home = &mut self.outside.home;
        let key = (ip, private);
        if !home.gates.contains_key(&key) {
            let device = Home::new(ip, home.net.clone()?)?;
            let gate = Gate::start_home(device, pages).ok()?;
            home.gates.insert(key, gate);
        }
        home.gates.get(&key).map(|gate| gate.addr().port())
    }

    /// The ports of 127.0.0.1 the gates to the home network listen on.
    pub fn home_gates(&self) -> Vec<u16> {
        let gates = self.outside.home.gates.values();
        gates.map(|gate| gate.addr().port()).collect()
    }

    /// Whether `url` is another page of the device the shown tab has open, or the one that did
    /// not come: what the device's pages stored (that the person signed in there) stays.
    pub(super) fn stays_home(&self, url: &str) -> bool {
        let tab = self.state.tabs.active();
        let came = |why| matches!(why, Why::Unreachable | Why::Certificate(_));
        let here = |t: &&Tab| t.refused.is_none_or(came);
        let tab = tab.filter(here).filter(|t| self.at_home(t).is_some());
        tab.is_some_and(|t| device(&t.url).is_some() && device(&t.url) == device(url))
    }

    /// The device's page in the shown tab ends: the engine's tab for the internet, which shows an
    /// empty page, is in front again.
    pub(super) fn leave_home(&mut self) -> Result<(), AppError> {
        let id = self.state.tabs.active().map(|t| t.engine);
        let open = id.and_then(|id| self.outside.home.open.remove(&id));
        let (Some(id), Some(open)) = (id, open) else {
            return Ok(());
        };
        if let Some(t) = self.state.tabs.by_engine(id) {
            (t.engine, t.can_back, t.can_forward) = (open.behind, open.back, false);
            (t.refused, t.secure, t.blocked, t.text_field) = (None, false, None, None);
            (t.url, t.title) = (NOTHING.to_owned(), String::new());
        }
        self.engine_tab_gone(id)?;
        self.engine.set_visible(open.behind, true)?;
        Ok(())
    }

    /// The engine's tab behind a page of the home network says whether it can go back.
    pub(super) fn behind_moved(&mut self, tab: TabId, can_back: bool) {
        for open in self.outside.home.open.values_mut() {
            if open.behind == tab {
                open.back = can_back;
            }
        }
    }

    /// The tab with the engine tab `id` closed: what waited behind a page of the home network
    /// goes, too.
    pub(super) fn close_behind(&mut self, id: TabId) -> Result<(), AppError> {
        match self.outside.home.open.remove(&id) {
            Some(open) => Ok(self.engine.close_tab(open.behind)?),
            None => Ok(()),
        }
    }

    /// Whether the device `tab` shows is opened without a question from now on (`None`: it shows
    /// none, or nothing is kept of it).
    pub(super) fn home_kept(&self, tab: &Tab) -> Option<bool> {
        let ip = self.at_home(tab).filter(|_| !tab.private)?;
        let kept = self.state.homes.get(&device(&tab.url)?, ip);
        Some(kept == Some(Kept::Always))
    }

    /// The person takes the question back, or wants it again when the browser has ended.
    pub(super) fn keep_home(&mut self, tab: &Tab, always: bool) -> Result<(), AppError> {
        if let (Some(ip), Some(host)) = (self.at_home(tab), device(&tab.url)) {
            let kept = if always { Kept::Always } else { Kept::Now };
            self.state.homes.allow(&host, ip, kept);
            self.save()?;
        }
        Ok(())
    }

    /// Whether a page of the tab `opener` that wants `url` in a tab of its own stays at the
    /// device it comes from.
    pub(super) fn same_device(&mut self, opener: TabId, url: &str) -> bool {
        let tab = self.state.tabs.by_engine(opener).cloned();
        let tab = tab.filter(|t| self.at_home(t).is_some());
        tab.is_some_and(|t| device(&t.url).is_some() && device(&t.url) == device(url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gets_no_further_than_the_first_page_of_a_device() {
        let reboot = "http://192.168.0.1:8080/reboot?now=1#x";
        assert_eq!(opens(reboot, By::Person), reboot);
        assert_eq!(opens(reboot, By::Page), "http://192.168.0.1:8080/");
        assert_eq!(opens("https://[fd00::1]?x", By::Page), "https://[fd00::1]/");
        let typed = opens("https://fritz.box/a", By::PersonByName);
        assert_eq!(typed, "http://fritz.box/a");
        assert_eq!(device("http://3232235521/").as_deref(), Some("192.168.0.1"));
        assert_eq!(device("https://Fritz.Box./x").as_deref(), Some("fritz.box"));
        assert_eq!(device("about:blank"), None);
    }
}
