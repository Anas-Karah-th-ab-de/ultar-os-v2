# Bedrohungsmodell

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 22.12.2026 · geprüft gegen `main` 7801fe52 (Abschnitte 2 bis 6 am Code abgeglichen); davor a74941cb0 (Abschnitt 8 gegen Zweig `claude/project-thread-8vaxn1`, 19.12., Zeilen Bus, USB und Netz gegen Zweig `offen/7.30-fuzz-bus-usb`, 20.12.; Abschnitt 2; Abschnitte 6 und 7 gegen Zweig `claude/project-thread-xyrk2o`; übrige Abschnitte gegen 4eee87dd) · Art: Entscheidung · Gilt: ja

KM Code Craft · Ultar OS v2 · Fassung vom 30.11.2026 · gehört zu [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md)

## 1. Was geschützt wird

Daten der Person (Dateien, Nachrichten, Kamera, Mikrofon, Standort), Schlüssel und Konten, Integrität von Kern und
System, Kontrolle über das Gerät (wer installiert, was läuft, was das Gerät verlässt).

## 2. Vertrauensgrenzen

| Grenze | Durchgesetzt durch |
|---|---|
| Gerät ↔ Netz | Brandmauer im Kern (alles zu), Noise-Kanal im Verbund (Beglaubigung des Verbund-Schlüssels gilt höchstens 90 Tage, OFFEN-PLAN 6.3b: eine kopierte Beglaubigung endet spätestens dann, Kanäle und Relais-Sitzung mit ihr; dazu signiert der Kontodienst jeden Kanal über dessen Handshake-Hash – nach dem ersten solchen Beweis lehnt das Gegenüber eine Kopie ohne Geräteschlüssel ab), E2E bei Anrufen |
| App ↔ App, App ↔ System | eigene uid je App, keine Kern-Rechte, Zellen (Namensräume), Bus-Richtlinie, Manifest-Berechtigungen |
| Dienst ↔ Dienst | eigene uid, nur erklärte Rechte, Speichergruppen, Systemaufruf-Filter je Dienst; als root nur `ident` und einmalig `firstboot` (dazu PID 1 `ultar-init` mit `Rights::INIT`) |
| Prozess ↔ Kern | Ring 3, eigene Adressräume, SMEP/SMAP/UMIP/NX (SMEP/SMAP in der Kern-CI Pflicht), W^X im Kern ohne Dauer-Ausnahme, KPTI auf betroffenen CPUs, Systemaufruf-Filter für Apps und Dienste, geprüfte Systemaufrufe (QEMU-CI 21.12.2026); seit SEC-7 Filter für jeden Dienst und Argumentregeln in Zellen (QEMU/KVM 21.12.2026); fehlt: Argumentregeln für Dienste, Gerät (OFFEN-PLAN P1.3, 7.13) |
| Gerät/Firmware ↔ Speicher | IOMMU (VT-d und AMD-Vi): Domäne je Gerät, Interrupt-Remapping, fail-closed; Treiber als Prozesse hinter `/dev/ultar/pci` – als Vorgabe nur E610 und abgeschottete LAN-Karten, die übrigen nur mit Schalter, Intel-GPU und NVIDIA im Kern (OFFEN-PLAN 7.24); Fehlersturm → Bus-Master aus, Treiberprozess beendet, erst nach FLR wieder frei (OFFEN-PLAN 7.27, QEMU 19.12.2026) |
| Herausgeber ↔ Gerät | signierte Pakete und Updates, auf dem Gerät eingebrannte Schlüssel, Startabbilder über Wurzel → Unterschlüssel, Widerrufsliste für Paket-/Store-Schlüssel; fehlt: Offline-Hauptschlüssel – die Wurzel ist bis zur Schlüsselzeremonie des Inhabers der Online-Update-Schlüssel (S6, SECURITY-AUDIT B-01) |
| Start | A/B mit Rückfall; Ultar-Kern prüft die Systempartition per Verity (signierte `verity.conf`, Wurzel aus dem Slot-Datensatz); Lader prüft Kern und `RESCUE.EFI` (Anhang `UKS2`), Untergrenze in UEFI-Variable mit TPM-Anker, eigene Untergrenze für `RESCUE.EFI`; Secure Boot mit eigenen PK/KEK/db, Authenticode in der Release-Kette; PCR 9 misst Slot, Verity-Wurzel, Kern, Startoptionen (QEMU-CI 21.12.2026, `docs/integration/verity-start.md`, `boot-ab.md`, `secure-boot.md`); eigene Schlüssel am Beelink G1 eingeschrieben (19.12.2026, `STAND.md` 1.1f); Datenschlüssel an PCR 0/2/4/7 + PIN versiegelt (swtpm); fehlt: Versiegelung mit dem TPM des Geräts, Attestierung |

