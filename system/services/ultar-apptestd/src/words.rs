//! The findings and decisions in words: what the cell reports as a kind becomes a text of the
//! contract with its weight – how much it matters depends on who can reach the application – and
//! what came from outside is cut and cleaned before anyone sees it.

use crate::wire::{App, Cert, Found, Reach, Service, What};
use ultar_bus::messages::apptest::{Finding, Weight, PROOF_PATH};
use ultar_bus::{Text, TextArg};
use ultar_prueffreigabe::{Denied, Verdict};

/// Longest word from outside in a finding.
const MAX_WORD: usize = 120;

/// Text from outside as one line: no control and no invisible direction characters, at most
/// `max` characters.
pub fn clean(said: &str, max: usize) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    said.chars().filter(|c| !hidden(*c)).take(max).collect()
}

fn data(words: &str) -> TextArg {
    TextArg::Verbatim(clean(words, MAX_WORD))
}

fn found(word: &str) -> Text {
    Text::key(&format!("apptest.found.{word}"))
}

/// The service behind a port, by its name or by its word.
fn named(service: Service) -> TextArg {
    match service.name() {
        Some(name) => TextArg::Verbatim(name.to_owned()),
        None if service == Service::Web => TextArg::Key("apptest.service.web".into()),
        None => TextArg::Key("apptest.service.unknown".into()),
    }
}

/// How much it matters: `outside` when the internet reaches it, `network` in a private network,
/// nothing to do on its own computer.
fn weight(reach: Reach, outside: Weight, network: Weight) -> Weight {
    match reach {
        Reach::Internet => outside,
        Reach::Private => network,
        Reach::Own => Weight::Info,
    }
}

/// Weight, words and the name of the advice.
fn told(app: &App, f: &Found) -> (Weight, Text, &'static str) {
    use Weight::{High, Info, Low, Medium};
    let port = || TextArg::Verbatim(f.port.to_string());
    let list = |names: Vec<&str>| TextArg::Verbatim(names.join(", "));
    match &f.what {
        What::Port(s) if s.inner() && app.reach != Reach::Own => {
            let text = found("service").with(port()).with(named(*s));
            (weight(app.reach, High, Medium), text, "service")
        }
        What::Port(s) => (Info, found("port").with(port()).with(named(*s)), "port"),
        What::Silent => (Info, found("silent").with(port()), "silent"),
        What::Version(said) => (Low, found("version").with(data(said)), "version"),
        What::Plain => (weight(app.reach, Medium, Low), found("plain"), "plain"),
        What::PasswordPlain => (
            weight(app.reach, High, Medium),
            found("password_plain"),
            "plain",
        ),
        What::NoTls => (Medium, found("tls"), "tls"),
        What::Cert(cert) => {
            let (word, outside) = match cert {
                Cert::Time => ("cert_time", High),
                Cert::Soon => ("cert_soon", Low),
                Cert::Name => ("cert_name", High),
                Cert::Issuer => ("cert_issuer", High),
            };
            (weight(app.reach, outside, Low), found(word), "cert")
        }
        What::Headers(names) => {
            let names = list(names.iter().map(|h| h.name()).collect());
            (Low, found("headers").with(names), "headers")
        }
        What::Cookie(name, lacks) => {
            let lacks = list(lacks.iter().map(|a| a.name()).collect());
            let text = found("cookie").with(data(name)).with(lacks);
            (Medium, text, "cookie")
        }
        What::Trace => (Low, found("trace"), "trace"),
        What::Exposed => (High, found("exposed").with(data(&f.path)), "exposed"),
        What::Listing => (Low, found("listing"), "listing"),
        What::Details => (Medium, found("details"), "details"),
        What::Cors => (High, found("cors"), "cors"),
        What::Unproven => (Info, found("unproven"), "unproven"),
        What::LeadsOut(to) => (Info, found("leads_out").with(data(to)), "leads_out"),
    }
}

/// What the cell found in `app`, for the person.
pub fn finding(app: &App, f: &Found) -> Finding {
    let (weight, what, advice) = told(app, f);
    let advice = Text::key(&format!("apptest.advice.{advice}"));
    let advice = match f.what {
        What::Unproven => advice.with(data(PROOF_PATH)).with(data(&app.code)),
        _ => advice,
    };
    let host = if app.host.contains(':') {
        format!("[{}]", app.host)
    } else {
        app.host.clone()
    };
    let web = !matches!(f.what, What::Port(_) | What::Silent | What::NoTls);
    let place = match (web, f.secure) {
        (false, _) => format!("{host}:{}", f.port),
        (true, true) if f.port == 443 => format!("https://{host}"),
        (true, false) if f.port == 80 => format!("http://{host}"),
        (true, true) => format!("https://{host}:{}", f.port),
        (true, false) => format!("http://{host}:{}", f.port),
    };
    let path = if web {
        clean(&f.path, MAX_WORD)
    } else {
        String::new()
    };
    Finding {
        weight,
        place: format!("{place}{path}"),
        what,
        advice,
    }
}

