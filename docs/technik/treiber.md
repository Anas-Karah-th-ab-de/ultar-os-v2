# Treiber

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Treiberentwickler, Sicherheitsprüfer

## Zweck

Ein Treiber verarbeitet Daten fremder Hardware. Ein Fehler darin soll nur dieses Gerät betreffen, nicht den Kern.

## Zwei Bauweisen

| | Kerntreiber | Treiberprozess |
|---|---|---|
| Ort | `kernel/ultar-kern/src/drivers/`, Logik in `drivers/kernel/` | `system/services/ultar-*treiber` |
| Fehler | hält schlimmstenfalls den Kern an | Prozess endet, Gerät wird zurückgesetzt, Neustart |
| Zugriff | alles im Kern | ein Gerät über `/dev/ultar/pci` |
| Ziel | nur, was zum Start nötig ist | alles andere |

## Der Geräte-Handle

- Öffnen verlangt das Recht `device_handle` und ein Gerätefenster mit den erlaubten Kennungen (`geraete` in der Dienstdatei).
- DMA-Puffer liegen nur in der eigenen IOMMU-Domäne. Ohne IOMMU und Interrupt-Umleitung verweigert der Kern den Handle.
- Register sind abbildbar, nie ausführbar; der Konfigurationsraum ist fast nur lesbar.
- Endet der Prozess, schaltet der Kern das Gerät ab, setzt es zurück und nimmt die Puffer zurück.

Welche Geräte außerhalb des Kerns laufen, legen `drivers::USER_MODE` und die Datei `\ultar\treiberprozess` auf der Startpartition fest.
Diese Datei wird gemessen: Nach einer Änderung gibt das TPM den Datenschlüssel nicht mehr frei.

Antwortet ein Gerät nicht in der Frist, startet der Kerntreiber es neu, bevor ein Puffer wieder verwendet wird: NVMe, AHCI, xHCI, HDA und
Netzkarten (QEMU, 25.12.2026). Meldet eine Steckkarte einen PCIe-Fehler, startet der Kern sie neu oder lässt sie los.
Ein USB-Gerät, das drei Anfragen nicht beantwortet, hat für jede weitere nur noch 0,1 Sekunden Zeit: Ein stummer Hub oder eine stumme
Tastatur ist nach Sekunden abgehandelt, nicht nach Minuten. Ein USB4-Gerät, das nach 20 Sekunden nicht gelesen ist, bleibt aus.

Neue Geräte richtet ein Prozessor ein, der gerade nichts zu tun hat (`devices::idle`), nicht mehr das Programm oder der Takt, die zufällig
vorbeikamen; nur wenn eine Sekunde lang keiner frei war, wie früher. Solange die Einrichtung auf ein Gerät wartet, liegt ihr Controller
wieder in der Liste, und die übrigen Geräte daran arbeiten weiter (`gen_xhci/shared.rs`). Mehrere neue Geräte kommen nacheinander dran.

Ein Befehl an einen Stick hält die USB-Controller nur für einzelne Schritte (`gen_xhci/bulk.rs`): Tastatur, Netzkarte und Ton an USB laufen
neben einem langsamen Stick weiter, und ein zweiter lässt sich einstecken. Wer die Liste der Platten oder Netzkarten hält, wartet nie auf
die Controller, außer der Stick selbst; neue Platten kommen deshalb erst in die Liste, wenn die Controller frei sind.
Karten dürfen im Betrieb kommen und gehen (QEMU, 25.12.2026); hinter USB4 erst nach einem Ja im Systemdialog.
Eine abgezogene Netzkarte behält im Kern ihren Platz, damit die Nummern der übrigen gelten; in `/sys/class/net`, `/proc/net/dev` und über
Netlink steht sie nicht mehr. Wieder angesteckt, bekommt eine USB-Netzkarte Platz und Namen zurück (`driver.rs` `add_usb`, erkannt an ihrer
MAC-Adresse): Die feste Adresse und die Regeln, die jemand für `usb0` eingestellt hat, setzt `ultar-netd` wieder. Eine andere Karte nimmt
einen neuen Platz, ab acht Karten den, der am längsten frei ist, und fängt dort ohne Adresse, Freigabe und Zähler der vorigen an. Bis zum
26.12.2026 legte jedes Anstecken einen neuen Platz an. Prüfung: Tor USBNET, zwanzigmal ab und an.