## 3. Angreifer

| Angreifer | Ziel | Hält heute | Fehlt |
|---|---|---|---|
| Netz (fremd) | Dienst übernehmen, Daten abgreifen | Brandmauer: von außen nur der Verbund-Port 47810 (nur für seinen Dienst, nur eingeschaltet) und kurz mDNS-Antworten an den Druckdienst; Angriffstest 13/13 (mit halboffenen Verbindungen und RST, N-12) | ausgehend ist alles erlaubt, was nicht gesperrt ist (kein Default-Deny nach außen); `ultar-sshd` vor der Anmeldung mit Rechten, nur mit Schalter (Abschnitt 6) |
| Bösartige oder kompromittierte App | fremde Daten, Kamera/Mikrofon, Ausbruch | uid, Modi, keine Rechte, Zelle, Manifest, Systemaufruf-Filter mit Argumentregeln | Handles statt globaler Rechte (S2) |
| Fremd-App (Android/Windows/Linux) | wie oben, mit großer fremder Codebasis | eigene Zelle (`ultar-foreign`) | wie oben |
| Helfer/LLM mit falschem Auftrag oder manipuliertem Inhalt | gefährliche Aktion im Namen der Person | eigene uid ohne Rechte, Bestätigung an Werkzeug und Argumente gebunden; Werkzeugausgaben als Daten markiert, nach Daten von außen fragt jede Änderung (P6.7); Prüfprotokoll jedes Schritts in logd, ohne logd keine Änderung (P6.8) – `docs/integration/ultar-agentd.md`, Linux 06.12.2026 | Prüfprotokoll gegen echtes logd und am Gerät; Täuschung des Modells in seinen Worten an die Person bleibt möglich (S5, S7) |
| Kompromittiertes Gerät oder Firmware (DMA, Modem, USB4) | Kernspeicher lesen/schreiben, mithören | IOMMU mit eigener Domäne je Gerät und Interrupt-Remapping (VT-d am G1 belegt, AMD-Vi nur QEMU) | Treiber im Kern (Intel-GPU, NVIDIA, alles ohne Schalter); böse Firmware der Plattform selbst |
| Kompromittierter Server oder Lieferweg | bösartiges Update oder Paket | Signaturprüfung auf dem Gerät; Server und Portal halten seit 12.12.2026 keine Schlüssel der Lieferung | Online-Schlüssel liegen in der geschützten GitHub-Umgebung, der Update-Schlüssel ist zugleich Wurzel der Startkette → Offline-Wurzel (S6, OFFEN-PLAN 7.26, B32) |
| Physischer Zugriff | System ändern, Daten lesen, alte Version einspielen | Datenverschlüsselung (vom Installer immer), geprüfte Startkette mit Verity und Untergrenze (UEFI-Variable + TPM-Zähler), Secure Boot, wo eigene Schlüssel eingeschrieben sind; Prüfsumme je Block für `/data` (nur neue Installationen) | Zurücksetzen der ganzen Datenpartition wird nicht erkannt (OFFEN-PLAN P3.6); ohne BIOS-Kennwort lässt sich Secure Boot abschalten (N-13, angenommen) |

