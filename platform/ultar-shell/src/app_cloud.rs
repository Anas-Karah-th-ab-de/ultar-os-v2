//! Einstellungen → Konto (Nummer), VPN und Store/Updates. Backend: crate `ultar-cloud` (+ ultar-vpn).
//!
//! Netzaufrufe laufen beim Tippen auf Knöpfe (kurze Anfragen). Für lange Aktionen (Store-Download,
//! OTA) wäre ein Hintergrund-Thread besser — als nächster Schliff am Gerät vermerkt.
use super::{App, Screen};
use crate::gfx::{rgb, Rect};
use crate::ui::{Al, Btn, Ui};

#[derive(Default)]
pub struct CloudState {
    pub apps: Vec<ultar_cloud::AppMeta>,
    pub apps_loaded: bool,
}

impl App {
    // ---------- Konto + eindeutige Nummer ----------
    pub(super) fn s_account(&mut self, ui: &mut Ui, area: Rect, sc: &mut f32) {
        let area = self.header(ui, area, self.t("Account"));
        ui.scroll_begin(area, sc);
        let mut y = area.y - *sc;
        let m = ui.dp(22.0);

        let signed_in = ultar_cloud::token().is_some();
        if let Some(num) = ultar_cloud::my_number() {
            ui.section(&mut y, self.t("Your Ultar number"));
            ui.label(
                Rect::new(m, y, ui.w - 2.0 * m, ui.dp(34.0)),
                &num,
                24.0,
                ui.th.text,
                true,
                Al::Start,
            );
            y += ui.dp(42.0);
            self.caption(
                ui,
                &mut y,
                self.t("Others with Ultar OS can call you on this number."),
            );
        }

        if signed_in {
            ui.section(&mut y, self.t("Signed in"));
            if ultar_cloud::my_number().is_none() {
                if ui.button(
                    Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
                    self.t("Get my number"),
                    Btn::Primary,
                ) {
                    match ultar_cloud::register_number() {
                        Ok(n) => self.toast(format!("{}: {n}", self.t("Number"))),
                        Err(e) => self.toast(e.to_string()),
                    }
                }
                y += ui.dp(56.0);
            }
        } else {
            ui.section(&mut y, self.t("Sign in or create account"));
            self.caption(ui, &mut y, self.t("One account for calls, store and VPN."));
            ui.field(
                Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
                "acc_user",
                &self.f("acc_user"),
                self.t("Username"),
            );
            y += ui.dp(56.0);
            ui.field(
                Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
                "acc_pw",
                &self.f("acc_pw"),
                self.t("Password"),
            );
            y += ui.dp(58.0);
            let bw = (ui.w - 2.0 * m - ui.dp(12.0)) / 2.0;
            if ui.button(
                Rect::new(m, y, bw, ui.dp(48.0)),
                self.t("Sign in"),
                Btn::Primary,
            ) {
                self.cloud_login(false);
            }
            if ui.button(
                Rect::new(m + bw + ui.dp(12.0), y, bw, ui.dp(48.0)),
                self.t("Create account"),
                Btn::Plain,
            ) {
                self.cloud_login(true);
            }
            y += ui.dp(56.0);
        }
        self.caption(
            ui,
            &mut y,
            &format!("{}: {}", self.t("Server"), ultar_cloud::base_url()),
        );
        ui.scroll_end(area, (y + *sc) - area.y + ui.dp(20.0), sc);
    }

    fn cloud_login(&mut self, create: bool) {
        let (u, p) = (self.f("acc_user"), self.f("acc_pw"));
        if u.len() < 3 || p.len() < 8 {
            self.toast(self.t("Username >=3, password >=8").into());
            return;
        }
        let r = if create {
            ultar_cloud::register(&u, &p)
        } else {
            ultar_cloud::login(&u, &p)
        };
        match r {
            Ok(_) => {
                // direkt Nummer holen
                let _ = ultar_cloud::register_number();
                self.toast(self.t("Signed in").into());
                self.fields.insert("acc_pw", String::new());
                self.focus = None;
            }
            Err(e) => self.toast(e.to_string()),
        }
    }

