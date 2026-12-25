# System services behind the desktop shell and the Settings app

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-24 (VPN on the Ultar kernel, branch `offen/w3-netz`) / 2026-12-23 (display bridge of the shell removed; branch `offen/prod-apps2`, Linux) / 2026-12-22 (`ultar-btd` report protocol, battery notifications, pairings in turn, passkey entry; branch `offen/hwx1-ohne-geraet`, Linux; device test dropped – no hardware with the owner, decision 2026-12-21) · 2026-12-21 (network limits re-checked against `main` 93c369e, branch `offen/fn6-verbund-netz`) · 2026-12-21 (`ultar-btd` sleeps without a poll, battery level; branch `offen/fn4-treiber`, Linux) / 2026-12-05 · checked against `main` 93c369e resp. 4eee87dd · Evidence: QEMU (`dienste-e2e.sh`, `svc-e2e.sh`, `bt-e2e.sh` are steps of `tools/kern-test/ci.sh`); device evidence for Wi-Fi and Bluetooth is in `docs/integration/wlan.md`, `bt-intel.md` and `docs/STAND.md`

## Purpose

The services the shell and the Settings app talk to: power, session, notifications, calendar, contacts, sound,
media, screenshot, network (with Wi-Fi and VPN), Bluetooth, removable drives, display, accounts and credentials.
Each is its own crate with its own user, service file, bus socket and policy rule. This document describes their
common frame, their contracts and the display, account, network and Bluetooth services in detail. Single services
with a document of their own: `ultar-audiod.md`, `ultar-contactsd.md`, `ultar-settingsd.md`, `wlan.md`,
`bt-intel.md`, `volumes-format.md`.

## Structure

### The services