## 4. Geräte

| Gerät | Vertrauensanker | Einschränkung |
|---|---|---|
| PC, Beelink GTi15 Ultra | UEFI Secure Boot mit eigenen Schlüsseln, TPM vorhanden | am Beelink G1 am 19.12.2026 eingeschrieben und belegt, seit 20.12. für das Laborabbild abgeschaltet; TPM-Versiegelung nur mit swtpm belegt; ThinkPad nicht eingerichtet |

## 5. Restrisiken (bleiben)

CPU-Mikrocode und Firmware des Herstellers; Seitenkanäle (Spectre-Familie); Fehler im eigenen Rust-Code des Kerns
(kleiner durch Auslagerung, nie null); die Person selbst
bestätigt eine schädliche Aktion.

## 6. Entwickler-Zugang (`ultar-sshd`)

Stand 10.12.2026 (Behebungsplan 5.1, SECURITY-AUDIT S-03, Zweig `claude/project-thread-xyrk2o`; QEMU-Beleg `ssh-e2e.sh`
`SSH: ALLES OK` im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026), Einzelheiten: `integration/ssh.md`.

| | |
|---|---|
| Was er ist | SSH auf Port 2222. Der lauschende Dienst läuft als uid 850 (nicht root, seit SA-5 14.12.2026) mit nur `kill_any`, `set_id`, `file_admin` (`Rights::DEVELOPER`); jede Sitzung (Shell, Befehl, SFTP) läuft als uid 851 ohne Kern-Rechte und ohne Zusatzgruppen. Treiber laden, Kern-Partition schreiben, Neustart, Brandmauer und Dienstdateien gehen nur noch an der Gerätekonsole |
| Wer ihn startet | der Kern selbst, nicht `ultar-init`; geführt in `ultar-init/tests/kernel_started.rs` |
| Wann | in jeder Ausgabe standardmäßig aus; nur mit `an` im versiegelten Ordner `/data/ultar/entwickler` (echter Ordner von uid 850, 0700) oder `/etc/ultar/entwickler` eines Entwicklungsabbilds; `aus` gewinnt; `ultar.entwickler=1` gilt nicht mehr. Ohne Schalter kein Prozess und kein offener Port |
| Wer hinein darf | nur eingetragene öffentliche Schlüssel (`authorized_keys` 0600 von 850 im versiegelten Ordner; `/etc/ultar/entwickler.keys`); kein Kennwort |
| Angreifer Netz | Anmeldung 30 s, höchstens 6 Schlüsselversuche und 16 Verbindungen; der Port gilt nur für Sockets von uid 850 (ein anderes Programm kann ihn nicht belegen, ein beendeter Dienst lässt ihn zu). **Restrisiko:** ein Fehler in `russh` vor der Anmeldung träfe einen Prozess mit `kill_any`, `set_id`, `file_admin`; die Trennung des Vor-Anmelde-Teils ist offen |
| Angreifer mit gültigem Schlüssel | bekommt eine Sitzung als 851 ohne Rechte: keine Treiber, keine Rohpartitionen, keine Brandmauer, kein Neustart, keine Dienstdateien, keine Schlüsselliste und damit keine Persistenz über die Sitzung hinaus; Abbruch nach 15 min Leerlauf. Er liest, was allgemein lesbar ist, erreicht Dienste auf 127.0.0.1 über Weiterleitung und bei eingeschalteter Fernsteuerung Bildschirm und Eingabe |
| Angreifer auf dem Gerät | wer als uid 850 oder mit `file_admin` in `/data/ultar/entwickler` schreiben kann, schaltet den Zugang zum nächsten Start ein. Seit 10.12. hat `updated` eine eigene uid (841, Plan 5.6); root bleiben nur `ident` und einmalig `firstboot` |
| Fernsteuerung | Bildschirmfoto, Tippen, Wischen nur mit `sharing.remote_control`; Bindung an bestätigte Aktionen fehlt (S5) |

