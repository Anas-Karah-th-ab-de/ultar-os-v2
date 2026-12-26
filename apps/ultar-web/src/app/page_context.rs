//! The page's context menu (OFFEN-PLAN 2.10b) as the browser's own menu: open a link or a
//! picture in a new tab, copy a link's address (to the system's clipboard, `window.rs`), save a
//! picture or what a link names through the system's picker (the person names the file; the engine
//! downloads it as an ordinary download, the browser writes it into the chosen file and removes its
//! copy from the downloads folder; a link's copy stays there when that fails), the editing commands of a field, back, forward, reload.

use super::page_ui::{safe_name, FileAnswer, SaveTarget, MAX_UPLOAD};
use super::{AppError, Browser};
use crate::engine::page_ui::{EditCommand, PageContext};
use crate::engine::{DownloadId, TabId, WebEngine};
use ultar_ui::geom::Point;
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// Menu ids of the page's context menu start here.
pub(super) const CONTEXT_BASE: u32 = 3000;
/// Longest link address put on the clipboard (bytes).
pub const MAX_COPIED_LINK: usize = 8192;

/// What is saved through the picker.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Thing {
    /// A picture of the page.
    Picture,
    /// What a link names ("Save link as").
    Link,
}

impl Thing {
    fn saved_key(self) -> &'static str {
        match self {
            Thing::Picture => "web.ctx.image_saved",
            Thing::Link => "web.ctx.link_saved",
        }
    }

    fn failed_key(self) -> &'static str {
        match self {
            Thing::Picture => "web.ctx.image_failed",
            Thing::Link => "web.ctx.link_failed",
        }
    }
}

/// A picture or a link's file being saved through the picker.
pub(super) enum Saving {
    /// The picker is open: where it is.
    Picking {
        /// What is saved.
        thing: Thing,
        /// The tab whose page shows it.
        tab: TabId,
        /// Its address.
        url: String,
    },
    /// The engine downloads it; then it goes into `target`.
    Downloading {
        /// What is saved.
        thing: Thing,
        /// Its address (the download that starts with it is this one).
        url: String,
        /// The download, once it started.
        download: Option<DownloadId>,
        /// The file the person chose.
        target: Box<dyn SaveTarget>,
    },
}

/// The name suggested for a picture: the last part of its address, or "image".
pub fn picture_name(url: &str) -> String {
    last_part(url, "image")
}

/// The name suggested for what a link names: the last part of its address, or "download".
pub fn link_name(url: &str) -> String {
    last_part(url, "download")
}

fn last_part(url: &str, otherwise: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = match path.starts_with("data:") {
        true => "",
        false => path.rsplit('/').next().unwrap_or(""),
    };
    match safe_name(last).as_str() {
        "upload" => otherwise.to_owned(),
        name => name.to_owned(),
    }
}

impl<E: WebEngine> Browser<E> {
    /// Text the browser put on the clipboard since the last call ("Copy link address"); the
    /// window offers it to the system's clipboard.
    pub fn take_copy(&mut self) -> Option<String> {
        let page = self.state.page.copy.take();
        // Ctrl+C and Ctrl+X in a field of the window (the address)
        page.or_else(|| self.ui.take_copy())
    }

    /// An address for the system's clipboard.
    pub(super) fn copy_address(&mut self, url: &str) {
        self.state.page.copy = Some(crate::engine::page_ui::cut(url, MAX_COPIED_LINK));
    }

    /// What a page copied: the window offers it to the system's clipboard.
    pub(super) fn copied(&mut self, text: String) {
        if !text.is_empty() {
            self.state.page.paste.copied_by_page(&text);
            self.state.page.copy = Some(text);
        }
    }

    /// The picker is open for a picture to be saved.
    pub(super) fn picking_save(&self) -> bool {
        matches!(self.state.page.saving, Some(Saving::Picking { .. }))
    }