    // ---------- VPN ----------
    pub(super) fn s_vpn(&mut self, ui: &mut Ui, area: Rect, sc: &mut f32) {
        let area = self.header(ui, area, self.t("VPN (all traffic via your server)"));
        ui.scroll_begin(area, sc);
        let mut y = area.y - *sc;
        let m = ui.dp(22.0);

        if ultar_cloud::token().is_none() {
            self.caption(ui, &mut y, self.t("Sign in first (Account)."));
            ui.scroll_end(area, (y + *sc) - area.y + ui.dp(20.0), sc);
            return;
        }

        let st = crate::sys::vpn_status();
        let state = if st.up {
            self.t("Connected")
        } else {
            self.t("Disconnected")
        };
        ui.section(&mut y, self.t("Status"));
        ui.label(
            Rect::new(m, y, ui.w - 2.0 * m, ui.dp(28.0)),
            state,
            18.0,
            if st.up { ui.th.text } else { ui.th.sub },
            true,
            Al::Start,
        );
        y += ui.dp(34.0);
        if st.up {
            self.caption(
                ui,
                &mut y,
                &format!("{}  ↓{} ↑{}", st.address, st.rx, st.tx),
            );
        }
        self.caption(ui, &mut y, self.t("When on, nothing leaves the device directly — all traffic goes through your server."));

        if st.up {
            if ui.button(
                Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
                self.t("Disconnect"),
                Btn::Danger,
            ) {
                let _ = {
                    crate::sys::memo_clear();
                    ultar_vpn::disconnect()
                };
                self.toast(self.t("Disconnected").into());
            }
            y += ui.dp(56.0);
        } else if ui.button(
            Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
            self.t("Connect"),
            Btn::Primary,
        ) {
            // provisionieren (falls nötig) + Tunnel hoch
            if ultar_vpn::load_saved().is_none() {
                if let Err(e) = ultar_cloud::vpn_provision() {
                    self.toast(e.to_string());
                    return;
                }
            }
            match {
                crate::sys::memo_clear();
                ultar_vpn::connect_saved()
            } {
                Ok(()) => self.toast(self.t("Connected").into()),
                Err(e) => self.toast(e),
            }
            y += ui.dp(56.0);
        }
        ui.scroll_end(area, (y + *sc) - area.y + ui.dp(20.0), sc);
    }