| Service | Crate (bin) | uid | Bus name | What is real | Kernel right / group |
|---|---|---|---|---|---|
| power | `system/services/ultar-powerd` | 819 | `power` | battery/charger/temperature (`power.state`), sleep only where the kernel offers `mem` (screen locked first, fail closed), restart/power off through `init.power` (ordered shutdown), administrator dialog when others are signed in; torch (`power.torch`) and the vibration motor (`power.vibrate`, only `system.calld`, each pulse at most 5 s and ended by the kernel) through files `ultar-devd-seat` gives to group 819 | – |
| session | `system/services/ultar-sessiond` | 820 | `session` | the person in front – one at a time (`architecture/adr-personen.md`): sign out and switch lock first, end the person's apps (`launcher.person_end`), then anybody with an account may sign in; a new person is told (`session.state`) only when the launcher put their files in place (`launcher.person_front`); kept in `/run` across crashes, drops removed accounts | – |
| notifications | `system/services/ultar-notifyd` | 821 | `notify` | numbered notifications with ≤ 3 buttons, sender identity, buttons back to the sender only, limits (64 open, 30/min/sender); what came in one person's session goes with them and is there again when they come back, what the device itself says is for all; a removed account's go | – |
| calendar | `system/services/ultar-calendard` | 822 | `calendar` | events per person (checked file, atomic; a removed account's are deleted), day view for the shell, add/edit/remove for `app.calendar` (`calendar.edit` keeps the id; no such app is shipped yet) | – |
| contacts | `system/services/ultar-contactsd` | 847 | `contacts` | contacts per person (checked file, atomic), list/get/add/update/remove for `app.phone`, list only for `system.foreign`; `docs/integration/ultar-contactsd.md` | – |
| document signing | `system/services/ultar-docsign` (`ultar-docsignd`) | 853 | `docsign` | each person's signing key (ECDSA P-256, made at their first yes), PAdES signature over a hash from `app.pdf` only after `sysdialog.doc_sign`; `docs/integration/ultar-docsign.md` | – |
| time stamps | `system/services/ultar-docsign` (`ultar-stampd`) | 879 | `timestamp` | the way of a time stamp request (RFC 3161) from `docsignd` to the provider entered in `timestamp.toml` (delivered empty: never started); judges nothing, holds nothing; `docs/integration/ultar-docsign.md` | – (network to the provider) |
| printing | `system/services/ultar-print` (`ultar-printd`) | 854 | `print` | printers the person added (IPP Everywhere, home network only), jobs from `app.pdf` as a pipe, each after `sysdialog.print`; `docs/integration/ultar-print.md` | – (network to the home network) |
| developer access switch | `system/services/ultar-sshd` (`ultar-sshd schalter`) | 850 | `ssh` | follows `sharing.ssh`; switching on and every change of the key list only after `sysdialog.authenticate` V2 with a checked grant, switching off without a question; `ssh.state` → `security.state` → lock screen; `docs/integration/ssh.md` (OFFEN-PLAN 7.6) | – |
| audio | `system/services/ultar-audiod` | 823 | `audio` | the sound server (mixer, streams, microphone, outputs): `docs/integration/ultar-audiod.md` | `sound`, group 830 |
| media | `system/services/ultar-mediad` | 824 | `media` | media session (heartbeat 30 s; it ends when the person leaves), lock-screen buttons to the player | – |
| screenshot | `platform/ultar-captured` | 825 | `capture` | reads an output from the compositor (`ui.capture`), PNG into the person's `Pictures`, owned by them, links never followed | `file_admin` |
| network | `system/services/ultar-netd` | 826 | `net`, `vpn` | wired link + speed, Wi-Fi radio, airplane mode (rfkill), wish restored; Wi-Fi networks (WPA2-Personal supplicant, DHCP, DNS, saved, reconnect) and the WireGuard VPN: section 3; rules per network and per app, names per network (`netz-ton-mehrfach.md`) | `net_admin`, group 831 |
| network sign-in | `system/services/ultar-eapd` | 877 | `eap` | 802.1X: speaks EAP and TLS with the server behind the access point or switch; sleeps until the network service asks: `docs/integration/netz-anmeldung.md` | – (`netz = "aus"`) |
| test mode for one's own applications | `system/services/ultar-apptestd` | 880 | `apptest` | asks an administrator, holds the gate, the journal and every connection; the tool runs as `ultar-apptest-cell` in a process without network, files or rights; sleeps until Settings or the helper asks: `docs/integration/ultar-prueffreigabe.md` | – (`netz = "an"`) |
| Bluetooth | `system/services/ultar-btd` | 827 | `bluetooth` | presence, radio switch (rfkill), wish restored; own host stack: scan, pair (system dialog), bonds, connect, HID keyboards/mice (section 3) | `net_admin`, group 831 |
| removable drives | `system/services/ultar-volumed` | 828 | `volumes` | FAT/exFAT/ext4 of removable disks mounted for the person in front (`nosuid,nodev,noexec`, FAT files owner-only), eject (refused while busy), mount an ejected drive again (`volumes.mount`, only one it ejected for the person in front), pulled drives detached; an encrypted drive one person opened with its password is closed when they leave | `mount`, group 832 |
| display | `platform/ultar-displayd` | 817 | `display` | see below (w5/svc) | – |
| accounts | `system/services/ultar-accountd` | 818 | `account` | see below (w5/svc) | `file_admin` |
| credentials | `system/services/ultar-auth` (`ultar-authd`) | 813 | `auth` | shell work + `update_user`/`remove_user` | – |

Start on demand (`wake`, `idle_stop`): 20 services, the list with what wakes them in `architecture/dienste-bei-bedarf.md`; those
that keep something for a person also wake when an account is removed (`topic:account.removed`). The others run all the time.

Accessibility: settings keys `accessibility.*` (20 keys in the schema, among them `large_text`, `high_contrast`,
`screen_reader`, `on_screen_keyboard`, `mono_audio`, `reduce_motion`, `zoom`) – read/written with `settings.*`,
followed via `settings.changed`.

Every new service: own crate, own user and group (`rootfs/etc/ultar/ids.toml`), service file
`rootfs/etc/ultar/services/<name>.toml` for ultar-init (`notify = true`, `restart = "always"`, `[cgroup]`
memory/pids/cpu limits = memory group), its own bus socket (`services/bus.toml`, 0660, its group) and log socket
(`services/logd.toml`), a bus-policy rule (default deny), hardening by `ultar-service` (no kernel rights unless
listed), log records with fixed keys only (`svc.ready`, `<name>.<event>` + words), no secret anywhere.

**Who may call what** (broker policy, then the service itself): system components get the pseudo method
`<service>.system` (`power.system`, `session.system`, `notify.system`, `media.system`) – an app given a call by
mistake is still refused by the service (`Refused`/`Unsupported`/`PermissionDenied`); the sign-in pseudo method
`session.signin` only for `system.lock`; `init.power` needs `init.shutdown` too (only `system.powerd` and `init.*`
administrators). Tested in every process test with an app that the broker lets through.

### Shared parts

* `system/core/ultar-svckit`: command line (`--bus --log-socket --token-file --allow-root` + own options),
  `main()` (hardening, kernel rights, logger, readiness, exit codes), the bus loop (one thread for the service,
  feeders for requests and subscriptions, ticks, `Bus::later` for slow work on ≤ 4 helpers, **stop grace 2 s**
  so an answer begun on a helper is delivered before the connection closes), checked state files
  (`ULTARSTATE1`, length + CRC-32, atomic temp+fsync+rename+dir fsync, every cut/changed byte detected),
  `Access` (pseudo methods), console texts ar/en/de, catalogue checker; feature `testkit`: in-process broker with
  token identities, service binaries as children (`--allow-root` as root), stand-ins.
* `system/hal/ultar-hal-linux`: `power` (power_supply, thermal, `sys/power/state`), `sound` (ALSA control:
  card info, element list/info/read/write – the only `unsafe`, four ioctls on pointer-free fixed-size buffers),
  `net` (`sys/class/net`), `rfkill`, `block` (removable partitions, FAT/exFAT/ext4 superblocks, `mount(2)`).
  Every backend takes a root directory; absent interfaces are reported absent. Since 09.12.2026 (K-05) also the
  safe wrappers the shell, init and services use instead of their own `unsafe`: `sound::pcm_ioctl` (start, drain,
  sw_params), `v4l2` (`Device`, mapped buffers, isolated probe), `netif` (address, mask, flags, default route),
  `modem_v1` (`BootChannel`), `kernel` (kernel log, restart, RTC, ICMP socket, GNSS reset, `wake_on_signal`,
  `wait_readable`, `set_child_umask`), `process` (`send_signal`, `child_drop_group`, `child_isolate`,
  `fork_and_wait`, `pin_to_cpus`, `set_nice`, `free_space`, `unlink_on_terminate`) and `pty` (`open`,
  `set_window_size`, `make_controlling_terminal`); `ultar-hal-gfx` adds `fbdev::{get_var, get_fix, blank, pan}`,
  `evdev::query` and the ION buffer of `decon`. Descriptors are `OwnedFd`/`AsFd`, buffers slices, errors `io::Error`.
* `ultar-init`: bus call `init.power{PowerOff|Reboot}` (`control.rs`): checked against `init.shutdown`, then the
  ordered shutdown; not PID 1 → init exits after it (that is how the e2e run ends).

### Runtime wiring

Ids 813 authd, 817 displayd, 818 accountd, 819–828 as above; groups 830 audio, 831 radio, 832 disk. The shipped
policy (`rootfs/etc/ultar/bus-policy.toml`) gives `system.shell` the calls of the shell table (power, session,
notify, calendar.day, audio, media, capture, net, bluetooth, volumes, display, accounts), `system.lock` sign-in,
power, session users and media buttons, `app.settings` display/account/audio/net/bluetooth, `app.calendar` the
calendar, `app.*` `notify.post/dismiss/take_invoked`, `media.update/release` and the hint topics. `captured` has
`825 = "ui.capture"` in `compositor-rights.toml`.

### Contracts the shell and Settings use (`ultar_bus::messages`)

   * `notify::Post` **version 2** has `actions: Vec<Action>` (≤ 3, ids `[a-z0-9_]{1,32}`); `Posted` (v2) has
     `sender` (bus identity, set by the service).
     Calls `notify.invoke`, `notify.dismiss`, `notify.list`, `notify.take_invoked`; topics
     `notify.dismissed`, `notify.invoked` (hint naming the sender only).
   * `power`: `power.actions` (retained: `suspend/restart/power_off/needs_admin`) – the shell enables the power
     menu entries from it; calls `power.suspend/restart/off` answer `ActionReply{Done|Unsupported|Cancelled|
     Refused|Busy|Failed}`. Lock = `lock.lock`, sign out = `session.sign_out` (not in `power`).
   * `session`: the sign-in screen reports a sign-in with `session.signed_in{user}` (pseudo method
     `session.signin`, only `system.lock`) **instead of** `account.session` – the session service tells the account
     service itself. `switch_user` locks and leaves the person signed in; `sign_out` locks first.
   * `audio.state` has `present` + `has_volume`; `net.state` has `wifi_present`,
     `wifi_switch_off`, `airplane_possible`, `networks_supported`; `bluetooth.state` has `present`, `switch_off`,
     `devices_supported`; `calendar.day{date: Date}` → `{events: [{id,start_minute,duration_minutes,title}],
     more}`; `capture.screenshot` → `ShotOutcome::Saved(path)|NoUser|NoDisplay|Busy|Failed`; `media.state.now:
     Option<NowPlaying>` (None = no card); `volumes.state.mounted: [{id,name,uri,internal,kind,label,size_bytes,plugged}]` (v3: `kind` usb/card/disk from the bus – under the Ultar kernel from the `/media/<disk>-<start>` name; `plugged` = put in while running), `volumes.state.ejected: [{id,name,internal,kind}]` (v4 since 2026-12-10: ejected and still put in; `volumes.mount{id}` → `MountOutcome::Done|Unknown|Failed`).

### Display and account services: parts

| Part | Where |
|---|---|
| Display service (lib + bin `ultar-displayd`) | `platform/ultar-displayd/` – `ids.rs` (EDID → settings descriptor, `display.outputs` entry), `values.rs` (display settings followed), `plan.rs` (settings → arrangement), `changes.rs` (`display.apply` → settings), `core.rs` (state machine, the three revert layers), `service.rs` (calls), `link.rs` (compositor thread, `poll` on socket + wake-up, reconnect), `ports.rs`, `daemon.rs`, `msg.rs` (ar/en/de) |
| Account service (lib + bin `ultar-accountd`) | `system/services/ultar-accountd/` – `core.rs` (rules, checks, all-or-nothing changes), `store.rs` (account file + pictures, CRC, atomic), `ports.rs` (auth.*, sysdialog, homes), `names.rs` (names, `ids.toml`), `picture.rs` (PNG/JPEG check), `throttle.rs`, `refusal.rs` + `locales/{ar,en,de}.ftl` (35 refusals + 7 actions), `link.rs` (Ultar account, offline), `daemon.rs`, `msg.rs` |
| Compositor output management | `ultar-surface/src/proto/outputs.rs` (types, codec), requests `ConfigureOutputs`/`ConfirmOutputs`/`IdentifyOutputs`/`DetectOutputs`, events `OutputDetails`/`OutputSetupDone`/`OutputsDetected`, right `ui.output-config`; `ultar-compositor/src/{output_setup.rs, state/output_config.rs, server/outputs.rs}`, `output.rs` (placement, details), `backend/*` (modes, identity, `set_mode`), `decor.rs`/`render.rs` (display numbers) |
| HAL | `ultar-hal-gfx/src/edid.rs` (parser, fuzzed), `kms.rs` (EDID blob, mode list, mode switch), `ultar-hal` `Display::identification` (default `None`) |
| Bus contracts | `display_service.rs` (+ `Apply{Change}`, `Keep{more}`, `Revert`, `Projection`, error `code`), `account_local.rs` (new: local users), `auth_admin.rs` (new), `auth.rs` + `sysdialog.rs` (copies, see open point 1), `mod.rs` table |
| settingsd | `core/write.rs`: setting the *waiting* value again restarts its 15 s ("Keep more", §13 no. 43 – before it was a no-op, so the shell's "more time" did not work); test `setting_the_waiting_value_again_gives_the_full_time_once_more` |
| Runtime files | `rootfs/etc/ultar/services/{displayd,accountd}.toml`, bus/logd sockets per group, `ids.toml` (817, 818, `[ranges] people`), `bus-policy.toml` (rules below), `compositor-rights.toml` (`817 = "ui.output-config"`) |
| End to end | `platform/ultar-displayd/examples/svctest.rs` (+ `svctest/{setup,peers}.rs`), `tools/kern-test/svc-e2e.sh`, one step in `tools/kern-test/ci.sh` |

```
ultar-displayd --bus /run/ultar/bus/displayd.sock --compositor /run/ultar/ui/compositor.sock --log-socket /run/ultar/log/displayd.sock
ultar-accountd --bus /run/ultar/bus/accountd.sock --dir /data/ultar/accounts --homes /home --ids /etc/ultar/ids.toml
               --policy /etc/ultar/bus-policy.toml --uids 1000-19999 --log-socket /run/ultar/log/accountd.sock
```
Users 817 displayd (no rights) / 818 accountd (right `file_admin`, declared in the service file and kept by the
runtime: `spec.hardening.rights`). Policy rules added: `system.displayd`, `system.accountd`, `app.settings`
(display/account calls), `system.shell` (Super+P, keep/revert, identify), `system.lock` (`account.session`),
`system.installer` (`account.setup`, `user_create`). Image: install both binaries to `/usr/bin`, the accountd
catalogs to the service catalog directory the Settings app reads (`<catalogs>/accountd/<lang>.ftl`), create `/home`.

### Network: parts

| Part | Crate / file | What |
|---|---|---|
| Protocols without sockets | `system/core/ultar-netproto` | `wpa`: PMK (PBKDF2-HMAC-SHA1 4096), PRF, PTK, EAPOL-Key frames (MIC HMAC-SHA1-128, constant-time check), RSN element, supplicant state machine (4-way + group key; replay counter, ANonce and RSN-element downgrade checks, no key installed twice – KRACK), keys zeroized; `ie`: SSID and security of scan results; `dhcp`: messages and lease machine (selecting, requesting, bound, renew T1, rebind T2, expiry, NAK, backoff 4–64 s) |
| Kernel network interfaces | `system/hal/ultar-hal-netlink` | netlink codec and socket (requests, ACKs, dumps, events kept bounded), generic netlink family lookup, nl80211 (interfaces, scan, connect with `SOCKET_OWNER` + `CONTROL_PORT_OVER_NL80211`, EAPOL tx/rx, keys, port authorisation, signal), rtnetlink (links, MTU, up, addresses, routes), TUN, the DHCP socket (UDP 68 bound to the interface, broadcast); `unsafe` only in `sys.rs` (two socket options, `TUNSETIFF`) |
| Wi-Fi in the service | `system/services/ultar-netd/src/wifi/` | `core` + `join`: scan, choose the strongest access point, associate, handshake, keys, DHCP, signal every 10 s, reconnect with saved keys (5 s doubling to 5 min; after `disconnect` none); `saved`: name + PMK (never the password), MRU, ≤ 64, checked file 0600; `worker`: own thread polling nl80211, the DHCP socket and a wake-up socket; `calls.rs`: the bus calls, answered from the worker (the service loop never waits); `dns.rs`: `resolv.conf` |
| VPN | `system/services/ultar-vpnd` (library, run by `ultar-netd`) | `conf`: strict `.conf` reader (one `[Interface]`, one `[Peer]`, known keys only, refusals with line); `tunnel`: TUN `ultar-vpn0`, addresses, MTU (1420), routes (full tunnel: `0/1` + `128/1` and a host route to the server through the old gateway, removed again), boringtun `Tunn` on its own thread, incoming packets checked against `AllowedIPs`, roaming on authenticated packets; `service`: `vpn.*`, tunnels in `<state>/vpn/tunnels/<name>` (0600, dir 0700), wish restored at start |

`/etc/resolv.conf` is a link to `/run/ultar/net/resolv.conf` (written by netd, 0644, VPN servers first, at most
three). netd keeps the kernel rights `net_admin` and `set_time`. The VPN runs **inside `ultar-netd`** (`vpn` is a
second bus name of uid 826). Dependency: boringtun 0.7 (default features off: only its `noise` protocol module)
pulls `ring` (C and assembly), `x25519-dalek`, `chacha20poly1305`, `blake2`, `hmac`.

### Network contract (`ultar_bus::messages::net`, `vpn`)

* `net.scan` / `net.connect`: where no Wi-Fi device is
  reachable they answer `NetOutcome::NoDevice`; `net.state.networks_supported` is `true`
  only with a Wi-Fi interface driven by the service, `net.state.ssid` / `signal_percent` are filled.
  `net.connect` joins and remembers; `Failed` covers wrong password, not found, timeout (use `net.join` for the
  reason). `net.scan` lists one entry per name (strongest access point), hidden networks left out.
* Calls (version 1): `net.networks{}` → `NetworksReply{outcome, networks: [NetworkInfo{ssid, bssid,
  signal_percent, frequency_mhz, security: WifiSecurity, known, joinable, connected}]}` (every access point,
  strongest first); `net.join{ssid, secret: Option<Secret>, remember}` → `JoinReply{outcome: JoinOutcome}` with
  `Connected | NoDevice | RadioOff | NotFound | PasswordNeeded | BadPassword | WrongPassword | Unsupported |
  Refused | Timeout | Busy | Failed`; `net.disconnect{}` → `NetReply` (no automatic reconnection until the next
  join); `net.forget{ssid}` → `NetReply` (`Failed` when not saved); `net.known{}` → `KnownReply{ssids}` (most
  recent first). **Call timeout for `net.join` / `net.connect`: 30 s** (scan ≤ 10 s, association ≤ 8 s,
  handshake ≤ 8 s); `net.scan` / `net.networks`: 15 s.
* Retained topic `net.wifi`: `WifiLink{phase: NoDevice | Off | Disconnected | Scanning | Associating |
  Authenticating | ObtainingAddress | Connected, ssid, signal_percent, address "a.b.c.d/n", router, dns}`.
* Module `vpn` (bus name `vpn`, served by netd): retained `vpn.state` = `VpnState{available, unavailable:
  Option<NoTun | NoRight>, profiles: [VpnProfile{name, endpoint, addresses, full_tunnel}], active, status: Off |
  Connecting | Up | Failed, handshake_age_secs, rx_bytes, tx_bytes, dns}`; `vpn.import{name, config: Secret}` →
  `ImportReply{outcome: Done | BadName | Exists | TooMany | Invalid{problem: ConfProblem, line} | Unavailable |
  Failed}`; `vpn.set{on, name: Option}` → `VpnReply{outcome: Done | Unavailable | NotFound | Failed}` (name
  `None`: last used, or the only one) – **this is `qs.vpn`'s toggle**; `vpn.remove{name}` → `VpnReply`.
  `ConfProblem`: `Unreadable | Syntax | UnknownKey | Duplicate | Missing | BadKey | BadAddress | BadEndpoint |
  BadNumber | PeerCount` – show the line number; `UnknownKey` covers `PostUp`/`PreUp`/`Table`/… (never run).
* Policy (`rootfs/etc/ultar/bus-policy.toml`): `system.shell` and `app.settings` got `net.networks`,
  `net.join`, `net.disconnect`, `net.forget`, `net.known`, `vpn.set` (Settings also `vpn.import`, `vpn.remove`)
  and subscribe `net.wifi`, `vpn.state`; `system.netd` registers `net` and `vpn`, publishes `net.wifi` and
  `vpn.state`, subscribes `vpn.state`.
* `ultar-svckit`: `Bus::poster()` → `Poster<S>` (work posted to the loop from a service-owned thread) and
  `main_pair(program, options, rights, build → (A, B))` (one program, two bus services, each its own connection).

### Bluetooth: parts

`system/services/ultar-btd`: `stack/` is a host stack **without I/O** (fed packets, wishes and the time; answers
packets and news), `runner.rs` the stack thread (transport, bonds file, input sink, snapshot), `service.rs` the
bus side. Reviewed primitives only: `p256` (ECDH, point validation), `aes` (AES-128), `cmac` (AES-CMAC),
`subtle` (constant-time compares), `zeroize`, `getrandom`; the protocol state machines are ours.

| Layer | File | What |
|---|---|---|
| HCI | `stack/hci.rs` | H4 framing, commands, events (strict parsing, lengths checked), EIR/AD (name cleaned: no control characters, ≤ 64 octets) |
| host | `stack/host.rs`, `events.rs` | controller setup (reset, address, buffers, event masks, SSP + SC host support, LE host, extended inquiry, page scan only with bonded classic devices, never discoverable), LE + BR/EDR scan (ends after 20 s), devices (≤ 64) with name/class/appearance/RSSI, one command in flight, ACL credits, time limits (connect 15 s, pairing 60 s) |
| L2CAP | `stack/l2cap.rs` | reassembly (frame ≤ 1024 octets), fixed LE channels, BR/EDR signalling (connect/configure/disconnect), ≤ 4 channels/link, incoming channels only HID of encrypted bonded devices |
| SMP | `stack/smp.rs` | **LE Secure Connections only**: Just Works, Numeric Comparison, Passkey (we display, or the person types the number the device shows: our IO capability is KeyboardDisplay), both roles; refuses legacy pairing, keys < 128 bit, a reflected public key (CVE-2020-26558), points off the curve; Pairing Failed ends it, later PDUs dropped; IRK + identity address of the peer kept (private addresses resolved with `ah`) |
| SSP | `stack/events.rs` | classic Secure Simple Pairing: IO capability `DisplayYesNo` (BR/EDR knows no KeyboardDisplay) + MITM, numeric comparison / consent / passkey shown; a device that only shows a number (`DisplayOnly`) is refused once and asked again with us as `KeyboardOnly`, then the person types its number – the controller does the P-256 work; PIN (legacy) refused; only SSP link keys (types 4, 5, 7, 8) kept |
| GATT | `stack/att.rs`, `att_report.rs` | HOGP client: HID service, characteristics; with a report map (0x2A4B) and reports (0x2A4D): the map read whole (Read + Read Blob, ≤ 512 octets), each report's CCCD and Report Reference, protocol mode → report, every input report enabled; without, or with a map not understood: protocol mode → boot, CCCDs of boot keyboard/mouse input; battery level read and, where it notifies, its notifications on; our own GATT server is empty ("request not supported") |
| HID | `stack/hid.rs`, `reportmap.rs`, `link.rs` | report protocol: the report map's input fields (keyboard page arrays and bitmaps, modifiers, buttons 1–5, relative X/Y/wheel, AC pan, media keys; ≤ 32 fields, ≤ 64 usages, ≤ 512 bits a report, push stack ≤ 4) → Linux input events, keys and buttons kept per report; boot keyboard (modifiers, 6 keys, rollover kept) and mouse (3 buttons, X/Y, wheel); classic HID control (`SET_PROTOCOL boot`) + interrupt channels |
| bonds | `stack/bonds.rs` | `/data/ultar/bluetooth/bonds` (svckit state file: CRC, atomic, **0600**), ≤ 32, keys zeroed on drop, never in `Debug`/logs/bus |
| HAL | `ultar-hal-linux/src/bluetooth.rs`, `uinput.rs` | controller list (`sys/class/bluetooth`), HCI user channel (`sockaddr_hci`, one `unsafe impl`), uinput keyboard/mouse (five integer ioctls) |

### Bluetooth contract (`ultar_bus::messages::bluetooth`, version 2; `BluetoothState` version 3)

`bluetooth.state` (+ `scanning`, `pairing: Option<{id, phase: Running|Paired|Failed}>`, `found` – unpaired
devices of the running or last scan – and `devices_revision`, which changes with every change of the device list:
a shown list asks `bluetooth.devices` again when it changes, so found devices appear while the scan runs; the
service publishes at most twice a second), `bluetooth.devices`
(`Device` + `paired`, `kind`, `rssi`, `le`, `input`, `audio_unsupported`), calls `scan{on}`, `pair{id}`,
`connect{id}`, `disconnect{id}`, `forget{id}` → `BtReply{Done|NoDevice|SwitchOff|Unsupported|Failed|
UnknownDevice|Busy}`; ids are `AA:BB:CC:DD:EE:FF` (`/r` = LE random). `pair` answers when the pairing started;
its end shows in `bluetooth.state.pairing`.

**`sysdialog.bt_pair`** (`PairConfirm`, defined in `messages/bluetooth.rs`):
`{device_name, address, kind, question: Consent | Compare(u32) | Show(u32) | Type}` →
`PairConfirmReply{accept, passkey: Option<u32>}` (both version 2 since 2026-12-22; `Type` and `passkey` are new).
Called only by `system.btd` (policy rule added: `call = ["sysdialog.bt_pair"]`), timeout `CALL_TIMEOUT_MS`;
unanswered within `ANSWER_WITHIN_MS` → `accept: false`. Show it in the trusted frame like `permission`:
Consent: "Pair with {name}?" [Pair] [Cancel]; Compare: the number as six digits (leading zeros) "Does {name}
show this number?" [Yes] [No]; Show: "Type {number} on {name}, then Enter" [Cancel] (the answer only cancels;
close the dialog when `bluetooth.state.pairing` leaves `Running`); Type: "Enter the number {name} shows" with a
field for six digits [Cancel] [Pair] – six digits answer `{accept: true, passkey: Some(n)}`, anything else empties
the field and the question stays; unanswered, cancelled or the pairing over → no (`ultar_dialog_core::bt`). The
service takes a typed number only for a `Type` question and only below 1 000 000; a `true` without a number is a no.
The name is data from the air: plain text.
The desktop and the phone shell answer it (`platform/ultar-desktop/src/app/sysdialog.rs`,
`platform/ultar-mobile/src/program/dialog.rs`).

### Bluetooth and virtual input on the Ultar kernel

| Node | Right (only gate) | What |
|---|---|---|
| `/dev/ultar/hciN` (char 10:240+N) | `bluetooth` (bit 10) | one H4 record per `write` (`01` command → control request 0x20/0 on EP0, `02` ACL → bulk OUT, ≤ 1021 data octets; else `EINVAL`, not taken `EIO`), one per `read` (`04` event from interrupt IN, `02` ACL from bulk IN; streams cut by their headers; buffer too small `EINVAL`, record kept); `O_NONBLOCK`/`poll`; second opener `EBUSY`; controller gone `ENODEV`; ≤ 256 records / 128 KiB queued (more dropped, logged at close) |
| `/dev/ultar/uinput` (char 10:223) | `input_inject` (bit 11) | Linux `uinput`: `UI_SET_EVBIT/KEYBIT/RELBIT/ABSBIT` (keys 1..0x2ff, rel 0..15, abs 0..63), `UI_DEV_SETUP`, `UI_ABS_SETUP`, legacy `uinput_user_dev` write, `UI_DEV_CREATE` → normal `/dev/input/eventN` (uevent, sysfs, `EVIOCG*` from the declaration), `UI_GET_SYSNAME` → `inputN`, `UI_GET_VERSION` 5, `UI_DEV_DESTROY`; events must be declared (else `EINVAL`, nothing delivered; abs held to range); ≤ 256 per write; rate 1000/s, burst 256 (`EAGAIN`); ≤ 8 devices (`ENOSPC`); gone with the last close / process end |

`RAW_DEVICE`, `FILE_ADMIN` and node owner/mode open neither node (default deny). New rights in
`isolation/rights.rs`, `ultar-service` (`Right::Bluetooth`, `Right::InputInject`) and `ultar-init` (`bluetooth`,
`input_inject`); `btd.toml` keeps `net_admin, bluetooth, input_inject`; `entwickler.toml` (remote control)
gains `input_inject`. Files: `kernel/ultar-kern/src/drivers/gen_xhci/bt.rs` (transport), `src/svcdev/`
(nodes, gate), `src/input/virt.rs` (declared capabilities). HAL: `ultar_hal_linux::bluetooth::{ultar_nodes,
RawNode}`, `ultar_hal_linux::uinput::{node, VirtualInput::create_at}`; btd: `runner::open` tries the Linux user
channel, then the Ultar nodes; the `Uinput` sink uses `uinput::node(root)`.

## Behaviour and limits

### Display service

**Flow.** The compositor sends `OutputDetails` (connector, EDID identity, size, every mode) to clients with
`ui.output-config` – only the display service (uid 817). displayd turns them into `DisplayDescriptor`s
(manufacturer, product as 4 hex digits, serial) → `settings.set_displays` → ids like `del-a0c4-8`
(`settingsd` keys the stored values **per display combination of these ids**: the same monitor on another port
keeps its settings; a projector is another combination) → `settings.list{display}` → plan → `ConfigureOutputs`.
It publishes `display.outputs` (retained, `BusSession` republishes after a broker restart).

**Plan** (`plan.rs`): extend / mirror (`mirror_displays`, < 2 connected → all) / single (`single_display`, else the
main display); main display = `display.primary` if connected, else the built-in one, else the first (§13 no. 64 –
there is no "off"); per display resolution (`auto` = preferred), refresh (0 = preferred, else nearest offered),
scale (25 % steps, 100–300 %), position (overlapping stored positions → side by side from the main display).

**`display.apply`** (`Change::Projection` Super+P – ThisDeviceOnly = built-in, SecondOnly = first other external –,
`Primary`, `Arrangement` after dragging, `Mode`) sets the settings (all or nothing; values already in effect are
left alone) → settingsd makes them provisional (15 s). **`display.keep{more}`** confirms every waiting display key,
or with `more` sets them again (restarts the 15 s). **`display.revert`** takes them back. `identify` (numbers 5 s,
drawn by the compositor in the middle of each output), `detect` (rescan, answer after `OutputsDetected`, 3 s).
Errors: `Service(1 UNKNOWN_DISPLAY, 2 INVALID, 3 SETTINGS_UNAVAILABLE, 4 NOT_PENDING, 5 NO_COMPOSITOR)`.

**Keep-or-revert – three layers** (all tested with the real processes):
1. settingsd takes the change back after 15 s – also when the asking app ended; displayd follows `changed` /
   `pending_resolved` and sends the old arrangement as final.
2. While a display key waits, every setup is **provisional in the compositor** with the remaining time + 3 s
   (`GRACE_MS`): if displayd hangs or settingsd hangs/ends, the compositor goes back by itself; if displayd's
   connection ends (crash, kill -9), **at once**. displayd then holds (sends nothing) until settingsd resolves the
   change, so the compositor's safe step is not undone.
3. At start displayd takes back display changes still waiting in settingsd (it ended inside the window).
A changed display setting waits ≤ 200 ms for its `pending`/`pending_resolved` (separate topics) before the
compositor follows – a provisional change never reaches the compositor as a final one.

**Compositor side** (`ui.output-config`, checked per request; others get `Permission` and are dropped):
`ConfigureOutputs{Setup{serial, arrangement, provisional_ms ≤ 120 s, outputs}}` is checked as a whole (every
connected output exactly once, modes from its list, one included primary, scale steps, positions ≤ 32768, no overlap
when extended, upright only) → modes switched on the backend (all or none, rolled back) → applied. A second setup
of the same client while one waits keeps the first "before"; another client gets `Busy`. Deadline, owner gone,
hot-plug → previous arrangement and modes back (`RevertedTimeout`/`RevertedHotplug`). `ConfirmOutputs{serial}`.
At most 4 setups queued. The display service counts as a system client (reserved slots).

**The picture of a display** (`picture.rs`, OFFEN-PLAN 4.15). All of it is a setting that displayd follows at once,
without "Keep?":

| Setting | What happens |
|---|---|
| `display.<id>.brightness` (0–100) | `ConfigureBrightness` → the compositor asks its backend → HAL (`FBIO_ULTAR_BRIGHTNESS`, `ultar-hal-gfx/src/fblight.rs`) → the kernel driver: DDC/CI over the wires the EDID came from (`intel-display.md`). Offered where `display.outputs` says `brightness`. |
| `display.<id>.color_profile` | `""`: pictures go out as they are (taken as sRGB). `own`: from the primaries and gamma of the EDID. Any other word: a profile that was added. |
| `display.night_light.*` | `night.rs`: 1700–6500 K from sunset to sunrise, between two times or always. It comes and goes over half an hour, a small step a minute. Sunset is worked out (`sun.rs`) for the city of `datetime.timezone.name`; nothing is asked of a position. A zone without a known city takes the two times of the plan. |

- **Whose brightness counts.** A display nobody has set one for keeps its own; displayd writes that value into the
  setting, so the slider starts where the display is (before, it said 80 % whatever the monitor showed). What was set
  is sent once – when the display comes, when the setting changes. A monitor that rounds, or whose own buttons are
  used later, is not argued with. (Decision of the session of 24.12.2026, the owner can change it.)
- **Colours.** displayd works out one matrix (light to light) and three curves (`colour.rs`) and sends them as
  `ConfigureColour`; the compositor (`ultar-compositor/src/colour.rs`) runs every changed pixel through tables on its
  way to the display. What programs capture stays as they drew it. White stays the display's white (relative
  colorimetric). Without a profile and without night light nothing is worked out.
