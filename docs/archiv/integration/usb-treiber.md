# USB-Controller als Prozess (`ultar-usbtreiber`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Kameras ohne MJPEG, Zweig `offen/w4-treiber`; Abziehen eines Sticks, Zweig `offen/w3-kern`) / 23.12.2026 (Controller ohne Antwort, Zweig `offen/prod-treiber`, QEMU/KVM) / 22.12.2026 (HWX-1, Zweig `offen/hwx1-ohne-geraet`: AX88179/RTL8153, NCM-Bündeln, Ton 24/32 Bit mit Rückmeldung; Linux) / 21.12.2026 (CDC-NCM und USB-Audio-Klasse 2.0 im Prozess, Zweig `offen/fn4-treiber`, Linux: Rechner-Tests, clippy; nicht in QEMU) / 18.12.2026 · geprüft gegen Zweig `claude/project-thread-cb11up` (TR-6; USB-Speicher TR-9; USB-Ton, Kamera und Bluetooth 18.12.) auf `main` 77fe1061 · Beleg: **QEMU/TCG lokal** 18.12.2026 (`tools/kern-test/usb-treiber.sh`: `USB-TREIBER: ALLES OK`); CI-Lauf und Gerät offen.

## Zweck

Der xHCI-Treiber des Kerns (`kernel/ultar-kern/src/drivers/gen_xhci.rs` samt Klassentreibern, rund 4 500 Zeilen,
45 `unsafe`) verarbeitet in Ring 0, was fremde USB-Geräte liefern: Ereignisse, Deskriptoren, Berichte. Ein Fehler
dort trifft den ganzen Kern (SECURITY-AUDIT V-07). `ultar-usbtreiber` treibt den Controller stattdessen als Prozess
über das Geräte-Handle `/dev/ultar/pci` (`pci-griff.md`): Register, DMA-Puffer in der Domäne des Controllers und seine
Unterbrechung; ein Fehler beendet den Prozess, nicht den Kern.