Der USB-Controller meldet Eingaben selbst (`gen_xhci/irq.rs`, Merkmal `xhci-irq`, ab Werk an): Die Unterbrechung quittiert nur und weckt,
abgeholt wird im Takt. Am G1 liefen so drei Stunden mit 770 000 Unterbrechungen, auch unter Dauerlast, ohne einen verpassten Bericht
(26.12.2026; `/proc/ultar/geraet`, Zeile `xhci-irq`).

## Was ein präpariertes Gerät nicht mehr kann

Ein Gerät kann alles behaupten, und mancher Code liest es, bevor die Person gefragt wird. Diese Grenzen gelten seit dem 25.12.2026:

| Das Gerät … | Der Kern … | Befund |
|---|---|---|
| nennt sich im Absender wie ein anderes, etwa wie die Systemplatte | lässt jeden PCIe-Anschluss den Absender prüfen (ACS). Ein Anschluss ohne diese Fähigkeit prüft nicht | N-60 |
| meldet einen Fehler im Namen eines anderen | bezieht ihn nur auf Geräte hinter demselben Anschluss | N-61 |
| antwortet auf eine USB-Anfrage erst nach der Frist | hat die Anfrage beim Controller schon zurückgenommen, bevor er ihren Speicher freigab | N-75 |
| schweigt oder nennt Hunderte Anschlüsse (USB) | wartet nach drei Anfragen ohne Antwort nur noch 0,1 s je weiterer | N-73, N-77 |
| schickt endlos Steckmeldungen oder antwortet immer kurz vor der Frist (USB4) | hält höchstens 64 Meldungen und gibt es nach 20 s auf | N-71, N-79 |
| nennt Blöcke unter 512 Byte, eine zu kurze Konfiguration oder einen leeren Kennspeicher | nimmt es nicht an | N-57, N-66, N-67 |
| schickt einen Funkrahmen, der kürzer ist als sein Kopf | verwirft ihn | N-65 |

Beleg: Tore STICK-WECHSEL und PCI-HOTPLUG in QEMU/KVM, Tests der Kisten unter Linux; am Gerät offen. Was auf einem präparierten Datenträger steht:
[Laufwerke](laufwerke.md).

## Einen Treiber aus dem Kern nehmen

Umgezogen wird je Klasse: `netz wlan ton usb usb4 npu anzeige zufall`.

| Regel | Stelle |
|---|---|
| Ab Werk gilt `AB_WERK`, heute leer. Die Schalterdatei ersetzt es ganz, das Wort `kern` holt alles zurück. | `drivers/kernel/ringe/src/prozess.rs` |
| Hat 60 s nach dem Start nie ein Prozess mit dem Gerät gearbeitet, nimmt es der Kerntreiber. Danach nie mehr, sonst wäre ein Absturz der Weg zurück in den Kern. | `devices/rueckfall.rs` |
| Tut ein Prozess 30 s nichts, obwohl etwas wartet, wird er beendet und neu gestartet. | `svcdev/pci/haenger.rs` |
| Antwortet der Treiber einer Platte nicht, kostet das die Frist von 10 s einmal, nicht je Auftrag. Den der Startplatte beendet der Kern, der bereitstehende Ersatz übernimmt den Auftrag. | `svcdev/pci/block.rs`, `proc/carried.rs` |

In `AB_WERK` kommt eine Klasse erst nach dem Lauf am Gerät: von Ubuntu aus `vorbereiten.py sitzung … --schalter treiberprozess="<klasse>"`, dann `geraet-treiberprozess.sh pruefen`, 24 Stunden Gebrauch.
Zuerst `wlan`, dann `ton` (Entscheidung der Sitzung vom 25.12.2026, vom Inhaber änderbar). Die Intel-Grafik bleibt im Kern: Ein Prozess
hielte die Seitentabellen der Grafikeinheit und damit jedes Bild, und ohne Bild gibt es keinen sicheren Rückfall.
[Ausführlich](../archiv/integration/treiber-sicherheit.md)

## Anzeige und Ton

Neue Teile der Intel-Anzeige sind aus, bis sie am Gerät belegt sind. In `\ultar\intel-display-mehr` auf der Startpartition schaltet ein Wort
seinen Teil bei jedem Start ein, mit einem `-` davor aus; ohne die Datei gilt die Vorgabe. Im Betrieb nimmt
`/sys/bus/pci/drivers/intel-display/ultar_start` dasselbe Wort mit `+` oder `-`. Bis auf den Ton sind sie nur mit Rechner-Tests belegt.

