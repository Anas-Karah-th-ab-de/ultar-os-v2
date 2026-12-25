//! The workshop's door on a real bus (`codewerk.act`, `src/agent.rs`): the helper gets answers,
//! an unknown tool or too long an argument is refused, and nobody else may call.

use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::codewerk::{Act, ERROR_TOOL, MAX_ARG};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_codewerk::agent;
use ultar_codewerk::place::Place;

const POLICY: &str = r#"
[[rule]]
identity = "app.km-code-craft.codewerk"
register = ["codewerk"]

[[rule]]
identity = "system.agentd"
call     = ["codewerk.act"]

[[rule]]
identity = "app.other"
"#;

const WAIT: Duration = Duration::from_secs(20);

fn act(tool: &str, args: &[(&str, &str)]) -> Act {
    Act {
        tool: tool.to_owned(),
        args: args
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

/// The workshop's program on the bus in `dir`, as the app `codewerk` is in its cell; its
/// registration lasts as long as the client returned.
fn serve_workshop(dir: &std::path::Path, connect: &dyn Fn(&str) -> Client) -> Client {
    let app = connect("app.km-code-craft.codewerk");
    let endpoint = app.register("codewerk").unwrap();
    let place = Place {
        areas: dir.join("areas"),
        data: dir.join("data"),
        rust: dir.join("rust"),
        cell: env!("CARGO_BIN_EXE_ultar-codewerk-zelle").into(),
    };
    std::fs::create_dir_all(dir.join("areas/documents")).unwrap();
    std::thread::spawn(move || {
        while let Ok(request) = endpoint.recv_timeout(Duration::from_secs(60)) {
            agent::serve(&place, request);
        }
    });
    app
}

const PROJECT: &str = "files://documents/Apps/notizen";

#[test]
fn only_the_helper_uses_the_workshop_and_only_its_tools() {
    let dir = tempfile::tempdir().unwrap();
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let mut builder = Broker::builder(Policy::from_toml_str(POLICY).unwrap());
    for name in ["app.km-code-craft.codewerk", "system.agentd", "app.other"] {
        builder = builder.listen(&dir.path().join(format!("{name}.sock")), fixed(name));
    }
    let _broker = builder.start().unwrap();
    let connect = |name: &str| {
        let socket = dir.path().join(format!("{name}.sock"));
        Client::connect(&socket, ClientOptions::named("bench")).unwrap()
    };
    let _workshop = serve_workshop(dir.path(), &connect);
    let helper = connect("system.agentd");
    let ask = |tool: &str, args: &[(&str, &str)]| helper.call(&act(tool, args), WAIT).unwrap();
    let made = ask("code_start", &[("name", "Notizen")]);
    assert!(made.ok && made.text.contains(PROJECT), "{}", made.text);
    let files = ask("code_files", &[("project", PROJECT)]);
    let listed = files.text.contains("src/lib.rs") && files.text.contains("src/main.rs");
    assert!(listed, "{}", files.text);
    // without the toolchain a build says so instead of failing somewhere
    let built = ask("code_build", &[("project", PROJECT)]);
    assert!(
        !built.ok && built.text.contains("toolchain"),
        "{}",
        built.text
    );
    let outside = ask(
        "code_read",
        &[
            ("project", "files://documents/../etc"),
            ("file", "src/lib.rs"),
        ],
    );
    assert!(!outside.ok);
    let refused =
        |e: Result<_, BusError>| matches!(e, Err(BusError::Remote(ErrorCode::Service(ERROR_TOOL))));
    assert!(refused(helper.call(&act("rm", &[]), WAIT)));
    let long = "x".repeat(MAX_ARG + 1);
    assert!(refused(
        helper.call(&act("code_write", &[("text", long.as_str())]), WAIT)
    ));
    let other = connect("app.other");
    assert!(other.call(&act("code_files", &[]), WAIT).is_err());
}