Bisher im Prozess: **Tastatur und Maus** (HID-Boot-Protokoll) an den Wurzelanschlüssen und **hinter Hubs**
(TR-4, bis fünf Ebenen), **Tabletts** und andere Zeiger mit absoluten Koordinaten (TR-6), **Netzadapter** der Standardklasse CDC-ECM und mit RNDIS (TR-5), **Sticks und Platten** (TR-9), **Tonkarten** der Audio-Klasse 1.0, **Kameras** der Video-Klasse mit MJPEG und **Bluetooth-Controller** (18.12.). Alles andere bleibt beim Kerntreiber – deshalb ist der Prozess **keine Vorgabe**, sondern ein Schalter des Inhabers.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Regeln ohne `unsafe` | `system/services/ultar-usbtreiber/src/lib.rs`, `input.rs` | TRB-Kodierung, Ereignisprüfung (`Event::valid`: Slot und Anschluss in den Grenzen des Controllers), Deskriptor-Zerlegung mit festen Obergrenzen (`interfaces`, höchstens 16), HID-Boot-Berichte → Eingabeereignisse |
| Controller | `src/xhci.rs`, `src/arena.rs` | Übernahme von der Firmware, Reset, DCBAA/Scratchpad/Befehls- und Ereignisring in einem DMA-Puffer von 128 Seiten, eine Unterbrechung, Befehle und Steuerübertragungen mit Frist |
| Geräte | `src/geraete.rs` | Anschluss zurücksetzen, Adresse, Deskriptoren, Konfiguration, Bericht-Endpunkt; je Gerät ein virtuelles Eingabegerät; Abziehen gibt Slot und Seiten zurück |
| Tablett | `src/hid.rs` (Regeln ohne `unsafe`: HID-Berichtsdeskriptor, soweit ein absoluter Zeiger ihn braucht), `src/tablett.rs` | Berichtsdeskriptor lesen; Tasten, X, Y und Rad nach ihrer Lage im Bericht als virtuelles Tablett („USB-Tablett (Treiberprozess)“) |
| Hubs | `src/hub.rs` (Regeln ohne `unsafe`: Lage im Baum, Hub-Deskriptor, Statuswörter), `src/hubs.rs` | Hub dem Controller melden, Anschlüsse einschalten, Geräte zurücksetzen und anbinden; der Status-Endpunkt des Hubs meldet Änderungen, kein Abfragen im Takt |
| Netzadapter | `src/ecm.rs` (Regeln ohne `unsafe`: Funktion im Konfigurationsdeskriptor, Adresse, Meldungen, Rahmenlängen), `src/rndis.rs` (Regeln ohne `unsafe`: Nachrichten, Antworten, Rahmenkopf), `src/netz.rs` | Daten-Alternative wählen, zwei Bulk-Endpunkte, je acht Puffer für Empfang und Senden; Rahmen über die Rahmenbrücke des Handles (`UPCI_NET_*`) zum Netzstapel des Kerns und zurück |
| Tonkarte | `drivers/kernel/uac` (Regeln ohne `unsafe`, dieselben wie im Kerntreiber: Deskriptoren, Wahl von Einstellung und Rate, Paketgrößen, Umrechnung auf 48 kHz Stereo), `src/ton.rs` | isochrone Endpunkte nur, solange ein Programm in ihrer Richtung spielt oder aufnimmt (seit 25.12.2026 jede für sich, `UPCI_SND_STATE`); Ton über die Tonbrücke des Handles (`UPCI_SND_*`) zum Knoten `/dev/ultar/pcm-usb0` des Kerns und zurück |
| Kamera | `drivers/kernel/uvc` (Regeln ohne `unsafe`, dieselbe Kiste wie im Kerntreiber: Deskriptoren, Bildgröße, Einstellung, Probe/Commit, Bilder aus den Nutzlasten zusammensetzen), `src/kamera.rs` | Strom nur, solange ein Programm den Knoten hält; jedes fertige Bild über die Kamerabrücke (`UPCI_CAM_*`) zum Knoten `/dev/ultar/kamera` des Kerns |
| Bluetooth | `src/hci.rs` (Regeln ohne `unsafe`: Schnittstelle e0/01/01 und ihre drei Endpunkte, Ereignisse und ACL-Daten aus den Übertragungen zu ganzen Paketen schneiden, Aufzeichnungen zum Gerät prüfen), `src/bluetooth.rs`, `src/funktionen.rs` (Verteilung der Übertragungen an Ton, Kamera, Bluetooth) | Ereignisse (16 Übertragungen zu je einem Paket) und ACL-Daten (4 × 1 KiB) laufen, solange der Controller steckt; Befehle als Klassenanfrage auf Endpunkt 0, ACL-Daten mit vier Puffern auf Bulk OUT; alles über die Bluetooth-Brücke (`UPCI_HCI_*`) zum Knoten `/dev/ultar/hciN` des Kerns |
| Kern | `svcdev/pci/hci.rs` (Bluetooth-Brücke), `svcdev/hci.rs` (Knoten zur Brücke), `drivers/gen_xhci/bt.rs` (`reserve`: die Knotennummer des Prozesses nimmt der Kerntreiber nicht), `svcdev/pci/kamera.rs` (Kamerabrücke), `svcdev/kamera.rs` (Knoten zur Brücke, solange der Kerntreiber keine Kamera hat), `svcdev/pci.rs`, `svcdev/pci/ton.rs` (zweiter Platz für eine USB-Tonkarte, `UPCI_SND_DETACH`), `svcdev/pcm.rs` (`pcm-usb0` zur Brücke, solange der Kerntreiber keine Karte 0 hat), `svcdev/pci/netz.rs` (Anmelden einer Schnittstelle auch für einen USB-Host-Controller), `svcdev/pci/block.rs` (Anmelden einer Platte auch für einen USB-Host-Controller), `svcdev/uinput.rs` (`is_node` für `proc::lend`), `drivers/mod.rs` `user_mode`, `svcdev/pci/window.rs` `ANY_USB` | Abgabe des Controllers, Eingabe über `/dev/ultar/uinput` |
| Dienst | `rootfs/etc/ultar/services/usbtreiber.toml` | uid 862, Rechte `device_handle` und `input_inject`, Fenster `8086:fffe` und `1b36:000d` |

**Abgabe:** Der Kern überlässt einen USB-Controller nur dann einem Prozess, wenn der Inhaber ihn in
`\ultar\treiberprozess` nennt (`vvvv:dddd`) **und** der Kern ihn abschotten kann (eigene VT-d-Domäne und Interrupt
Remapping). Fehlt die Abschottung, bindet der Kerntreiber wie bisher – ein Rechner mit USB-Tastatur bleibt bedienbar –
und der Prozess endet mit Erfolg („nichts zu tun“).

