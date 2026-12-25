# Start, Update und Secure Boot

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 und PR #236 · Für: Entwickler, Verantwortliche für Startkette und Updates

## Zweck

Nur unveränderte, vom Herausgeber signierte Software startet. Ein misslungenes Update darf ein Gerät nie unbrauchbar machen.

## Aufbau der Platte

| Partition | Inhalt | Schreibt |
|---|---|---|
| `ULTAR-EFI` | Lader `\EFI\BOOT\BOOTX64.EFI`, Rettungssystem `\EFI\ULTAR\RESCUE.EFI` | Installer |
| `ULTAR-BOOTCTL` | Slot-Tabelle in zwei Kopien, Datensatz je Slot | Installer, Lader, Update |
| `ultar-kernel-a`, `ultar-kernel-b` | Kern mit Signatur | Installer, Update |
| `ultar-system-a`, `ultar-system-b` | Systempartition, nur lesend | Installer, Update |
| `ultar-data` | verschlüsselte Daten, gemeinsam für beide Slots | System |

## Vertrauenskette

```mermaid
flowchart LR
  FW["Firmware<br/>db"] -->|Authenticode| L["Lader"]
  L -->|"Ed25519, Zertifikat der Offline-Wurzel"| K["Kern, Rettung"]
  K -->|"signierter Hash-Baum"| S["Systempartition"]
  L -->|"PCR 9"| T["TPM"]
  T -->|"PCR 0/2/4/7 und PIN"| D["Datenschlüssel"]
```

- Der Lader verweigert Kerne unter der **Rückfallgrenze**. Sie steht in einer UEFI-Variable und im TPM; es gilt der höhere Wert.
  Das TPM übernimmt eine neue Grenze sofort ganz (QEMU, 24.12.2026). Am Referenzgerät stand sie am 25.12.2026 nach der Installation
  richtig im Sicherheitsbaustein (Intel PTT, `tools/kern-test/tpmnv.py --geraet`).
- Der Kern hängt die Systempartition nur geprüft ein, jeder 4-KiB-Block einzeln.
- Ein Messfehler mit vorhandenem TPM verhindert den Start.

## Ablauf eines Updates

1. `ultar-updated` lädt das Bündel und prüft Signatur, Kanal und Fassung, bevor etwas geschrieben wird.
2. Er schreibt in den nicht laufenden Slot und merkt ihn für einen Probestart vor.
3. Meldet sich das neue System gesund, wird es bestätigt und die Grenze angehoben.
4. Nach drei Fehlstarts startet der Lader den alten Slot; ist keiner startbar, das Rettungssystem.

**Von selbst:** Der Dienst ruht und wird jede Stunde, durch einen Aufruf oder ein eingestecktes Laufwerk geweckt. Ist „System automatisch
aktualisieren“ an (`updates.auto_system`, ab Werk), sucht, lädt und schreibt er Updates im Zeitfenster, ab Werk 02:00 bis 05:00 Uhr **UTC** (die
Einstellung nennt die Weltzeit nicht, OFFEN-PLAN 2.24), und nie über getaktete Verbindungen, solange das nicht erlaubt ist. Neu gestartet wird nur
mit der Person. In der Version 0.9.9 lief das nie (N-127). Beleg: Linux, 24.12.2026 (`ultar-update/tests/quiet.rs`); am Gerät offen.

## Wann das Gerät von selbst sucht

Von selbst sucht, lädt und installiert das Gerät nur im **Zeitfenster**, ab Werk 02:00–05:00, und nur über ein Netz ohne Volumengrenze.
Neu gestartet wird nie von selbst. Das Fenster gilt in der Ortszeit des Geräts, also nach der Zeitzone der Einstellungen
(`datetime.timezone.name`): für das System (`ultar-updated`) wie für die Apps (Store). Beide rechnen mit `ultar_i18n::daily`; die Seite
„Updates“ und `uupdate policy` nennen die Zone.