- **Profiles** (`icc.rs`): ICC versions 2 and 4 of displays with a matrix and curves (`curv`, `para`), with the
  correction for the graphics card (`vcgt`) that calibration programs leave. Profiles that hold only tables (LUT) are
  refused with their own code. A profile is a file from outside: at most 256 KiB, every offset checked, read again at
  every start; the id is its name cleaned for a file name (`/data/ultar/displays/<id>.icc`, at most 32).
- **HDR.** `display.outputs` says `hdr` only when the display takes the PQ curve (EDID, HDR block) **and** the picture
  has more than eight bits for each colour. Every frame buffer of this system has eight (`XRGB8888`), and PQ in eight
  bits shows bands, so `hdr` is `false` everywhere today; both halves are reported to displayd, and the switch appears
  by itself where a driver offers a deeper plane.

**Contract for the Settings app and the shell.** `display.outputs`: `brightness`, `hdr`, `profiles` (ids to choose
from; `own` = `PROFILE_OWN` is shown in the person's language, every other id is a name). Calls (right:
`app.settings`): `display.add_profile{data}` → `{id}`, `display.remove_profile{id}`; displays that used a removed
profile are automatic again. Errors: `6 NO_PROFILE` (not a display's profile, or damaged), `7 PROFILE_KIND` (tables
only), `8 TOO_MANY_PROFILES`, `9 UNKNOWN_PROFILE`, `10 STORAGE`. Adding does not choose: the app sets
`display.<id>.color_profile` when the person says so.

