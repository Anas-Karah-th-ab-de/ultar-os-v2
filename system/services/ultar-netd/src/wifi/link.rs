//! The link to an access point after the join: rekeying (group and pairwise), DHCP,
//! signal, and its end.

use super::core::WifiCore;
use super::join::Join;
use std::net::Ipv4Addr;
use ultar_bus::messages::net::{JoinOutcome, WifiLink, WifiPhase};
use ultar_hal_netlink::nl80211::Bss;
use ultar_hal_netlink::NetError;
use ultar_netproto::dhcp::{Action, Client, Lease};
use ultar_netproto::wpa::{KeyMgmt, Pmk, Step, Supplicant};

/// How often the signal is read while connected.
pub const SIGNAL_MS: u64 = 10_000;
/// Signal checks in a row without a station after which the link counts as lost.
pub const GONE_CHECKS: u8 = 2;
/// errno: no such station.
const ENOENT: i32 = 2;
/// errno: not connected.
const ENOTCONN: i32 = 107;
/// How often the kernel's lease is read back while the address is still missing (Ultar: the
/// kernel runs DHCP itself and sends no event when it has an address).
pub const KERNEL_LEASE_MS: u64 = 250;

/// The link to an access point.
pub(super) struct Link {
    pub ssid: Vec<u8>,
    pub bssid: [u8; 6],
    pub air: super::core::Joined,
    pub sup: Option<Box<Supplicant>>,
    /// The sign-in it was made with: the server may ask again.
    pub sign_in: Option<Box<ultar_bus::messages::net::SignIn>>,
    pub dhcp: Client,
    pub lease: Option<Lease>,
    pub signal: Option<u8>,
    /// The same as the driver says it (dBm).
    pub dbm: Option<i8>,
    pub signal_at: u64,
    /// When the kernel's lease was read back last ([`IpLayer::kernel_dhcp`]).
    ///
    /// [`IpLayer::kernel_dhcp`]: super::driver::IpLayer::kernel_dhcp
    pub lease_at: u64,
    /// Signal checks in a row that found no station: the link is gone without a `Disconnected`.
    pub gone_checks: u8,
}

impl Link {
    pub fn phase(&self) -> WifiPhase {
        if self.lease.is_some() {
            WifiPhase::Connected
        } else {
            WifiPhase::ObtainingAddress
        }
    }

    /// When the link needs the next tick. With `kernel_dhcp` the own DHCP client is never
    /// polled, so its deadline (the join time) must not count: it stayed in the past and the
    /// worker woke without pause for as long as the link lasted (HW-8d7b36cb ZB3: 91 % of a
    /// core, nearly all of it in the kernel).
    pub fn deadline(&self, kernel_dhcp: bool) -> u64 {
        let signal = self.signal_at + SIGNAL_MS;
        if !kernel_dhcp {
            return self.dhcp.next_deadline().min(signal);
        }
        if self.lease.is_none() {
            (self.lease_at + KERNEL_LEASE_MS).min(signal)
        } else {
            signal
        }
    }

    pub fn describe(&self, s: &mut WifiLink) {
        s.ssid = Some(String::from_utf8_lossy(&self.ssid).into_owned());
        s.signal_percent = self.signal;
        if let Some(l) = &self.lease {
            s.address = Some(format!("{}/{}", l.address, l.prefix));
            s.router = l.router.map(|r| r.to_string());
            s.dns = l.dns.iter().map(|d| d.to_string()).collect();
        }
    }
}

impl WifiCore {
    pub(super) fn rekey(&mut self, from: [u8; 6], frame: &[u8]) {
        let (Some(d), Some(i), Some(l)) = (
            self.driver.as_mut(),
            self.iface.as_ref(),
            self.link.as_mut(),
        ) else {
            return;
        };
        let Some(sup) = l.sup.as_mut().filter(|_| l.bssid == from) else {
            return;
        };
        // (without random numbers no renewal of the pairwise key begins; the rest goes on)
        let mut snonce = [0u8; 32];
        let step = if (self.random)(&mut snonce) {
            sup.receive_linked(frame, snonce)
        } else {
            sup.receive(frame)
        };
        match step {
            // message 4 goes out under the old key, then the new one takes over
            Ok(Step::Renewed {
                reply,
                tk,
                group,
                igtk,
            }) => {
                if d.send_eapol(i.index, from, &reply, true).is_ok() {
                    let _ = d.install_key(i.index, Some(from), 0, &tk, &[0; 8]);
                    for k in group.into_iter().chain(igtk) {
                        let _ = d.install_key(i.index, None, k.index, &k.key, &k.rsc);
                    }
                }
            }
            Ok(Step::Rekey { reply, group, igtk }) => {
                if d.send_eapol(i.index, from, &reply, true).is_ok() {
                    let _ = d.install_key(i.index, None, group.index, &group.key, &group.rsc);
                    if let Some(k) = igtk {
                        let _ = d.install_key(i.index, None, k.index, &k.key, &k.rsc);
                    }
                }
            }
            Ok(Step::Send(reply)) => {
                let _ = d.send_eapol(i.index, from, &reply, true);
            }
            _ => {}
        }
    }

