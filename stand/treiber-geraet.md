# treiber – Geräteschritte (Stand 25.12., 03:50 UTC)

**Laborkern:** `LABOR_KERN="xhci-irq"`, sonst nichts. Ohne dieses Merkmal sagt 4.7b nichts; alle anderen Schritte gehen mit jedem Kern.
**Statische Programme:** `pcmtest` (ultar-call), `helligkeit` und `xeblit` (beide ultar-hal-gfx), `tastebild` (kernel/ultar-kern/user). `pcmtest` bitte aus
dem Stand mit `--nur-aufnehmen` bauen (Commit steht unten, sobald gepusht); mit einem älteren scheitert 4.1a.
**Skripte:** tools/kern-test/geraet-{treiber,helligkeit,abmelden,usb4,ton-bild}.sh. Alle als root, alles in einen Ordner, hier `P=/data/geraet-treiber`.
Noch keins davon ist am Gerät gelaufen. geraet-treiber.sh ist nur gegen nachgestellte Zählerdateien geprüft.

**Reihenfolge, damit ein Stillstand wenig kostet** – was den Rechner anhalten kann, kommt nach allen anderen Bereichen:
1. gleich nach dem Start: 4.21, 4.1a, 4.7d, 4.2b (lesen, Ton, Aufnahme; 2 Minuten)
2. in der Sitzung der Person: 4.16, 4.15, 4.5b
3. nach allen anderen Bereichen: 4.7b (echte Maus und Tastatur), dann 4.5a
4. ganz am Schluss: 3.20, 4.10, 4.12 Ton – sie nehmen Treiber von laufenden Geräten
geraet-treiber.sh schreibt jede Zeile sofort nach `$P/geraet-treiber.log`. Nach einem Stillstand mit den fehlenden Nummern neu starten.

## 4.21, 4.1a, 4.7d, 4.2b in einem Lauf
Vorbereiten: 5 Minuten nach dem Start; niemand spielt Ton ab, nimmt auf oder hat Einstellungen › Ton offen (die Pegelanzeige hört mit)
Handgriff:   sh $P/geraet-treiber.sh $P 4.21 4.1a 4.7d 4.2b
Erwartet:    GERAET-TREIBER: ALLES OK. Einzeln: „4.21 Grafikkern: running: GuC …“, „4.21 WLAN: … firmware …“; „4.1a in Ruhe: N Tonereignisse in 10 s“ mit
             N unter 50 (vorher rund 1180); „4.1a …: MIKROFON: ALLES OK“; „4.7d fünf Sekunden Ton: N Unterbrechungen“ mit N ab 100; „4.2b … höchstens 60“
             „MIKROFON: STUMM“ hieße: Bilder kommen, alle Werte null – dann bitte die Zeile „peak …, mean …“ an mich. Eine Zeile „--“ ist kein Beleg.

## 4.16 Taste bis Bild
Vorbereiten: als Person: `ulaunch start` mit dem Editor, in das Textfeld klicken (Einfügemarke blinkt), Bildschirmfoto; daraus ein Rechteck um die Marke
             ablesen, etwa 300 Punkte breit und 40 hoch, Marke am linken Rand: X Y
Handgriff:   $P/tastebild X Y 300 40 60
Erwartet:    TASTEBILD: n=60/60 mittel=… median=… p95=… max=…; bitte abschreiben. Einen festgelegten Grenzwert gibt es nicht; in QEMU waren es 23,4 ms im
             Mittel. Kommt „no press changed the rectangle“, stimmt das Rechteck nicht oder das Fenster hat die Tastatur nicht.

## 4.15 Helligkeit am Monitor
Handgriff:   sh $P/geraet-helligkeit.sh $P/helligkeit     (Bild wird etwa 1 s heller oder dunkler)
Erwartet:    GERAET-HELLIGKEIT: ALLES OK. „KEINE“ heißt: dieser Monitor bietet DDC/CI nicht an oder hat es im eigenen Menü aus; das ist kein Beleg.
             Danach mit der Kamera: Einstellungen › Bildschirm › Nachtlicht an → Bild wird sichtbar wärmer; aus → wie vorher

## 4.5b Dienst rechnet auf der Grafikeinheit
Handgriff:   als root `a=$(cat /proc/ultar/gpu_busy_ns); sleep 40; b=$(cat /proc/ultar/gpu_busy_ns); echo "gpu $(((b - a) / 1000000)) ms"`,
             in den 40 s dem Helfer eine Frage stellen, die mehrere Sätze braucht. Danach dasselbe ohne Frage als Vergleich.
Erwartet:    mit Frage mehrere tausend ms, ohne Frage deutlich weniger

## 4.7b xHCI mit Unterbrechung
Vorbereiten: Laborkern; `grep xhci-irq /proc/ultar/geraet` zeigt vier Zahlen (Unterbrechungen, angekündigt, verpasst, kurz davor)
Handgriff:   10 Minuten echte USB-Maus und -Tastatur (nicht die Fernsteuerung, die geht nicht über USB), dabei einmal 1 Minute Ton oder Aufnahme; dann
             sh $P/geraet-treiber.sh $P 4.7b
Erwartet:    kein Einfrieren und „… 0 verpasst“. Dann empfehle ich den Schalter im Auslieferungskern. Mit mehr als 0 bleibt er aus, bitte die Zeile an mich.

## 4.5a Bildkopie durch die Grafikeinheit
Handgriff:   sh $P/geraet-treiber.sh $P 4.5a     (schreibt einmal ein Muster auf den Bildschirm)
Erwartet:    „full screen: GPU … us, processor … us per copy“ und XEBLIT: OK; beide Zahlen bitte abschreiben

## 3.20 Treiber ab- und wieder anmelden
Vorbereiten: alles andere ist fertig; kein Programm benutzt NPU oder WLAN. Die LAN-Karte der eigenen Fernsitzung lässt das Skript aus.
Handgriff:   sh $P/geraet-abmelden.sh 10
Erwartet:    GERAET-ABMELDEN: ALLES OK (NPU, USB4, WLAN, ixgbe je 10 Runden)

## 4.10 USB4
Handgriff:   sh $P/geraet-usb4.sh
Erwartet:    ohne Dock: GERAET-USB4: KEIN DOCK mit „alle Host-Router laufen“. Das belegt nur die Host-Router; der Punkt bleibt „H“, bis ein Dock da ist.

## 4.12 Ton über HDMI oder DisplayPort
Handgriff:   sh $P/geraet-ton-bild.sh $P/pcmtest
Erwartet:    GERAET-TON-BILD: ALLES OK, oder KEINER (der Monitor sagt nicht, dass er Ton spielt; kein Beleg). Ob der Ton zu hören ist, weiß nur ein Ohr.

## Braucht eine Person am Gerät
3.26: Monitorkabel ziehen, Neustart, 2 Minuten warten; über die Fernsitzung `grep ^anzeige= /proc/ultar/anzeige` → Ersatzanzeige 1920x1080, Dienste laufen;
      Kabel stecken → Bild und Anmeldung erscheinen ohne Neustart.
8.4:  Gespräch über Lautsprecher und Mikrofon in einem Raum. Ob der G1 einen Lautsprecher hat, ist noch offen.

## Kein Schritt in diesem Lauf
4.6 (nur virtuelle Maschine) · 7.18 (3.20 deckt das Ab- und Anmelden mit ab; Fehler lassen sich am Gerät nicht auf Befehl erzeugen) · 7.31 (24 Stunden)
