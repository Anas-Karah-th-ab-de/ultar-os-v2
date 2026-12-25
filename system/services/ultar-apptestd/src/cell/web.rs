//! What the pages of a web server give away. About twenty requests a server, all of which only
//! read: the front page (its redirects through the gate), an answer to a foreign site, `TRACE`,
//! a few files that must not be in a web folder, two pages that do not exist and three folders.
//! A file counts as exposed only when its content is what its name says – a server that answers
//! everything with its front page exposes nothing.

use super::http::Page;
use super::link::Over;
use super::{At, Tester};
use crate::wire::{Ask, Attribute, Header, Reach, Reply, What};
use std::io::{Read, Write};

/// Redirects followed in a row.
const MAX_MOVES: usize = 5;
/// A site that is not the application's own.
const FOREIGN: &str = "https://ultar-test.invalid";
/// Headers that name software.
const SOFTWARE: [&str; 4] = ["server", "x-powered-by", "x-aspnet-version", "x-generator"];
/// Files that must not be readable, and what stands in them.
const PRIVATE: [(&str, &str); 14] = [
    ("/.git/HEAD", "ref: refs/"),
    ("/.svn/wc.db", "SQLite format 3"),
    ("/.hg/requires", "revlogv1"),
    ("/.DS_Store", "Bud1"),
    ("/.aws/credentials", "aws_access_key_id"),
    ("/.ssh/id_rsa", "PRIVATE KEY"),
    ("/server.key", "PRIVATE KEY"),
    ("/server-status", "Apache Server Status"),
    ("/phpinfo.php", "PHP Version"),
    ("/backup.sql", "CREATE TABLE"),
    ("/dump.sql", "CREATE TABLE"),
    ("/docker-compose.yml", "services:"),
    ("/wp-config.php.bak", "DB_PASSWORD"),
    ("/actuator/env", "propertySources"),
];
/// Folders whose files are often listed by mistake.
const FOLDERS: [&str; 3] = ["/uploads/", "/files/", "/backup/"];
/// Pages that do not exist: a name, and bytes that are no text.
const MISSING: [&str; 2] = ["/ultar-test-missing", "/%ff"];
/// How the inside of a program looks on a page.
const INSIDE: [&str; 9] = [
    "Traceback (most recent call last)",
    "Stack trace:",
    "\tat java.",
    "at System.",
    "SQLSTATE[",
    "ORA-0",
    "' panicked at ",
    "goroutine 1 [",
    "/node_modules/",
];

/// The headers a page lacks.
fn lacks(page: &Page, secure: bool) -> Vec<Header> {
    let policy = page.header("content-security-policy");
    let sniffs = page.header("x-content-type-options");
    let sniffs = sniffs.is_none_or(|v| !v.trim().eq_ignore_ascii_case("nosniff"));
    let framed = page.header("x-frame-options").is_none()
        && !policy.is_some_and(|p| p.contains("frame-ancestors"));
    let missing = [
        (
            Header::Hsts,
            secure && page.header("strict-transport-security").is_none(),
        ),
        (Header::Csp, policy.is_none()),
        (Header::NoSniff, sniffs),
        (Header::Frames, framed),
        (Header::Referrer, page.header("referrer-policy").is_none()),
    ];
    missing
        .into_iter()
        .filter(|(_, missing)| *missing)
        .map(|(header, _)| header)
        .collect()
}

/// The name of a cookie and the attributes it lacks (`None`: nothing, or it is taken back).
fn cookie(said: &str, secure: bool) -> Option<(String, Vec<Attribute>)> {
    let mut parts = said.split(';').map(str::trim);
    let (name, value) = parts.next()?.split_once('=')?;
    let set: Vec<String> = parts
        .map(|p| {
            p.split('=')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        })
        .collect();
    let has = |attribute: Attribute| {
        let name = attribute.name().to_ascii_lowercase();
        set.iter().any(|s| *s == name)
    };
    // a token against forged requests is read by the page's own script
    let for_scripts = ["csrf", "xsrf"]
        .iter()
        .any(|w| name.to_ascii_lowercase().contains(w));
    let lacks: Vec<Attribute> = [Attribute::Secure, Attribute::HttpOnly, Attribute::SameSite]
        .into_iter()
        .filter(|a| !has(*a))
        .filter(|a| secure || *a != Attribute::Secure)
        .filter(|a| !for_scripts || *a != Attribute::HttpOnly)
        .collect();
    (!lacks.is_empty() && !value.is_empty()).then(|| (name.trim().to_owned(), lacks))
}