**Gerätefenster:** Der Geräteteil `fffe` steht für jeden USB-Host-Controller (Klasse 0c, Unterklasse 03) des
Herstellers, so wie `ffff` für jeden Netz-Controller. Es weitet nichts: gebunden wird nur, was der Kern abgibt.

**Eingabe:** Der Prozess legt je Tastatur und Maus ein Gerät über `/dev/ultar/uinput` an („USB-Tastatur
(Treiberprozess)“, „USB-Maus (Treiberprozess)“). Der Kern nennt den Erzeuger (uid 862); Sitz und Oberfläche lassen
solche Geräte nur von den eingetragenen Kennungen zu (`devd-seat.toml` `virtual_owners`, `compositor.toml`
`--allow-virtual-owner`). Die Ratenbegrenzung des Knotens gilt auch hier. Der Prozess öffnet beim Start 16 Knoten
im Voraus (`src/eingabe.rs`): seit er eine Platte treiben kann, darf er später keine Datei mehr öffnen müssen
(siehe Speicher).

**Speicher:** Ein USB-Stick oder eine USB-Platte (Klasse 08, SCSI transparent, Bulk-Only: `src/bot.rs` Regeln,
`src/speicher.rs`) wird über die Blockbrücke des Handles eine Platte der Blockschicht des Kerns
(`block-bruecke.md`): `TEST UNIT READY`, `READ CAPACITY (10)`, dann `READ (10)`/`WRITE (10)` in Befehlen zu
höchstens 4 KiB und `SYNCHRONIZE CACHE`. Der wartende Kern lässt den Prozess auf sich laufen; dort darf er nur
Aufrufe auf dem Handle, auf seiner Ausgabe und auf schon offenen Eingabeknoten machen (`lend::may`). Deshalb
bedient die Schleife Plattenaufträge zuerst, bleibt der Prozess einfädig und sind die Eingabeknoten vorab offen.
Abgezogen (seit 24.12.2026, OFFEN-PLAN 9.10d): der Prozess meldet es dem Kern (`UPCI_BLK_DETACH`), die Einhängungen
verschwinden, Zugriffe enden sofort mit Fehler; wieder eingesteckt ist es eine neue Platte (vorher blieb die alte stehen und
lief mit gleicher Größe weiter – auch wenn es ein anderer Stick war).

**Tonkarte (18.12.):** Eine Karte der Audio-Klasse 1.0 (Headset, USB-Lautsprecher, Mikrofon) meldet der Prozess über
die Tonbrücke an; der Knoten bleibt im Kern: `/dev/ultar/pcm-usb<N>`, ohne Ausgabe `mic-usb<N>` (bis 21.12.2026 nur
`N` = 0, seither bis vier Karten über alle Controller), nie `/dev/ultar/pcm`
(sonst verdeckte ein Headset die eingebaute Karte). Rechte, ein einziger Öffner und das Format (48 kHz, 16 Bit,
Stereo) sind die des Knotens. Erst wenn ein Programm ihn öffnet, richtet der Prozess die isochronen Endpunkte ein
(ohne Fehlerwiederholung, mit der Nutzlast je Dienstintervall), wählt die Einstellungen, setzt die Rate, wo die Karte
eine Steuerung dafür hat, und hält je Richtung bis 32 Übertragungen bereit (bei Full Speed 32 ms); Pakete mehrerer
Übertragungen teilen sich eine Seite. Wiedergabe: höchstens 100 ms Vorlauf im Prozess, ohne Ton gehen Pakete mit
Stille. Aufnahme: jedes Paket wird auf 48 kHz umgerechnet und je Schleifenrunde übergeben. Schließt das Programm,
wählt der Prozess Einstellung 0 und gibt Endpunkte und Seiten frei. Abgezogen: der Prozess meldet die Karte ab
(`UPCI_SND_DETACH`), der Knoten verschwindet, ein Programm daran liest `ENODEV`. Stürzt der Prozess ab, bleibt der
Knoten ohne Treiber; der neue Prozess übernimmt ihn. Eine Karte je Controller.

