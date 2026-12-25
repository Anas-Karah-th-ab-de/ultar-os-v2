//! `ultar-apptestd` – the test mode for one's own applications (see the library documentation).
//!
//! ```text
//! ultar-apptestd --bus PATH --state DIR --cell PROGRAM [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_apptestd::AppTest;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-apptestd", &["state", "cell"], None, |args, _| {
        let state = args.required_path("state").map_err(|_| Msg::BadArguments)?;
        let cell = args.required_path("cell").map_err(|_| Msg::BadArguments)?;
        Ok(AppTest::new(state, cell))
    })
}
