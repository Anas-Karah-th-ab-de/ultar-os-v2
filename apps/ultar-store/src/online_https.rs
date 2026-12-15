//! The real HTTPS client of the online source (feature `online`).
//!
//! Pure Rust: `ureq` with rustls and the Graviola crypto provider (the same stack as the system
//! updater), certificates always validated against the Mozilla roots compiled in, HTTPS only,
//! no redirects, no proxy taken from the environment, fixed timeouts.

use crate::online::{Fetch, FetchError};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Connect/response/read timeout of every request.
const TIMEOUT: Duration = Duration::from_secs(20);

/// True when this CPU can run the TLS provider (Graviola) – the same check as the updater's
/// `tls_available`; on other CPUs the store stays offline instead of stopping.
pub fn tls_available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("aes")
            && std::arch::is_x86_feature_detected!("pclmulqdq")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("adx")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("neon")
            && std::arch::is_aarch64_feature_detected!("aes")
            && std::arch::is_aarch64_feature_detected!("pmull")
            && std::arch::is_aarch64_feature_detected!("sha2")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// HTTPS `GET` with ureq.
pub struct UreqFetch {
    agent: ureq::Agent,
}

impl UreqFetch {
    /// The client; `None` on a CPU without the TLS provider's features.
    pub fn new() -> Option<UreqFetch> {
        if !tls_available() {
            return None;
        }
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls_graviola::default_provider()))
            .root_certs(RootCerts::WebPki)
            .disable_verification(false)
            .build();
        let agent_name = ultar_brand::release::user_agent("ultar-store", env!("CARGO_PKG_VERSION"))
            .map(|l| l.as_str().to_string())
            .unwrap_or_else(|_| "ultar-store".to_string());
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(agent_name)
            .max_redirects(0)
            .http_status_as_error(false)
            .https_only(true)
            .proxy(None)
            .timeout_resolve(Some(TIMEOUT))
            .timeout_connect(Some(TIMEOUT))
            .timeout_send_request(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_per_read(Some(TIMEOUT))
            .build();
        Some(UreqFetch {
            agent: ureq::Agent::new_with_config(config),
        })
    }
}

impl Fetch for UreqFetch {
    fn get(&self, url: &str, max: u64, sink: &mut dyn Write) -> Result<u64, FetchError> {
        self.get_from(url, 0, max, sink)
    }

    /// With `from > 0` a range request (`Range: bytes=<from>-`); only `206 Partial Content`
    /// counts then – a server that sends the whole file again answers `200`, which is
    /// reported as that status so the caller starts over.
    fn get_from(
        &self,
        url: &str,
        from: u64,
        max: u64,
        sink: &mut dyn Write,
    ) -> Result<u64, FetchError> {
        let mut request = self.agent.get(url);
        if from > 0 {
            request = request.header("Range", format!("bytes={from}-"));
        }
        let response = request.call().map_err(|_| FetchError::Unreachable)?;
        let status = response.status().as_u16();
        if status != if from > 0 { 206 } else { 200 } {
            return Err(FetchError::Status(status));
        }
        let mut reader = response.into_body().into_reader().take(max + 1);
        // a sink that stops (the person cancelled, the disk is full) is not the network
        let n = copy(&mut reader, sink)?;
        if n > max {
            return Err(FetchError::TooLarge);
        }
        Ok(n)
    }
}

/// Copies the body into the sink, telling a broken connection from a sink that stopped.
fn copy(reader: &mut dyn Read, sink: &mut dyn Write) -> Result<u64, FetchError> {
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => return Ok(done),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(FetchError::Unreachable),
        };
        sink.write_all(&buf[..n]).map_err(|_| FetchError::Io)?;
        done += n as u64;
    }
}

/// The device check of the online source (`ultar-store --online-check`): whether this CPU runs the
/// TLS provider, and what a `GET` of the catalogue answers – with the client's own error, which
/// the store itself keeps to `Unreachable`. One line each, for the device check list.
pub fn check(url: &str) -> String {
    let mut out = format!("tls_available {}\n", tls_available());
    let Some(fetch) = UreqFetch::new() else {
        out.push_str("client: none (TLS provider not usable on this CPU)\n");
        return out;
    };
    let target = format!("{}/{}", url.trim_end_matches('/'), crate::source::CATALOG_FILE);
    match fetch.agent.get(&target).call() {
        Ok(r) => {
            let status = r.status().as_u16();
            let n = r
                .into_body()
                .into_reader()
                .take(crate::source::MAX_CATALOG_BYTES as u64 + 1)
                .bytes()
                .count();
            out.push_str(&format!("{target}: status {status}, {n} bytes\n"));
        }
        Err(e) => out.push_str(&format!("{target}: error {e}\n")),
    }
    out
}