**Kamera (18.12.):** Eine Kamera der Video-Klasse 1.1/1.5 – MJPEG, ohne das YUY2 oder NV12 (24.12.2026) – meldet der Prozess über die Kamerabrücke an
(`UPCI_CAM_ATTACH/STATE/DELIVER/DETACH` 0x5550_4317–1a, Bit 60 der `read`-Maske). Der Knoten bleibt im Kern:
`/dev/ultar/kamera` (320×240 für Gespräche) und `kamera-voll` (bis 1280×720), Recht `camera`, ein Öffner, je
Lesen ein ganzes Bild, nur das neueste. Erst wenn ein Programm öffnet, handelt der Prozess den Strom aus
(15 Bilder je Sekunde), wählt die Einstellung, die die verlangte Nutzlast trägt und die der Controller gewährt,
und hält 64 Übertragungen bereit; nur jede achte meldet sich mit einer Unterbrechung. Ein Bild entsteht aus den
Nutzlasten bis zum Ende-Bit oder Wechsel der Bildkennung; ein verlorenes Stück, das Fehlerbit, mehr als 1 MiB oder
kein JPEG-Anfang – bei einem unkomprimierten Bild: nicht genau seine Länge – verwerfen es. Kameras mit Bulk- statt isochronem Endpunkt
gehen seit 24.12.2026 ebenso (`Payload`: eine Nutzlast über mehrere Übertragungen). Unkomprimierte Bilder tragen einen Kopf
von 16 Byte (`UROH`, Format, Breite, Höhe; `ultar_uvc::raw`); `ultar-camerad` macht daraus JPEG. Der Kern prüft nur Länge und JPEG-Anfang oder Kopf; das Bild entschlüsselt das Programm, das
es liest. Abgezogen: abgemeldet, der Knoten verschwindet. Eine Kamera je Controller; der Kerntreiber geht vor.

**Bluetooth (18.12.):** Einen Bluetooth-Controller (Klasse e0/01/01) meldet der Prozess über die Bluetooth-Brücke
an (`UPCI_HCI_ATTACH/DELIVER/FETCH/DETACH` 0x5550_431b–1e, Bit 59 der `read`-Maske); der Kern gibt ihm eine
Knotennummer, die sein eigener Treiber nicht belegt. Der Knoten `/dev/ultar/hciN` bleibt im Kern mit Recht
`bluetooth`, einem Öffner, einer H4-Aufzeichnung je Aufruf und dem Verbot der Herstellerbefehle (OGF 0x3F, `EPERM`,
S-11). Der Kern prüft beide Richtungen: vom Prozess nur ganze Ereignisse und ACL-Daten bis 1021 Byte (sonst
`EINVAL`), zum Prozess nur, was der Knoten zuließ; beide Warteschlangen sind begrenzt (256 Aufzeichnungen und
128 KiB zum Programm, Überzähliges verworfen und gezählt; 64 zum Gerät, darüber `EAGAIN`). Anders als beim
Kerntreiber reiht `write` nur ein: einen Fehler des Geräts sieht das Programm nicht am Schreiben, sondern am
ausbleibenden Ereignis. Stirbt der Prozess, bleibt die Knotennummer; ein offener Knoten liest `ENODEV` (neue
Seriennummer), weil der nächste Prozess den Controller neu beginnt; ohne Treiber gibt `open` `ENODEV`, `write`
`EIO`. Abgezogen: abgemeldet, der Knoten verschwindet. Ein Controller je Host-Controller; Intel-Firmware lädt der
Prozess wie der Kerntreiber nicht.

**Laborstart ohne init:** `treiberprozess /bin/ultar-usbtreiber <vvvv:dddd> +eingabe` an der Kernkonsole; `+eingabe`
gibt zusätzlich `input_inject` (`Rights::INPUT_DRIVER`).

**Hubs:** Ein Gerät sitzt an einer Lage (`Place`: Wurzelanschluss, Route mit vier Bit je Ebene, Tiefe). Was ein Hub
über sich sagt, ist das Wort eines fremden Geräts: höchstens 15 Anschlüsse je Hub (mehr kann eine Route nicht
benennen), höchstens fünf Ebenen, höchstens 32 Hub-Durchsichten je Schleifenrunde. Ein langsames Gerät hinter einem
High-Speed-Hub spricht über dessen Übersetzer (TT, Slot und Anschluss im Slot-Kontext). Geht ein Hub, gehen alle
Geräte hinter ihm.