| Wort | Wirkung |
|---|---|
| `ton` | Ton über HDMI und DisplayPort; ab Werk an (Gerät G1, 26.12.2026: `geraet-ton-bild.sh`, 48 000 Bilder je Sekunde, das Bild blieb) |
| `licht` | Bildschirm eines Notebooks: Strom, Beleuchtung und Bild mit den Übertragungsraten, die er selbst nennt |
| `sparen` | Bildschirme gehen ganz aus, die Anzeigeeinheit ruht und kommt mit dem Bild wieder |
| `grafik` | die Grafikeinheit startet mit den Grundeinstellungen, die Intel empfiehlt |

Ein Bildschirm geht nur aus, wenn der Treiber ihn wieder einschalten kann. Nicht gebaut ist HDMI über 340 MHz; 4K60 braucht DisplayPort.

Wird das Kabel des einzigen Bildschirms gezogen, läuft sein Bild weiter. Steckt es wieder, setzt der Treiber an DisplayPort dieselbe Auflösung mit
demselben Puffer noch einmal, denn nur dabei wird die Verbindung neu ausgehandelt; ein anderer Bildschirm bekommt eine Auflösung gleicher Größe, die er
kennt. Das geschieht mit der Startsicherung und höchstens dreimal in 30 Sekunden, falls ein Bildschirm bei jedem neuen Bild kurz loslässt
(`replug.rs`, `first.rs`). HDMI braucht das nicht. Beleg: Rechner-Tests mit nachgebauten Registern, 26.12.2026; am Gerät ungeprüft (3.26).

Der Prozessor zeichnet in einen neuen Bildpuffer über BAR2 der Grafik. Das geht nur, wenn BAR2 dasselbe zeigt wie die Tabelle, über die die Anzeige
liest (GGTT). Nach dem Linux-Treiber ist das seit Grafik 12.70 (Core Ultra: Meteor und Arrow Lake) nicht mehr so: BAR2 zeigt dort den Speicher des
Chips. Am Gerät ist es ungeklärt; ein Vermerk vom 30.11.2026 (Archiv, intel-display.md, 0c) liest sich, als ginge es doch. Deshalb fragt der Treiber
bei der Übernahme (`buffer::bar2_shows_ggtt`): Er schreibt eine Marke in seine leere Seite und liest sie über BAR2. Kommt sie nicht an, bietet er nur
die laufende Auflösung mit ihren Bildraten an, und ein zweiter Bildschirm bleibt mit Grund im Protokoll aus, statt schwarz zu leuchten.

Wo ein Bild liegt, sagt die Tabelle ab der Adresse, von der die Ebene liest (`ggtt::behind`), nicht die Adresse des Prozessors; die falsche Rechnung
ließ bis zum 26.12.2026 jede Kopie der Grafikeinheit zum Bildschirm scheitern (4.5a). Diese Kopie bleibt aus (`ULTAR_GPU_BLIT=1` schaltet sie ein),
bis `geraet-treiber.sh 4.5a` am Gerät durchläuft.

Der Tonbaustein der Anzeige verbirgt seine Stecker, bis der Treiber alle einschaltet (`digital.rs`, Verb 0x781, Bit 0; Bit 1 gilt nur DisplayPort 1.2).
Er antwortet erst, wenn der Takt zwischen Anzeige und Toncontroller läuft. Den schaltet der Anzeigetreiber deshalb bei seinem Start ein, vor der
Suche des Tontreibers nach seinen Codecs. Kommt der Takt später (erster Bildschirm im Betrieb, Anzeige war ohne Strom), setzt der Tontreiber seinen
Controller einmal neu auf; laufender Ton hat dabei eine kurze Lücke. Der Ton gehört zum Bild: Er endet mit ihm und eine halbe bis eine Sekunde,
nachdem das Kabel ab ist. Spielen zwei Bildschirme Ton, bekommt ihn der erste. Beleg: Rechner-Tests für die Suche in der Tabelle, die Stecker und die
Schalter, 26.12.2026; am Gerät belegt ist der Ton nach dem Einschalten im Betrieb, offen sind der Weg ab dem Start, Kabel ab und die Frage an BAR2
(4.12, 4.5a). Läuft der Tontreiber als eigenes Programm (`ton` in `AB_WERK`), spielt der Bildschirm nicht.

