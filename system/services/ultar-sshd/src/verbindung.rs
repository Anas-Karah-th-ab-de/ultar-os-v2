//! One SSH connection in a process of its own (V-15 of `docs/archiv/security/VULNERABILITY-REGISTER.md`).
//!
//! Everything the peer sends – key exchange, sign-in, channels, SFTP, forwards – is read here, by
//! `ultar-sshd verbindung`, which the listening server starts for each connection as the session user
//! ([`crate::sitzung::befehl`]: 851, no kernel right, `no_new_privs`). A fault in the protocol code,
//! before or after the sign-in, therefore gives no more than a session has. The server's own rights
//! stay in the listener, which only accepts; what a connection needs of it, it asks over the control
//! socket ([`crate::dienst`]). Standard input is that socket, standard output the connection.
//! What stays: the process holds the host key (russh signs with it), so whoever takes it over can
//! afterwards pretend to be this device.

use crate::dienst::Dienst;
use crate::{annahme, fernbild, heim, log, mit_rohren, sitzung, starten, text_senden, Lauf, Pty};
use russh::keys::ssh_key::HashAlg;
use russh::keys::PrivateKey;
use russh::server::{Auth, Msg, PublicKeyOffer, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId};
use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex};

/// How long the process waits for its channels to end what they started once the connection is gone.
const AUFRAEUMEN: Duration = Duration::from_secs(10);

/// `ultar-sshd verbindung <address>`: serves the one connection, then ends.
pub fn laufen(adr: &str) -> anyhow::Result<()> {
    let steuer: OwnedFd = std::io::stdin().as_fd().try_clone_to_owned()?;
    let leitung: OwnedFd = std::io::stdout().as_fd().try_clone_to_owned()?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    rt.block_on(async {
        let (dienst, schluessel) = Dienst::verbinden(steuer).await?;
        let tcp = std::net::TcpStream::from(leitung);
        tcp.set_nonblocking(true)?;
        let tcp = tokio::net::TcpStream::from_std(tcp)?;
        let key = PrivateKey::from_openssh(&schluessel)?;
        let id = russh::SshId::Standard("SSH-2.0-UltarOS_Entwickler".into());
        let cfg = Arc::new(annahme::config(key, id));
        if cfg.nodelay {
            let _ = tcp.set_nodelay(true);
        }
        let zeit = annahme::Zeit::default();
        let (laeuft, mut fertig) = mpsc::channel(1);
        let h = Verbindung::neu(adr.to_string(), zeit.clone(), dienst, laeuft);
        let leitung = annahme::Leitung::neu(tcp, zeit.clone());
        if let Ok(s) = russh::server::run_stream(cfg, leitung, h).await {
            let _ = s.await;
        }
        if let Some(grund) = zeit.abgelaufen() {
            log(&format!("{adr}: {grund}, getrennt"));
        }
        // the channels end their programs with all these started; ending first would leave those behind
        let _ = tokio::time::timeout(AUFRAEUMEN, fertig.recv()).await;
        anyhow::Ok(())
    })
}

/// Eine Verbindung
struct Verbindung {
    adr: String,
    zeit: annahme::Zeit,
    kanaele: Arc<Mutex<HashMap<ChannelId, Channel<Msg>>>>,
    pty: HashMap<ChannelId, Pty>,
    env: HashMap<String, String>,
    dienst: Dienst,
    /// Held by every task that serves a channel: the process waits for them ([`laufen`])
    laeuft: mpsc::Sender<()>,
}

impl Verbindung {
    fn neu(adr: String, zeit: annahme::Zeit, dienst: Dienst, laeuft: mpsc::Sender<()>) -> Self {
        Verbindung {
            adr,
            zeit,
            kanaele: Arc::default(),
            pty: HashMap::new(),
            env: HashMap::new(),
            dienst,
            laeuft,
        }
    }

    /// Serves a channel until its program and all it started has ended.
    fn bedienen(&self, ch: Channel<Msg>, l: Lauf) {
        let (zeit, laeuft) = (self.zeit.clone(), self.laeuft.clone());
        let (dienst, pid) = (self.dienst.clone(), l.pid);
        tokio::spawn(async move {
            crate::bedienen(ch, l, zeit).await;
            // what the program left in the background ends with the channel: a later session could
            // not end it
            dienst.baum_beenden(pid).await;
            drop(laeuft);
        });
    }

    async fn nimm(&self, id: ChannelId) -> Option<Channel<Msg>> {
        self.kanaele.lock().await.remove(&id)
    }
}

impl russh::server::Handler for Verbindung {
    type Error = anyhow::Error;