**Tablett (TR-6):** Eine HID-Schnittstelle ohne Boot-Protokoll, deren Berichtsdeskriptor X und Y als absolute Werte
beschreibt (Grafiktablett, Zeiger einer virtuellen Maschine oder eines KVM-Umschalters), wird ein virtuelles Tablett.
Der Deskriptor ist das Wort des Geräts: höchstens 512 Einträge, 16 Verwendungen je Eintrag, 8 Berichtskennungen,
Berichte bis 64 Byte; ein Feld außerhalb davon wird nicht übernommen, ein zu kurzer Bericht verworfen. Koordinaten
werden auf höchstens 65 535 Schritte je Achse gebracht. Andere HID-Geräte ohne Boot-Protokoll (Spielsteuerungen,
Medientasten, Tabletts mit Stiftdruck als eigenem Gerät) bleiben unbedient.

**Netzadapter (TR-5):** Der Prozess meldet einen CDC-ECM-Adapter über die Rahmenbrücke als Schnittstelle `ethN`
(Treibername `treiberprozess`) an; der Netzstapel bleibt im Kern, der Prozess bewegt nur Rahmen. Bietet ein Gerät
mehrere Konfigurationen (QEMUs `usb-net`: RNDIS zuerst, CDC-ECM als zweite), nimmt der Prozess die mit der
Standardklasse. Ein Gerät, das nur **RNDIS** spricht (Handy, das seine Verbindung teilt), wird über RNDIS bedient:
Start, Adresse und Paketfilter als Nachrichten über Endpunkt 0, jeder Rahmen hinter einem Kopf von 44 Byte; Längen
und Versätze aus dem Gerät werden gegen den Puffer geprüft, höchstens acht Rahmen je Übertragung. Die Option
`--rndis-zuerst` kehrt die Vorliebe um (Prüfweg an QEMUs Adapter). Bei CDC-ECM stammt die Adresse stammt aus der
Zeichenkette des Geräts (zwölf Hex-Ziffern); eine Gruppen- oder Nulladresse wird abgelehnt, das Gerät dann nicht
bedient. Rahmen von 14 bis 1518 Byte; was nicht passt, wird verworfen. Ein Adapter je Controller (die Brücke kennt
eine Schnittstelle je Handle); ein zweiter wird genannt und in Ruhe gelassen. Ohne Meldung des Adapters gilt die
Verbindung als da (wie bei Linux); die Geschwindigkeit ist die Obergrenze des USB-Anschlusses, bis der Adapter eine
nennt. Zieht man den Adapter ab oder endet der Prozess, bleibt die Schnittstelle ohne Verbindung bestehen und wird
beim nächsten Anmelden wieder übernommen.

## Verhalten und Grenzen

* Mit Schalter gehen am betroffenen Controller verloren: **Bluetooth**, USB-Netz über CDC-NCM, Tastaturen ohne Boot-Protokoll und Berührungsbildschirme mit mehreren Fingern. Der Prozess adressiert ein solches Gerät, nennt es im Protokoll („kein treiber in diesem prozess“)
  und lässt es in Ruhe.
* Der Controller wird als ganzer abgegeben; ein Teilen zwischen Kern und Prozess gibt es nicht.
* Stürzt der Prozess ab, verschwinden seine Eingabegeräte, der Kern schaltet Bus-Master und Meldungen des Controllers
  ab; der neu gestartete Prozess übernimmt ihn und findet die Geräte erneut.
* Kein USB3-Streams-Transfer, isochron nur für Tonkarten und Kameras (Bluetooth-Sprache über SCO fehlt wie im Kern), kein Energiesparen der Anschlüsse.
* Mit dem Netzadapter kann der Prozess Rahmen in den Netzstapel geben und dessen Rahmen sehen – wie jeder
  Netztreiber als Prozess; die Firewall und der Stapel des Kerns stehen dahinter. Dafür braucht er kein weiteres Recht
  als `device_handle`, aber der Kern nimmt eine Schnittstelle nur von einem Netz- oder USB-Host-Controller an.
* Was der Prozess vom Gerät liest, bleibt in ihm: Ereignisse, die nicht zu Slot/Anschluss passen, werden verworfen
  und gezählt; ein Endpunkt mit acht Fehlern in Folge ruht.

