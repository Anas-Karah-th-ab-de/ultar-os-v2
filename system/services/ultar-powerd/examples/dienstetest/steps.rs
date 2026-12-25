//! The checks of the run, in order.

use crate::setup::Run;
use crate::{running, wait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::audio::{AudioOutcome, AudioState, SetVolume};
use ultar_bus::messages::auth::{Method, Secret, SetOutcome, SetSecret};
use ultar_bus::messages::bluetooth::{BluetoothState, BtOutcome, Set as SetBluetooth};
use ultar_bus::messages::calendar::{CalendarOutcome, Date, Day, Entry, Put};
use ultar_bus::messages::lock::{Lock, LockReply};
use ultar_bus::messages::media::{Button, Command, MediaOutcome, MediaState, Next, Update};
use ultar_bus::messages::net::{
    Join, JoinOutcome, NetOutcome, NetState, SetAirplane, WifiLink, WifiPhase,
};
use ultar_bus::messages::notify::{
    Action, Body, Category, Invoke, NoteOutcome, Post, TakeInvoked, Urgency,
};
use ultar_bus::messages::power::{ActionOutcome, PowerActions, PowerOff, Suspend};
use ultar_bus::messages::session::{SessionOutcome, SessionState, SignOut, SignedIn};
use ultar_bus::messages::volumes::{Eject, EjectOutcome, VolumesState};
use ultar_bus::messages::vpn::{SetVpn, VpnOutcome, VpnState};
use ultar_bus::{Call, Client, Text, Topic};
use ultar_service::log::confirm::{ConfirmLink, Reply};
use ultar_service::log::{Level, Record};

const CALL: Duration = Duration::from_secs(30);

fn call<C: Call>(client: &Client, c: &C, what: &str) -> Result<C::Reply, String> {
    wait(what, || client.call(c, CALL).ok())
}

pub fn latest<T: Topic + Clone>(
    client: &Client,
    what: &str,
    ok: impl Fn(&T) -> bool,
) -> Result<T, String> {
    let sub = client
        .subscribe::<T>()
        .map_err(|e| format!("{what}: {e}"))?;
    wait(what, || {
        let mut last = None;
        while let Ok(Some(v)) = sub.try_recv() {
            last = Some(v);
        }
        last.filter(|v| ok(v))
    })
}

/// The lock screen's part: answers `lock.lock`, counts the locks.
fn lock_screen(run: &Run) -> Result<(Client, Arc<AtomicU32>), String> {
    let client = run.client("system.lock")?;
    let endpoint = client.register("lock").map_err(|e| format!("lock {e}"))?;
    let locks = Arc::new(AtomicU32::new(0));
    let count = locks.clone();
    std::thread::spawn(move || {
        endpoint.run(|r| {
            let _ = r.respond::<Lock>(|_| {
                count.fetch_add(1, Ordering::SeqCst);
                Ok(LockReply { locked: true })
            });
        })
    });
    Ok((client, locks))
}

fn sign_in(run: &Run, lock: &Client, shell: &Client) -> Result<(), String> {
    crate::launcher::play(run)?;
    let installer = run.client("system.installer")?;
    let first = SetSecret {
        user: "amal".into(),
        display_name: "Amal".into(),
        method: Method::Password,
        current: None,
        new: Secret::new("ultar-pass-1".into()),
    };
    let made = call(&installer, &first, "account in the credential store")?;
    if made.outcome != SetOutcome::Done {
        return Err(format!("set_secret {:?}", made.outcome));
    }
    let r = call(
        lock,
        &SignedIn {
            user: "amal".into(),
        },
        "signed in",
    )?;
    if r.outcome != SessionOutcome::Done {
        return Err(format!("sign in {:?}", r.outcome));
    }
    latest::<SessionState>(shell, "session state", |s| {
        s.user.as_deref() == Some("amal")
    })?;
    println!("DIENSTE: amal signed in (credential store, sign-in screen, session state)");
    Ok(())
}

fn notifications(run: &Run, shell: &Client) -> Result<(), String> {
    let chat = run.client("app.chat")?;
    let post = Post {
        urgency: Urgency::Normal,
        category: Category::Message,
        app_id: "tech.code-craft.chat".into(),
        title: Text::key("chat.new_message"),
        body: Body::Verbatim("hello".into()),
        actions: vec![Action {
            id: "reply".into(),
            label: Text::key("chat.action.reply"),
        }],
    };
    let id = call(&chat, &post, "notify.post")?.id;
    let invoked = call(
        shell,
        &Invoke {
            id,
            action: "reply".into(),
        },
        "notify.invoke",
    )?;
    if invoked.outcome != NoteOutcome::Done {
        return Err(format!("invoke {:?}", invoked.outcome));
    }
    let back = call(&chat, &TakeInvoked {}, "take_invoked")?.invoked;
    if back.len() != 1 || back[0].id != id {
        return Err(format!("invoked {back:?}"));
    }
    println!("DIENSTE: notification button went back to its sender");
    Ok(())
}

fn calendar(run: &Run, shell: &Client, admin: &Client) -> Result<(), String> {
    let app = run.client("app.calendar")?;
    let date = Date {
        year: 2026,
        month: 11,
        day: 24,
    };
    let put = Put {
        id: None,
        instead_of: None,
        event: Entry {
            title: "doctor".into(),
            date,
            start_minute: 600,
            duration_minutes: 30,
            ..Entry::default()
        },
    };
    // The calendar follows the session topic; it may take a moment after the sign-in.
    let mut said = String::new();
    let kept = wait("calendar.put", || {
        let reply = app.call(&put, CALL);
        said = format!("{reply:?}");
        reply
            .ok()
            .filter(|r| matches!(r.outcome, CalendarOutcome::Done(_)))
    });
    kept.map_err(|e| format!("{e}: {said}"))?;
    let day = call(shell, &Day { date }, "calendar.day")?;
    if day.events.len() != 1 {
        return Err(format!("day {day:?}"));
    }
    // nobody started the calendar service: the word about the session or the call above woke it
    wait("calendard woken", || {
        crate::running(admin)
            .iter()
            .any(|(name, _, _)| name == "calendard")
            .then_some(())
    })?;
    println!("DIENSTE: calendar event of the person in front, the calendar service was woken");
    Ok(())
}

fn devices(run: &Run, shell: &Client) -> Result<(), String> {
    let audio = latest::<AudioState>(shell, "audio state", |_| true)?;
    let volume = call(shell, &SetVolume { percent: 40 }, "audio.set_volume")?.outcome;
    let audio_ok = if audio.present {
        volume == AudioOutcome::Done
    } else {
        volume == AudioOutcome::NoDevice
    };
    let actions = latest::<PowerActions>(shell, "power actions", |_| true)?;
    let sleep = call(shell, &Suspend {}, "power.suspend")?.outcome;
    let sleep_ok = if actions.suspend {
        sleep == ActionOutcome::Done
    } else {
        sleep == ActionOutcome::Unsupported
    };
    if !audio_ok || !sleep_ok || (run.fake_root && !actions.suspend) {
        return Err(format!(
            "devices audio {audio:?}/{volume:?} sleep {actions:?}/{sleep:?}"
        ));
    }
    println!(
        "DIENSTE: audio present={} ({volume:?}), sleep offered={} ({sleep:?})",
        audio.present, actions.suspend
    );
    Ok(())
}

pub fn media(run: &Run, lock: &Client) -> Result<(), String> {
    let player = run.client("app.chat")?;
    let commands = player.subscribe::<Command>().map_err(|e| e.to_string())?;
    let up = Update {
        title: "Song".into(),
        artist: "Band".into(),
        playing: true,
        can_next: true,
        can_previous: false,
    };
    if call(&player, &up, "media.update")?.outcome != MediaOutcome::Done {
        return Err("media.update".into());
    }
    latest::<MediaState>(lock, "media card", |s| {
        s.now.as_ref().is_some_and(|n| n.player == "app.chat")
    })?;
    if call(lock, &Next {}, "media.next")?.outcome != MediaOutcome::Done {
        return Err("media.next".into());
    }
    let c = wait("media command", || commands.try_recv().ok().flatten())?;
    if c.button != Button::Next || c.player != "app.chat" {
        return Err(format!("command {c:?}"));
    }
    println!("DIENSTE: lock screen media button reached the player");
    Ok(())
}

pub fn radios(shell: &Client) -> Result<(), String> {
    let net = latest::<NetState>(shell, "net state", |_| true)?;
    let airplane = call(shell, &SetAirplane { on: true }, "net.set_airplane")?.outcome;
    let bt = latest::<BluetoothState>(shell, "bluetooth state", |_| true)?;
    let bt_set = call(shell, &SetBluetooth { on: true }, "bluetooth.set")?.outcome;
    let net_ok = if net.airplane_possible {
        airplane == NetOutcome::Done
    } else {
        airplane == NetOutcome::NoDevice
    };
    let bt_ok = if bt.present {
        bt_set != BtOutcome::NoDevice
    } else {
        bt_set == BtOutcome::NoDevice
    };
    if !net_ok || !bt_ok || net.networks_supported || bt.devices_supported {
        return Err(format!("radios {net:?}/{airplane:?} {bt:?}/{bt_set:?}"));
    }
    let drives = latest::<VolumesState>(shell, "volumes state", |_| true)?;
    let eject = call(shell, &Eject { id: "sdz9".into() }, "volumes.eject")?.outcome;
    if eject != EjectOutcome::Unknown {
        return Err(format!("eject {eject:?}"));
    }
    println!(
        "DIENSTE: removable drives mounted={} (eject of an unknown drive: {eject:?})",
        drives.mounted.len()
    );
    println!(
        "DIENSTE: network wired={} wifi={} airplane possible={} ({airplane:?}); bluetooth present={} ({bt_set:?})",
        net.wired.is_some(), net.wifi_present, net.airplane_possible, bt.present
    );
    wired(shell)
}

/// The wired network as the kernel holds it (QEMU user network): the interface with its own
/// object (MAC, driver, DHCP address, router, DNS), no Wi-Fi object without an adapter, and
/// the internet check under way or done.
fn wired(shell: &Client) -> Result<(), String> {
    use ultar_bus::messages::net::{Internet, LinkState};
    let net = latest::<NetState>(shell, "net state with a wired address", |n| {
        n.wired.is_some()
            && n.ethernet
                .iter()
                .any(|l| l.state == LinkState::Connected && l.address.is_some())
    })?;
    let eth = net
        .ethernet
        .iter()
        .find(|l| l.state == LinkState::Connected)
        .ok_or("no connected wired interface")?;
    let ok = eth.mac.len() == 17
        && eth.driver.is_some()
        && eth.gateway.is_some()
        && !eth.dns.is_empty()
        && eth.lease_secs.is_some()
        && net.wifi_link.is_none()
        && net.internet != Internet::Offline;
    if !ok {
        return Err(format!("wired {net:?}"));
    }
    println!(
        "DIENSTE: ethernet {} ({}) {} via {} dns {:?}, Wi-Fi object: none, internet {:?}",
        eth.name,
        eth.driver.as_deref().unwrap_or("-"),
        eth.address.as_deref().unwrap_or("-"),
        eth.gateway.as_deref().unwrap_or("-"),
        eth.dns,
        net.internet
    );
    Ok(())
}

/// Wi-Fi networks and the VPN: honest "no device" / "unavailable" where the
/// kernel has no Wi-Fi or TUN (QEMU on the Ultar kernel).
fn wifi_and_vpn(shell: &Client) -> Result<(), String> {
    let wifi = latest::<WifiLink>(shell, "net.wifi", |_| true)?;
    let net = latest::<NetState>(shell, "net state", |_| true)?;
    let join = Join {
        ssid: "home".into(),
        secret: None,
        remember: false,
    };
    let joined = call(shell, &join, "net.join")?.outcome;
    let wifi_ok = if net.networks_supported {
        wifi.phase != WifiPhase::NoDevice
    } else {
        wifi.phase == WifiPhase::NoDevice && joined == JoinOutcome::NoDevice
    };
    let vpn = latest::<VpnState>(shell, "vpn.state", |_| true)?;
    let on = call(
        shell,
        &SetVpn {
            on: true,
            name: None,
        },
        "vpn.set",
    )?
    .outcome;
    let vpn_ok = if vpn.available {
        on == VpnOutcome::NotFound
    } else {
        on == VpnOutcome::Unavailable && vpn.unavailable.is_some()
    };
    if !wifi_ok || !vpn_ok {
        return Err(format!("wifi {wifi:?}/{joined:?} vpn {vpn:?}/{on:?}"));
    }
    println!(
        "DIENSTE: wifi {:?} (join: {joined:?}); vpn available={} {:?} (switch on: {on:?})",
        wifi.phase, vpn.available, vpn.unavailable
    );
    Ok(())
}

fn restart_after_kill(admin: &Client, shell: &Client) -> Result<(), String> {
    let pid = running(admin)
        .into_iter()
        .find(|(n, _, _)| n == "powerd")
        .map(|(_, _, pid)| pid)
        .ok_or("powerd pid")?;
    let target = rustix::process::Pid::from_raw(pid as i32).ok_or("pid")?;
    rustix::process::kill_process(target, rustix::process::Signal::KILL)
        .map_err(|e| e.to_string())?;
    wait("powerd restarted", || {
        running(admin)
            .into_iter()
            .any(|(n, _, p)| n == "powerd" && p != pid)
            .then_some(())
    })?;
    latest::<PowerActions>(shell, "power actions after restart", |a| a.power_off)?;
    println!("DIENSTE: killed power service restarted by init");
    Ok(())
}

/// The shipped log service confirms a record on the helper's socket (`--confirm`) once it is
/// stored, synced and chained – what the helper waits for before each change (SECURITY-AUDIT
/// S-06) – here on the kernel the run uses, with logd as its own user under its filter.
fn confirmed_log(run: &Run) -> Result<(), String> {
    let mut link = ConfirmLink::to(&run.at("run/log/agentd.sock"));
    let record = Record::new(Level::Notice, "agent.audit.intent").count("request", 1);
    let reply = wait("confirmed log record", || {
        link.send(&record, Duration::from_secs(10))
    })?;
    let Reply::Stored { seq, .. } = reply else {
        return Err(format!("log confirm {reply:?}"));
    };
    println!("DIENSTE: helper's log record stored, synced and chained at {seq}");
    Ok(())
}

/// Every step; the last one ends the machine through init.
pub fn all(run: &Run, admin: &Client) -> Result<(), String> {
    if run.fake_root {
        let state = run.at("root").join(ultar_hal_linux::power::SUSPEND_STATE);
        std::fs::create_dir_all(state.parent().ok_or("root")?).map_err(|e| e.to_string())?;
        std::fs::write(&state, "freeze mem\n").map_err(|e| e.to_string())?;
        // The image gives the power service write access to this file (root:powerd 0660).
        use std::os::unix::fs::PermissionsExt;
        for dir in state
            .ancestors()
            .skip(1)
            .take_while(|d| d.starts_with(run.at("root")))
        {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o666))
            .map_err(|e| e.to_string())?;
    }
    let (lock, locks) = lock_screen(run)?;
    confirmed_log(run)?;
    let shell = run.client("system.shell")?;
    sign_in(run, &lock, &shell)?;
    notifications(run, &shell)?;
    calendar(run, &shell, admin)?;
    devices(run, &shell)?;
    media(run, &lock)?;
    radios(&shell)?;
    wifi_and_vpn(&shell)?;
    restart_after_kill(admin, &shell)?;
    crate::helper::all(run)?;
    crate::test_mode::all(run)?;
    crate::load::check(run)?;
    crate::journal::check(run)?;
    crate::rest::check(run, admin, &shell, &lock)?;
    let out = call(&shell, &SignOut {}, "session.sign_out")?;
    if out.outcome != SessionOutcome::Done || locks.load(Ordering::SeqCst) == 0 {
        return Err(format!("sign out {:?}", out.outcome));
    }
    latest::<SessionState>(&shell, "signed out", |s| s.user.is_none())?;
    println!("DIENSTE: signed out behind the lock screen");
    off(&shell)
}

/// The end of a run that signs nobody in (`--cable`).
pub fn end(run: &Run) -> Result<(), String> {
    off(&run.client("system.shell")?)
}

fn off(shell: &Client) -> Result<(), String> {
    let off = call(shell, &PowerOff {}, "power.off")?;
    if off.outcome != ActionOutcome::Done {
        return Err(format!("power off {:?}", off.outcome));
    }
    println!("DIENSTE: power off through the service manager");
    Ok(())
}