/// A decision of the gate, for the journal the person sees.
pub fn decision(verdict: &Verdict) -> Text {
    let word = match verdict {
        Verdict::Allowed(addr) => {
            return Text::key("apptest.went.allowed").with(TextArg::Verbatim(addr.to_string()))
        }
        Verdict::Redirected => "moved",
        Verdict::Stopped | Verdict::Refused(Denied::Stopped) => "stopped",
        Verdict::Refused(Denied::Over) => "over",
        Verdict::Refused(Denied::UsedUp) => "used_up",
        Verdict::Refused(Denied::Unreadable) => "unreadable",
        Verdict::Refused(Denied::Host) => "host",
        Verdict::Refused(Denied::Port) => "port",
        Verdict::Refused(Denied::Address) => "address",
        Verdict::Refused(Denied::Redirects) => "redirects",
        Verdict::Refused(Denied::NoGrant | Denied::Wait(_) | Denied::Journal) => "refused",
    };
    Text::key(&format!("apptest.went.{word}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Attribute, Header};
    use ultar_bus::messages::apptest::PART;

    fn app(reach: Reach) -> App {
        App {
            host: "shop.test".into(),
            port: 443,
            secure: true,
            ports: vec![443],
            reach,
            code: "ultar-1234".into(),
        }
    }

    fn all() -> Vec<What> {
        vec![
            What::Port(Service::Web),
            What::Port(Service::Redis),
            What::Port(Service::Unknown),
            What::Silent,
            What::Version("nginx/1.25".into()),
            What::Plain,
            What::PasswordPlain,
            What::NoTls,
            What::Cert(Cert::Time),
            What::Cert(Cert::Soon),
            What::Cert(Cert::Name),
            What::Cert(Cert::Issuer),
            What::Headers(vec![Header::Csp, Header::Frames]),
            What::Cookie("sid".into(), vec![Attribute::HttpOnly]),
            What::Trace,
            What::Exposed,
            What::Listing,
            What::Details,
            What::Cors,
            What::Unproven,
            What::LeadsOut("other.test:443".into()),
        ]
    }

    fn at(what: What) -> Found {
        Found {
            app: 0,
            port: 443,
            secure: true,
            path: "/.env".into(),
            what,
        }
    }

    #[test]
    fn every_finding_and_decision_has_words_and_every_place_an_argument() {
        for lang in ["ar", "en", "de"] {
            let mut tr = ultar_i18n::Translator::new(ultar_i18n::Lang::parse(lang).unwrap());
            tr.add_part(&PART).unwrap();
            let check = |text: &Text| {
                let words = tr.t(&text.key);
                assert!(tr.has(&text.key), "{lang} {}", text.key);
                let places = (0..4)
                    .filter(|i| words.contains(&format!("{{arg{i}}}")))
                    .count();
                assert_eq!(places, text.args.len(), "{lang} {words}");
            };
            for reach in [Reach::Own, Reach::Private, Reach::Internet] {
                for what in all() {
                    let f = finding(&app(reach), &at(what));
                    check(&f.what);
                    check(&f.advice);
                }
            }
            for why in [
                Denied::NoGrant,
                Denied::Stopped,
                Denied::Over,
                Denied::UsedUp,
                Denied::Unreadable,
                Denied::Host,
                Denied::Port,
                Denied::Address,
                Denied::Redirects,
                Denied::Journal,
            ] {
                check(&decision(&Verdict::Refused(why)));
            }
            check(&decision(&Verdict::Redirected));
            check(&decision(&Verdict::Allowed("[::1]:80".parse().unwrap())));
            for why in ["busy", "person", "none", "limits", "unusable"] {
                check(&crate::plan::refused(why, None));
            }
            for why in ["address", "ports", "unknown", "never"] {
                check(&crate::plan::refused(why, Some("x")));
            }
        }
    }

    #[test]
    fn who_reaches_it_decides_how_much_it_matters() {
        let weighs = |reach, what| finding(&app(reach), &at(what)).weight;
        let redis = || What::Port(Service::Redis);
        assert_eq!(weighs(Reach::Own, redis()), Weight::Info);
        assert_eq!(weighs(Reach::Private, redis()), Weight::Medium);
        assert_eq!(weighs(Reach::Internet, redis()), Weight::High);
        assert_eq!(weighs(Reach::Own, What::Cert(Cert::Issuer)), Weight::Info);
        assert_eq!(weighs(Reach::Own, What::Exposed), Weight::High);
    }

    #[test]
    fn words_from_outside_are_one_clean_line() {
        let evil = "x\u{202e}gpj.exe\r\nSet-Cookie: a\u{0}\u{2066}b";
        assert_eq!(clean(evil, 80), "xgpj.exeSet-Cookie: ab");
        assert_eq!(clean(&"é".repeat(500), 80).chars().count(), 80);
        let f = finding(&app(Reach::Own), &at(What::Exposed));
        assert_eq!(f.place, "https://shop.test/.env");
        let mut six = app(Reach::Own);
        six.host = "::1".into();
        let mut found = at(What::Port(Service::Ssh));
        found.port = 22;
        assert_eq!(finding(&six, &found).place, "[::1]:22");
    }
}