/// It asks for a password.
fn asks_password(page: &Page) -> bool {
    page.is_html() && (page.holds("type=\"password\"") || page.holds("type=password"))
}

/// It lists a folder.
fn lists(page: &Page) -> bool {
    let titles = [
        "<title>Index of /",
        "<title>Directory listing for /",
        "[To Parent Directory]",
    ];
    page.status == 200 && titles.iter().any(|t| page.holds(t))
}

/// `KEY=value` lines, as the settings of a program are kept.
fn settings(page: &Page) -> bool {
    let name = |k: &str| {
        let plain = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_';
        k.len() >= 3 && k.bytes().all(plain)
    };
    let line = |l: &str| l.split_once('=').is_some_and(|(k, _)| name(k.trim()));
    page.status == 200 && !page.is_html() && page.text().lines().any(line)
}

/// The path a redirect to the same place leads to.
fn path_of(location: &str, from: &str) -> String {
    let rest = match location.split_once("://") {
        Some((_, rest)) => rest.find(['/', '?']).map_or("/", |at| &rest[at..]),
        None => match location.strip_prefix("//") {
            Some(rest) => rest.find(['/', '?']).map_or("/", |at| &rest[at..]),
            None => location,
        },
    };
    let rest = rest.split('#').next().unwrap_or_default();
    match rest.chars().next() {
        Some('/') => rest.to_owned(),
        Some('?') => format!("{}{rest}", from.split('?').next().unwrap_or("/")),
        _ => {
            let folder = from.split('?').next().unwrap_or("/");
            let folder = folder.rfind('/').map_or("/", |at| &folder[..=at]);
            format!("{folder}{rest}")
        }
    }
}

impl<S: Read + Write> Tester<S> {
    /// The front page of the server at `at`, and what is seen on the way there. `None`: it leads
    /// elsewhere (a confirmed place is looked at as such), or nothing comes.
    fn front(&mut self, at: &At<'_>) -> Result<Option<(String, Page)>, Over> {
        let mut path = "/".to_owned();
        for _ in 0..=MAX_MOVES {
            let Some(page) = self.get(at, &path)? else {
                return Ok(None);
            };
            for (name, lacks) in page.all("set-cookie").filter_map(|c| cookie(c, at.secure)) {
                self.link
                    .found(at.found(&path, What::Cookie(name, lacks)))?;
            }
            let Some(location) = page.leads_to().map(str::to_owned) else {
                return Ok(Some((path, page)));
            };
            let follow = Ask::Follow {
                host: at.app.host.clone(),
                port: at.port,
                secure: at.secure,
                location: location.clone(),
            };
            match self.link.ask(&follow)? {
                Reply::Place { host, port, secure } => {
                    if (host.as_str(), port, secure) != (&*at.app.host, at.port, at.secure) {
                        return Ok(None);
                    }
                    path = path_of(&location, &path);
                }
                _ => {
                    self.link.found(at.found(&path, What::LeadsOut(location)))?;
                    return Ok(None);
                }
            }
        }
        Ok(None)
    }

    /// What the front page itself shows.
    fn page(&mut self, at: &At<'_>, path: &str, page: &Page) -> Result<(), Over> {
        if !at.secure && at.app.reach != Reach::Own {
            let plain = match asks_password(page) {
                true => What::PasswordPlain,
                false => What::Plain,
            };
            self.link.found(at.found(path, plain))?;
        }
        let missing = lacks(page, at.secure);
        if page.is_html() && !missing.is_empty() {
            self.link.found(at.found(path, What::Headers(missing)))?;
        }
        for name in SOFTWARE {
            let told = page
                .header(name)
                .filter(|v| v.bytes().any(|b| b.is_ascii_digit()));
            if let Some(told) = told {
                self.link
                    .found(at.found("", What::Version(told.to_owned())))?;
            }
        }
        if lists(page) {
            self.link.found(at.found(path, What::Listing))?;
        }
        Ok(())
    }

    /// Whether another site may read answers for signed-in people, and `TRACE`.
    fn answers(&mut self, at: &At<'_>) -> Result<(), Over> {
        let foreign = self.fetch(at, ("GET", "/", Some(("Origin", FOREIGN))))?;
        let open = |p: &Page| {
            let yes = |name: &str, value: &str| p.header(name).map(str::trim) == Some(value);
            yes("access-control-allow-origin", FOREIGN)
                && yes("access-control-allow-credentials", "true")
        };
        if foreign.as_ref().is_some_and(open) {
            self.link.found(at.found("/", What::Cors))?;
        }
        let mark = ("X-Ultar-Test", "comes-back");
        let trace = self.fetch(at, ("TRACE", "/", Some(mark)))?;
        if trace.is_some_and(|p| p.status == 200 && p.holds(mark.0) && p.holds(mark.1)) {
            self.link.found(at.found("/", What::Trace))?;
        }
        Ok(())
    }