* **Controller ohne Antwort** (23.12.2026): ein laufender xHCI beantwortet jeden Befehl, auch mit einem Fehler. Bleiben zwei
  Befehle hintereinander ganz ohne Ereignis, gilt er als tot und der Treiber endet (Neustart mit Controller-Reset). Nach
  einer Plattenübertragung ohne Antwort fragt der Treiber mit `No Op`-Befehlen nach, ob das Gerät oder der Controller
  schuld ist. Vorher blieb der Prozess mit zerstörtem Ereignisring stehen, alle Geräte dahinter waren tot. Ohne Speicher am
  Controller fällt es erst beim nächsten Befehl auf (Einstecken, Abziehen).

* **Tastatur und Zeiger hinter einer Schnittstelle** (Klasse 3/1/1, ein Endpunkt, unterschieden durch die Berichtsnummer:
  ESP32-S3 der Geräteprüfung, manche KVM-Umschalter und Funkempfänger): der Treiber **im Kern** liest sie seit 23.12.2026
  im Berichtsprotokoll und legt beide Eingabegeräte an (`gen_xhci/pointer.rs` `attach_both`, `hid.rs` `keyboard`), wenn
  der Tastaturbericht wie der Boot-Bericht aufgebaut ist; sonst bleibt es beim Boot-Protokoll. Der Treiberprozess liest
  dort weiter nur die Tastatur. Prüfung: `tools/kern-test/hid_kombi.py` (QEMU, usb-redir) in `installer-e2e.sh`
  mit `FEHLT=1 FERN=1`; am Gerät noch nicht geprüft.

## Prüfung

`IMG=1 bash scripts/build-kern.sh`, dann `bash tools/kern-test/usb-treiber.sh` (Tor in `tools/kern-test/ci.sh`):
QEMU `qemu-xhci` hinter `intel-iommu` mit Remapping, `usb-kbd` und `usb-mouse`; `usb-treiber.py` spielt über den
QEMU-Monitor den Nutzer, `/bin/usbproz` prüft im Gast.