    async fn auth_publickey_offered(
        &mut self,
        _u: &str,
        o: PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(if self.dienst.schluessel(o.public_key, None).await {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        k: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if self.dienst.schluessel(k.public_key, Some(user)).await {
            self.zeit.anmelden();
            log(&format!(
                "angemeldet: {user} von {} ({})",
                self.adr,
                k.public_key.fingerprint(HashAlg::Sha256)
            ));
            Ok(Auth::Accept)
        } else {
            log(&format!(
                "abgelehnt: {user} von {} ({})",
                self.adr,
                k.public_key.fingerprint(HashAlg::Sha256)
            ));
            Ok(Auth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        ch: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.kanaele.lock().await.insert(ch.id(), ch);
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        id: ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _pw: u32,
        _ph: u32,
        _m: &[(russh::Pty, u32)],
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.pty.insert(
            id,
            Pty {
                term: term.into(),
                cols: cols as u16,
                rows: rows as u16,
            },
        );
        s.channel_success(id)?;
        Ok(())
    }

    async fn env_request(
        &mut self,
        id: ChannelId,
        k: &str,
        v: &str,
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.env.insert(k.into(), v.into());
        s.channel_success(id)?;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        data: &[u8],
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd = String::from_utf8_lossy(data).into_owned();
        log(&format!(
            "befehl ({}): {}",
            self.adr,
            cmd.chars().take(200).collect::<String>()
        ));
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        if let Some((t, code)) = self.dienst.befehl(&cmd).await {
            tokio::spawn(async move {
                let _ = ch.data_bytes(t.into_bytes()).await;
                let _ = ch.exit_status(code).await;
                let _ = ch.eof().await;
                let _ = ch.close().await;
            });
            return Ok(());
        }
        let pty = self.pty.get(&id).cloned();
        match starten(Some(&cmd), pty.as_ref(), &self.env) {
            Ok(l) => {
                self.bedienen(ch, l);
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn shell_request(&mut self, id: ChannelId, s: &mut Session) -> Result<(), Self::Error> {
        log(&format!("shell ({})", self.adr));
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        let pty = self.pty.get(&id).cloned();
        let gruss = format!(
            "{} – Entwickler-Zugang ({}). „ultar-hilfe“ zeigt die eingebauten Befehle.\r\n",
            ultar_brand::PRODUCT,
            if pty.is_some() {
                "Terminal"
            } else {
                "ohne Terminal"
            }
        );
        let _ = ch.data_bytes(gruss.into_bytes()).await;
        match starten(None, pty.as_ref(), &self.env) {
            Ok(l) => {
                self.bedienen(ch, l);
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        if name != "sftp" {
            return Ok(s.channel_failure(id)?);
        }
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        log(&format!("sftp ({})", self.adr));
        // ein eigener Prozess der Sitzung (ohne Rechte), nie der Dienst selbst
        let exe = std::env::current_exe()?;
        let heim = heim();
        let mut c = sitzung::befehl(&exe.to_string_lossy(), &heim);
        c.arg("sftp-server").arg(&heim);
        match mit_rohren(c) {
            Ok(l) => {
                self.bedienen(ch, l);
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        ch: Channel<Msg>,
        host: &str,
        port: u32,
        _oa: &str,
        _op: u32,
        reply: russh::server::ChannelOpenHandle,
        _s: &mut Session,
    ) -> Result<(), Self::Error> {
        // Fernbild: die Seite antwortet im Tunnel selbst (kein offener Port auf dem Gerät)
        if matches!(host, "127.0.0.1" | "localhost" | "::1") && port == fernbild::PORT {
            reply.accept().await;
            log(&format!("fernbild ({})", self.adr));
            let st = annahme::Bewegt::neu(ch.into_stream(), self.zeit.clone());
            tokio::spawn(fernbild::bedienen(st, self.dienst.clone()));
            return Ok(());
        }
        // nur Dienste auf dem Gerät selbst (Sprachmodell, Web-Verwaltung …) – kein Sprungbrett ins Netz
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") || port == 0 || port > 65535 {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        let ziel = format!("127.0.0.1:{port}");
        match tokio::net::TcpStream::connect(&ziel).await {
            Ok(mut tcp) => {
                reply.accept().await;
                log(&format!("weiterleitung ({}) → {ziel}", self.adr));
                let zeit = self.zeit.clone();
                tokio::spawn(async move {
                    let mut st = annahme::Bewegt::neu(ch.into_stream(), zeit);
                    let _ = tokio::io::copy_bidirectional(&mut st, &mut tcp).await;
                });
            }
            Err(_) => reply.reject(russh::ChannelOpenFailure::ConnectFailed).await,
        }
        Ok(())
    }

    async fn channel_eof(&mut self, id: ChannelId, s: &mut Session) -> Result<(), Self::Error> {
        // Kanäle ohne laufenden Prozess (noch in der Tabelle) schließen
        if self.kanaele.lock().await.remove(&id).is_some() {
            s.close(id)?;
        }
        Ok(())
    }
}