    /// The page's context menu: what the browser can do with what is under the pointer.
    pub(super) fn page_context(&mut self, c: PageContext) -> Result<(), AppError> {
        let (Some(page), Some(tab)) = (self.chrome.page, self.state.tabs.active()) else {
            return Ok(());
        };
        if tab.engine != c.tab {
            return Ok(());
        }
        let (can_back, can_forward) = (tab.can_back, tab.can_forward);
        // the picker asks one thing at a time
        let picker_busy = self.state.page.saving.is_some()
            || matches!(
                self.page_question(),
                Some(super::page_ui::Shown::Files { .. } | super::page_ui::Shown::More { .. })
            );
        let items = context_items(&c, (can_back, can_forward), picker_busy);
        let Some(rect) = self.ui.rect(page) else {
            return Ok(());
        };
        let s = self.ui.env().scale.max(0.1);
        let pos = Point::new(rect.x + c.x as f32 / s, rect.y + c.y as f32 / s);
        // (not when something else has been opened above the page meanwhile)
        let menu = Menu::new(items);
        if self.ui.open_context_menu(page, pos, menu).is_ok() {
            self.state.page.context = Some(c);
        }
        Ok(())
    }

    /// A choice in the page's context menu.
    pub(super) fn context_chosen(&mut self, id: u32) -> Result<(), AppError> {
        let Some(c) = self.state.page.context.take() else {
            return Ok(());
        };
        let tab = c.tab;
        match id - CONTEXT_BASE {
            1 => {
                if let Some(url) = c.link {
                    self.open_from_context(tab, &url)?;
                }
            }
            2 => {
                if let Some(url) = c.image {
                    self.open_from_context(tab, &url)?;
                }
            }
            3 => {
                if let Some(url) = c.link {
                    self.copy_address(&url);
                    self.notify("web.ctx.link_copied");
                }
            }
            4 => {
                if let Some(url) = c.image {
                    self.save_as(Thing::Picture, tab, url);
                }
            }
            5 => {
                if let Some(url) = c.link {
                    self.save_as(Thing::Link, tab, url);
                }
            }
            12 => self.state.page.paste.ask(tab),
            n @ 10..=13 => {
                let command = EditCommand::ALL[(n - 10) as usize];
                self.engine.edit(tab, command)?;
            }
            20 => self.history_step(true)?,
            21 => self.history_step(false)?,
            22 => self.reload()?,
            _ => {}
        }
        Ok(())
    }

    fn open_from_context(&mut self, tab: TabId, url: &str) -> Result<(), AppError> {
        self.engine_event(crate::engine::EngineEvent::NewTab {
            opener: tab,
            url: url.to_owned(),
        })
    }

    /// "Save image as", "Save link as": the person names the file in the picker first.
    fn save_as(&mut self, thing: Thing, tab: TabId, url: String) {
        if self.state.page.saving.is_some() {
            return;
        }
        let name = match thing {
            Thing::Picture => picture_name(&url),
            Thing::Link => link_name(&url),
        };
        if self.state.page.files.ask_save(&name) {
            self.state.page.saving = Some(Saving::Picking { thing, tab, url });
        } else {
            self.notify(thing.failed_key());
        }
    }

    /// The picker's answer for a picture or a link: with a file, the engine downloads it.
    pub(super) fn save_target(&mut self, answer: FileAnswer) -> Result<(), AppError> {
        let Some(Saving::Picking { thing, tab, url }) = self.state.page.saving.take() else {
            return Ok(());
        };
        if let FileAnswer::SaveTo(target) = answer {
            if self.engine.download(tab, &url)? {
                self.state.page.saving = Some(Saving::Downloading {
                    thing,
                    url,
                    download: None,
                    target,
                });
            } else {
                self.notify(thing.failed_key());
            }
        }
        // a file field that waited for the picker
        self.next_page_question()
    }

    /// A download started: the one being saved, when it has its address.
    pub(super) fn save_started(&mut self, id: DownloadId, started: &str) {
        if let Some(Saving::Downloading { url, download, .. }) = self.state.page.saving.as_mut() {
            if download.is_none() && url == started {
                *download = Some(id);
            }
        }
    }