### Account service

**Calls** (`account.*`, `messages/account_local.rs`): `users_list`, `user_create{name, display_name, kind,
password, confirm}`, `user_rename`, `user_picture{Initials | Builtin(<24) | Image(PNG/JPEG ≤ 256 KiB)}`,
`user_password{user, current?, new, confirm}`, `user_kind`, `user_auto_login{user?}` (at most one),
`user_remove{user, Keep|Delete}`, `user_picture_get`, `session{user?}` (sign-in screen only); topic `account.users`
(retained). Each answers `UsersReply{Ok(LocalUsers) | Err(Refusal{reason: Text})}`.
The Ultar account (`account.status` …, §12.1) talks to the account server `ultraos-server`
(`--account-server`, default `ultar.code-craft.tech`, HTTPS) on its own thread (`src/link.rs`, server port
`link_cloud.rs` through `ultar-cloud`, files `link_store.rs`): create/sign in registers this device with its own
key and gets its number; the account token stays in `/data/ultar/accounts/link` (`0600`); the device token for
the Verbund relay goes to `--relay-token` (`/data/ultar/account-relay`, group `accountrelay` 838 shared with the
mesh service only) and is removed on sign-out. Only a refused password uses up one of 5 attempts (then 15 min
lock); a server that cannot be reached uses none and, while signed in, shows `Offline` with the last state.
Device list, removing another device, password change and the services of this device work; deleting the
account is refused (`accountd.link.not_offered`: the server has no such call). Live check against the release
server: `tests/live_link.rs` (ignored; `ULTAR_LIVE_USER`, `ULTAR_LIVE_PASSWORD`).

