//! The command line of the host, as `engine::remote::HostConfig::args` of the browser writes
//! it. Anything else is refused: the host is never started by hand in a release.

use std::ffi::OsString;
use std::path::PathBuf;

/// What the browser asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// Profile folder of the engine (cookies, storage, cache).
    pub profile: Option<PathBuf>,
    /// Downloads folder; without one every download is refused.
    pub downloads: Option<PathBuf>,
    /// Product token of the browser (only logged; pages see WebKit's user agent).
    pub product: Option<String>,
    /// Content-blocker list.
    pub filter: Option<PathBuf>,
    /// The only way out: a proxy (`http://user:password@host:port`).
    pub proxy: Option<String>,
    /// Straight to the internet (`--direct`, the TV box).
    pub direct: bool,
    /// Arrow keys move the focus from link to link (`--spatial`, a remote control).
    pub spatial: bool,
    /// The browser's stream socket of the sound server (`--audio-socket`): where the sound of
    /// pages goes. Without one pages are silent.
    pub audio_socket: Option<PathBuf>,
}

/// Parses the options; `None` for anything unknown, incomplete or contradictory.
///
/// This host builds no cell (it confines itself, `confine`), so it starts only when the
/// browser says so itself with `--no-cell`; the cell options of the Servo host are refused,
/// never ignored. The sound socket is no cell option: it is the sound server's own socket. The way out must be named: a proxy or `--direct`, never both and never
/// neither.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Option<Args> {
    let mut a = Args::default();
    let mut uncelled = false;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.to_str()? {
            "--profile" => a.profile = Some(it.next()?.into()),
            "--downloads" => a.downloads = Some(it.next()?.into()),
            "--user-agent" => a.product = Some(it.next()?.into_string().ok()?),
            "--filter" => a.filter = Some(it.next()?.into()),
            "--proxy" => a.proxy = Some(it.next()?.into_string().ok()?),
            "--direct" => a.direct = true,
            "--spatial" => a.spatial = true,
            "--audio-socket" => a.audio_socket = Some(it.next()?.into()),
            "--no-cell" => uncelled = true,
            _ => return None,
        }
    }
    let proxy = a.proxy.as_deref().is_some_and(|p| !p.is_empty());
    (uncelled && proxy != a.direct).then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_web::engine::remote::HostConfig;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn what_the_browser_writes_for_the_tv_box_is_understood() {
        // the browser's own words (`HostConfig::args`), so the two cannot drift apart
        let config = HostConfig {
            program: "/usr/lib/ultar/web/libexec/ultar-web-engine".into(),
            cell: None,
            profile: "/p".into(),
            downloads: "/d".into(),
            user_agent: "UltarWeb/0.9".into(),
            filter: Some("/f.json".into()),
            proxy: None,
            proxy_socket: None,
            audio_socket: Some("/run/ultar/audio/app.browser.sock".into()),
            direct: true,
            spatial: true,
        };
        let a = parse(config.args()).unwrap();
        assert_eq!(a.profile.as_deref(), Some(std::path::Path::new("/p")));
        assert_eq!(a.downloads.as_deref(), Some(std::path::Path::new("/d")));
        assert_eq!(a.product.as_deref(), Some("UltarWeb/0.9"));
        assert_eq!(a.filter.as_deref(), Some(std::path::Path::new("/f.json")));
        assert!(a.direct && a.spatial && a.proxy.is_none());
        let sound = std::path::Path::new("/run/ultar/audio/app.browser.sock");
        assert_eq!(a.audio_socket.as_deref(), Some(sound));
        // through a proxy, without a remote control and without sound
        let config = HostConfig {
            direct: false,
            spatial: false,
            proxy: Some("http://u:p@127.0.0.1:9".into()),
            audio_socket: None,
            ..config
        };
        let a = parse(config.args()).unwrap();
        assert_eq!(a.proxy.as_deref(), Some("http://u:p@127.0.0.1:9"));
        assert!(!a.direct && !a.spatial && a.audio_socket.is_none());
    }

    #[test]
    fn the_way_out_is_named_exactly_once() {
        assert!(
            parse(os(&["--no-cell"])).is_none(),
            "neither proxy nor direct"
        );
        assert!(
            parse(os(&["--no-cell", "--proxy", ""])).is_none(),
            "an empty proxy"
        );
        assert!(parse(os(&[
            "--no-cell",
            "--proxy",
            "http://u:p@127.0.0.1:9",
            "--direct"
        ]))
        .is_none());
        let a = parse(os(&["--no-cell", "--proxy", "http://u:p@127.0.0.1:9"])).unwrap();
        assert_eq!(a.proxy.as_deref(), Some("http://u:p@127.0.0.1:9"));
        assert!(!a.direct);
    }

    #[test]
    fn a_cell_this_host_cannot_build_is_refused_not_ignored() {
        assert!(
            parse(os(&["--direct"])).is_none(),
            "no cell and not told so"
        );
        assert!(parse(os(&["--direct", "--cell-ro", "/usr/lib/ultar/web"])).is_none());
        assert!(parse(os(&["--direct", "--no-cell", "--proxy-socket", "/s"])).is_none());
        assert!(
            parse(os(&["--direct", "--no-cell", "--audio-socket"])).is_none(),
            "a sound socket without a path"
        );
        assert!(
            parse(os(&["--direct", "--no-cell", "--profile"])).is_none(),
            "value missing"
        );
        assert!(parse(os(&["--direct", "--no-cell", "--verbose"])).is_none());
    }
}
