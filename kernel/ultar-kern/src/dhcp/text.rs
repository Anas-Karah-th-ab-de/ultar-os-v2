//! The text interface of an interface's IPv4 state (`/sys/class/net/<if>/ultar_ipv4`): reading the
//! state, and the commands of the network service (address, metric, routes).

use super::*;
use alloc::string::String;

/// `route add|del <a.b.c.d>/<nn> [router] [metric]` on interface `n`.
fn route_write<'a>(n: usize, mut w: impl Iterator<Item = &'a str>) -> Result<(), &'static str> {
    let add = match w.next() {
        Some("add") => true,
        Some("del") => false,
        _ => return Err("add or del"),
    };
    let (ipt, nn) = w.next().and_then(|a| a.split_once('/')).ok_or("destination missing")?;
    let dst = parse_ip(ipt).ok_or("bad destination")?;
    let nn: u32 = nn.parse().ok().filter(|x| *x <= 32).ok_or("bad prefix")?;
    let mask = if nn == 0 { [0; 4] } else { (u32::MAX << (32 - nn)).to_be_bytes() };
    if !add {
        crate::route::remove(dst, mask, n);
        return Ok(());
    }
    let gw = match w.next() {
        Some("-") | None => [0; 4],
        Some(g) => parse_ip(g).ok_or("bad router")?,
    };
    let metric = match w.next() {
        Some(m) => m.parse().ok().ok_or("bad metric")?,
        None => with_if(n, |s| s.metric),
    };
    crate::route::add(crate::route::Route { dst, mask, gw, nic: n, metric })
}

fn ip_text(a: [u8; 4]) -> String {
    alloc::format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

fn prefix(mask: [u8; 4]) -> u32 {
    u32::from_be_bytes(mask).count_ones()
}

/// `/sys/class/net/<if>/ultar_ipv4`: the address state of interface `n` as `key=value` lines.
pub fn ipv4_text(n: usize) -> String {
    let now = crate::arch::uptime_ms();
    let s = with_if(n, |s| *s);
    let active = active_nic() == n && CONFIG.lock().is_some();
    let mut t = alloc::format!("mode={}\nstate={}\nactive={}\nlink_changes={}\n", if s.fixed.is_some() { "static" } else { "dhcp" }, s.phase.word(), u8::from(active), s.link_changes);
    t += &alloc::format!("metric={}\nmetric_auto={}\n", s.metric, u8::from(s.metric_fixed.is_none()));
    t += if crate::karten::local(n) { "internet=aus\n" } else { "internet=an\n" };
    t += &crate::weiter::text(n);
    let (rx, tx) = crate::net::traffic(n);
    t += &alloc::format!("rx_bytes={rx}\ntx_bytes={tx}\n");
    if let Some(c) = s.cfg {
        t += &alloc::format!("address={}/{}\n", ip_text(c.ip), prefix(c.mask));
        if c.gw != [0; 4] {
            t += &alloc::format!("gateway={}\n", ip_text(c.gw));
        }
        let dns: Vec<String> = [c.dns, c.dns2].iter().filter(|d| **d != [0; 4]).map(|d| ip_text(*d)).collect();
        if !dns.is_empty() {
            t += &alloc::format!("dns={}\n", dns.join(" "));
        }
    }
    if let Some(l) = s.lease {
        let left = |x: u64| if x == u64::MAX { u64::MAX / 1000 } else { x.saturating_sub(now) / 1000 };
        t += &alloc::format!("server={}\nlease={}\nrenew_in={}\nexpires_in={}\n", ip_text(l.server), l.secs, left(l.t1), left(l.end));
    }
    // who asked for which address, and whether the answer reached the card (`socket/arp.rs`)
    t += &crate::socket::arp_text(n);
    t
}

/// A write to `ultar_ipv4`: `dhcp`, `renew`, `mtu <n>` (a tunnel), `metric auto|<n>`, `route add|del <a.b.c.d>/<nn> [router]
/// [metric]`, `internet an|aus`, `teilen aus|an|lan` (guests, `weiter.rs`) or `static <a.b.c.d>/<nn> [router]
/// [dns[,dns2]]`.
pub fn ipv4_write(n: usize, text: &str) -> Result<(), &'static str> {
    let mut w = text.split_whitespace();
    match w.next() {
        Some("dhcp") => start_dhcp(n),
        Some("renew") => renew(n),
        // only a tunnel: what goes into it is wrapped once more on its way
        Some("mtu") => {
            let m: u32 = w.next().and_then(|m| m.parse().ok()).filter(|m| (576..=1500).contains(m)).ok_or("bad mtu")?;
            if !NET.lock().get(n).is_some_and(|d| d.tunnel()) {
                return Err("not a tunnel");
            }
            crate::net::set_mtu(n, m);
        }
        Some("metric") => match w.next() {
            Some("auto") => set_metric(n, None),
            Some(m) => set_metric(n, Some(m.parse().ok().filter(|x| *x <= 9999).ok_or("bad metric")?)),
            None => return Err("metric missing"),
        },
        Some("route") => return route_write(n, w),
        // whether the router behind this card is a way to the internet
        Some("internet") => match w.next() {
            Some(word @ ("an" | "aus")) => crate::karten::set_local(n, word == "aus"),
            _ => return Err("internet an|aus"),
        },
        Some("teilen") => crate::weiter::control(n, w.next())?,
        Some("static") => {
            let a = w.next().ok_or("address missing")?;
            let (ipt, nn) = a.split_once('/').ok_or("prefix missing")?;
            let ip = parse_ip(ipt).ok_or("bad address")?;
            let nn: u32 = nn.parse().ok().filter(|x| (1..=32).contains(x)).ok_or("bad prefix")?;
            let mask = (u32::MAX << (32 - nn)).to_be_bytes();
            let gw = match w.next() {
                Some("-") | None => [0; 4],
                Some(g) => parse_ip(g).ok_or("bad router")?,
            };
            let mut cfg = Config { ip, mask, gw, ..Default::default() };
            if let Some(d) = w.next() {
                let mut it = d.split(',');
                cfg.dns = it.next().and_then(parse_ip).ok_or("bad dns")?;
                if let Some(d2) = it.next() {
                    cfg.dns2 = parse_ip(d2).ok_or("bad dns")?;
                }
            }
            if w.next().is_some() {
                return Err("too many words");
            }
            set_static(n, cfg);
            if let Some(d) = NET.lock().get_mut(n) {
                d.set_up();
            }
        }
        _ => return Err("unknown command"),
    }
    Ok(())
}

