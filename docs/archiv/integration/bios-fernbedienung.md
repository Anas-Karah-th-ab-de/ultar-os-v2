# Firmware-Menü fernbedienen – Kamera + ESP32 als Tastatur (`tools/bios-fern/`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 19.12.2026 · geprüft gegen Zweig `offen/b32-secureboot-g1` auf `main` 06c474e43 · Beleg: **Gerät** (Beelink G1,
AMI Aptio 2.22.1297, BIOS GT115T203, 19.12.2026): Secure-Boot-Schlüssel über dieses Werkzeug gelöscht und PK
eingeschrieben, Secure Boot ein- und ausgeschaltet (`secure-boot.md`, „Beelink G1: enrolment as done on 2026-12-19“)

## Zweck

Das Firmware-Menü (BIOS/UEFI-Setup) eines Testgeräts lässt sich nicht über SSH bedienen. Für Schritte dort – Secure Boot
ein/aus, Schlüssel löschen oder eintragen, Startreihenfolge – braucht es Bildschirm und Tastatur. Dieses Werkzeug gibt
beides an einen entfernten Arbeitsplatz: eine **Kamera** vor dem Bildschirm des Geräts liefert das Bild, ein **ESP32-S3**
am USB des Geräts ist dessen Tastatur und Maus. So kann eine Sitzung (Mensch oder KI) das Menü bedienen, ohne vor dem
Gerät zu sitzen. Kennwörter (Setup-Kennwort, Anmeldung) tippt **nie** das Werkzeug: die gibt der Inhaber selbst ein.

## Aufbau

| Teil | Was | Wo |
|---|---|---|
| Kamera | Logitech HD Pro Webcam C920 am Arbeitsplatz-PC, auf den Bildschirm des Geräts gerichtet | `kamera.ps1` (ffmpeg, DirectShow, 1920×1080, das 9. Bild nach dem Öffnen, damit die Belichtung steht) → `kamera.jpg` |
| HID-Brücke | ESP32-S3: UART0 über den CH343 (USB-Seriell, am PC `COM15`) nimmt Zeilen; der native USB-Anschluss steckt im Gerät und meldet sich als Tastatur + Maus „Ultar-Pruef-HID“ | Firmware `hidbridge.ino`, gebaut und aufgespielt mit `esp-bau.sh` (Arduino-CLI, Board `esp32s3`) |
| Steuerung | sendet Zeilen an die Brücke, wartet je Zeile auf `OK …` | `esp.ps1` (PowerShell; `ESP_PORT` statt `COM15`, `ESP_PAUSE` ms zwischen Tasten, Standard 350) |

Befehle der Brücke (eine Zeile, Antwort `OK <zeile>`): `T <text>` tippt Text (US-Belegung), `K <taste>[+<taste>]`
drückt Tasten (`enter`, `esc`, `tab`, `bs`, `del`, `space`, `up`/`down`/`left`/`right`, `f1`–`f12`, `ctrl`, `alt`,
`shift`, `super`, ein Zeichen), `M dx dy` bewegt die Maus, `C [l|r]` klickt, `D` doppelklickt, `W n` scrollt, `P`
antwortet nur. In `esp.ps1` wiederholt `"K down*3"` eine Zeile dreimal.

**Ablauf**

1. Gerät ins Firmware-Menü bringen: aus einem laufenden Linux `systemctl reboot --firmware-setup` (über SSH), sonst
   beim Einschalten `K del` wiederholt senden.
2. Bild holen (`kamera.ps1`), lesen, Tasten senden (`esp.ps1 "K right*2" "K down*2" "K enter"`), wieder ein Bild –
   jeder Schritt wird am Bild geprüft, nie blind mehrere Menüs weit.
3. Ändern nur mit einem Bild der Abfrage davor (welcher Dialog, welche Taste markiert); bei einer unerwarteten Abfrage
   abbrechen (`K esc`) statt raten.
4. Speichern mit `K f4` + `K enter` („Save configuration and exit“), danach am Bild oder per SSH prüfen, dass der
   Wert gilt (z. B. `mokutil --sb-state`, `efi-readvar`).

## Verhalten und Grenzen

* Das Bild ist eine Momentaufnahme; ein Dialog, der nach dem Bild erscheint, fehlt darin. Nach jedem Tastendruck, der
  einen Dialog öffnen kann, 1–3 s warten.
* Die Brücke tippt nur, was die US-Belegung kennt (keine Umlaute, kein Arabisch).
* Ein Setup- oder Anmeldekennwort tippt das Werkzeug nicht; der Inhaber gibt es am Gerät ein.
* Die Brücke ist eine echte Tastatur am Gerät: wer `COM15` öffnen kann, bedient das Gerät. Sie bleibt nur gesteckt,
  solange sie gebraucht wird, oder am Prüfgerät im Labor.

## Prüfung

| Prüfung | Ergebnis |
|---|---|
| `esp.ps1 P` | 19.12.2026: Antwort `OK P` |
| Kamerabild des laufenden Ubuntu und des AMI-Setups | 19.12.2026: Menütexte lesbar (Main, Security, Secure Boot, Expert Key Management, Dateiauswahl) |
| Secure-Boot-Einrichtung am Beelink G1 über dieses Werkzeug | 19.12.2026: Setup-Modus, Factory Key Provision aus, PK aus Datei, Secure Boot ein – jeder Schritt am Bild und danach per `efi-readvar` belegt (`secure-boot.md`) |

## Offen

* OFFEN-PLAN B32

## Verlauf

* 19.12.2026: aus den Skripten der Hardware-Prüfung (`ultar-pruefung\esp`, 12.12.) in das Repo übernommen, mit
  Kamera-Skript und Anleitung; zuerst für die Secure-Boot-Einrichtung am G1 benutzt.
