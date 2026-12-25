use super::sites::Why;
use super::*;
use std::io::BufRead;

fn ask(head: &str) -> Result<Ask, Refusal> {
    parse(head.as_bytes())
}

#[test]
fn a_tunnel_and_a_plain_request_are_understood() {
    assert_eq!(
        ask("CONNECT Example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n"),
        Ok(Ask::Tunnel {
            host: "example.com".into(),
            port: 443
        })
    );
    assert_eq!(
        ask("CONNECT [2606:4700::1111]:443 HTTP/1.1\r\n\r\n"),
        Ok(Ask::Tunnel {
            host: "2606:4700::1111".into(),
            port: 443
        })
    );
    let Ok(Ask::Plain {
        host, port, head, ..
    }) = ask(
        "GET http://example.com/a/b?c=1 HTTP/1.1\r\nHost: example.com\r\nProxy-Authorization: Basic eA==\r\n\
         Proxy-Connection: keep-alive\r\nConnection: keep-alive\r\nKeep-Alive: 5\r\nAccept: */*\r\n\r\n",
    ) else {
        panic!("not a plain request");
    };
    assert_eq!((host.as_str(), port), ("example.com", 80));
    assert_eq!(
        String::from_utf8(head).unwrap(),
        "GET /a/b?c=1 HTTP/1.1\r\nHost: example.com\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    let Ok(Ask::Plain { port, head, .. }) = ask("POST HTTP://example.com:8080?x HTTP/1.0\r\n\r\n")
    else {
        panic!("not a plain request");
    };
    assert_eq!(port, 8080);
    assert!(String::from_utf8(head)
        .unwrap()
        .starts_with("POST /?x HTTP/1.0\r\n"));
}

#[test]
fn anything_else_is_a_bad_request() {
    for bad in [
        "CONNECT example.com HTTP/1.1\r\n\r\n",
        "CONNECT example.com:0 HTTP/1.1\r\n\r\n",
        "CONNECT example.com:99999 HTTP/1.1\r\n\r\n",
        "GET https://example.com/ HTTP/1.1\r\n\r\n",
        "GET /relative HTTP/1.1\r\n\r\n",
        "GET http://user@example.com/ HTTP/1.1\r\n\r\n",
        "GET http://exa mple.com/ HTTP/1.1\r\n\r\n",
        "get http://example.com/ HTTP/1.1\r\n\r\n",
        "GET http://example.com/ SPDY/3\r\n\r\n",
        "GET http:// HTTP/1.1\r\n\r\n",
    ] {
        assert_eq!(ask(bad), Err(Refusal::BadRequest), "{bad:?}");
    }
}

/// Sends `head` through the gate and returns its status line and the stream.
fn through(gate: &Gate, head: &str) -> (String, std::io::BufReader<TcpStream>) {
    let mut stream = TcpStream::connect(gate.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let mut reader = std::io::BufReader::new(stream);
    let mut status = String::new();
    reader.read_line(&mut status).unwrap();
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() > 2 {
        line.clear();
    }
    (status.trim_end().to_string(), reader)
}

#[test]
fn a_tunnel_carries_bytes_both_ways() {
    let echo = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = echo.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = echo.accept().unwrap();
        let mut b = [0u8; 5];
        s.read_exact(&mut b).unwrap();
        s.write_all(&b.map(|c| c.to_ascii_uppercase())).unwrap();
    });
    let gate = Gate::start().unwrap();
    let (status, mut reader) =
        through(&gate, &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"));
    assert_eq!(status, "HTTP/1.1 200 Connection established");
    reader.get_mut().write_all(b"hallo").unwrap();
    let mut back = [0u8; 5];
    reader.read_exact(&mut back).unwrap();
    assert_eq!(&back, b"HALLO");
}

#[test]
fn the_engine_closing_a_tunnel_ends_it_at_the_site_too() {
    // a site that never closes (an idle HTTP/2 connection): the gate must not keep it open
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = site.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = site.accept().unwrap();
        let mut b = [0u8; 16];
        let n = s.read(&mut b).unwrap_or(1);
        let _ = tx.send(n);
    });
    let gate = Gate::start().unwrap();
    let begin = std::time::Instant::now();
    let (status, reader) = through(&gate, &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"));
    assert_eq!(status, "HTTP/1.1 200 Connection established");
    assert_eq!(gate.sites().why("127.0.0.1", begin), None, "it was reached");
    drop(reader);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)),
        Ok(0),
        "the site saw the end"
    );
}

