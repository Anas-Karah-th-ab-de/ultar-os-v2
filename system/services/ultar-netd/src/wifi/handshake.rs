//! The 4-way handshake of a join: from the key the network and this device share to the keys in the
//! card, then the port opens.

use super::core::WifiCore;
use super::driver::WifiDriver;
use super::join::{own_rsn, Join, Stage, HANDSHAKE_MS};
use ultar_bus::messages::net::JoinOutcome;
use ultar_hal_netlink::nl80211::Bss;
use ultar_netproto::ie;
use ultar_netproto::wpa::{GroupKey, Pmk, Step, Supplicant};

/// After message 4: the keys into the card (pairwise CCMP; group CCMP, or the TKIP group key
/// of a WPA/WPA2 mixed network; integrity group), then the port opens.
fn open_port(
    d: &mut dyn WifiDriver,
    index: u32,
    to: [u8; 6],
    tk: &[u8],
    group: &GroupKey,
    igtk: Option<&GroupKey>,
) -> bool {
    d.install_key(index, Some(to), 0, tk, &[0; 8]).is_ok()
        && d.install_key(index, None, group.index, &group.key, &group.rsc)
            .is_ok()
        && igtk.is_none_or(|k| d.install_key(index, None, k.index, &k.key, &k.rsc).is_ok())
        && d.authorize(index, to).is_ok()
}

impl WifiCore {
    pub(super) fn start_handshake(&mut self, mut j: Join, bss: Bss, pmk: Pmk, now: u64) {
        let Some(mac) = self.iface.as_ref().map(|i| i.mac) else {
            return;
        };
        let mut snonce = [0u8; 32];
        if !(self.random)(&mut snonce) {
            return self.end_join(j, JoinOutcome::Failed);
        }
        let ap_rsn = ie::find_raw(&bss.ies, ie::RSN).unwrap_or_default();
        let sup = Supplicant::new(
            pmk.clone(),
            bss.bssid,
            mac,
            ap_rsn,
            own_rsn(&bss, j.mgmt),
            snonce,
        )
        .with_key_mgmt(j.mgmt);
        j.stage = Stage::Handshake {
            bss,
            pmk,
            sup: Box::new(sup),
            msg1: false,
        };
        j.deadline = now + HANDSHAKE_MS;
        self.join = Some(j);
    }

    /// An EAPOL frame of the access point.
    pub(super) fn eapol(&mut self, from: [u8; 6], frame: &[u8], now: u64) {
        let secured = self.join.as_ref().is_some_and(|j| j.mgmt.enterprise());
        if let Some(Stage::Associating { bss, pmk }) = self.stage_of_join() {
            if bss.bssid == from && (pmk.is_some() || secured) {
                // The frame came before the association event.
                self.associated(0, now);
            }
        }
        if self.sign_in_frame(from, frame, now) {
            return;
        }
        if let Some(Stage::Handshake { bss, .. }) = self.stage_of_join() {
            if bss.bssid == from {
                return self.handshake(frame, now);
            }
        }
        self.rekey(from, frame);
    }

    fn handshake(&mut self, frame: &[u8], now: u64) {
        let Some(mut j) = self.join.take() else {
            return;
        };
        let Stage::Handshake {
            bss,
            pmk,
            mut sup,
            msg1,
        } = j.stage
        else {
            self.join = Some(j);
            return;
        };
        let step = sup.receive(frame);
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return;
        };
        let to = bss.bssid;
        match step {
            Ok(Step::Send(reply)) => {
                let _ = d.send_eapol(i.index, to, &reply, false);
                j.stage = Stage::Handshake {
                    bss,
                    pmk,
                    sup,
                    msg1: true,
                };
                self.join = Some(j);
            }
            Ok(done @ Step::Complete { .. }) => {
                j.stage = Stage::WaitScan;
                self.handshake_done(j, bss, sup, pmk, done, now);
            }
            step @ (Ok(Step::Rekey { .. } | Step::Renewed { .. }) | Err(_)) => {
                if let Err(e) = step {
                    // The check a dropped frame failed (never key material): a handshake
                    // that then ends is explained in the service's log.
                    eprintln!(
                        "netd: wifi handshake: frame of {} bytes dropped: {e}",
                        frame.len()
                    );
                }
                j.stage = Stage::Handshake {
                    bss,
                    pmk,
                    sup,
                    msg1,
                };
                self.join = Some(j);
            }
        }
    }

    /// The handshake's last message (`done`, a [`Step::Complete`]): send the reply, open the
    /// port with the keys and bring the link up; if that fails, disconnect and give up. `j` is
    /// already past the handshake (`Stage::WaitScan`).
    fn handshake_done(
        &mut self,
        j: Join,
        bss: Bss,
        sup: Box<Supplicant>,
        pmk: Pmk,
        done: Step,
        now: u64,
    ) {
        let Step::Complete {
            reply,
            tk,
            group,
            igtk,
        } = done
        else {
            return;
        };
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return;
        };
        let to = bss.bssid;
        let ok = d.send_eapol(i.index, to, &reply, false).is_ok()
            && open_port(d.as_mut(), i.index, to, &tk, &group, igtk.as_ref());
        if ok {
            self.link_up(j, bss, Some(sup), Some(pmk), now);
        } else {
            let _ = d.disconnect(i.index);
            j.finish(JoinOutcome::Failed);
        }
    }
}