## 7. Helfer: Anfragen von außen, Audit, Rücknahme

Stand 10.12.2026 (Behebungsplan 5.2–5.5, SECURITY-AUDIT S-04, S-05, S-06, S-13; Linux-Tests, QEMU mit der CI
ausstehend), Einzelheiten: `integration/ultar-agentd.md`.

- **Selbsterweiterung:** `ultar-settingsd` verweigert der Kennung `system.agentd` jede Änderung im Bereich „assistant“, an
  `assistant.*` und an jeder Einstellung je App oder Gerät (`apps.right.<id>.*`, `mesh.device.<id>.*`), auch mit
  Verwalterrechten – die Sperre hält, wenn der Helfer kompromittiert ist.
- **Fremdgesteuerte Änderungen:** Anfragen eines gekoppelten Geräts und gespeicherte Abläufe werden wie gelesene
  Fremddaten behandelt – keine Änderung ohne Bestätigung der Person am Gerät; der Sperrzustand kommt allein vom
  Sperrbildschirm (`lock.state`), ein unbekannter Zustand zählt für Verbund und Sprache als gesperrt.
- **Audit:** fail-closed bis „gespeichert und verkettet“ – `logd` bestätigt einen Eintrag des Helfers erst nach `fsync`
  und Kopfdatei, sonst unterbleibt die Änderung. Gegen einen Angreifer, der Gerät und Kettenschlüssel kontrolliert und
  die Geschichte samt Kopfdatei neu schreibt oder kürzt, hilft ein Anker außerhalb des Geräts: `ulog head` liefert
  `SEQ:LINK`, `ulog verify --anchor` erkennt jede Abweichung. **Restrisiko:** der Transport des Ankers nach außen ist
  noch Handarbeit.
- **Selbst startende Abläufe (OFFEN-PLAN 5.10; Stand 21.12.2026, Linux):** Auslöser Zeit, Nachricht, Gerät, Datei nur mit
  Zustimmung der Person im Systemdialog beim Speichern (gebunden an genau diesen Auslöser), nie bei gesperrter oder
  unbekannter Sperre (der Ablauf wartet), höchstens einmal je Minute je Ablauf durch Ereignisse, jeder Auslöser im
  Audit (`agent.audit.trigger`). Der Auslöser bringt keine Worte in den Ablauf (eine Nachricht kann keine Befehle
  einschleusen); die Schritte bleiben Fremddaten wie oben. **Restrisiko:** wer Nachrichten senden kann, kann einen
  zugestimmten Ablauf einmal je Minute anstoßen – nur mit dessen festen Schritten. Ordner: der Helfer bekommt keinen Dateizugriff; der
  Ordnerwächter (`ultar-folderwatch`, eigener Benutzer, liest nur Namen einer Ebene unterhalb der Bereiche, folgt keinem
  Verweis) meldet nur die Kennung des Ordners (`integration/ultar-folderwatch.md`); Ordner wählen und Abläufe ändern
  darf nur die Einstellungen-App (Bus-Regel), jede Änderung im Audit (`agent.audit.flow`).
- **Fenster lesen (OFFEN-PLAN 5.2a; Stand 24.12.2026, Linux):** Knöpfe, Felder und Texte eines Fensters bekommt der Helfer
  nur auf dem Weg der Bildschirmaufnahme: `assistant.see_screen` und ein Ja im Systemdialog für jede Frage, nie bei Sperre,
  Inkognito, Sprache aus dem Raum oder Verbund. Kennwort- und PIN-Felder tragen nie Inhalt (schon die App lässt ihn weg),
  Systemfenster kommen nicht vor, Apps aus Zellen (Windows, Android, Linux) sind als solche gezeichnet. Was darin steht, sind
  Fremddaten: Danach ändert der Helfer nichts ohne Rückfrage.