#[test]
fn a_plain_request_reaches_the_site_in_origin_form_without_the_proxys_headers() {
    let site = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = site.local_addr().unwrap().port();
    let seen = std::thread::spawn(move || {
        let (s, _) = site.accept().unwrap();
        let mut r = std::io::BufReader::new(s);
        let mut head = String::new();
        let mut line = String::new();
        while r.read_line(&mut line).unwrap() > 2 {
            head.push_str(&line);
            line.clear();
        }
        r.get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
        head
    });
    let gate = Gate::start().unwrap();
    let (status, mut reader) = through(
        &gate,
        &format!(
            "GET http://127.0.0.1:{port}/seite?q=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Proxy-Authorization: Basic eA==\r\nConnection: keep-alive\r\n\r\n"
        ),
    );
    assert_eq!(status, "HTTP/1.1 200 OK");
    let mut body = String::new();
    reader.read_to_string(&mut body).unwrap();
    assert_eq!(body, "ok");
    assert_eq!(
        seen.join().unwrap(),
        format!("GET /seite?q=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n")
    );
}

#[test]
fn this_device_and_the_local_network_are_never_reached() {
    let gate = Gate::start().unwrap();
    for target in [
        "192.168.1.1:443",
        "10.0.0.7:80",
        "172.16.0.1:443",
        "169.254.169.254:80",
        "100.64.0.1:443",
        "0.0.0.0:80",
        "[fd00::1]:443",
        "[fe80::1]:443",
        "[::ffff:192.168.0.1]:443",
    ] {
        let begin = std::time::Instant::now();
        let (status, _) = through(&gate, &format!("CONNECT {target} HTTP/1.1\r\n\r\n"));
        assert_eq!(status, "HTTP/1.1 403 Forbidden", "{target}");
        // a tunnel has no page: the window learns it here
        let (host, _) = target.rsplit_once(':').unwrap();
        assert_eq!(gate.sites().why(host, begin), Some(Why::Local), "{target}");
    }
    let (status, _) = through(&gate, "GET http://192.168.178.1/ HTTP/1.1\r\n\r\n");
    assert_eq!(status, "HTTP/1.1 403 Forbidden");
    let (status, _) = through(&gate, "CONNECT example.com HTTP/1.1\r\n\r\n");
    assert_eq!(status, "HTTP/1.1 400 Bad Request");
    let long = format!(
        "GET http://example.com/ HTTP/1.1\r\nX: {}\r\n\r\n",
        "a".repeat(MAX_HEAD + 10)
    );
    let (status, _) = through(&gate, &long);
    assert_eq!(status, "HTTP/1.1 431 Request Header Fields Too Large");
}

/// A page that is not opened says so in the person's language: it was an empty answer, and the
/// window stayed white. A tunnel and `HEAD` get the status alone.
#[test]
fn a_refused_page_says_why() {
    for lang in [ultar_i18n::Lang::Ar, ultar_i18n::Lang::De] {
        let tr = crate::catalog::translator(lang).unwrap();
        let gate = Gate::start_via(None, Pages::new(&tr)).unwrap();
        let said = |head: &str| {
            let (status, mut reader) = through(&gate, head);
            let mut body = String::new();
            reader.read_to_string(&mut body).unwrap();
            (status, body)
        };
        let (status, body) = said("GET http://192.168.178.1/ HTTP/1.1\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 403 Forbidden");
        assert!(body.contains(tr.t("web.refused.local").as_ref()), "{body}");
        let code = format!("lang=\"{}\"", lang.code());
        assert!(body.contains(&code), "{body}");
        let (status, body) = said("GET http://gibtsnicht.invalid/ HTTP/1.1\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 502 Bad Gateway");
        let wanted = tr.t("web.refused.unreachable");
        assert!(body.contains(wanted.as_ref()), "{body}");
        for bare in ["CONNECT 192.168.178.1:443", "HEAD http://192.168.178.1/"] {
            let (status, body) = said(&format!("{bare} HTTP/1.1\r\n\r\n"));
            assert_eq!(status, "HTTP/1.1 403 Forbidden", "{bare}");
            assert_eq!(body, "", "{bare}");
        }
    }
}

