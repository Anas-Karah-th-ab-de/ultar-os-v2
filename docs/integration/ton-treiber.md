# Ton-Controller als Prozess (`ultar-tontreiber`)

Stand: 25.12.2026 (Lage des Tons, 8.4; Aufnahme bei AC'97, 4.22: Zweig `offen/w4-treiber`) / 23.12.2026 (stillstehende Ausgabe, Zweig `offen/prod-treiber`, QEMU/KVM) / 18.12.2026 · geprüft gegen Zweig `claude/project-thread-03egpq` (TR-7) auf `main` d2ea4c8b, AC'97 gegen Zweig `claude/project-thread-cb11up` (18.12.) · Beleg: **QEMU/TCG lokal** 17./18.12.2026 (`tools/kern-test/ton-treiber.sh`: `TON-TREIBER: ALLES OK`); CI-Lauf und Gerät offen.

## Zweck

Der HDA-Treiber des Kerns (`kernel/ultar-kern/src/drivers/gen_hda.rs` samt `gen_hda/strom.rs` und `irq.rs`) spricht in
Ring 0 mit dem Codec, durchsucht dessen Knotengraph nach dem Weg Pin ← DAC und schreibt Pufferlisten, die der
Controller per DMA liest. Ein Fehler dort trifft den ganzen Kern (SECURITY-AUDIT V-07). `ultar-tontreiber` treibt den
Controller stattdessen als Prozess über das Geräte-Handle `/dev/ultar/pci` (`pci-griff.md`): Register, DMA-Puffer
in der Domäne des Controllers und seine Unterbrechung; ein Fehler beendet den Prozess, nicht den Kern.

Die Programme merken davon nichts: `/dev/ultar/pcm` bleibt der Knoten des Kerns (Recht `sound`, ein Öffner,
48 kHz / 16 Bit / Stereo, `pcm-mono`), nur liegen hinter ihm jetzt die Ringe des Prozesses statt die des Kerntreibers.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Regeln ohne `unsafe` | `system/services/ultar-tontreiber/src/lib.rs` | Befehlswort, Verbindungslisten (Bereiche aufgelöst, höchstens 64 Einträge), Rang der Ausgabe-Pins (Lautsprecher, Kopfhörer, Line-Out), Größe der Befehlsringe, Lage von Karte und Programm im Ring (`Pos`: 50 ms Stille nach Rückstand, höchstens 120 ms Vorlauf, beim Lesen geht das Älteste verloren) |
| AC'97 (18.12.) | `src/ac97.rs`, Regeln `ac97_position`/`ac97_last` in `lib.rs` | Klasse 04/01 (Intel-ICH-Busmaster, QEMU `AC97`), Ausgabe und seit 25.12.2026 Aufnahme (Mikrofon) mit 48 kHz wie `gen-ac97`: AC-Link aus dem Kaltstart, Codec auf 0 dB, je Richtung eine Pufferliste 32 × 2 KiB über einen Ring von 64 KiB (`Engine`); hielt der Busmaster an, zählen die Lagen am Anfang des Rings weiter (`Pos::again`); Register über die Portaufrufe des Handles (`UPCI_PORT_IN/OUT`), Meldung je Eintrag über die Leitungsunterbrechung (ohne sie schaut der Prozess alle 5 ms); Puffer über 4 GiB abgelehnt (der Busmaster adressiert 32 Bit) |
| Controller | `src/hda.rs` | BAR 0, Reset (CRST), CORB/RIRB in einer DMA-Seite, Befehle mit Frist 100 ms, ein Ausgabe- und ein Eingabestrom als Ring von 64 KiB mit acht Teilen (eine Meldung je 8 KiB ≈ 43 ms), Quittung der Ströme |
| Codec | `src/codec.rs` | Audio-Funktionsblock, Weg Pin ← … ← DAC und ADC ← … ← Pin (Mikrofon vor Line-In) mit Tiefe 5 und ohne Kreise, Verstärker auf 0 dB, EAPD; dieselbe Wahl wie `gen-hda` |
| Schleife | `src/main.rs` (gemeinsam über `Card` für HDA und AC'97) | Binden (Klasse 04/03, sonst 04/01), eine MSI, Brücke anmelden; je Weckruf: Ströme starten/stoppen nach `UPCI_SND_STATE`, Ausgabe aus der Brücke holen, Aufnahme abgeben |
| HAL | `system/hal/ultar-hal-pci/src/ton.rs` | `snd_attach`, `snd_open`, `snd_fetch`, `snd_deliver`, Bit `SND_PENDING` (1<<62) der Weckmaske |
| Kern | `svcdev/pci/ton.rs` (Tonbrücke), `svcdev/pcm.rs` (Brücke vor `gen-hda`/`gen-ac97`), `svcdev/pci.rs` (Weiterleitung, Abbau), `drivers/mod.rs` `user_mode`, `svcdev/pci/window.rs` `ANY_SOUND` | Abgabe des Controllers, Warteschlangen zwischen Knoten und Prozess |
| Dienst | `rootfs/etc/ultar/services/tontreiber.toml` | uid 863, nur Recht `device_handle`, Fenster `8086:fffd` |

**Abgabe:** wie beim USB-Controller nur, wenn der Inhaber den Controller in `\ultar\treiberprozess` nennt
(`vvvv:dddd`) **und** der Kern ihn abschotten kann (eigene VT-d-Domäne und Interrupt Remapping). Fehlt die
Abschottung, bindet `gen-hda` wie bisher – ein Rechner verliert seinen Ton nicht. Der Geräteteil `fffd` im
Gerätefenster steht für jeden HDA-Controller (Klasse 04, Unterklasse 03) und seit 18.12. jeden AC'97-Controller
(04/01) des Herstellers; AC'97 gibt der Kern ebenfalls nur abgeschottet ab, sonst bindet `gen-ac97`. Die Brücke
nimmt beide Controller mit und ohne Aufnahme an (AC'97 bis 25.12.2026 nur ohne).

**Tonbrücke** (`ioctl` am gebundenen Handle):

| Aufruf | Nummer | Inhalt |
|---|---|---|
| `UPCI_SND_ATTACH` | `0x5550_430c` | Karte anmelden; Bit 0: sie nimmt auf. Ein HDA-Controller (Klasse 04/03) wird `/dev/ultar/pcm`; ein USB-Host-Controller (0c/03) die USB-Karte hinter ihm, `/dev/ultar/pcm-usb0` (Bit 1: sie hat keine Ausgabe, dann `mic-usb0`; 18.12.); sonst `EACCES`, je Platz eine Karte (`EBUSY`) |
| `UPCI_SND_FETCH` | `0x5550_430d` | `puffer \| kapazität << 48`: was ein Programm geschrieben hat (ganze Rahmen), `EAGAIN` wenn nichts wartet |
| `UPCI_SND_DELIVER` | `0x5550_430e` | `puffer \| länge << 48`: Aufnahme (ganze Rahmen, höchstens 64 KiB) |
| `UPCI_SND_STATE` | `0x5550_430f` | Bit 0: ein Programm spielt, Bit 1: es nimmt auf (seit 25.12.; vorher hieß 1 „jemand hält den Knoten“) – nur dieser Strom läuft |
| `UPCI_SND_DETACH` | `0x5550_4316` | die Karte ist weg (USB-Karte abgezogen, 18.12.): ihr Knoten verschwindet, ein Programm daran liest `ENODEV` |
| `UPCI_SND_POSITION` | `0x5550_432d` | Adresse von vier `u64` (Frames seit dem Start der Ströme): Platz des nächsten Frames, gespielt, aufgenommen, abgegeben; nach jeder Runde (25.12.) |

**Richtungen** (25.12.2026): wer den Knoten öffnet, bekommt nur, was er verlangt – zum Schreiben geöffnet läuft die Ausgabe, zum Lesen
das Mikrofon, zu beidem beides; jede Richtung hat einen Halter für sich (`EBUSY` nur für die schon vergebene), Lesen
an einem Knoten, der nur spielt, ist `EBADF` (`ultar_ringe::richtung::Dirs`, `svcdev/pcm.rs`). Vorher startete jedes Öffnen beide
Ströme: ein Mikrofon lief, sobald jemand spielte. Das gilt für `gen-hda`, `gen-ac97`, den USB-Ton im Kern und die
Treiberprozesse (Bits von `UPCI_SND_STATE`). `pcmtest` prüft es am Knoten (`directions`).

**Lage des Tons** (25.12.2026): `ioctl` `PCM_POSITION` (`0x5550_5001`) am Knoten gibt vier `u64` in Frames seit dem Öffnen –
den Platz, den der nächste geschriebene Frame bekommt (Stille des Treibers zählt mit), gespielt, aufgenommen, gelesen.
Die Kerntreiber lesen dafür LPIB (HDA), CIV/PICB (AC'97) oder zählen ihre Pakete (USB); hinter einem Treiberprozess
rechnet der Kern aus dessen letzter Meldung, den eigenen Warteschlangen und der Zeit seither (höchstens 100 ms: ein
stehender Prozess lässt die Lage nicht weglaufen). `EAGAIN`, solange der Prozess noch nichts gemeldet hat.
`written − played` ist, was noch kommt, `played − recorded` verbindet Lautsprecher und Mikrofon (`ultar-audiod.md`).

Bit 62 der `read`-Maske weckt den Prozess, wenn ein Programm öffnet, schließt oder schreibt; die Meldungen der Ströme
wecken ihn über die MSI. Die Warteschlange vor dem Prozess fasst 80 ms, der Prozess läuft höchstens 120 ms vor der
Karte – zusammen die 200 ms, die der Knoten vorher zusagte (`pcmtest` misst dieselbe Rate wie mit `gen-hda`). Die
Aufnahme fasst ≈ 341 ms; ein Leser, der weiter zurückfällt, verliert das Älteste (gezählt als `verworfen`).

## Verhalten und Grenzen

* Die Karte überlebt ihren Prozess: ohne Treiber bleibt `/dev/ultar/pcm`, `open` gibt `ENODEV`; der neu gestartete
  Prozess meldet sich an und startet die Ströme, wenn ein Programm den Knoten noch hält (dessen Schreiben wartet so
  lange – nicht in QEMU geprüft, siehe Offen).
* Was über die Brücke geht, sind Abtastwerte: der Kern prüft nur Längen und ganze Rahmen. Der Prozess sieht, was
  Programme abspielen, und liefert, was das Mikrofon aufnimmt – wie jeder Tontreiber; mehr Rechte als `device_handle`
  braucht er nicht, und die Brücke nimmt nur ein HDA-Controller an.
* Antworten des Codecs sind begrenzt: Suchtiefe 5, keine Kreise, Verbindungslisten höchstens 64 Einträge, Knotenbereich
  aus dem Funktionsblock. Ein Controller, der alle Bits gesetzt liest oder sein CRST verliert, beendet den Prozess.
* Der Konsolenbefehl `ton` (Prüfton im Kern) gilt nur für `gen-hda`; mit Treiberprozess meldet er „keine Tonausgabe“ –
  Prüfton dann über `/dev/ultar/pcm` (`pcmtest`).
* Ein Controller, ein Codec (der erste mit Ausgabeweg), ein Ausgabe- und ein Eingabestrom, nur 48 kHz / 16 Bit /
  Stereo – wie `gen-hda`. HDMI-Ton der Grafik und mehrere Karten fehlen auch dort.

* **Ausgabe steht still** (23.12.2026): bewegt sich die Position eines laufenden Stroms 1 s lang nicht (die Karte erreicht
  ihre Pufferliste nicht mehr), endet der Treiber mit „ausgabe steht still“ und wird neu gestartet (`lib.rs` `Progress`). Die
  Karte weckt dann niemanden mehr; nachgesehen wird deshalb auch, wenn das Programm den Knoten schließt.
* **LPIB geprüft auf den Fehler des AC'97** (Lage aus zwei nicht zusammen gelesenen Registern, 23.12.2026): HDA liest die
  Lage aus einem einzigen 32-Bit-Register, im Kern (`gen_hda/strom.rs`) wie im Prozess; der Fehler kann dort nicht auftreten.

## Prüfung

`IMG=1 bash scripts/build-kern.sh`, dann `bash tools/kern-test/ton-treiber.sh` (Tor in `tools/kern-test/ci.sh`):
QEMU `intel-hda` + `hda-duplex` hinter `intel-iommu` mit Remapping; `/bin/tonproz` prüft im Gast die Brücke und den
Absturz, `pcmtest` (`ultar-call`) den Ton.

| Was | Ergebnis 17.12.2026 (QEMU/TCG lokal) |
|---|---|
| Abgabe und Start mit nur `device_handle` | Controller gebunden, Brücke „ausgabe und eingabe“, Codec 0 `1af4:0022`: Pin 3 ← DAC 2, Pin 5 → ADC 4 |
| `pcmtest` (2 s 440 Hz, Aufnahme zugleich) | 51 923 Rahmen/s geschrieben (Kerntreiber: 52 144), 380 424 Byte aufgenommen: `PCM: ALLES OK` |
| zweiter Binder | `EBUSY`, solange der Prozess hält |
| `SIGKILL` an den Treiber | Karte „ohne-treiber“, Controller frei („bus-master aus, meldungen aus“), `open` → `ENODEV`; Neustart übernimmt, `pcmtest` wieder grün |
| QEMU-Ausgabe als WAV | 440 Hz in dem, was die Karte gespielt hat (72 577 laute Rahmen) |
| Gegenprobe ohne IOMMU, Schalter gesetzt | `gen-hda` behält den Controller, Prozess endet mit „nichts zu tun“, `pcmtest` über den Kerntreiber grün |
| AC'97 (QEMU `AC97` 8086:2415 hinter VT-d, 18.12.2026) | Brücke „nur ausgabe“, Leitungsunterbrechung; `pcmtest --output-only` zweimal grün, 440 Hz in der WAV-Datei von QEMU; zweiter Binder `EBUSY`; `SIGKILL`: Karte ohne Treiber, Neustart übernimmt; ohne IOMMU behält `gen-ac97` den Controller |
| AC'97 in beide Richtungen (25.12.2026, Stand 9f998d248, QEMU am G1 ohne KVM) | als Prozess hinter VT-d und als `gen-ac97` ohne IOMMU: `pcmtest` spielt und nimmt zugleich auf, `PCM: ALLES OK`; aufgenommen wird Stille, mehr liefert QEMU ohne Mikrofon nicht |

CI unter KVM (main-Läufe 17.12.2026 bis `55b7f091`): `TON-TREIBER: ALLES OK`. Mit TR-9 (#168, CI-Lauf von PR #170) rot, weil das
64-MiB-Startabbild der CI (dort mit Compositor und busybox) voll war: `mcopy` brach mit „Disk full“ vor `pcmtest` ab,
auch `devd-qemu.sh` traf es. Seit dem Nachzug baut `scripts/build-kern.sh` das Abbild mit 128 MiB, und das Tor meldet
einen gescheiterten Kopiervorgang als eigenen Fehler (17.12.2026 lokal: Ton-Tor und `DEVD-QEMU: ALLES OK`).

Ausreißer unter KVM (OFFEN-PLAN 7.28, 20./21.12.2026: „PCM: ALLES OK (x1, erwartet 2)“, „ohne iommu: PCM: ALLES OK“ fehlt): nicht der Ton, sondern die Uhr des Kerns. `pcmtest` misst das Tempo der Karte an `CLOCK_MONOTONIC`; die TSC-Eichung an PIT-Kanal 2 lag auf einem belasteten KVM-Rechner bis 66 % zu hoch (rote Starts: 3902–6110 statt 3686 MHz), die Uhr lief entsprechend langsam, `pcmtest` sah bis 84 000 Rahmen/s. Seit 21.12. eicht der Kern mit Fehlerschranke (`kernel/ultar-kern/src/arch/tsc.rs`, Zeile `[tsc] … geeicht: …` im Startprotokoll), und das Tor verlangt in allen fünf Starts dieselbe Rate (höchstens 2 % Abstand). Gegenprobe am Bau-Rechner unter Volllast (30 Starts `pcmtest` über `gen-hda`, KVM): ohne Behebung 13 rot, mit 0 rot (Takt 3686,28–3686,38 MHz, Schranke 74–139 ppm).

Rechner-Tests: `cargo test -p ultar-tontreiber` (Befehlswort, Verbindungslisten auch bei feindlicher Länge,
Pin-Rang, Ringgrößen, Lage im Ring bei Rückstand und Überlauf, Ringstücke, AC'97-Lage aus CIV/PICB und LVI).

## Offen

* CI-Lauf unter KVM mit dem 128-MiB-Abbild; echte Hardware (Intel-HDA am Beelink) – dort mit Abbild, `ultar-init` und Dienst
  `tontreiber`, Lautsprecher und Mikrofon, Klinke ein/aus (Pin-Sense ist auch in `gen-hda` nicht gebaut).
* USB-Tonkarten hinter einem USB-Controller als Prozess nutzen dieselbe Brücke (zweiter Platz, `usb-treiber.md`).
* Neustart des Treibers, während ein Programm spielt (Knoten bleibt offen), nicht automatisch geprüft.
* AC'97: nur in QEMU belegt; echte ICH-Controller vor PCI 2.3 kennen das Abschalten der Leitung nicht, dann schaut
  der Prozess alle 5 ms (geschrieben, nicht geprüft). AC'97 anderer Hersteller (SiS, nVidia, AMD) liegt nicht im
  Fenster `8086:fffd` des Dienstes; die Konsole (`treiberprozess`) nimmt sie mit ihrer Kennung.
* Erst nach dem Gerät kann der Prozess Vorgabe werden (`USER_MODE_ISOLATED` für Ton); bis dahin Schalter des Inhabers.