- **Ja ohne Kennwort (`sysdialog.consent`, Stand 24.12.2026, Linux):** Gewöhnliche Handlungen des Helfers (App öffnen, Datei
  ändern) fragt der Systemdialog mit „Erlauben“ und „Ablehnen“; Verwaltersachen verlangen weiter das Kennwort. Beide Fragen
  zeigen den genauen Inhalt, und die Freigabe gilt nur dafür, einmal, eine Minute. **Restrisiko:** wer am entsperrten Gerät
  sitzt, kann erlauben.
- **Prüfmodus für eigene Anwendungen (OFFEN-PLAN 5.16; Stand 25.12.2026, Linux):** `ultar-apptestd` geht nur zu Zielen, die ein
  Verwalter im Systemdialog mit Namen, Adressen, Anschlüssen und Grenzen bestätigt hat, im Internet nur, wenn dort der Code der
  Person liegt; jede Auflösung und Weiterleitung wird neu geprüft (DNS-Rebinding), jede Entscheidung vorher protokolliert. Die
  Bytes von außen liest allein eine Zelle ohne Netz, Dateien und Kernrecht. **Restrisiko:** Im eigenen Netz bestätigt der
  Verwalter selbst, dass ihm der Rechner gehört (`integration/ultar-prueffreigabe.md`).
- **Rücknahme:** `agent.undo` nur für Änderungen mit bekanntem Gegenteil, nur im Arbeitsspeicher (30 min), nur wenn der
  Zustand noch so ist, wie der Helfer ihn hinterließ; der Rest steht im Audit als nicht umkehrbar.

## 8. Angriffsflächen-Inventar (OFFEN-PLAN 7.30 b)

Stand 19.12.2026. Je Fläche, was sie prüft: ein Fuzzer (`tools/fuzz/fuzz_targets/`, Job fuzz), ein Tor (QEMU-Skript in
`tools/kern-test/`, Kern-Job) oder Tests auf dem Linux-Wirt – und was offen bleibt. Die Angreifer im Einzelnen stehen
in [`security/THREAT-MODEL.md`](security/THREAT-MODEL.md) (SA-1, zehn Angreifermodelle); beide Dateien zusammen sind das
eine Bedrohungsmodell, Abweichungen gelten als Fehler dieses Abschnitts.