| Was | Ergebnis 17./18.12.2026 (QEMU/TCG lokal) |
|---|---|
| Abgabe und Start mit `device_handle` + `input_inject` | Controller gebunden, Tastatur und Maus als Eingabeknoten |
| Taste A, Zeigerbewegung und linke Taste | kommen am jeweiligen Knoten an |
| Tastatur abziehen und wieder anstecken | Knoten verschwindet, Maus bleibt, neuer Knoten, Taste B kommt an |
| `SIGKILL` an den Treiber, Neustart | Knoten weg, Controller frei („bus-master aus, meldungen aus“), Neustart übernimmt, Taste und Zeiger wieder da |
| Tastatur und Maus hinter einem Hub (`HUB=1`, QEMU `usb-hub`, Full Speed) | Hub mit 8 Anschlüssen erkannt, beide Geräte angebunden; Taste, Zeiger, Tastatur ab/an über den Status-Endpunkt; `SIGKILL` und Neustart |
| USB-Netzadapter als einzige Netzkarte (`NETZ=1`, QEMU `usb-net`, CDC-ECM, Full Speed) | `eth0` mit der Adresse des Adapters; `nettest treiberprozess` (DHCP, DNS, TCP zum Wirt, Ping, Firewall, statisch und zurück) dreimal `NETTEST: ALLES OK`: nach dem Start, nach Abziehen und Anstecken des Adapters, nach `SIGKILL` und Neustart des Treibers |
| Derselbe Adapter über RNDIS (`--rndis-zuerst`) | `eth0 … (rndis)`, `NETTEST: ALLES OK` nach dem Start und nach Abziehen und Anstecken |
| USB-Tablett (`TABLETT=1`, QEMU `usb-tablet`) | Eingabeknoten „USB-Tablett (Treiberprozess)“; die über QMP gesetzte Lage 12345/23456 kommt als absolutes X/Y an, linke Taste gedrückt und gelöst; Abziehen entfernt das Gerät |
| USB-Stick (QEMU `usb-storage`, 64 MiB ext4), je mit einem und zwei Kernen | Platte 1 über die Blockbrücke; `platten probe` (lesen, schreiben, leeren, zurücklesen) 15–106 ms; ext4 eingehängt, zwei Fäden lesen 1 MB mit richtigen Summen; Tastatur und Maus arbeiten daneben; abgezogen: Lesen endet sofort mit Fehler; wieder eingesteckt: Probe grün; `SIGKILL` und Neustart: Datei liest; kein Auftrag lief in die Frist; Abbild danach unverändert |
| USB-Tonkarte (QEMU `usb-audio`, Audio-Klasse 1.0, Full Speed, nur Ausgabe; 18.12.2026) | `/dev/ultar/pcm-usb0` über die Tonbrücke; `pcmtest` spielt 2 s 440 Hz im Takt der Karte (≈ 52 000 Rahmen/s, 0 verlorene Übertragungen), der Ton steht in der WAV-Datei von QEMU; abgezogen: Knoten weg; eingesteckt: wieder da, `pcmtest` grün; `SIGKILL` und Neustart: übernommen, `pcmtest` grün |
| Kamerabrücke (QEMU hat keine USB-Kamera; an Stelle des Treibers meldet `usbproz geber` eine erfundene Kamera an; 18.12.2026) | `/dev/ultar/kamera` liefert das kleine, `kamera-voll` das volle Bild, ganz; ein zweiter Öffner bekommt `EBUSY`; kein JPEG und mehr als 1 MiB weist der Kern ab; abgemeldet: Knoten weg, `open` gibt `ENOENT` |
| Bluetooth-Brücke (QEMU hat keinen USB-Bluetooth-Controller; an Stelle des Treibers meldet `usbproz bt-geber` einen erfundenen an; 18.12.2026) | `/dev/ultar/hci0`; HCI_Reset bekommt Command Complete, ACL-Daten kommen ganz zurück; Herstellerbefehl `EPERM`, abgeschnittener Befehl `EINVAL`, zweiter Öffner `EBUSY`; abgeschnittenes Ereignis und ein Befehl vom Treiber weist der Kern ab; Treiber-Neustart: offener Knoten liest `ENODEV`, derselbe Knoten öffnet wieder und antwortet; abgemeldet: Knoten weg, `open` gibt `ENOENT` |
| Gegenprobe ohne IOMMU, Schalter gesetzt | Kerntreiber `gen-xhci` behält den Controller, Prozess endet mit „nichts zu tun“; die USB-Tonkarte spielt über den Kerntreiber `uac` hinter demselben Knoten |

Rechner-Tests: `cargo test -p ultar-usbtreiber` (TRB, Ereignisse, Deskriptoren, Tastatur- und Mausberichte, Lage im
Baum, Hub-Deskriptor, Statuswörter, CDC-ECM: Funktion finden auch bei abgeschnittenem Deskriptor, Adresse,
Meldungen, Längen, Wahl der Konfiguration; RNDIS: Nachrichten, Antworten, Adresse und Rahmen in ihren Grenzen; HID: Deskriptor von QEMUs Tablett,
Berichtskennungen, abgeschnittene und überlaufende Deskriptoren; Speicher: Funktion finden, Hüllen CBW/CSW,
Größe, Sense, Aufträge prüfen und in Befehle schneiden; Bluetooth: Schnittstelle finden, Ereignisse über Übertragungsgrenzen, ACL-Daten, kaputte Längen, Aufzeichnungen zum Gerät).

## Offen

* CI-Lauf unter KVM; echte Hardware (Intel-xHCI am Beelink) – dort mit Abbild, `ultar-init` und Dienst `usbtreiber`.
* Hubs: der Übersetzer-Weg (langsames Gerät hinter High-Speed-Hub), USB-3-Hubs und geschachtelte Hubs sind
  geschrieben, aber in QEMU nicht prüfbar (`usb-hub` ist Full Speed) – am Gerät mit Dockingstation zu belegen.
* Netzadapter: echter CDC-ECM-Adapter (High/Super Speed, Meldungen über den Interrupt-Endpunkt – QEMUs Adapter
  schickt keine) und echtes Handy über RNDIS; Durchsatz ungemessen; Zustandsmeldungen eines RNDIS-Geräts (Verbindung
  weg) werden nicht ausgewertet. CDC-NCM (seit 21.12.2026: `ecm::Function::ncm`, Bündel über `ultar_usbnetz::ncm`,
  `SET_NTB_INPUT_SIZE` 2048; seit 22.12.2026 mehrere Rahmen je gesendetem Bündel und NTB32 gelesen) und die
  Treiber für ASIX AX88179 und Realtek RTL8153 (seit 22.12.2026, `netz_chip.rs`, dieselbe Logik auch im Kern; Empfangspuffer
  24 KiB am Stück über `Arena::block`) sind nur mit Rechner-Tests belegt – QEMU hat keinen solchen Adapter; der
  Gerätetest entfällt (keine Hardware beim Inhaber, Entscheidung 21.12.2026). Einzelheiten: `usb-net.md`.
