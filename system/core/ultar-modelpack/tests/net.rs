//! Packs from a stand-in for the store server: a transfer that breaks off is continued where it
//! was, a server without `Range` works too, and nothing the server changes is installed.

use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_modelpack::manifest::MIN_PART;
use ultar_modelpack::net::Server;
use ultar_modelpack::store::Store;
use ultar_modelpack::Error;

/// How the stand-in answers.
#[derive(Clone, Copy, PartialEq)]
enum How {
    /// As the store server does.
    Whole,
    /// Ends the connection after this many bytes of a part.
    BreaksAfter(usize),
    /// The same, and it does not know `Range`.
    NoRange(usize),
    /// Sends the device somewhere else.
    Redirects,
}

type Asked = Arc<Mutex<Vec<String>>>;

fn answer(mut stream: TcpStream, dir: &Path, how: How, asked: &Asked) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let mut from = 0usize;
    for line in lines {
        let line = line?.to_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(r) = line.strip_prefix("range: bytes=") {
            from = r.trim_end_matches('-').parse().unwrap_or(0);
        }
    }
    let path = first.split(' ').nth(1).unwrap_or("").to_owned();
    asked.lock().unwrap().push(format!("{path} {from}"));
    let name = path.strip_prefix("/store/ultar-models/").unwrap_or("-");
    if how == How::Redirects {
        return write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/x\r\nContent-Length: 0\r\n\r\n"
        );
    }
    let Ok(all) = std::fs::read(dir.join(name)) else {
        return write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
    };
    let ranged = from > 0 && !matches!(how, How::NoRange(_));
    let body = if ranged { &all[from..] } else { &all[..] };
    let status = if ranged {
        format!(
            "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
            all.len() - 1,
            all.len()
        )
    } else {
        "200 OK".to_owned()
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    let cut = match how {
        // each time a little further, as on a line that keeps failing
        How::NoRange(n) => from + n,
        How::BreaksAfter(n) => n,
        _ => usize::MAX,
    };
    let part = name.len() == 64;
    stream.write_all(
        &body[..if part {
            body.len().min(cut)
        } else {
            body.len()
        }],
    )
}

fn serve(dir: &Path, how: How) -> (Server, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/store", listener.local_addr().unwrap());
    let (dir, asked) = (dir.to_owned(), Asked::default());
    let seen = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream, &dir, how, &seen);
        }
    });
    let server = Server::new(&url)
        .unwrap()
        .with_pause(Duration::from_millis(1));
    (server, asked)
}

struct Bench {
    tmp: tempfile::TempDir,
    files: PathBuf,
    trusted: PathBuf,
    chat: Vec<u8>,
    part: String,
}

/// A signed pack `klein-n` of one part in the folder a server serves.
fn bench() -> Bench {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[11u8; 32]);
    let (files, trusted) = (tmp.path().join("files"), tmp.path().join("keys"));
    for dir in [&files, &trusted] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let public = trusted.join("store.ed25519");
    std::fs::write(&public, hex::encode(key.verifying_key().to_bytes()) + "\n").unwrap();
    std::fs::set_permissions(&public, std::fs::Permissions::from_mode(0o644)).unwrap();
    let chat: Vec<u8> = (0..3_000_000u32)
        .map(|i| (i * 7 + (i >> 9)) as u8)
        .collect();
    let part = hex::encode(Sha256::digest(&chat));
    std::fs::write(files.join(&part), &chat).unwrap();
    let body = format!(
        "format = \"ultar-modelpack-v1\"\nid = \"klein-n\"\ntier = \"klein\"\nversion = \"1\"\n\
         part_size = {MIN_PART}\n[needs]\nram_mb = 10\n[name]\nar = \"m\"\nen = \"m\"\n[[file]]\n\
         role = \"chat\"\nname = \"n.gguf\"\nsize = {}\nsha256 = \"{part}\"\nlicence = \"MIT\"\n\
         parts = [\"{part}\"]\n",
        chat.len()
    );
    std::fs::write(files.join("klein-n.modelpack.toml"), &body).unwrap();
    let sig = ultar_modelpack::sign::sign(body.as_bytes(), &key);
    std::fs::write(files.join("klein-n.modelpack.toml.sig"), sig).unwrap();
    // the list may name anything: only plain manifest names are asked for
    let list = "klein-n.modelpack.toml\n../../etc/passwd\nnotes.txt\n";
    std::fs::write(files.join("packs.txt"), list).unwrap();
    Bench {
        tmp,
        files,
        trusted,
        chat,
        part,
    }
}

impl Bench {
    fn install(&self, server: &Server, to: &str) -> Result<Vec<u8>, Error> {
        let (found, bad) = server.packs(&self.trusted)?;
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(found.len(), 1);
        let store = Store::new(self.tmp.path().join(to));
        let m = &found[0].manifest;
        server.fetch(m, &store, &mut |done, all| assert!(done <= all))?;
        store.assemble(m)?;
        Ok(std::fs::read(self.tmp.path().join(to).join("llm/n.gguf")).unwrap())
    }
}

#[test]
fn a_pack_comes_whole_also_over_a_line_that_keeps_breaking() {
    let b = bench();
    let (server, asked) = serve(&b.files, How::Whole);
    assert_eq!(b.install(&server, "whole").unwrap(), b.chat);
    assert_eq!(asked.lock().unwrap().len(), 4, "list, manifest, .sig, part");

    // seven breaks: more than the tries without progress, but each one brought something
    let (server, asked) = serve(&b.files, How::BreaksAfter(400_000));
    assert_eq!(b.install(&server, "broken").unwrap(), b.chat);
    let asked = asked.lock().unwrap();
    let part = |s: &&String| s.contains(&b.part);
    assert_eq!(asked.iter().filter(part).count(), 8, "{asked:?}");
    assert!(asked.last().unwrap().ends_with(" 2800000"), "{asked:?}");
}

#[test]
fn a_server_without_ranges_sends_again_and_what_is_here_is_read_past() {
    let b = bench();
    let (server, _) = serve(&b.files, How::NoRange(1_600_000));
    assert_eq!(b.install(&server, "norange").unwrap(), b.chat);
}

#[test]
fn a_changed_part_or_manifest_a_missing_part_and_a_redirect_install_nothing() {
    let b = bench();
    let (server, asked) = serve(&b.files, How::Whole);
    let mut other = b.chat.clone();
    other[1_000_000] ^= 1;
    std::fs::write(b.files.join(&b.part), &other).unwrap();
    let e = b.install(&server, "changed").unwrap_err();
    assert!(matches!(e, Error::HashMismatch(_)), "{e}");
    std::fs::remove_file(b.files.join(&b.part)).unwrap();
    let before = asked.lock().unwrap().len();
    let e = b.install(&server, "changed").unwrap_err();
    assert!(matches!(e, Error::Missing(_)), "{e}");
    let tries = asked.lock().unwrap().len() - before;
    assert_eq!(tries, 4, "what the server does not have is asked for once");
    assert!(!b.tmp.path().join("changed/llm/n.gguf").exists());

    let path = b.files.join("klein-n.modelpack.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("ram_mb = 10", "ram_mb = 11")).unwrap();
    let (found, bad) = server.packs(&b.trusted).unwrap();
    assert!(found.is_empty());
    assert_eq!(bad[0].1, Error::UnknownSigner);

    let (server, _) = serve(&b.files, How::Redirects);
    assert!(matches!(server.packs(&b.trusted), Err(Error::Io(_))));
}