    /// A download ended: what is being saved goes into the chosen file, its copy in the
    /// downloads folder and its line in the list go. A link's file that could not be written
    /// there (no room, larger than [`MAX_UPLOAD`]) stays in the downloads folder and the list.
    /// `true` when nothing is left to say about the download.
    pub(super) fn save_finished(&mut self, id: DownloadId, ok: bool) -> bool {
        let ours = matches!(
            self.state.page.saving,
            Some(Saving::Downloading { download: Some(d), .. }) if d == id
        );
        let Some(Saving::Downloading {
            thing, mut target, ..
        }) = ours.then(|| self.state.page.saving.take()).flatten()
        else {
            return false;
        };
        let folder = self.paths.as_ref().map(|p| p.downloads.clone());
        let copy = folder.and_then(|f| self.state.downloads.path(&f, id));
        let bytes = copy.as_ref().filter(|_| ok).and_then(|p| {
            let mut file = std::fs::File::open(p).ok()?;
            ultar_pick_bounded(&mut file)
        });
        let saved = bytes.is_some_and(|b| target.save(&b).is_ok());
        if !saved && ok && thing == Thing::Link {
            self.notify("web.ctx.link_kept");
            return false;
        }
        if let Some(p) = copy {
            let _ = std::fs::remove_file(p);
        }
        self.state.downloads.remove(id);
        self.notify(match saved {
            true => thing.saved_key(),
            false => thing.failed_key(),
        });
        true
    }
}

/// The entries of the page's context menu for what is under the pointer.
fn context_items(
    c: &PageContext,
    (can_back, can_forward): (bool, bool),
    picker_busy: bool,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let id = |n: u32| CONTEXT_BASE + n;
    if c.link.is_some() {
        items.push(MenuItem::new(id(1), Label::key("web.ctx.link_tab")));
        let mut save = MenuItem::new(id(5), Label::key("web.ctx.link_save"));
        if picker_busy {
            save = save.disabled();
        }
        items.push(save);
        items.push(MenuItem::new(id(3), Label::key("web.ctx.copy_link")));
    }
    if c.image.is_some() {
        items.push(MenuItem::new(id(2), Label::key("web.ctx.image_tab")));
        let mut save = MenuItem::new(id(4), Label::key("web.ctx.image_save"));
        if picker_busy {
            save = save.disabled();
        }
        items.push(save);
    }
    if c.editable || c.selection {
        let edits: &[(u32, &str)] = if c.editable {
            &[
                (10, "web.ctx.cut"),
                (11, "web.ctx.copy"),
                (12, "web.ctx.paste"),
                (13, "web.ctx.select_all"),
            ]
        } else {
            &[(11, "web.ctx.copy")]
        };
        for (n, key) in edits {
            items.push(MenuItem::new(id(*n), Label::key(*key)));
        }
    }
    let mut back = MenuItem::new(id(20), Label::key("web.ctx.back"));
    if !can_back {
        back = back.disabled();
    }
    if !items.is_empty() {
        back = back.separated();
    }
    let mut forward = MenuItem::new(id(21), Label::key("web.ctx.forward"));
    if !can_forward {
        forward = forward.disabled();
    }
    items.extend([
        back,
        forward,
        MenuItem::new(id(22), Label::key("web.ctx.reload")),
    ]);
    items
}

/// What `file` holds, at most [`MAX_UPLOAD`] bytes; `None` for more or on an error.
fn ultar_pick_bounded(file: &mut std::fs::File) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(MAX_UPLOAD + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_UPLOAD).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{link_name, picture_name};

    #[test]
    fn a_picture_is_offered_under_the_last_part_of_its_address() {
        assert_eq!(picture_name("https://a.example/x/Bild.png?w=3"), "Bild.png");
        assert_eq!(picture_name("https://a.example/"), "image");
        assert_eq!(picture_name("data:image/png;base64,AAAA"), "image");
        assert_eq!(picture_name("https://a.example/..%2F.png"), "%2F.png");
        assert_eq!(
            link_name("https://a.example/x/Bericht.pdf#s2"),
            "Bericht.pdf"
        );
        assert_eq!(link_name("https://a.example/"), "download");
    }
}