| Fläche | Fuzzer / Tor / Test | Offen (Nummer) |
|---|---|---|
| Systemaufrufe (Ring 3 → Kern) | `sysfuzz.sh` (Kern-Fuzzer im QEMU), `rechtetest`, `grenztest`, `schutztest` (seit 21.12.2026 auch Priorität fremder Prozesse, NICE/RTPRIO, FSIZE bei `ftruncate`, `PR_SET_SPECULATION_CTRL`), Systemaufruf-Filter für jeden Dienst (seit 21.12.2026 `launcher`/`foreign` mit Profil `cell`) und jede Zelle, Zähler `/proc/ultar/sysfilter` | Argumentregeln nur in Zellen, nicht für Dienste (7.13); Lauf am Gerät (7.13, 7.15) |
| Geräte-Handle `/dev/ultar/pci` | `pci-griff.sh` (Rechte, Gerätefenster, Konfigurationsschreiben, Abbildungen, DMA, Absturz, DMA-Fehlersturm mit und ohne FLR), `iommu-fehler.sh`, `amd-vi.sh` | Fehlerklassen je Treiber in einem Tor (7.27 b–d) |
| Bus-Nachrichten (`ultar-busd`) | Unit- und Dienst-Tests (Richtlinie, Identität); Fuzzer `bus` (Rahmen, Umschlag, Routing mit Richtlinie; Herkunft, Berechtigung und Empfänger je Schritt geprüft – Linux 20.12.2026, Zweig `offen/7.30-fuzz-bus-usb`) | Sockel, Anmeldung und Deskriptor-Weitergabe nicht im Fuzzer (nur Tests) |
| Netz eingehend | Brandmauer `drivers/kernel/firewall` (Host-Tests), `angriff-test.sh` (seit HW-13 auch 3000 halboffene Verbindungen mit RST wie `nmap -sS`, N-12), Fuzzer `netproto`; Fuzzer `netlink` (`rtnl.rs`, `genl.rs`/nl80211 des Kerns mit WLAN-Ereignissen; Antworten je Nachricht und Attribut geprüft – Linux 20.12.2026, kein Fund) | Netlink im Fuzzer über Ersatzteile für Prozess, Warteschlange und WLAN-Karte, nicht im laufenden Kern |
| Dateisysteme, Archive | Fuzzer `ext4`, `exfat`, `ntfs`, `lvm`, `rar`; `ext4-durable.sh`, `zell-ext4.sh` | ext4-Abbilder als Ganzes im Kern (nur der Parser ist gefuzzt) |
| Medien | `medien-fuzz.sh` | – |
| Pakete, Store | Fuzzer `pkg`; Store-Tests (manipulierte und unsignierte Antworten, Widerruf) | – |
| Update, Lieferung | Fuzzer `verity`, `loader`; `ab-test.sh` (Stromausfall, Rückfall, Teil H: manipuliertes, fremd signiertes, älteres Bündel abgelehnt); `ultar-update`-Tests (`protection.rs`, `verify_failures.rs`); `sign-chain-staging.sh` | Wurzel = Online-Schlüssel bis zur Zeremonie (7.26 a, B32) |
| Start, Schlüssel | `secureboot.sh` (auch dbx-Sperre und db-Rotation), `startbild-signatur.sh`, `seal-e2e.sh` (TIS und CRB, geordnetes Ende per `TPM2_Shutdown`), `panik-test.sh`; Secure Boot mit eigenen Schlüsseln am Beelink G1 (19.12.2026, `STAND.md` 1.1f) | Versiegelung und `TPM2_Shutdown` mit dem TPM des Geräts (7.26 c) |
| Helfer-Agent | `ultar-agentd`-Tests (`grant.rs`, `injection.rs`), `ultar-settingsd`-Tests (keine Selbsterweiterung) | Täuschung der Person in den Worten des Modells (Restrisiko) |
| Prüfmodus für eigene Anwendungen | `ultar-prueffreigabe` `tests/gate.rs`, `ultar-apptestd` (echte Zelle gegen ein Übungsziel mit fremden Antworten, Weiterleitungen, Riesenseiten), Schritt in `dienste-e2e.sh` | kein Fuzzer für HTTP- und Zertifikatsleser der Zelle; Lauf am Gerät (5.16) |
| Entwicklerzugang SSH | `ssh-e2e.sh` | Vor-Anmelde-Teil von `russh` mit Rechten (Abschnitt 6) |
| Fremd-Apps (Windows, Android, Linux) | `wine-kern.sh`, `foreign-e2e.sh`, `zell-netz-e2e.sh`, `launcher-e2e.sh` | – |
| USB-Peripherie | `usb-treiber.sh`, `bt-e2e.sh`; Fuzzer `usb` (Deskriptoren, HID, Ströme in `ultar-usbtreiber`, `ultar-uac`, HID-Leser des Kerns – Linux 20.12.2026; fand N-11) | übrige Deskriptor-Leser des Kerntreibers `gen_xhci` (`parse_descs`, UVC, CDC-ECM `mac_string_index`, DisplayLink `identity`) hängen an der Hardware-Datei und sind nicht gefuzzt; am 20.12.2026 durchgesehen: jede Länge gegen den Rest des Deskriptors geprüft, Listen durch den 4-KiB-Puffer begrenzt; die gleichen Leser im Treiberprozess sind gefuzzt |
| Firmware, Mikrocode, Seitenkanäle | – | Restrisiko (Abschnitt 5) |