    /// Files and folders that are not meant for visitors, and error pages that tell too much.
    fn hidden(&mut self, at: &At<'_>) -> Result<(), Over> {
        if self.get(at, "/.env")?.is_some_and(|p| settings(&p)) {
            self.link.found(at.found("/.env", What::Exposed))?;
        }
        for (path, holds) in PRIVATE {
            let page = self.get(at, path)?;
            if page.is_some_and(|p| p.status == 200 && p.text().contains(holds)) {
                self.link.found(at.found(path, What::Exposed))?;
            }
        }
        for path in FOLDERS {
            if self.get(at, path)?.is_some_and(|p| lists(&p)) {
                self.link.found(at.found(path, What::Listing))?;
            }
        }
        for path in MISSING {
            let page = self.get(at, path)?.filter(|p| p.status >= 400);
            if page.is_some_and(|p| INSIDE.iter().any(|mark| p.text().contains(mark))) {
                self.link.found(at.found(path, What::Details))?;
                break;
            }
        }
        Ok(())
    }

    /// Everything about the web server at `at`.
    pub(super) fn web(&mut self, at: &At<'_>) -> Result<(), Over> {
        if let Some((path, page)) = self.front(at)? {
            self.page(at, &path, &page)?;
        }
        self.answers(at)?;
        self.hidden(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(status: u16, headers: &[(&str, &str)], body: &str) -> Page {
        let headers = headers
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()));
        Page {
            status,
            headers: headers.collect(),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn a_page_lacks_what_it_does_not_send() {
        let bare = page(200, &[], "");
        assert_eq!(lacks(&bare, true).len(), 5);
        assert!(
            !lacks(&bare, false).contains(&Header::Hsts),
            "nothing to pin without TLS"
        );
        let good = page(
            200,
            &[
                ("strict-transport-security", "max-age=1"),
                (
                    "content-security-policy",
                    "default-src 'self'; frame-ancestors 'none'",
                ),
                ("x-content-type-options", "NoSniff"),
                ("referrer-policy", "no-referrer"),
            ],
            "",
        );
        assert!(lacks(&good, true).is_empty());
    }

    #[test]
    fn a_cookie_is_judged_by_its_attributes() {
        use Attribute::{HttpOnly, SameSite, Secure};
        let lacks = |said, secure| cookie(said, secure);
        let name = |n: &str| n.to_owned();
        assert_eq!(
            lacks("sid=1", true),
            Some((name("sid"), vec![Secure, HttpOnly, SameSite]))
        );
        assert_eq!(
            lacks("sid=1; Path=/", false),
            Some((name("sid"), vec![HttpOnly, SameSite]))
        );
        assert_eq!(lacks("sid=1; secure; HttpOnly; SameSite=Lax", true), None);
        assert_eq!(lacks("csrf_token=1; Secure; SameSite=Lax", true), None);
        assert_eq!(lacks("sid=; Max-Age=0", true), None, "it is taken back");
    }

    #[test]
    fn a_file_counts_only_with_its_content() {
        assert!(settings(&page(200, &[], "# x\nDB_PASSWORD=1\n")));
        let html = [("content-type", "text/html; charset=utf-8")];
        assert!(!settings(&page(200, &html, "<a href=x>AAA=1</a>\nAAA=1")));
        assert!(!settings(&page(404, &[], "DB_PASSWORD=1")));
        assert!(lists(&page(
            200,
            &html,
            "<html><title>Index of /files</title>"
        )));
        assert!(!lists(&page(200, &html, "<title>Shop</title>")));
        assert!(asks_password(&page(
            200,
            &html,
            "<INPUT Type=\"Password\">"
        )));
    }

    #[test]
    fn a_redirect_to_the_same_place_is_a_path() {
        for (location, from, path) in [
            ("/login?a#b", "/", "/login?a"),
            ("https://shop.test/in", "/", "/in"),
            ("https://shop.test", "/x", "/"),
            ("//shop.test/a/b", "/", "/a/b"),
            ("next", "/a/b?c", "/a/next"),
            ("?page=2", "/a?page=1", "/a?page=2"),
        ] {
            assert_eq!(path_of(location, from), path, "{location}");
        }
    }
}