    /// Keeps what a joined network needs to be joined again (when it is to be remembered or
    /// already is): its key, with SAE also the password, and for a hidden one the choice to probe
    /// for it by name.
    fn remember_joined(&mut self, j: &Join, pmk: Option<Pmk>) {
        if j.remember || self.saved.get(&j.ssid).is_some() {
            // with SAE the session's PMK is not a key to keep: the WPA2 key of the same
            // password is (for an access point that offers both), and the password itself
            let (key, password) = match j.mgmt {
                // (the key of a sign-in is worth nothing next time)
                KeyMgmt::Eap | KeyMgmt::EapSha256 => (None, None),
                KeyMgmt::Psk => (pmk, None),
                KeyMgmt::Sae => (
                    j.secret
                        .as_ref()
                        .and_then(|s| Pmk::from_passphrase(s, &j.ssid).ok())
                        .or_else(|| self.saved.get(&j.ssid).and_then(|e| e.pmk.clone())),
                    j.secret.clone(),
                ),
            };
            let _ = self.saved.remember(&j.ssid, key);
            if let Some(s) = self.sign_in_for(j).cloned() {
                let _ = self.saved.remember_sign_in(&j.ssid, &s);
            }
            if let Some(p) = password {
                let _ = self.saved.remember_password(&j.ssid, &p);
            }
            if j.hidden.is_some() {
                // probed for by name when it is looked for again
                let choice = self.saved.choice(&j.ssid);
                let _ = (self.saved).set_choice(
                    &j.ssid,
                    super::saved::Choice {
                        hidden: true,
                        ..choice
                    },
                );
            }
        }
    }

    pub(super) fn link_up(
        &mut self,
        j: Join,
        bss: Bss,
        sup: Option<Box<Supplicant>>,
        pmk: Option<Pmk>,
        now: u64,
    ) {
        let Some(iface) = self.iface.clone() else {
            return;
        };
        self.remember_joined(&j, pmk);
        let signed_in = j.mgmt.enterprise();
        let sign_in = self.sign_in_for(&j).filter(|_| signed_in).cloned();
        let _ = self.ip.open(&iface.name);
        let mut xid = [0u8; 4];
        // A transaction id needs no secrecy: a failed source keeps zeros.
        let _ = (self.random)(&mut xid);
        self.link = Some(Link {
            ssid: j.ssid.clone(),
            bssid: bss.bssid,
            air: super::core::Joined {
                bssid: bss.bssid,
                freq_mhz: bss.freq_mhz,
                security: ultar_netproto::ie::security(&bss.ies, bss.capability & 0x10 != 0),
            },
            sup,
            sign_in: sign_in.map(Box::new),
            dhcp: Client::new(iface.mac, u32::from_ne_bytes(xid), now),
            lease: self.roam.lease.take(),
            signal: Some(WifiCore::percent(bss.signal_mbm)),
            dbm: i8::try_from(bss.signal_mbm / 100).ok(),
            signal_at: now,
            lease_at: now,
            gone_checks: 0,
        });
        self.reset_backoff();
        j.finish(JoinOutcome::Connected);
        self.dhcp(now);
    }

    pub(super) fn drop_link(&mut self) {
        if let Some(l) = self.link.take() {
            self.roam.lease = l.lease.filter(|_| self.roam.moving());
            self.end_sign_in();
            self.hang_up();
            // (another access point of the same network: the address is the same there)
            if let Some(i) = self.iface.as_ref().filter(|_| !self.roam.moving()) {
                let _ = self.ip.deconfigure(&i.name);
            }
            self.ip.close();
        }
    }

    /// DHCP and the signal of the link.
    pub(super) fn dhcp(&mut self, now: u64) {
        let (Some(link), Some(iface)) = (self.link.as_mut(), self.iface.as_ref()) else {
            return;
        };
        if self.ip.kernel_dhcp() {
            link.lease = self.ip.kernel_lease(&iface.name);
            link.lease_at = now;
            self.update_signal(now);
            return;
        }
        let mut actions = Vec::new();
        let mut buf = [0u8; 1500];
        for _ in 0..16 {
            match self.ip.recv(&mut buf) {
                Ok(Some(n)) => actions.extend(link.dhcp.receive(&buf[..n], now)),
                _ => break,
            }
        }
        actions.extend(link.dhcp.poll(now));
        for a in actions {
            match a {
                Action::Broadcast(b) => {
                    let _ = self.ip.send(Ipv4Addr::BROADCAST, &b);
                }
                Action::Unicast(to, b) => {
                    let _ = self.ip.send(to, &b);
                }
                Action::Configure(lease) => {
                    if self.ip.configure(&iface.name, &lease).is_ok() {
                        link.lease = Some(lease);
                    }
                }
                Action::Deconfigure => {
                    let _ = self.ip.deconfigure(&iface.name);
                    link.lease = None;
                }
            }
        }
        self.update_signal(now);
    }

    /// The signal of the access point, at most every `SIGNAL_MS`.
    fn update_signal(&mut self, now: u64) {
        let (Some(link), Some(iface)) = (self.link.as_mut(), self.iface.as_ref()) else {
            return;
        };
        if now >= link.signal_at + SIGNAL_MS {
            link.signal_at = now;
            if let Some(d) = self.driver.as_mut() {
                match d.signal(iface.index, link.bssid) {
                    Ok(Some(dbm)) => {
                        link.gone_checks = 0;
                        link.signal = Some(WifiCore::percent(i32::from(dbm) * 100));
                        link.dbm = Some(dbm);
                    }
                    Err(NetError::Kernel(ENOTCONN | ENOENT) | NetError::NoDevice) => {
                        link.gone_checks = link.gone_checks.saturating_add(1);
                    }
                    _ => {}
                }
            }
            // the kernel has no station any more (a driver that started again, a lost event):
            // the link is gone even though no `Disconnected` came (G1, 18.12.2026)
            if link.gone_checks >= GONE_CHECKS {
                self.drop_link();
                self.reconnect_soon(now);
            }
        }
    }
}