Ein Mikrofon läuft nur, solange jemand aufnimmt. Wiedergabe und Aufnahme einer Karte haben je einen Besitzer; AC'97 kann beides
(QEMU, 25.12.2026).

Stecken mehrere Tongeräte, sind eine Ausgabe und ein Mikrofon in Gebrauch; Gespräche und einzelne Apps können andere bekommen (Einstellungen › Ton,
`ultar-audiod`). Was die Person gewählt hat, gilt, bis sie „Automatisch“ wählt (erster Eintrag, wie beim Mikrofon). Ohne Wahl, und solange das gewählte Gerät fehlt, spielt die eingebaute Karte; der Bildschirm
spielt statt ihrer, wenn sie niemand hört: Der Rechner hat keine eigenen Lautsprecher, und an seinen Anschlüssen steckt nichts (`ausgang-leer=ja` in
`/proc/ultar/ton`, `Nodes::cards`). Sagt der Codec nicht, was steckt, bleibt es bei der Karte. Der Dienst sieht alle fünf Sekunden nach, was da ist,
der Tonfaden zehnmal je Sekunde, solange etwas spielt und ein Bildschirm oder eine Buchse mitredet: Kopfhörer, Kabel und Bild nehmen laufende Musik
mit. Der Strom zum Bildschirm bleibt nach dem ersten Ton offen und trägt Stille, weil viele Bildschirme beim Anlaufen kurz stumm sind und einen kurzen
Hinweiston verschluckten. Beleg: Gerät mit dem Prüfgerät als Headset, 25.12.2026 (`ablaeufe/ton.txt`: Ausgabe je App, Mikrofon, abziehen und
anstecken); Vorauswahl des Bildschirms: Linux mit nachgestelltem Kern, 26.12.2026 (`ends_process.rs`), am Gerät offen.

Vor jeder Karte hält `ultar-audiod` so viel Ton bereit, dass keine Lücke entsteht, wenn es später an die Reihe kommt: 60 ms, vor einer Karte am USB
40 ms über das hinaus, was schon als Paket unterwegs ist; eine Karte, die trotzdem leer lief, bekommt mehr, bis 150 ms. Die Fäden eines Programms
wechseln sich im Kern ab. Deshalb fragt der Dienst für Antworten höchstens zweimal je Sekunde nach den Karten, und die Seite Einstellungen › Ton fragt
ihrerseits nicht öfter: Beides zusammen hielt den Tonfaden so oft auf, dass an einem USB-Headset zwei Drittel der Musik Stille waren (N-166, G1,
25.12.2026). Beleg: Prüfungen `engine_move_tests.rs`, Tor APPS-FUNKTION (ton, „umzug“); am Gerät war das Headset nach dem
Umzug nicht mehr still (26.12.2026); die Messung über zehn Sekunden (`ton.txt`) steht aus.

Hat die eingebaute Karte neben Lautsprecher und Mikrofon eine Buchse, sind das je zwei Ausgaben und Mikrofone in der Liste, jedes mit eigener
Lautstärke; in Gebrauch ist eines (4.25). Steckt ein Kopfhörer, schweigen die Lautsprecher; wird er gezogen, spielen sie wieder. Wählt die Person
das andere Ende, gilt das bis zum nächsten Stecken oder Ziehen. Der Codec meldet beides von selbst, und der Treiber fragt ihn dazu einmal je
Sekunde. Die Wege vom Wandler zum Anschluss sucht `drivers/kernel/hda/src/ways.rs` für den Kerntreiber und den Treiberprozess gemeinsam; der
Dienst wählt über `/dev/ultar/pcm-weg` und liest in `/proc/ultar/ton`, was steckt. Gespräche und Apps bekommen die Karte, nicht das Ende. Beleg:
Rechner-Tests mit Codec-Graphen, die nach der HDA-Spezifikation selbst geschrieben sind (ein Wandler für beide Ausgänge oder zwei, Mischer
dazwischen, Mikrofon mit Vorspannung, Lautsprecher mit eigenem Verstärker), und der Dienst mit einem nachgestellten Treiber, 26.12.2026. Es sind
nachgebaute Graphen, kein Notebook hier. QEMU hat keine Buchse; dort belegt sind der Ton über die gefundenen Wege und der Schalter (Tor PCM-E2E mit HDA
und AC97, 26.12.2026). Das Mikrofon eines Headsets am gemeinsamen Anschluss gibt es nur, wenn die Firmware ihm einen eigenen Pin zuschreibt; die
Schalter der Hersteller dafür fehlen.

