//! A small `files` service and its policy for the descriptor tests.

use super::{client_with_token, token_broker};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use ultar_bus::{Broker, Client, ErrorCode, IncomingRequest, Policy};

/// Who may what. `system.devd` offers `files` and may hand a descriptor
/// back from `files.open` (not from `files.leak`). `app.phone` may hand one
/// over to `files.import` and to `ghost.take`, which nobody offers.
/// `app.thirdparty` may call everything of `files` and pass nothing.
pub const POLICY: &str = r#"
[[rule]]
identity = "system.devd"
register = ["files"]
pass_fd  = ["files.open"]

[[rule]]
identity = "app.phone"
call     = ["files.*", "ghost.*"]
pass_fd  = ["files.import", "ghost.take"]

[[rule]]
identity = "app.thirdparty"
call     = ["files.*"]
"#;

/// A broker with [`POLICY`], the `files` service and two apps.
pub struct Bus {
    pub broker: Broker,
    pub path: PathBuf,
    pub service: Client,
    pub phone: Client,
    pub thirdparty: Client,
}

pub fn bus(tag: &str) -> Bus {
    let (broker, path) = token_broker(tag, Policy::from_toml_str(POLICY).unwrap());
    let service = client_with_token(&path, "system.devd").unwrap();
    let endpoint = service.register("files").unwrap();
    thread::spawn(move || endpoint.run(serve));
    Bus {
        phone: client_with_token(&path, "app.phone").unwrap(),
        thirdparty: client_with_token(&path, "app.thirdparty").unwrap(),
        broker,
        path,
        service,
    }
}

/// `import` answers the content of the file the caller handed over, `open`
/// and `leak` hand back a new file with the text of the request, `count`
/// answers how many descriptors came with the request.
fn serve(mut request: IncomingRequest) {
    let fds = request.take_fds();
    let outcome = match request.method() {
        "import" => match fds.into_iter().next() {
            Some(fd) => request.reply_raw(&read_all(fd)),
            None => request.fail(ErrorCode::BadPayload),
        },
        "open" | "leak" => match request.decode_raw::<String>() {
            Ok(text) => request.reply_raw_with_fds(&(), &[temp_file(&text).as_fd()]),
            Err(_) => request.fail(ErrorCode::BadPayload),
        },
        "count" => request.reply_raw(&(fds.len() as u32)),
        _ => request.fail(ErrorCode::UnknownMethod),
    };
    let _ = outcome;
}

/// An open, already unlinked file that holds `content`, positioned at its start.
pub fn temp_file(content: &str) -> File {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("ubus-fd-{}-{number}", std::process::id()));
    let mut file = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    file.write_all(content.as_bytes()).unwrap();
    file.rewind().unwrap();
    file
}

/// Reads the file behind a received descriptor and closes it.
pub fn read_all(fd: OwnedFd) -> String {
    let mut text = String::new();
    File::from(fd).read_to_string(&mut text).unwrap();
    text
}

/// Whether the descriptor is closed when the process starts another program.
pub fn is_cloexec(fd: &OwnedFd) -> bool {
    let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd())).unwrap();
    let flags = info.lines().find_map(|line| line.strip_prefix("flags:"));
    u32::from_str_radix(flags.unwrap().trim(), 8).unwrap() & 0o2_000_000 != 0
}

/// Descriptors this process has open right now.
pub fn open_fds() -> usize {
    std::fs::read_dir("/proc/self/fd").unwrap().count()
}