**Rules:** own display name, own picture and own password *with the current one* need no dialog; everything else
(another user, kind, auto sign-in, create, remove, a password without the current one) needs an administrator's
password in the **system dialog, asked by accountd itself** (an app cannot skip or fake it). Exception: the very
first administrator of an empty device, by an identity the policy gives the pseudo method `account.setup`
(installer). Always ≥ 1 administrator; the signed-in user cannot be removed; system names/ids from `ids.toml` are
never given; ids from `--uids` (1000–19999), a removed user's id is never given again (files may carry it).
Checks run *before* the dialog. One dialog at a time (others `busy`), on its own thread – listing keeps answering.

**Security:** Argon2id hashing, verification and its back-off are in `ultar-authd` (argon2 crate). accountd: new ==
confirm with `constant_time_eq`, passwords only in the self-wiping `Secret` (Debug `<hidden>`), never logged or
stored; log records carry fixed words only (`accountd.changed op=create`). Limits: 8 changes per caller then one per
2 s; wrong current password → 1 s·2ⁿ up to 5 min per account (on top of authd's); ≤ 64 users; pictures checked
(fuzzed). A damaged account file (CRC line, strict parser) → every change refused (`store_damaged`), file not
overwritten. Creation is all or nothing: home (0700, chown to the new id) → password in authd → admin flag →
account file; any failure undoes the earlier steps. Removal: authd first, then the home is moved to
`/home/.removed/<name>-<uid>` (0700) or deleted (links not followed, `remove_dir_all`).

**One list, home folders, users that cannot sign in (05.12.2026).** The credential store of `ultar-authd` is
where an account exists (installer, lock and sign-in screen); accountd takes its accounts into its file
(`adopt.rs`). Every user the credential store has gets a missing `/home/<name>` from accountd itself
(`Homes::ensure`: made 0700 and handed to the user's id, anything already there – folder, file, link – left
as it is; once at start and for every newly taken account) – the right `file_admin` it already holds for new
users, no new right and nothing for an app. A record only accountd's file still names is published with
`LocalUser::can_sign_in = false`, does not count as an administrator (the last-administrator rule counts only
administrators that can sign in) and accepts only `user_remove` (everything else: `accountd.refused.cannot_sign_in`
before any dialog); removing it does not need the credential store to know it.
**Automatic sign-in (05.12.2026).** The sign-in screen signs in, at a fresh start, the user accountd marks
(`account.users_list` → `ultar_lock_core::auto_login::auto_login_user`, read only): one user at most, set with
`user_auto_login` after the system dialog (Settings › Users: one switch per user). It takes effect only when
`LocalUsers::auto_login_possible` – the kernel's control file of the data partition (`--crypt-state`, default
`/sys/kernel/ultar/crypt`) says `open`: encrypted and unlocked at start; otherwise accountd refuses the switch
(`accountd.refused.auto_login_needs_encryption`) and the sign-in screen ignores any marking. The credential store
has no account without a password, so there is no second case. The old device setting `users.auto_login` is read
once at start and taken over once (only when nobody is marked, when its user is known; a line
`legacy_auto_login taken` in the account file), then ignored; the sign-in screen no longer reads it. The
sign-in screen still waits for the settings (parental window), never signs into a running session.

