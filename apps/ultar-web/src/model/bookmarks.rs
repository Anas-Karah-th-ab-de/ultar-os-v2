//! The pages the person keeps, in the order they were added. A bookmark is made and removed
//! by the person only; clearing the history leaves them.

use super::store::{self, StoreError};
use std::path::Path;

/// Most bookmarks kept (the newest is refused beyond it, none is dropped silently).
pub const MAX_BOOKMARKS: usize = 5000;
/// Longest title kept, in characters (a page chooses its title itself).
const MAX_TITLE: usize = 300;

/// One kept page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// Address.
    pub url: String,
    /// The page's title when it was kept.
    pub title: String,
}

/// The bookmarks, newest last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bookmarks {
    list: Vec<Bookmark>,
}

impl Bookmarks {
    /// Keeps a page; `false` when it is no web page, kept already, or there are too many.
    pub fn add(&mut self, url: &str, title: &str) -> bool {
        let page = crate::url::host_of(url).is_some();
        if !page || self.has(url) || self.list.len() >= MAX_BOOKMARKS {
            return false;
        }
        self.list.push(Bookmark {
            url: url.to_owned(),
            title: title.chars().take(MAX_TITLE).collect(),
        });
        true
    }

    /// Removes the bookmark of `url`; `false` when there is none.
    pub fn remove(&mut self, url: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|b| b.url != url);
        self.list.len() < before
    }

    /// `true` when `url` is kept.
    pub fn has(&self, url: &str) -> bool {
        self.list.iter().any(|b| b.url == url)
    }

    /// The bookmarks, newest first.
    pub fn newest(&self) -> impl Iterator<Item = &Bookmark> {
        self.list.iter().rev()
    }

    /// Bookmarks whose address or title matches the typed text (Arabic-tolerant), newest
    /// first.
    pub fn matching<'a>(&'a self, typed: &'a str) -> impl Iterator<Item = &'a Bookmark> {
        let typed = typed.trim();
        self.newest().filter(move |b| {
            !typed.is_empty()
                && (b.url.contains(typed) || ultar_i18n::arabic::search_matches(&b.title, typed))
        })
    }

    /// Reads the file (`url  title` lines).
    pub fn load(path: &Path) -> Result<Bookmarks, StoreError> {
        let mut b = Bookmarks::default();
        for (n, row) in store::read(path)?.into_iter().enumerate() {
            let [url, title] = row.as_slice() else {
                return Err(StoreError::Damaged(n + 1));
            };
            if !b.add(url, title) {
                return Err(StoreError::Damaged(n + 1));
            }
        }
        Ok(b)
    }

    /// Writes the file atomically.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let row = |b: &Bookmark| vec![b.url.clone(), b.title.clone()];
        store::write(path, &self.list.iter().map(row).collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_kept_once_found_and_removed() {
        let mut b = Bookmarks::default();
        assert!(b.add("https://a.example/", "المكتبة"));
        assert!(!b.add("https://a.example/", "again"), "kept already");
        assert!(!b.add("about:blank", "no page"));
        assert!(b.add("https://b.example/", "B\tTab\nLine"));
        let newest: Vec<&str> = b.newest().map(|b| b.url.as_str()).collect();
        assert_eq!(newest, ["https://b.example/", "https://a.example/"]);
        assert_eq!(b.matching("مكتبه").count(), 1, "letter forms are one");
        assert_eq!(b.matching("example").count(), 2);
        assert_eq!(b.matching(" ").count(), 0);
        let path = std::env::temp_dir().join(format!("ultar-web-bm-{}.tsv", std::process::id()));
        b.save(&path).unwrap();
        assert_eq!(Bookmarks::load(&path).unwrap(), b);
        std::fs::write(&path, "nowhere\tx\n").unwrap();
        assert!(Bookmarks::load(&path).is_err(), "damaged is reported");
        let _ = std::fs::remove_file(&path);
        assert!(b.remove("https://a.example/"));
        assert!(!b.remove("https://a.example/"));
        assert_eq!(b.newest().count(), 1);
    }
}