| Zeitumstellung | Fenster an diesem Tag (Beispiel Berlin) |
|---|---|
| Eine Stunde fehlt | 02:00–05:00 beginnt um 03:00. Läge es ganz in der fehlenden Stunde, beginnt es mit der Umstellung und dauert so lange wie sonst |
| Eine Stunde kommt doppelt | 02:00–05:00 beginnt beim ersten 02:00 und dauert vier Stunden; 02:10–02:50 gilt nur beim ersten Mal |

`ultar-updated` schläft zwischen zwei Läufen bis zu einer Stunde. Ist das Fenster, auch durch die Umstellung, kürzer, bleibt er dafür wach.
Die Zone liegt neben der Regel in der Datei `policy.zone`: So liest die vorige Fassung nach einem Rückfall die Regel weiter.

## Eigene Secure-Boot-Schlüssel eintragen

1. Schlüssel erzeugen: `tools/secureboot/sb.sh` (PK, KEK, db). PK und KEK bleiben offline.
2. Vorhandene Schlüssel der Firmware sichern.
3. In der Firmware PK, KEK und db eintragen, Secure Boot einschalten.
4. Gegenprobe: Ein unsigniertes EFI-Programm muss abgewiesen werden.

Der Ablauf für das Referenzgerät samt Firmware-Eigenheiten steht in [secure-boot.md](../archiv/integration/secure-boot.md).

## Gerätekennung

Jede Installation hat ein zufälliges Geheimnis. Daraus entstehen der Gerätecode (`UGK-…`) und eine eigene Kennung je App. Mit TPM liegt das
Geheimnis verschlüsselt auf der Platte, und den Schlüssel dazu hält nur das TPM dieses Rechners: Eine Kopie der Platte öffnet es nicht. Der
Code ist ein Name, kein Beweis. Für verkaufte Geräte stellt `tools/fertigung` eine Urkunde aus; dafür fehlt die Hersteller-Wurzel des Inhabers.
Beleg: QEMU/KVM, 25.12.2026 (21 Prüfungen über neun Starts); Gerät offen (OFFEN-PLAN 7.17).

## Fallstricke

| Fall | Folge | Vermeiden |
|---|---|---|
| Laborkern mit höherer Fassung über älterem System gestartet | Grenze steigt dauerhaft, das Gerät verweigert sein eigenes System | Fassung von Kern und System vor dem Start vergleichen |
| Lader von vor dem 23.12.2026 | lehnt neue Kerne ab | Neuinstallation |
| Laborabbild ausliefern | Entwicklungsschlüssel im Gerät | `tools/release/vps/release-guard.sh` verweigert die Veröffentlichung |

## Grenzen

Das Update ersetzt den Lader nicht. Neue Wurzeln und Sperrlisten für Startschlüssel brauchen deshalb einen neuen Lader. Verity und
Update-Bündel tragen noch denselben Online-Schlüssel (OFFEN-PLAN 7.34).

## Prüfen

```bash
cargo test -p ultar-i18n daily        # Zeitfenster in Ortszeit, beide Umstellungen
tools/kern-test/ab-test.sh            # Update, Rückfall, Rettung
tools/kern-test/secureboot.sh         # Secure Boot und TPM in QEMU
tools/kern-test/seal-e2e.sh           # Datenschlüssel im TPM
tools/kern-test/ident-tpm.sh          # Gerätekennung im TPM
tools/kern-test/lebenszyklus.sh       # ganzer Ablauf auf einer Platte
tools/geraet-lebenszyklus/            # derselbe Ablauf am Gerät
```

Weitere Phasen am Gerät: `geraet` misst Kern, Schutz, Netz und Modell ohne Person am Gerät. `sitzung` öffnet für höchstens sechs Stunden SSH
mit einem Schlüssel und Fernsteuerung; Aufträge laufen dabei als root. Danach wird der Zugang zurückgenommen.

Handgriffe am Schreibtisch fährt `tools/geraet-oberflaeche/bedienen.py` nach einer Liste (`ablaeufe/*.txt`): Es klickt nach Text, den die
Texterkennung des Geräts liest, tippt und urteilt je Schritt. Dieselbe Liste läuft vorher in einer VM mit dem Gerätepaket.