### Bluetooth: default deny

**Default deny:** nothing pairs unless the person asked for that device (`bluetooth.pair`) and confirmed in the
system dialog (also Just Works: "pair with this device?"); an incoming pairing / IO capability request nobody
asked for is refused; incoming connections only from bonded classic devices (HID reconnect); a bonded LE device
whose key no longer works is disconnected, never re-paired silently. Service: kernel right `net_admin` (user
channel), group 831 (rfkill), bus calls only from `system.shell`/`app.settings` (policy) – apps are refused.

### Bluetooth: scanning and transport on the Ultar kernel

- btd logs `btd.controller` (HCI version, manufacturer) and every command the controller refuses
  (`btd.hci_refused` opcode/status); a scan refused in both parts (inquiry and LE) ends at once.
- Scan: inquiry (GIAC, 10.24 s, results with RSSI in both layouts, extended inquiry results with names), remote
   name requests for the nameless ones after the inquiry (one at a time, 12 s each at most), LE scan active (names
   from scan responses) or passive (`Config::le_active`), duplicates reported so the RSSI follows; one entry per
   address, a new scan starts with a fresh list (paired and connected devices stay).
   A command the controller does not answer within 4 s is given up (`btd.hci_refused` with status 255) and the
   next one goes out; a controller that refuses the inquiry beside its LE scan (Command Disallowed) scans in
   turns: LE for 10 s, then the inquiry alone (7.68 s).
   Transport: the event endpoint is read one USB packet per transfer with up to 32 transfers queued (an event whose
   length is a multiple of the packet size has no zero-length packet after it and was held back until the next
   event with one long transfer); interrupt endpoints get their Max ESIT Payload.
- One controller node is opened by one descriptor at a time; more than four controllers are not bound.
- SCO/eSCO (interface 1, isochronous) is not offered.

### Limits

General:
- `powerd` sleeps only where the kernel offers `mem`; sleep, rfkill on real radios and mounting real sticks were
  not tested on hardware when the services were written (unchecked on 4eee87dd).

Display:
- Orientation is stored and planned but the compositor draws only upright (`Transform::Normal`): a turned
  display is shown upright and logged `displayd.orientation_unsupported`.
- Colours are worked out in software, for the changed part of the picture; the Intel display could do it in its pipe
  (`intel-display.md`). Colour profiles made of tables only are refused.
- The shell has no display bridge of its own since 2026-12-23 (OFFEN-PLAN 4.15). Before, it called
  `settings.set_displays`, which settingsd refused (no administrator), so Super+P "only this device" / "only the
  second" did nothing, and it sent `SetDisplayMode` to the compositor beside displayd. Now Super+P is `display.apply`
  (`Change::Projection`), the main display's settings id comes from `display.outputs`, and the brightness slider shows
  only for a display that reports `brightness`. `SetDisplayMode` stays in the compositor's protocol for the shell
  right; nothing sends it.

Accounts:
- **Linux without capabilities:** accountd keeps the kernel right `file_admin` (enforced on the Ultar kernel);
   on Linux a non-root service has no `CAP_CHOWN`, so a new home cannot be handed to the new id and the creation
   is refused (`home_failed`, nothing left). The image must create `/home` (root, 0755) and `/data/ultar/accounts`
   comes from `dirs`. People's ids are not written to `/etc/passwd` (the image build writes only `ids.toml`).
- Deleting the Ultar account is refused (the server has no such call). Child protection and per-user language
  have no service.

Network:
- WPA3-Personal (SAE) is built (`system/core/ultar-netproto/src/wpa/sae.rs`, `ultar-netd/src/wifi/sae_join.rs`);
  DHCP on the wired link is built (`ultar-netd/src/wired.rs`). What runs on the device: `docs/integration/wlan.md`.
- Hidden networks are built (`net.join_hidden`, the name is probed for in each scan;
  `ultar-netd/src/wifi/hidden_tests.rs` 3 and `calls_saved` 1 – Linux, 2026-12-21).
- The access point may renew the pairwise key inside a connection (since 2026-12-23, `Supplicant::receive_linked`):
  message 1 starts a second handshake with a fresh nonce, the keys in use stay until message 3 proves the new one,
  a key in use is never installed again (Linux tests; no access point that does it was at hand).
- A new DHCP address is looked for in the network before use (since 2026-12-23, kernel DHCP client `dhcp.rs`, RFC 5227:
  three ARP questions, 200 ms apart); another device's address is declined (`DHCPDECLINE`) and asked for anew after
  10 s. State word `checking`. On a Linux base the service's own client (`ultar-netproto`) does not check.
- Enterprise networks (802.1X) on Wi-Fi and cable are built since 2026-12-25: `netz-anmeldung.md`. IPv6 in this service
  (switch, fixed addresses, name servers) since 2026-12-24: `ipv6.md`. Several Wi-Fi cards since 2026-12-25:
  `netz-ton-mehrfach.md`. Not built: WEP/WPA1 (refused).
  Drivers without `CONTROL_PORT_OVER_NL80211` cannot run the handshake: join answers `Failed`.