* Tonkarten der Klasse 2.0 (seit 21.12.2026, `ton.rs`): beim Anschluss RANGE der Taktquelle (`ultar_uac::v2`), beim
  Öffnen Wähler und Takt per CUR; seit 22.12.2026 auch 24 und 32 Bit (Unterplätze von 3 oder 4 Byte) und bei
  asynchroner Ausgabe der Rückmelde-Endpunkt (8 Übertragungen in einer Seite; die Pakete folgen der gemeldeten Rate,
  `pace::feedback_rate`, Abweichung über 1/64 wird nicht geglaubt) – ohne Lauf (QEMUs `usb-audio` ist Klasse 1.0);
  der Gerätetest entfällt (keine Hardware beim Inhaber, Entscheidung 21.12.2026). Der Kern spielt 24/32 Bit ebenso
  und folgt dem Rückmelde-Endpunkt mit derselben Regel (`gen_xhci/uac_takt.rs`, seit 22.12.2026).
* Bluetooth: der Weg im Prozess (Endpunkte, Zusammensetzen, Befehle auf Endpunkt 0, ACL auf Bulk) ist geschrieben,
  aber nur über die Rechner-Tests der Regeln und die Brücke im Gast belegt – QEMU hat keinen USB-Bluetooth-
  Controller; am Beelink (Intel AX/BE, Firmware nötig) zu prüfen. Ein zweiter Controller bleibt unbedient. Es fehlt noch
  DisplayLink (`gen_xhci/dl3`, Dock-Bildschirme); erst danach kann der Prozess Vorgabe werden.
* Kamera: der Strom im Prozess (Probe/Commit, isochroner Empfang, Bildzusammenbau am Gerät) ist geschrieben, aber
  nur über die Rechner-Tests der Regeln und die Brücke im Gast belegt; am Beelink mit C920 zu prüfen. Der
  Kerntreiber lief am 24.12.2026 in QEMU gegen eine nachgestellte Kamera (`tools/kern-test/kamera-usb.py` über
  usbredir, isochron und bulk, `kamera-e2e.sh` mit `KAMERA_EMU`), der Prozess noch nicht. Zwei Kameras an einem Controller: die zweite bleibt unbedient.
* Tonkarte: Aufnahme nur im Rechner-Test der Umrechnung belegt (QEMUs `usb-audio` hat keinen Eingang); echtes Headset
  am Gerät; höchstens vier Karten zusammen (`svcdev/pci/ton.rs` `MAX_USB`; mehrere zugleich am Gerätegriff nicht geprüft); High-Speed-Karten mit mehreren
  Paketen je Mikrorahmen geschrieben, nicht geprüft; Audio-Klasse 2.0 nur mit Rechner-Tests (siehe oben); ein Knoten ohne
  Treiber nach einem Absturz bleibt, bis die Karte wieder angemeldet wird.
* Speicher: ein Medium je Controller, nur LUN 0, nur 512-Byte-Blöcke, höchstens 2 TiB, ein Befehl zu 4 KiB zur Zeit
  (Durchsatz ungemessen), kein UAS; nach einem Transportfehler ruht das Medium bis zum neuen Einstecken (keine
  Wiederherstellung); spät eingehängte Dateisysteme sind nur lesbar; echter Stick am Gerät ungeprüft. Sind die 16
  vorab geöffneten Eingabeknoten verbraucht, öffnet der Prozess einen weiteren – trifft das auf einem Rechner mit
  einem Kern auf einen wartenden Plattenauftrag, läuft dieser in die Frist (10 s).
* HID über den absoluten Zeiger hinaus (Medientasten, Mehrfinger-Berührung, Stiftdruck); echtes Tablett am Gerät; Fuzzing der Deskriptor-Zerlegung über `usb-redir`.