    // ---------- Store ----------
    /// Ultar Store wie in der Web-Demo: Empfohlen-Karte, App-Liste mit Installieren, darunter Ubuntu (apt)
    pub(super) fn s_store_cloud(&mut self, ui: &mut Ui, area: Rect, sc: &mut f32) {
        use crate::ui::Ic;
        let area = self.header(ui, area, self.t("Ultar Store"));
        ui.scroll_begin(area, sc);
        let m = ui.dp(16.0);
        let mut y = area.y - *sc;
        let (c, cs) = (ui.th.text, ui.th.sub);
        let signed = ultar_cloud::token().is_some();
        let apps = self.cloud.apps.clone();
        // Empfohlen
        let fr = Rect::new(m, y, ui.w - 2.0 * m, ui.dp(104.0));
        let ac = ui.th.accent;
        ui.cv.rrect(fr, ui.dp(20.0), ui.th.line);
        ui.cv.rrect(fr.inset(1.0), ui.dp(19.0), ui.th.card);
        ui.cv.rrect(fr.inset(1.0), ui.dp(19.0), ac.alpha(0.12));
        let inn = Rect::new(
            fr.x + ui.dp(18.0),
            fr.y + ui.dp(16.0),
            fr.w - ui.dp(36.0),
            ui.dp(18.0),
        );
        ui.label(inn, self.t("Featured"), 12.0, cs, false, Al::Start);
        let feat = apps
            .first()
            .map(|a| format!("{} {}", a.name, a.version))
            .unwrap_or_else(|| "KM POS".into());
        ui.label(
            Rect::new(inn.x, inn.y + ui.dp(18.0), inn.w, ui.dp(26.0)),
            &feat,
            20.0,
            c,
            true,
            Al::Start,
        );
        ui.para(
            inn.x,
            inn.y + ui.dp(46.0),
            inn.w,
            self.t("Every app is signed with Ed25519 and verified on the device."),
            13.0,
            cs,
        );
        y += fr.h + ui.dp(14.0);
        // Apps
        let rh = ui.dp(70.0);
        let rows: usize = if !signed || !self.cloud.apps_loaded || apps.is_empty() {
            1
        } else {
            apps.len()
        };
        let lr = Rect::new(m, y, ui.w - 2.0 * m, rh * rows as f32);
        ui.card(lr);
        if !signed || !self.cloud.apps_loaded || apps.is_empty() {
            let r = Rect::new(m, y, ui.w - 2.0 * m, rh);
            let (msg, act) = if !signed {
                (self.t("Sign in first (Account)."), self.t("Account"))
            } else if !self.cloud.apps_loaded {
                (self.t("Apps from the Ultar server"), self.t("Load apps"))
            } else {
                (self.t("No apps available yet."), "")
            };
            ui.label(
                Rect::new(r.x + ui.dp(16.0), r.y, r.w - ui.dp(140.0), r.h),
                msg,
                14.0,
                cs,
                false,
                Al::Start,
            );
            if !act.is_empty() {
                let bw = ui.text_w(act, 13.5, true) + ui.dp(28.0);
                let br = Rect::new(
                    if ui.rtl {
                        r.x + ui.dp(14.0)
                    } else {
                        r.right() - ui.dp(14.0) - bw
                    },
                    r.cy() - ui.dp(18.0),
                    bw,
                    ui.dp(36.0),
                );
                if ui.button(br, act, Btn::Primary) {
                    if !signed {
                        self.go(Screen::Account);
                    } else {
                        match ultar_cloud::store_list() {
                            Ok(a) => {
                                self.cloud.apps = a;
                                self.cloud.apps_loaded = true;
                            }
                            Err(e) => self.toast(e.to_string()),
                        }
                    }
                    ui.dirty = true;
                }
            }
            y += rh;
        } else {
            for (i, app) in apps.iter().enumerate() {
                let r = Rect::new(m, y, ui.w - 2.0 * m, rh);
                if i > 0 {
                    ui.cv
                        .rect(Rect::new(r.x + 1.0, r.y, r.w - 2.0, 1.0), ui.th.line);
                }
                let ix = if ui.rtl {
                    r.right() - ui.dp(14.0) - ui.dp(46.0)
                } else {
                    r.x + ui.dp(14.0)
                };
                let ir = Rect::new(ix, r.cy() - ui.dp(23.0), ui.dp(46.0), ui.dp(46.0));
                ui.cv.rrect(ir, ui.dp(14.0), rgb(0x2A2D35));
                ui.icon(Ic::Box, ir.cx(), ir.cy(), ui.dp(22.0), ui.th.accent);
                let bt = self.t("Install");
                let bw = ui.text_w(bt, 13.5, true) + ui.dp(28.0);
                let br = Rect::new(
                    if ui.rtl {
                        r.x + ui.dp(14.0)
                    } else {
                        r.right() - ui.dp(14.0) - bw
                    },
                    r.cy() - ui.dp(18.0),
                    bw,
                    ui.dp(36.0),
                );
                let tx = if ui.rtl {
                    br.right() + ui.dp(10.0)
                } else {
                    ir.right() + ui.dp(12.0)
                };
                let tw = r.w - ui.dp(46.0) - bw - ui.dp(50.0);
                let nf = ui.fit(&app.name, 15.0, false, tw);
                ui.label(
                    Rect::new(tx, r.y + ui.dp(15.0), tw, ui.dp(20.0)),
                    &nf,
                    15.0,
                    c,
                    false,
                    Al::Start,
                );
                let sub = format!(
                    "v{} · {}",
                    app.version,
                    crate::sys::human(app.size.max(0) as u64)
                );
                ui.label(
                    Rect::new(tx, r.y + ui.dp(37.0), tw, ui.dp(18.0)),
                    &sub,
                    12.5,
                    cs,
                    false,
                    Al::Start,
                );
                if ui.button(br, bt, Btn::Primary) {
                    match ultar_cloud::store_install(app) {
                        Ok(name) => {
                            ultar_notify::post(
                                "app",
                                "store",
                                &format!("{}: {name}", self.t("Installed")),
                                "",
                                ultar_notify::Urgency::Normal,
                            );
                            self.toast(format!("{}: {name}", self.t("Installed")));
                        }
                        Err(e) => self.toast(e.to_string()),
                    }
                    ui.dirty = true;
                }
                y += rh;
            }
        }
        y += ui.dp(14.0);
        // Ubuntu (apt)
        ui.section(&mut y, "Ubuntu (apt)");
        ui.kb.row_end.set(-1.0);
        for p in ["htop", "ffmpeg", "python3", "git", "gimp"] {
            let y0 = y;
            ui.kb.row_bg.set(Some(rgb(0x5A2A1C)));
            ui.row(
                &mut y,
                Some(Ic::Box),
                p,
                Some("Ubuntu 24.04"),
                Some("          "),
                false,
            );
            let r = Rect::new(m, y0, ui.w - 2.0 * m, y - y0);
            let bw = ui.dp(54.0);
            let br = Rect::new(
                if ui.rtl {
                    r.x + ui.dp(14.0)
                } else {
                    r.right() - ui.dp(14.0) - bw
                },
                r.cy() - ui.dp(18.0),
                bw,
                ui.dp(36.0),
            );
            if ui.button(br, "apt", Btn::Plain) {
                self.go(Screen::Pkg(p.to_string(), String::new()));
                ui.dirty = true;
            }
        }
        ui.kb.row_bg.set(Some(rgb(0x2A2D35)));
        if ui.row(
            &mut y,
            Some(Ic::Search),
            self.t("All Ubuntu packages"),
            None,
            None,
            true,
        ) {
            self.go(Screen::Store);
            ui.dirty = true;
        }
        y += ui.dp(20.0);
        ui.scroll_end(area, (y + *sc) - area.y, sc);
    }

    // ---------- Updates ----------
    pub(super) fn s_updates(&mut self, ui: &mut Ui, area: Rect) {
        let area = self.header(ui, area, self.t("System update"));
        let mut y = area.y + ui.dp(8.0);
        let m = ui.dp(22.0);
        if ultar_cloud::token().is_none() {
            self.caption(ui, &mut y, self.t("Sign in first (Account)."));
            return;
        }
        if ui.button(
            Rect::new(m, y, ui.w - 2.0 * m, ui.dp(48.0)),
            self.t("Check for updates"),
            Btn::Primary,
        ) {
            match ultar_cloud::update_check("stable") {
                Ok(Some(rel)) => {
                    ultar_notify::post(
                        "system",
                        "update",
                        &format!("{} v{}", self.t("Update available"), rel.version),
                        "",
                        ultar_notify::Urgency::Normal,
                    );
                    self.toast(format!("{} v{}", self.t("Update available"), rel.version));
                }
                Ok(None) => self.toast(self.t("System is up to date").into()),
                Err(e) => self.toast(e.to_string()),
            }
        }
        y += ui.dp(58.0);
        self.caption(
            ui,
            &mut y,
            self.t("Updates are signed and hash-verified before they are applied."),
        );
    }
}
