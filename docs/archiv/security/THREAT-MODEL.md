# Sicherheitsaudit SA-1 – Bedrohungsmodelle

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Stand · Gilt: ja – Teil des einen Bedrohungsmodells: `SECURITY-THREAT-MODEL.md` (Grenzen, Angriffsflächen-Inventar Abschnitt 8) und diese Datei (die zehn Angreifer des Audits SA-1)

Gilt für Plattform A (Desktop x86-64, eigener Kern), wenn nicht anders gesagt. Für Plattform B (Galaxy A30) siehe Abschnitt 11.
„Testergebnis“ nennt nur Tests mit Beleg (T…/EV…); „nicht getestet“ heißt nicht „sicher“.

## Was Ultar OS nicht schützen kann

- Eine kompromittierte oder bösartige **Firmware** (UEFI, Intel ME/CSME, Mikrocode, Controller-Firmware von SSD, WLAN, USB).
- Einen Angreifer mit dem **GitHub-Konto des Inhabers** – heute gleichbedeutend mit Signatur-Hoheit über alle Geräte (V-02, V-03).
- Hardware-Implantate, Tastatur-Abgreifer, Kaltstart-Angriffe auf den RAM, Seitenkanäle der CPU über das hinaus, was eIBRS/IBPB/KPTI
  leisten (V-13).
- Daten, die eine Person selbst einer berechtigten App gibt; Phishing; einen Nutzer, der dem Helfer gefährliche Aktionen bestätigt.
- Ein Gerät ohne eingeschriebene eigene Secure-Boot-Schlüssel (heute jedes Gerät, V-04).
- Absolute Sicherheit wird nicht behauptet.

## 1. Entfernter Angreifer (Netz)

| Feld | Inhalt |
|---|---|
| Fähigkeiten | sendet beliebige Pakete im selben Netz oder aus dem Internet; kein Konto auf dem Gerät |
| Angriffsfläche | IPv4-Stapel im Kern (ARP, DHCP-Client, DNS-Client, TCP, UDP, ICMP), Treiber der Netzkarten (Ring 0), offene Ports (Standard keiner; Verbund 47810 nur für uid 833; SSH 2222 nur wenn eingeschaltet), Clients: Browser-Engine, Update-Client (HTTPS), Tor, Verbund |
| Sicherheitsgrenze | Brandmauer im Kern; Dienste mit eigener uid und Syscall-Filter |
| Schutzmechanismus | Default-Deny eingehend, Port je Benutzer, ausgehende Sperren, kein IPv6, TLS im Update-Client mit Schlüsselbindung |
| Testergebnis | T4-01: 0 offene Ports, keine Antwort auf Ping, Flut-/RST-Angriffe überstanden (E4) |
| Restrisiko | Speicherfehler im Netztreiber oder Stapel → Kern (V-07); keine ASLR macht Exploits in Netz-Clients (Browser, Fremd-Apps) leichter (V-01) |
| Nicht abgedeckt | Angriffe über WLAN-Firmware, Bluetooth-Luftschnittstelle, bösartige Server gegen Browser-Engine (nicht getestet) |

## 2. Lokaler unprivilegierter Angreifer

| Feld | Inhalt |
|---|---|
| Fähigkeiten | führt Code als eigene uid ohne Kernrechte aus (z. B. SSH-Sitzung 851, App-Zelle) |
| Angriffsfläche | ~Linux-Syscall-ABI des Kerns, `/proc`, Bus, Gerätknoten |
| Sicherheitsgrenze | uid/gid, Rechte-Bits, Zellen, Syscall-Filter |
| Schutzmechanismus | Rechte nur abnehmend; `read_user`/`write_user` über Seitentabelle; Filter EPERM |
| Testergebnis | RECHTETEST, ZELLTEST, FILTERTEST lokal (E4); SYSFUZZ ohne Kernstopp (E4, 3fb596b6); SSH-Sitzung kann Schlüssel/Schalter nicht ändern (E4) |
| Restrisiko | Kernfehler in ~68 000 Zeilen ohne unabhängige Durchsicht; ohne ASLR/KASLR leichter ausnutzbar |
| Nicht abgedeckt | gezielte Rennen (Mehrkern), abdeckungsgesteuertes Syscall-Fuzzing |

## 3. Kompromittierte Anwendung

| Feld | Inhalt |
|---|---|
| Fähigkeiten | beliebiger Code in einer App-Zelle (eigene uid je App, Profil-Filter) |
| Angriffsfläche | Bus-Methoden, die Apps erlaubt sind (Launcher, Update lesen/prüfen/laden, Medien, Benachrichtigung), Compositor (Wayland), Dateiauswahl |
| Sicherheitsgrenze | Zelle + Bus-Policy |
| Schutzmechanismus | Default-Deny am Bus, Rechte je App über System-Dialog, Netzrecht je Zelle |
| Testergebnis | ZELL-NETZ 53, ZELL-BIND 66, LAUNCHER (E4, 3fb596b6); App-Angriffsprogramm 17/17 abgewehrt (Projektstand AT-2, CI-Lauf 48978452471 – auf einem älteren Commit, in SA-1 nicht wiederholt) |
| Restrisiko | Launcher mit fünf starken Rechten ist das nächste Ziel (V-06) |
| Nicht abgedeckt | Fehler im Compositor/Wayland-Parser, Fremd-Apps (Wine/Android-Laufzeit) |

## 4. Kompromittierter Systemdienst

