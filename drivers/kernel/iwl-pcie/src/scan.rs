//! Intel-WLAN: die Netzsuche.

use crate::dev::Wlan;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::cmd::{self, ScanChannel};
use ultar_iwl::frame::Bss;

/// Die Netzsuche: was sie fand, ob sie läuft, ihre Nummer.
#[derive(Default)]
pub struct Scan {
    pub list: Vec<Bss>,
    pub running: bool,
    uid: u32,
}

impl Wlan {
    /// Eine Suche über alle Kanäle starten (DFS-Kanäle nur hörend; mit den Regeln des Landes über
    /// die, die es erlaubt, und nur hörend, wo es das verlangt).
    pub fn scan_start(&mut self) -> Result<(), String> {
        if self.seen.running {
            return Ok(());
        }
        if self.hosting.on() {
            return Err(String::from("busy as an access point"));
        }
        let everywhere = || ultar_iwl::SCAN_CHANNELS.iter().map(|&c| (c, !ultar_iwl::dfs(c))).collect();
        let search = self.rules().map_or_else(everywhere, |r| r.search());
        let chans: Vec<ScanChannel> = search.into_iter().map(|(channel, active)| ScanChannel { channel, active }).collect();
        self.seen.uid = self.seen.uid.wrapping_add(1) % 4;
        let req = cmd::scan_request(self.seen.uid, self.mac, &chans, self.ap.is_some());
        self.seen.list.clear();
        self.seen.running = true;
        if let Err(e) = self.send(cmd::SCAN_REQ, &req) {
            self.seen.running = false;
            return Err(e);
        }
        self.note("scan started");
        Ok(())
    }
}