Jedes Tongerät heißt überall gleich (4.24): eines am USB, wie es sich selbst nennt, sonst nach Hersteller und Art („Logitech USB-Headset“), ein
Bildschirm „HDMI: …“ oder „DisplayPort: …“, die eingebaute Karte nach dem, was hinter ihrem Anschluss steckt („Lautsprecher“, „Kopfhöreranschluss“).
Zwei gleiche bekommen eine Nummer. Die Treiber fragen das Gerät beim Anstecken, `/proc/ultar/ton` sagt es dem Tondienst; ohne das Recht `sound`
gibt es die Datei nicht, weil sie Seriennummern nennt. Die Wahl und die Lautstärke gehören dem Gerät, nicht der Buchse: Kennung und Seriennummer
machen es wieder erkennbar, bei Geräten ohne Seriennummer dazu der Anschluss. Den Text setzt `ultar_i18n::sound::sound_name` in der Sprache der
Person zusammen; was niemand sieht, ist darin zu sehen (`plain_name`). Bluetooth-Kopfhörer gibt es noch nicht (4.2c). Beleg: QEMU/KVM, 25.12.2026
(Tore USB-TON-E2E, TON-TREIBER, USB-TREIBER); am Gerät offen.

Manche USB-Karten kommen stumm oder ohne Verstärkung an; Linux stellt das von außen (`alsactl`). Hier öffnet der Treiber den Weg einmal beim
Anstecken (`drivers/kernel/uac`, `units.rs`): Stummschaltung aus, das Mikrofon auf die Mitte seiner Verstärkung, höchstens 20 dB. Eine Ausgabe behält
ihre Lautstärke, außer sie steht ganz unten. Später fasst er die Regler nicht mehr an: Ein Knopf am Headset bewegt dieselben, und was die Person dort
stellt, bleibt. Die automatische Verstärkung bleibt, wie das Gerät sie hat. Beleg: QEMU/KVM mit einem nachgebauten stummen Mikrofon, beide Treiber
(`TEILE=mikrofon tools/kern-test/usb-treiber.sh`), 25.12.2026. Am Gerät half das nicht: Das eingebaute Mikrofon des G1 (1d6b:a4a7)
lieferte am 26.12.2026 auch mit aufgehobener Stummschaltung und 3002 fehlerfreien Übertragungen nur Nullen (OFFEN-PLAN 4.1a). Ob es unter Linux
etwas liefert, wird gegengeprüft.

## WLAN (Intel BE200)

Der Kern oder der Prozess `ultar-wlantreiber` treibt die Karte mit demselben Code (`drivers/kernel/iwl`, `iwl-pcie`); über Netze,
Kennwörter und Schlüssel entscheidet `ultar-netd` über nl80211. Der Kern nimmt diese Befehle nur von Programmen mit dem Recht `net_admin`
an; auch die Netze ringsum bekommt sonst niemand zu lesen, weil sie den Ort verraten. Endet `ultar-netd`, endet auch sein Netz.

Schützt der Zugangspunkt seine Verwaltungsrahmen (PMF, bei WPA3 immer), fragt ihn der Treiber, ob er diese Station noch kennt (SA Query,
`iwl-pcie/src/sa_query.rs`): wenn eine ungeschützte Abmeldung ankommt, und von selbst, wenn vier Sekunden lang Daten hinausgehen und nichts
zurückkommt, höchstens alle zehn Sekunden. Kommt eine Sekunde lang keine Antwort, endet die Verbindung, und `ultar-netd` meldet sich neu an.
Der Anlass war ein Zugangspunkt, der ohne Abmeldung neu startete: Die Karte galt am Gerät 65 Sekunden lang als verbunden, und nichts kam durch
(N-165, 25.12.2026). Beendet wird eine stille Verbindung nur bei einem Zugangspunkt, der zu Beginn auf eine solche Frage geantwortet hat; einer,
der es nie tut, behält seine Stationen. Ohne PMF gibt es die Frage nicht, dort gilt die Abmeldung sofort, mit der ein Zugangspunkt Daten einer
fremden Station beantwortet. Beleg: Tests an der nachgebildeten Karte, 25.12.2026; der Lauf am Gerät steht aus (`ablaeufe/wlan.txt`, `neustart`).

