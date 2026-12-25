# Anmeldung an Netzen (802.1X): Firmen-WLAN und Kabel

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 · geprüft gegen `main` d4c4d61d8 + Zweig `offen/w4-netz` · Beleg: Linux (Host-Tests `ultar-eap`, `ultar-eapd`, `ultar-netd`; eigener Server gegen `wpa_supplicant`); QEMU/KVM (`eap-e2e.sh`, 25.12.2026: Kabel mit PEAP, TTLS und Zertifikat); WLAN mit Anmeldung und Gerät unbelegt

## Zweck

Ein Firmen- oder Hochschulnetz lässt ein Gerät erst hinein, wenn es sich bei einem Server hinter dem Zugangspunkt oder dem
Schalter angemeldet hat (IEEE 802.1X). Dieses Dokument beschreibt, wer das im System tut, was dabei geprüft wird und was
geschieht, wenn es scheitert.

## Aufbau

```text
Schalter / Zugangspunkt --EAPOL--> ultar-netd --Bus: eap.packet--> ultar-eapd (ultar-eap, rustls)
```

| Teil | Ort |
|---|---|
| Protokoll, rein: EAP-TLS, PEAP mit MS-CHAPv2 (samt Bindung an den Tunnel), EAP-TTLS mit PAP oder MS-CHAPv2; TLS 1.2 und 1.3 | `system/core/ultar-eap` |
| Der Teil ohne Rechte: eigener Benutzer 877, kein Kernrecht, `netz = "aus"` (kein Internet-Socket), Filterprofil `app`, 24 MiB; schläft, bis der Netzdienst fragt, und endet nach 2 min ohne Arbeit | `system/services/ultar-eapd`, `rootfs/etc/ultar/services/eapd.toml` |
| Nachrichten `eap.begin`, `eap.packet`, `eap.end` (nur `ultar-netd` darf sie rufen) | `ultar-bus` `messages/eap.rs` |
| Kabel: Rahmen vom Typ `0x888E`, Fristen, Ruhe nach einer Ablehnung | `ultar-netd/src/cable.rs`, `sign_in.rs`; Kern `socket/eapol.rs` |
| WLAN: Verbinden, Anmeldung, dann der 4-Wege-Handschlag mit dem Schlüssel der Anmeldung (WPA2/WPA3-Enterprise) | `ultar-netd/src/wifi/sign_in.rs`, `ultar-netproto` `wpa` |
| Am Bus: `net.join_sign_in` (WLAN), `net.set_wired_sign_in` und das Thema `net.wired_sign_in` (Kabel); Typen `SignIn`, `SignInMethod`, `SignInPhase`, `SignInProblem` | `ultar-bus` `messages/net_signin.rs` |

Warum ein eigener Prozess: der Server spricht TLS mit dem Gerät, bevor er geprüft ist, und das Kennwort der Person liegt dabei
im Speicher. Der Netzdienst darf Adressen und Wege ändern; er liest von den Paketen nur den Rahmen.

## Verhalten und Grenzen

* **Das Zertifikat des Servers wird immer geprüft:** gegen das Zertifikat des Betreibers (`authority`, PEM) oder die öffentlichen
  Stellen (dann ist der Name des Servers, `domain`, Pflicht), mit Datum, Zweck und Name. Fehlt beides, lautet die Antwort
  `Incomplete`; einen Weg „trotzdem verbinden“ gibt es nicht. Beim Fehlschlag sagt `SignInProblem` den Grund (`Untrusted`,
  `WrongName`, `Expired`, `Refused` …), damit die Oberfläche ihn nennen kann.
* **Vor dem Tunnel wird nichts über die Person gesagt:** der äußere Name ist `anonymous` (mit dem Bereich hinter dem `@`), außer
  der Betreiber verlangt einen anderen (`outer`).
* **MS-CHAPv2** (MD4, DES) ist gebrochen und läuft nur im geprüften TLS-Tunnel; bei PEAP wird das Ergebnis an den Tunnel gebunden
  (Crypto-Binding, MS-PEAP), sonst nahm ein Fremder in der Mitte die Anmeldung an.
* **Kennwörter und Schlüssel** stehen in den Zustandsdateien des Netzdienstes (0600), nie im Protokoll. Der Schlüssel eines
  Gerätezertifikats wird ohne Kennwort erwartet (PEM).
* **Nach einer Ablehnung wartet das Gerät** 1, 10, 20, dann 30 Minuten, bevor es dieselbe Anmeldung von selbst wiederholt: ein
  falsches Kennwort im Minutentakt sperrt das Konto. Ein neuer Versuch der Person beginnt sofort.
* **Kabel:** ein Kabel ohne solchen Schalter wird nicht aufgehalten – das Gerät fragt dreimal, niemand antwortet, DHCP läuft
  daneben. Nach der Anmeldung wird sofort eine neue Adresse geholt. Der Server darf jederzeit wieder fragen.
* **EAPOL-Sockets im Kern:** die einzigen Rahmen unterhalb von IP, die ein Programm sieht: nur mit `NET_ADMIN`, nur im
  Namensraum des Rechners, nur Typ `0x888E` (`EPROTONOSUPPORT` für jeden anderen); der Absender ist immer die eigene Karte.
* Nicht gebaut: EAP-FAST, EAP-SIM/AKA, MACsec, Anmeldung mit einem Zertifikat aus einem Sicherheitsschlüssel; Einrichtung aus einer
  Datei des Betreibers (`.mobileconfig`, eduroam-CAT).

## Prüfung

* Linux: `cargo test -p ultar-eap` (Peer gegen den eigenen Server in `tests/partner`: jedes Verfahren über TLS 1.2 und 1.3,
  fremder Server, falscher Name, falsches Kennwort, fehlende Bindung), `-p ultar-eapd`, `-p ultar-netd` (`enterprise_tests.rs`,
  `cable_tests.rs`, `sign_in.rs`).
* Der eigene Server ist gegen einen fremden Client geprüft: `tools/kern-test/eap-partner.sh` (Urteil `EAP-PARTNER: ALLES OK`, ohne
  root) lässt `wpa_supplicant` sich in acht Fällen anmelden (TLS, PEAP, TTLS-PAP, TTLS-MSCHAPv2, je TLS 1.2 und 1.3) und
  vergleicht die Schlüssel. So prüft der Peer nicht nur gegen sein eigenes Spiegelbild. `hostapd` und `freeradius` lagen
  auf dem Prüfrechner nicht vor.
* QEMU: `tools/kern-test/eap-e2e.sh` (Urteil `EAP-E2E: ALLES OK`, ohne root): die ausgelieferten Dienste auf dem Ultar-Kern an
  einem gespielten Schalter, je Verfahren zuerst die Wege, die scheitern müssen (fremder Server, anderer Name, falsches Kennwort –
  keine Adresse), dann der richtige und sofort eine Adresse; `ultar-eapd` läuft dabei wie seine Datei sagt. Am Kabel standen weder
  Name noch Kennwort lesbar. Gegenprobe: kennt der Server ein anderes Kennwort, bleibt das Kabel zu.
* Gerät: nicht gelaufen (kein solches Netz am Prüfplatz).

## Offen

* siehe OFFEN-PLAN 8.5.

## Verlauf

* 24./25.12.2026: gebaut (Zweig `offen/w4-netz`).