- VPN: one peer per tunnel, server names are resolved at switch-on (tried again every 10 s while not found), no live
  reconfiguration. Without a TUN device `vpn.state` says `available = false, NoTun`. The Ultar kernel has one since
  2026-12-24, and a full tunnel locks every way around it there (`vpn-sperre.md`); on a Linux base there is no lock.

Bluetooth:
- Audio devices are listed but not connected (`Device.audio_unsupported`; `pair`/`connect` answer `Unsupported`).
- HID over GATT runs in report protocol where the device serves a map, else boot protocol; classic HID stays in
  boot protocol. Not built: absolute axes and digitizers in report maps, LE connection parameter updates (refused
  politely), own IRK/privacy. Boot protocol, and so a classic HID device, carries no battery level.
- Several pairings: a `pair`/`connect` while one runs waits its turn (at most 4, `host::MAX_WANTS`); several
  bonded keyboards and mice are connected and used at once (links are independent).
- The kernel's xHCI driver works by polling: an open `hciN` is pumped on `read`/`poll` (every 8 ms while a reader
  waits).

### `ultar-btd`: waiting and battery (2026-12-21)

- The stack thread no longer wakes every 50 ms (OFFEN-PLAN 4.2b). It waits on the HCI transport and a wake pipe at
  once (`ultar_hal_linux::bluetooth::{read_or_wake, Waker}`, both the user channel and the Ultar raw node), at most
  until the host's next due time (`Host::next_due`: unanswered command, scan turns, name request, connection and
  pairing time-outs) and never longer than 10 s (`runner::IDLE_MAX`). `Stack::command` wakes it through the pipe.
  Test transports without a wake keep the old 50 ms look (`Transport::read_or_wake` default).
- LE keyboards and mice: once input runs, the battery level is read once (Battery Service 0x180F, characteristic
  0x2A19) if the device listed the service before its HID service; it is in the snapshot (`DeviceView::battery`) and
  on the bus (`Device.battery_percent` of `bluetooth.devices`, only while connected; a change publishes the state). A refusal or an odd answer ends only the battery reading, never the input (OFFEN-PLAN 4.2d).

### `ultar-btd`: report protocol, pairings in turn, passkey entry (2026-12-22, HWX-1)

- `stack/reportmap.rs` reads a report map into input fields and turns input reports into events (keys to the
  keyboard input, buttons and axes to the mouse input; consumer keys mute/volume/play/next/previous/stop); every
  count and length bounded, a map beyond 512 octets or with more pushes than 4 is not read.
- `stack/att_report.rs`: the HOGP steps of report protocol (see the GATT row); a refusal while reading the map or a
  reference falls back to boot protocol, never to no input.
- Battery: the level is read after input starts and, where its characteristic notifies, its notifications are
  enabled (a later level arrives as a notification).
- Pairing: our LE IO capability is KeyboardDisplay; a device that shows a number (DisplayOnly) makes the stack ask
  `Ask::Type`, the system dialog asks the person, the number goes to SMP (`Cmd::Typed`); a wrong number fails the
  confirm values on both sides (no bond, link dropped).
- Classic (BR/EDR) knows no KeyboardDisplay: we start as `DisplayYesNo`; if the peer is `DisplayOnly` the stack refuses
  that first confirmation without asking anyone and authenticates once more as `KeyboardOnly` (on the same link, or on
  a new one if the device hung up), the controller sends User Passkey Request, the same dialog asks, the number goes
  back as User Passkey Request Reply. A no, a number over six digits or a wrong one ends it; there is no third try.
- Bus: `Device.battery_percent` is filled from the stack (`service::device`); by policy only `system.shell` and
  `app.settings` may call `bluetooth.devices`, only `system.btd` may open the pairing dialog
  (`ultar-busd` `policy_settings_tests`).
- Tests (Linux 2026-12-22): `stack::reportmap::tests` (5, maps rebuilt after the descriptors of a keyboard with
  consumer keys, a 12-bit mouse with two wheels and a bitmap keyboard; broken maps, 20 000 mutated maps each),
  `stack::att::tests` (report protocol trace, refusals → boot, battery notifications), `tests/hogp.rs` (simulated
  peripherals: report protocol, two devices paired in turn and used at once, passkey typed right / wrong / seven
  digits, unpaired device gets nothing), `tests/classic.rs` (scripted controller: typed number with and without a
  hang-up, no / too long / wrong number), `runner::tests::the_battery_level_reaches_the_bus_and_every_change_is_announced`,
  `ultar-dialog-core` `bt::tests`, `ultar-bus` round trip. Not in QEMU (QEMU
  has no BLE controller with SMP/GATT; `bt-e2e.sh` scripts BR/EDR + LE advertising only), not on a device (no
  hardware with the owner, decision 2026-12-21).

## Verification

`ultar-btd` `tests/idle.rs` (idle stack: at most 1 wait in 600 ms; counter-check with the fallback ≥ 6; a wish is
answered at once), `tests/scan.rs` `the_next_due_time_follows_the_timers_of_the_host`, `stack::att::tests`
(battery read, refused battery read keeps input), `ultar-hal-linux` `bluetooth::tests::a_wake_ends_the_wait_and_a_packet_wins`
– Linux 2026-12-21. Not on the Ultar kernel or the device (wake-ups there: OFFEN-PLAN 4.2b).


Scripts on the Ultar kernel in QEMU, all steps of `tools/kern-test/ci.sh`: `svc-e2e.sh` (`SVC: ALLES OK`),
`dienste-e2e.sh` (`DIENSTE: ALLES OK`), `bt-e2e.sh` (`BT: ALLES OK`). Tests were not run again on 2026-12-05; the
counts below are those recorded when the services were written.

### Services

Per crate (`cargo test -p <crate>`; process tests start the real binary against an in-process broker; root and a
plain user with umask 002): svckit 13, hal-linux 14, auth +1 (manage) , powerd 4 + 4 process (sleep after lock,
lock refusal stops sleep, restart/off through init, admin dialog with two people, cancelled dialog, apps refused,
missing init → Failed, hanging dialog → Busy for others, **kill -9 during the dialog** leaves nothing half done),
sessiond 2 + 2 (only the sign-in screen signs in, unknown accounts, switch/sign-out with and without lock screen,
**crash keeps sessions**, removed account drops, damaged state file → nobody), notifyd 4 (incl. fuzz) + 2 (buttons
to sender only, refusals, flood limit, crash empties), calendard 3 + 1 + 1 (per person, read-only shell, apps
refused, restart keeps, damaged file never overwritten), audiod 2 + 1 (fake cards: volume/mute/output/restore/
hot-plug; no device), mediad 1 + 1, captured 5 + 1 (**real compositor, real PNG of 64×48**), netd 3 + 1 (switches,
hardware switch, wish survives **kill -9**), btd 28 + 1 (+ 6 stack end-to-end/trace, section 4), volumed 2 + 1, init +1 process (`init.power`), contracts
+11. End to end: `dienstetest` (host with `--fake-root`, and **QEMU on the Ultar kernel** via `dienste-e2e.sh`).

### Display and account services

