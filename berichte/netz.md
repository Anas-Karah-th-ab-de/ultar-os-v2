# Bericht netz (Welle 4) – laufend, Stand 24.12.2026 22:55 UTC (Zwischenstand)

## 0. Namen für „ober“ (Einstellungen, Bus)
- Einstellung `network.ipv6` (Schalter, ab Werk aus) · Thema `net.ipv6` (`Ipv6State`) · Aufruf `net.set_ipv6`.
- 802.1X: Aufruf `net.join_sign_in { ssid, sign_in: SignIn, remember }` → `JoinSignInReply { outcome, problem }`, `net.set_wired_sign_in { sign_in: Option<SignIn> }`,
  Thema `net.wired_sign_in` (`WiredSignIn { phase, interface, identity, method, problem }`). `SignIn { method: Peap|TtlsMschapV2|TtlsPap|Certificate, identity,
  outer, password, authority (PEM), domain, certificate (PEM), key (PEM) }`; ohne `authority` und `domain` → `Incomplete` (kein Schalter „ohne Prüfung“).
  Ein Netz mit `WifiSecurity::Enterprise` in `net.networks` fragt nach dieser Anmeldung.
- 8.2b N6 (kommt): `NetworkRule` + `role: NetworkRole (Auto, Internet, LocalOnly, Backup)`, `trust: NetworkTrust (Auto, Home, Public)`, `domains: Vec<String>`;
  `net.app_rules` / `net.set_app_rule { rule: AppRule { app, networks: AppNetworks } }`, `AppNetworks: Any, Unmetered, Only(Vec<NetworkId>), Blocked`.
- 8.1 (kommt): Thema `net.hotspot`, Aufruf `net.set_hotspot`.

## 1. Stand je Punkt (Zwischenstand)
| Nr | Stand | was fehlt |
|---|---|---|
| N-2, N-3 | fertig (Code, Test, Gegenprobe g1 rot) | – |
| 3.18 | Code + Rechner-Tests fertig, QEMU läuft | Lauf pruef2, Gegenprobe gegen2 |
| 8.3 | Code + Nachspiel + Fuzz-Ziel fertig | QEMU-Messung gegen Linux, Gegenprobe |
| 8.5 | ultar-eap, ultar-eapd, EAPOL im Kern, WPA-Enterprise im Protokoll | Anbindung in netd, e2e, IPv6 im Tunnel |
| 8.2b, 8.2a, 8.1, 4.3d/e/f, 7.20/7.33 | noch zu bauen | |