| Feld | Inhalt |
|---|---|
| Fähigkeiten | Code als Dienst-uid mit dessen Rechten |
| Sicherheitsgrenze | eigene uid, Rechte laut Dienstdatei, Filter, cgroup-Grenzen |
| Schutzmechanismus | 46 von 48 Diensten ohne root; Verity schützt das System |
| Testergebnis | INIT, DIENSTE (E4, 3fb596b6); Dienstdateien geprüft (EV-18) |
| Restrisiko | `launcher`, `firstboot`, `accountd`, `captured` mit `file_admin`; `updated` mit `raw_device` schreibt Slots (Signaturprüfung im Lader fängt fremde Kerne – E4) |
| Nicht abgedeckt | Persistenz über `/data`-Konfiguration anderer Dienste durch `file_admin`-Inhaber |

## 5. Kompromittierter Treiber

| Feld | Inhalt |
|---|---|
| Fähigkeiten | Fehler in einem Kerntreiber, ausgelöst durch Gerät oder Daten |
| Sicherheitsgrenze | **keine** im Kern (Ring 0) – nur DMA-Grenze der IOMMU |
| Schutzmechanismus | IOMMU je Gerät, Ring-Prüfung, `unsafe`-freie Treiberlogik |
| Testergebnis | IOMMU-FEHLER (E4), Ring-Fuzz (E3) |
| Restrisiko | vollständige Kernkompromittierung (V-07) |
| Nicht abgedeckt | GPU-/NPU-Treiber am Gerät, WLAN (iwlwifi-Firmware) |

## 6. Manipulierte Updates

| Feld | Inhalt |
|---|---|
| Fähigkeiten | liefert Bündel über Netz oder USB-Stick; kann Metadaten, Version, Inhalt ändern |
| Sicherheitsgrenze | Ed25519-Signatur mit Geräte-Anker; Rollback-Index; Lader prüft Kern erneut |
| Testergebnis | Host-Tests (656 inkl. `verify_failures`, `r3_https_downgrade`, `power_loss`, E3); AB-TEST 53 (E4, 3fb596b6) |
| Restrisiko | Wer den Online-Schlüssel hat, ist kein Angreifer mehr, sondern Herausgeber (V-02) |
| Nicht abgedeckt | Update am Gerät (nie gelaufen laut READINESS) |

## 7. Physischer Zugriff

| Feld | Inhalt |
|---|---|
| Fähigkeiten | Gerät in der Hand, USB-Stick, Firmware-Menü, Ausbau der SSD |
| Schutzmechanismus | LUKS2 für `/data` (Passphrase), Sperrbildschirm, Secure Boot (nur wenn eingeschrieben), BIOS-Passwort (Inhaber) |
| Testergebnis | CRYPTTEST (E4, 3fb596b6); Secure Boot nur OVMF (E4) |
| Restrisiko | ohne eingeschriebene PK/KEK startet die Firmware fremde EFI-Programme (V-04); kein Sealing → keine Bindung der Daten an den unveränderten Start (V-05); Entwicklerschalter `/data/ultar/entwickler/an` am Gerät des Inhabers an (OFFEN-PLAN 7.1a) |
| Nicht abgedeckt | Evil-Maid ohne Messung beim Entsperren, Thunderbolt/USB4 vor IOMMU-Start |

## 8. Bösartige Peripherie

| Feld | Inhalt |
|---|---|
| Fähigkeiten | USB-/USB4-/PCIe-Gerät mit beliebigen Deskriptoren, DMA-fähige Geräte |
| Sicherheitsgrenze | IOMMU (DMA), Treiber (Ring 0) |
| Testergebnis | IOMMU-FEHLER, GERAETETEST-USB, Hotplug (E4 in QEMU) |
| Restrisiko | Treiberfehler (V-07); keine Sperre neuer USB-Geräte im gesperrten Zustand (vgl. GrapheneOS „Charging-only when locked“) – im Code nicht gefunden |
| Nicht abgedeckt | echte DMA-Angriffe am Gerät, USB-Fuzzing |

## 9. Lieferkette

| Feld | Inhalt |
|---|---|
| Fähigkeiten | manipulierte Kiste auf crates.io, manipulierte Action, ungepinnter Fremdcode, vorgebaute Binärdateien |
| Schutzmechanismus | `Cargo.lock`, `cargo deny` (advisories/bans/sources), Actions per SHA, SBOM, reproduzierbares Abbild |
| Testergebnis | G-01, G-02; EV-24, EV-27 |
| Restrisiko | `llama.cpp` ungepinnt, `wpa_supplicant` binär (V-10); Lizenzprüfung aus (V-11); Warnungen/Code-Scanning aus |
| Nicht abgedeckt | Durchsicht neuer Abhängigkeiten durch eine zweite Person (V-03) |

## 10. Insider

| Feld | Inhalt |
|---|---|
| Fähigkeiten | Schreibrecht auf das Repository oder Zugriff auf die Umgebung `ultar-release`; heute: **eine Person** (Inhaber) und von ihr beauftragte KI-Sitzungen |
| Schutzmechanismus | Pflicht-Check „CI result“ (umgehbar für Admins) |
| Testergebnis | Merges mit roter/laufender CI nachgewiesen (V-03) |
| Restrisiko | Hintertür im Kern oder Workflow ohne zweite Durchsicht; KI-Sitzungen pushen Markierungszeilen direkt auf `main` (Projektregel) |
| Nicht abgedeckt | Trennung von Code-Freigabe und Signatur-Freigabe |

## 11. Plattform B (Galaxy A30)

Für alle zehn Modelle gilt: Grenzen kommen vom Linux-Kern 4.4.177 ohne Sicherheitspflege und ohne Verified Boot (V-12). Ein
entfernter Angreifer mit einem bekannten Kern-Exploit für 4.4 und ein physischer Angreifer (Startabbild tauschen) sind **nicht**
abgewehrt. Keine Tests auf `main` belegen das Gegenteil.