| Crate / target | Tests | What |
|---|---|---|
| `ultar-displayd` lib | 23 | plan (modes, positions, single/mirror, upright), changes (Super+P targets, checks), core (provisional, keep, revert, start revert, refusals, compositor revert + hold, settings unavailable → retry, hot-plug, companion wait), ids, values (bounds), daemon args, msg |
| `ultar-displayd` `tests/process.rs` | 7 | real displayd + in-process settingsd + compositor: ids, Super+P + keep, keep more + revert, **app ends**, **displayd killed** (compositor back at once, settings back after restart), **settingsd stopped** (compositor deadline, no undo, settingsd back), identify/detect/hot-plug/permission, mode switch |
| `ultar-accountd` lib | 22 | rules, rollback, own vs other, wrong password waits, last admin, remove keep/delete, damaged file, store (every cut + every changed byte), homes (links not followed), throttle, pictures (fuzzed), catalogs complete ar/en/de, link |
| `ultar-accountd` `tests/process.rs` | 7 | real accountd + broker + stand-ins: first admin without dialog, dialog for the rest, **standard user cannot change others or escalate**, own password, broker refusals, removal keep/delete + last admin, **kill -9 while the dialog is open**, damaged file |
| `ultar-compositor` | +3 unit, `tests/output_config.rs` 10 | rights, details, final/provisional/confirm/second-setup, owner gone, busy, 10 wrong setups + backend refusal rollback, single/mirror, hot-plug revert + detect, numbers (incremental == full frame) |
| `ultar-surface`, `ultar-hal-gfx`, `ultar-bus`, `ultar-settingsd`, `ultar-busd`, `ultar-logd`, `ultar-init` | +2, +3, +4, +1, +1 (changed 2), (1 changed), shipped files | codecs, EDID (fuzzed), contracts, keep-more, shipped service files/sockets |

### Network

`ultar-netproto` 22 (recorded handshake byte for byte, wrong password → MIC failure, replays, repeated message
3 answered without keys, downgrade, nonce change, fuzz of frames/elements/DHCP with fixed seeds, DHCP state
machine incl. renew/rebind/expiry/NAK), `ultar-hal-netlink` 14 (codec + fuzz, real rtnetlink and genl on the
host, nl80211 absent → `Unavailable`), `ultar-netd` 12 unit (Wi-Fi core: no device, scan, open + DHCP, WPA2
keys = PTK derived in the test, port opened, rekey + replay, wrong password not saved, WPA3/not found/
password needed/bad password/busy/radio off, reconnect after loss and after restart, disconnect stops it,
forget) + `dhcp_netns` (real dnsmasq over veth between namespaces: lease, default route, removal; root) +
`process` (host without Wi-Fi: `NoDevice` everywhere, radios, kill -9) + `vpn_process` (no TUN → `NoTun`; as root
in `unshare -n`: import with refusals and line numbers, file 0600 without the key text, switch on, VPN DNS first
in `resolv.conf`, kill -9 → tunnel restored, off, remove), `ultar-vpnd` 5 unit + `tunnel_netns` (two tunnels in
two namespaces over veth, full tunnel on one side: split routes, server host route, UDP echo through the tunnel,
handshake and byte counters, host route removed afterwards; root). `dienstetest` checks `net.wifi`/`net.join`
(`NoDevice`) and `vpn.state`/`vpn.set` (`NoTun`/`Unavailable`) on the host and in QEMU on the Ultar kernel.

### Bluetooth

`cargo test -p ultar-btd`: 28 unit + 1 process + 4 simulated air + 2 classic trace:
* **Specification sample data:** f4, f5 (MacKey + LTK), f6, g2 (Core Vol 3 Part H App. D), ah (RPA resolution),
  the two P-256 samples (Core Vol 2 Part G 7.1.2: both public keys and the DHKey) – as the Linux kernel's self test
  carries them; points off the curve refused.
* **SMP:** two state machines against each other: numeric comparison accepted / refused on either side, Just
  Works with a display-less device, passkey (right and wrong number, 20 rounds), legacy/short keys/bad
  parameters/not pairable refused, reflected public key, tampered confirm value and DHKey check fail, 3000 hostile
  PDUs (fixed seed) never yield keys.
* **HCI/L2CAP/ATT/HID:** events in spec layout (hand-written – no controller to record from), 20 000 hostile
  events/ACL/AD records (fixed seed), a HOGP combo device trace, ATT refusals, 3000 hostile ATT sequences,
  keyboard/mouse report decoding, bond file 0600 / damaged file / limit / IRK resolution.
* **End to end (`tests/sim.rs`):** two complete hosts over two simulated LE controllers (commands answered as the
  specification says, ACL forwarded with a 27-octet buffer = fragmentation, encryption granted only if both sides
  hold the same LTK): scan finds the advertiser with name and RSSI, pair with numeric comparison (same number on
  both), same LTK on both sides, disconnect, reconnect with the bond and no question, forget; a "no" on either
  screen leaves no bond and drops the link; a non-pairable peer; a stale bond is not re-paired behind the
  person's back. `/dev/vhci` / `btvirt` are not available here (no Bluetooth in this kernel).
* **Classic trace (`tests/classic.rs`):** inquiry with EIR name, pair: link key negative reply, IO capability
  reply, numeric comparison through the dialog, link key kept, encryption, HID control + interrupt channels,
  `SET_PROTOCOL(boot)`, a key press reaches the input sink, disconnect removes it; IO capability / PIN / user
  confirmation / connection requests nobody asked for are refused, an unasked link key is not kept.
* `ultar-hal-linux` +2 (controller list, uinput record layouts; uinput absent → refused), `ultar-bus` contract
  round trip + names.

* `bttest uinput` (first ci boot, `BTTEST-UINPUT: ALLES OK`, 38 checks): rights (827 with RAW_DEVICE+FILE_ADMIN,
  root without the right → `EACCES`; 827 with it opens and creates), keyboard seen by the seat (name, id, bits,
  sysfs, events in order, POLLIN), undeclared / wrong values refused, legacy setup record (btd's HAL sequence),
  rate limit, 257 events refused, destroy, tablet range + clamp, 8-device limit, empty declaration refused,
  device gone at close and when the process ends.
* `tools/kern-test/bt-e2e.sh` (`BT: ALLES OK`): `bttest hci` (22 checks: rights, EBUSY, EAGAIN, poll, Reset,
  Read BD_ADDR, a 258-octet event over 17 interrupt packets, ACL 300 and 1021 octets both ways, SCO/bad length/
  oversize refused, small buffer, dup/close) and `examples/btd-e2e` (shipped logd/bus/btd under ultar-init: btd
  as uid 827 sets the controller up – the controller log shows its Set Event Mask/SSP/LE host commands –,
  `bluetooth.state` present + devices supported, second opener `EBUSY`, btd's `Uinput` sink creates a keyboard
  the seat reads, removed with it; btd ends with code 0). The controller's scripted air: `bluetooth.scan` finds a
  phone (inquiry result with RSSI, name by remote name request), a keyboard (extended inquiry result, RSSI
  updated), a mouse (LE, 32-octet report) and a pen (LE, 16-octet report, named by its scan response), not the
  non-connectable beacon; `bluetooth.state` publishes them while scanning, `bluetooth.devices` lists each once,
  and the desktop's Bluetooth page built from that has a row for each.

## Open

- see OFFEN-PLAN 4.2a–c – Bluetooth: pair and use a keyboard/mouse on the device; idle wake-ups of `ultar-btd`;
  sound over Bluetooth (deferred, section D).
- see OFFEN-PLAN 4.3b–h – Wi-Fi on the device (speed, A-MPDU, AP mode, data path after joining).
- see OFFEN-PLAN 8.1, 8.2a–c – hotspot, several networks (N3–N6), sound T2–T6.
- see OFFEN-PLAN 3.6 – services that run all the time, to be moved to start on demand.
- see OFFEN-PLAN 9.9d, 9.10c–d – removable drives on the Ultar kernel (read-only mounts of the kernel).
- see OFFEN-PLAN 1.2b – services waking and sleeping, two networks, sound output on the device.
- see OFFEN-PLAN 8.5.
- see OFFEN-PLAN 4.15.

## History

- w5/svc: display and account services. w7/svc: eleven services, `ultar-svckit`, `ultar-hal-linux`, `init.power`.
- w8/net: Wi-Fi networks, DHCP/DNS, VPN; fixed a race in `ultar-displayd` (a refusal of a setup planned for
  another display list is stale and dropped; test
  `a_setup_planned_while_the_display_list_still_arrived_is_planned_again`) and the "busy" flag of `powerd` and
  `captured` (cleared on the helper before the answer).
- w8/bt, w8/kbt: own Bluetooth host stack; `/dev/ultar/hciN` and `/dev/ultar/uinput` in the kernel.
- The VPN was put inside `ultar-netd` when the kernel allowed 16 supplementary groups; the bound is 48 today
  (`kernel/ultar-kern/src/cred.rs`).