#[test]
fn a_process_of_another_user_gets_no_answer() {
    let id = std::process::Command::new("id").arg("-u").output();
    let root = id.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "0");
    let setpriv = std::process::Command::new("setpriv")
        .arg("--version")
        .output();
    if !root || !setpriv.is_ok_and(|o| o.status.success()) {
        eprintln!("gate: not root or no setpriv here – another user is not tried");
        return;
    }
    let gate = Gate::start().unwrap();
    // the same request from user 65534: the gate closes without a word
    let out = std::process::Command::new("setpriv")
        .args([
            "--reuid",
            "65534",
            "--regid",
            "65534",
            "--clear-groups",
            "python3",
            "-c",
        ])
        .arg(
            "import socket,sys\n\
             s=socket.create_connection(('127.0.0.1',int(sys.argv[1])),timeout=20)\n\
             s.sendall(b'CONNECT 93.184.215.14:443 HTTP/1.1\\r\\n\\r\\n')\n\
             try:\n    print(repr(s.recv(100)))\n\
             except ConnectionResetError:\n    print('reset')",
        )
        .arg(gate.addr().port().to_string())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // closed unread (a reset) or closed after reading: no byte of an answer either way
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(["b''", "reset"].contains(&said.trim()), "{said}");
    // and the browser's own user still is served
    let (status, _) = through(&gate, "CONNECT 10.0.0.1:443 HTTP/1.1\r\n\r\n");
    assert_eq!(status, "HTTP/1.1 403 Forbidden");
}

#[test]
fn a_socks_address_is_read_only_on_this_device() {
    let s = Socks::parse("socks5h://u:p@127.0.0.1:9050").unwrap();
    assert_eq!(
        (s.user.as_str(), s.password.as_str(), s.addr.port()),
        ("u", "p", 9050)
    );
    assert!(Socks::parse("socks5h://u:p@10.0.0.1:9050").is_none());
    assert!(Socks::parse("http://u:p@127.0.0.1:9050").is_none());
    assert!(Socks::parse("socks5h://127.0.0.1:9050").is_none());
}

/// A SOCKS5 server for one connection: checks user and password and the name, then echoes in
/// capitals; returns its address and what it was asked for.
fn fake_tor() -> (String, std::sync::mpsc::Receiver<(String, u16)>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut b = [0u8; 3];
        s.read_exact(&mut b).unwrap();
        assert_eq!(b, [5, 1, 2]);
        s.write_all(&[5, 2]).unwrap();
        let mut v = [0u8; 2];
        s.read_exact(&mut v).unwrap();
        let mut user = vec![0u8; v[1] as usize];
        s.read_exact(&mut user).unwrap();
        let mut n = [0u8; 1];
        s.read_exact(&mut n).unwrap();
        let mut pass = vec![0u8; n[0] as usize];
        s.read_exact(&mut pass).unwrap();
        let ok = user == b"tor-user" && pass == b"geheim";
        s.write_all(&[1, if ok { 0 } else { 1 }]).unwrap();
        if !ok {
            return;
        }
        let mut h = [0u8; 5];
        s.read_exact(&mut h).unwrap();
        assert_eq!(&h[..4], &[5, 1, 0, 3]);
        let mut name = vec![0u8; h[4] as usize];
        s.read_exact(&mut name).unwrap();
        let mut p = [0u8; 2];
        s.read_exact(&mut p).unwrap();
        tx.send((String::from_utf8(name).unwrap(), u16::from_be_bytes(p)))
            .unwrap();
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut b = [0u8; 5];
        s.read_exact(&mut b).unwrap();
        s.write_all(&b.map(|c| c.to_ascii_uppercase())).unwrap();
    });
    (format!("socks5h://tor-user:geheim@127.0.0.1:{port}"), rx)
}

#[test]
fn through_tor_the_name_goes_to_the_socks_port_unresolved() {
    let (url, asked) = fake_tor();
    let gate = Gate::start_via(Socks::parse(&url), Pages::default()).unwrap();
    let (status, mut reader) = through(&gate, "CONNECT example.org:443 HTTP/1.1\r\n\r\n");
    assert_eq!(status, "HTTP/1.1 200 Connection established");
    assert_eq!(asked.recv().unwrap(), ("example.org".to_string(), 443));
    reader.get_mut().write_all(b"hallo").unwrap();
    let mut back = [0u8; 5];
    reader.read_exact(&mut back).unwrap();
    assert_eq!(&back, b"HALLO");
}

#[test]
fn through_tor_local_names_and_addresses_are_refused() {
    let (url, _asked) = fake_tor();
    let gate = Gate::start_via(Socks::parse(&url), Pages::default()).unwrap();
    for target in [
        "192.168.1.1:80",
        "printer.local:80",
        "localhost:80",
        "10.1.2.3:443",
    ] {
        let (status, _) = through(&gate, &format!("CONNECT {target} HTTP/1.1\r\n\r\n"));
        assert!(status.contains("403"), "{target}: {status}");
    }
}