Vier Teile sind gebaut, aber ab Werk aus; jeder hat einen Entwicklerschalter. Gegenstelle am Gerät war das
[Prüfgerät](../HARDWARE.md#selbst-gebautes-prüfgerät) (`ablaeufe/wlan.txt`):

| Schalter | Wirkung | Belegt mit |
|---|---|---|
| `developer.wifi_hotspot` | die Karte ist Zugangspunkt für „Internet teilen“ | Gerät, 25.12.2026: Ein Gast meldet sich mit WPA3 an und tauscht Daten aus (zwei Läufe); er holt eine Seite aus dem Internet und kommt weder ins eigene Netz noch auf das Gerät. WPA2: Linux (`tools/geraet-netz/zugangspunkt-hwsim.py`) |
| `developer.wifi_roaming` | Wechsel zum besseren Zugangspunkt desselben Netzes | Linux: `tools/geraet-netz/wechsel-hwsim.py` (25.12.2026); für das Gerät fehlen zwei Zugangspunkte (OFFEN-PLAN 4.3d) |
| `developer.wifi_power_save` | die Station schläft zwischen den Baken | Gerät, 25.12.2026: Die Firmware nimmt es an, 20 von 20 Antworten, wach wie schlafend |
| `developer.wifi_country` | Kanäle und Breite nach dem Land, das die Firmware nennt | Gerät, 25.12.2026 (`netz-geraet.sh land`) |

Beitritt am Gerät, 25.12.2026: 48 von 48 hintereinander, jeder bis zur Adresse, dazu 4 von 4 nur mit WPA3. Nur mit WPA2 waren es 3 von 4: Der erste,
gleich nach dem Umschalten des Prüfgeräts, blieb ohne Antwort. Verschwindet ein Zugangspunkt und kommt unter anderer Kennung auf einem anderen Kanal
wieder, verbindet sich das Gerät von selbst und behält seine Adresse. Bei 2,4 GHz nimmt der Treiber mit Absicht nur 20 MHz (`ht.rs`): 72 Mbit/s,
2,4 MB/s vom Prüfgerät. Mit 5 GHz lief das Gerät zuletzt am 18.12.2026 (OFFEN-PLAN 4.3c).

802.11ax wird nur gelesen (`/sys/kernel/ultar/wlan` nennt, was ein Zugangspunkt böte), nicht genutzt: Die Befehle der Firmware dafür sind mit
dieser Karte noch nicht aufgezeichnet. Am Gerät prüft `tools/geraet-netz/netz-geraet.sh`.

## Kameras an USB

`drivers/kernel/uvc` liest die Beschreibung und setzt die Bilder zusammen, `gen_xhci/uvc.rs` im Kern oder `ultar-usbtreiber` überträgt sie.
MJPEG geht vor; YUY2 und NV12 packt der Kameradienst zu JPEG. Vor jeder Aushandlung wählt der Treiber Einstellung 0, obwohl sie schon gilt:
Manche Kameras (Xbox Live Vision Cam, alles mit TinyUSB) lehnen sonst jede Anfrage ab. Beim Anhalten stoppt erst der Endpunkt samt seiner
Schlange, dann erfährt es das Gerät; umgekehrt liefen Übertragungen ins Leere. Das Mikrofon der Kamera ist ein eigenes Tongerät und wird für
Videos genommen. Beleg: Gerät (`ablaeufe/kamera.txt`) und QEMU/KVM, 25.12.2026, mit dem selbst gebauten
[Prüfgerät](start-und-update.md#prüfen) als Kamera: Bild, Foto, Video mit Ton, Codes, dazu die Kamera nur mit unkomprimierten Bildern.

## Bluetooth

`ultar-btd` bringt seinen Stapel selbst mit (`src/stack`, ohne Ein- und Ausgabe, deshalb ohne Hardware prüfbar) und bedient Tastaturen und Mäuse,
klassisch und LE. Gekoppelt wird nur, was die Person auswählt und im Systemdialog bestätigt, bei LE nur mit Secure Connections.

Ein klassisches Gerät ruft den Rechner an, ein LE-Gerät wirbt nur. Hat der Funk nichts anderes zu tun, wartet deshalb der Controller mit
seiner Annahmeliste auf die gekoppelten Eingabegeräte (`stack/back.rs`); der Dienst schläft dabei. Was die Person trennt, bleibt getrennt, bis sie
es wieder verbindet oder Bluetooth neu startet. Ein Gerät, das seinen Schlüssel verloren hat, wird nicht weiter gerufen.

In Ruhe wacht der ganze Dienst seltener als einmal je Sekunde auf: Der Stapel wartet auf Paket, Wunsch oder Frist und meldet dem Dienst, wenn sich
etwas geändert hat, höchstens alle 500 ms. Jeder Weg zum Controller (`runner::Transport`), auch eine Hülle um einen anderen, muss selbst auf beides
warten. Zwei Regeln hängen daran. Jede Frist steht in `Host::next_due` und ist nach einem Takt vorbei; bliebe eine stehen, liefe der Stapel ohne Pause
(`tests/desk` sieht nach jedem Schritt nach). Und nach dem Schlaf stellt der Thread zuerst die Uhr des Stapels (`Host::at`), dann reicht er weiter,
was ihn geweckt hat; sonst begänne eine Suche in der Vergangenheit und wäre gleich zu Ende.

Der Ultar-Kern hat keinen Funkschalter (`rfkill`): Dort ist der Dienst der Schalter. Aus heißt, er setzt den Controller zurück und schließt ihn.
Beleg für Ruhe und Schalter: Ultar-Kern in QEMU/KVM mit nachgebautem Controller (`bt-e2e.sh`), 25.12.2026: 11 Weckungen in 20 s Ruhe, ein Dienst
vom Nachmittag 433; aus (der Knoten ist frei) und wieder an. Am Gerät wachte jener Dienst am 25.12.2026 1324-mal in 60 s auf,
mit der Behebung am 26.12.2026 noch 16-mal.

Viele neuere Geräte wechseln alle paar Minuten ihre Adresse. Beim Koppeln nennen sie ihre feste Kennung und den Schlüssel, der die wechselnden
Adressen auflöst; beides liegt bei der Kopplung. Der Dienst gibt die Schlüssel dem Controller (Auflösungsliste, `stack/back.rs`): So ist es beim
Suchen, beim Klick und beim Warten immer dasselbe Gerät. Kann ein Controller keine Adressen auflösen, kommt ein solches Gerät nicht von selbst
wieder. Wer unter fester Adresse kommt, kann sich keine andere Kennung geben; nennt er seine eigene, gilt sein Schlüssel für spätere wechselnde Adressen.

Zwei Eigenheiten echter Geräte beim Koppeln: Viele Tastaturen bitten gleich nach dem Verbinden selbst um Sicherheit; läuft die Kopplung schon,
ändert das nichts. Und ein Controller an USB liefert Daten und Ereignisse auf zwei Wegen: Die Kennung des Geräts kann vor der Meldung
„verschlüsselt“ da sein und zählt erst danach. Scheitert eine Kopplung, steht der Grund im Protokoll (`btd.pair_failed`, `reason`).
Die Liste beim Suchen ordnet nach der Funkstärke, mit der ein Gerät gefunden wurde, nicht nach der laufenden: Sonst tauschen die Zeilen mit jedem
Funkpaket den Platz, und der Klick trifft das falsche Gerät (Entscheidung der Sitzung vom 25.12.2026, vom Inhaber änderbar).
Beleg mit dem Prüfgerät als LE-Tastatur mit Maus, 25.12.2026: am Gerät (`ablaeufe/bluetooth.txt`) koppeln mit Zahl, tippen, zeigen, trennen und
verbinden, von selbst wiederkommen; in QEMU/KVM mit dem durchgereichten Bluetooth des G1 auch nach einem Neustart und unter wechselnden Adressen.

## Einen Treiber bauen

1. Gerätelogik als eigenes Crate ohne `unsafe` unter `drivers/kernel/<name>`, mit Tests auf dem Host.
2. Jeden vom Gerät gemeldeten Index und jede Länge mit `ultar-ringe` prüfen.
3. Jedes Warten auf Hardware bekommt eine Frist.
4. Prozess in `system/services/` und Dienstdatei mit `rights = ["device_handle"]`, `geraete`, `netz = "aus"` anlegen.
5. Manifest in `drivers/manifests/` ergänzen (Kennungen, Rückfall).
6. Prüfskript mit Absturz, Hänger und DMA-Fehler schreiben (Vorbild `treiber-recovery.sh`).
7. Tabelle in [HARDWARE.md](../HARDWARE.md) ergänzen.

Vorlagen aus anderen Systemen nur mit verträglicher Lizenz und Eintrag in `drivers/kernel/THIRD-PARTY.md`. GPL-Code kommt nicht in den
ausgelieferten Kern (`tools/release/check-kern-gpl.sh`).

## Treiberpakete

`.utr` ist ein signiertes Paket mit Manifest. `ultar-devd` wählt zur Laufzeit: probieren, prüfen, Rückfall, Fehlgeschlagenes sperren.
Das Depot auf dem Installationsmedium baut `drivers/depot/build.sh`.

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Ab Werk laufen nur Netzkarten als Prozess. Für jede weitere Klasse fehlt der Lauf am Gerät | OFFEN-PLAN 7.24 |
| Alle Treiberprozesse zusammen liefen noch nie 24 Stunden | OFFEN-PLAN 7.31 |
| Die Kopie eines Bildes durch die Grafikeinheit und der Ton am Bildschirm scheiterten am Gerät (26.12.2026). Beides ist berichtigt, bleibt ab Werk aus und ist dort nicht wiederholt | OFFEN-PLAN 4.5a, 4.12 |
| Abmelden und wieder anmelden ging am Gerät für KI-Einheit, USB4 und WLAN, je zehn Runden (26.12.2026). Neustart stiller Geräte, PCIe-Fehler und Steckkarten im Betrieb sind nur in QEMU belegt. Seit N-132 startet ein Rechner mit NVMe mit eingeschalteten Unterbrechungen durch; auch das lief am Gerät noch nicht | OFFEN-PLAN 7.18 |
| Neue USB-Geräte kommen eines nach dem anderen an die Reihe: Neben einem stummen wartet das nächste 6 bis 11 s, und so lange ist ein Prozessor belegt | – |
| Unter voller Last setzte der Ton über USB in QEMU/KVM kurz aus (1 bis 40 ms) | – |
| Auf Rechnern mit Core Ultra gehen eine andere Auflösung und ein zweiter Bildschirm vermutlich nicht, bis der Treiber eigene Bildpuffer an den Caches vorbei abbildet; die Zeile „BAR2 at …“ beim Start entscheidet es | – |
| Auf Meteor Lake kann der Zugriff auf Chipspeicher und Tabelle über die BARs den Rechner anhalten; Linux umgeht sie dort (c08c364102d0, Wa_22018444074), Ultar nicht. Ob das Referenzgerät (Arrow Lake) betroffen ist, ist offen; beim Start nennt der Treiber, ob die Firmware den direkten Weg erlaubt | OFFEN-PLAN 4.13 |
| Für USB4 fehlt ein Dock, für ältere Karten (RTL8168, SATA, SD) das Gerät | OFFEN-PLAN 4.10, 4.22 |

## Prüfen

```bash
tools/kern-test/pci-griff.sh          # Geräte-Handle, auch mit AMD-Vi
tools/kern-test/iommu-fehler.sh       # DMA-Fehler
tools/kern-test/treiber-recovery.sh   # Absturz, Hänger, Unsinn, Leck
tools/kern-test/treiber-abbau.sh      # Treiber abmelden und wieder anmelden
tools/kern-test/platten-fehler.sh     # Neustart nach Zeitablauf
tools/kern-test/treiber-prozess.sh    # Schalter je Klasse, Rückfall, Neustart
tools/kern-test/start-platte.sh       # Treiber der Startplatte: Absturz und Hänger
tools/kern-test/pci-hotplug.sh        # Karten kommen und gehen
tools/kern-test/netz-treiber.sh       # ebenso usb-, ton-, platten-, anzeige-treiber.sh
tools/kern-test/geraet-treiber.sh     # am Gerät: Ton, Grafik, Firmware ablesen
```

## Vertiefung im Archiv

[Geräte-Handle](../archiv/integration/pci-griff.md) · [IOMMU](../archiv/integration/iommu.md) ·
[Sicherheitsmodell](../archiv/integration/treiber-sicherheit.md) · [Treiberstand je Gerät](../archiv/TREIBER-STAND.md) ·
[WLAN](../archiv/integration/wlan.md) · [USB](../archiv/integration/usb-treiber.md) · [Ton](../archiv/integration/ton-treiber.md) ·
[Platten](../archiv/integration/block-bruecke.md) · [Intel-Anzeige](../archiv/integration/intel-display.md) ·
[Intel-Grafik](../archiv/integration/intel-gt.md) · [NPU](../archiv/integration/intel-npu.md) · [USB4](../archiv/integration/usb4.md)