Fehlt am Gerät eine Kamera, ein Headset, eine Bluetooth-Tastatur, ein WLAN zum Prüfen oder die Hand für das Firmware-Menü, springt ein selbst gebautes
Prüfgerät ein, ein ESP32-S3 (`tools/bios-fern/pruefgeraet`). Sein USB steckt im Gerät, seine serielle Leitung am PC, der es mit
`tools/bios-fern/esp.ps1` steuert; im Ablauf heißt der Schritt `esp <befehl>`. Fertige Abläufe: `kamera.txt`, `ton.txt`, `bluetooth.txt`, `wlan.txt`.

| Befehl | Wirkung |
|---|---|
| `T <text>`, `K <taste+taste>`, `M <dx> <dy>`, `C`, `D`, `W`, `P` | tippen, Tasten, Maus, Rad (US-Belegung); `P` antwortet nur |
| `U 0`, `U 1`, `U 2`, `U 3` | am USB: nur Tastatur und Maus; dazu eine Kamera mit Mikrofon (MJPEG); dieselbe nur mit unkomprimierten Bildern; ein Headset |
| `J <bild.jpg>`, `J 0` | Bild vor die Linse (`tools/bios-fern/bild.py` macht es aus Text, Ziffern oder einem Foto); Testbild mit laufender Nummer |
| `BT AN`, `BT AUS`, `BT WEG` | LE-Tastatur mit Maus: an, aus, ohne Abschied verstummt |
| `BT ART tastatur\|einfach`, `BT PIN <zahl>`, `BT VERGISS`, `BT STAND`, `BT T …` | koppeln mit Zahl oder nur mit Rückfrage; Kopplungen löschen; Stand; tippen wie oben |
| `BT ADRESSE fest\|privat` | immer dieselbe Adresse; gekoppelt alle zehn Sekunden eine andere, die nur ein gekoppelter Rechner auflösen kann |
| `TON STAND`, `TON HZ <20-7000>` | was im Headset ankommt (Pegel, Höhe, Aussetzer) und ob jemand aufnimmt; Höhe des Tons, den sein Mikrofon liefert |
| `WLAN NETZ <kennwort\|-> <name>`, `WLAN AN`, `WLAN AUS` | eigener Zugangspunkt (2,4 GHz, 802.11n) mit DHCP, DNS und Seiten; `-`: ohne Kennwort |
| `WLAN ART wpa2\|wpa3\|gemischt`, `KANAL <1-13> [40]`, `PUNKT <0-9>`, `LEISTUNG <2-20>` | Schutz; Kanal und Breite; andere Kennung (BSSID); dBm |
| `WLAN GAST <kennwort> <name>`, `WLAN SUCHE <name>` | tritt einem fremden Netz bei; sieht nach, ob es in der Luft ist |
| `WLAN HOLE <adresse>`, `WLAN RUF <adresse> <port> [text]`, `WLAN STAND` | lädt eine Seite; baut eine Verbindung auf; Gäste, Zähler, Zustand |
| `WLAN SEITEN [NEU]` | welcher Gast welche Seite wie oft geholt hat; von vorn zählen. Seine Seiten erlauben jedem, sie zu lesen: Hält etwas eine fremde Webseite davon ab, ist es der Browser |

`pruefgeraet/bauen.sh` baut die Firmware mit ESP-IDF 5.5, `esptool` spielt sie auf. Einstellung und Kopplungen überstehen einen Neustart. Kennwörter
tippt das Prüfgerät nicht; das seines WLAN ist ein Wegwerfkennwort. Sein Zugangspunkt beantwortet jeden Namen mit sich selbst: Für den Gast sieht das
wie Internet aus, ist aber keines. 5 GHz, 802.11ac und zwei Zugangspunkte zugleich kann es nicht.

## Vertiefung im Archiv

[A/B-Start und Formate](../archiv/integration/boot-ab.md) · [Secure Boot](../archiv/integration/secure-boot.md) ·
[Verity](../archiv/integration/verity-start.md) · [Installer](../archiv/integration/installer-boot.md) ·
[Gerätekennung](../archiv/DEVICE-IDENTITY.md) · [Format des Update-Bündels](../archiv/SYSTEM-UPDATE.md)
