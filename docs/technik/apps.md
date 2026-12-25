# Apps und Programme anderer Systeme

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 und PR #236 · Für: App-Entwickler, Prüfer

## Zweck

Jede App läuft in einer eigenen Zelle. Sie sieht nur ihre Dateien, bekommt nur erlaubte Rechte und kann andere nicht stören.

## Was eine App bekommt

| Schutz | Umsetzung |
|---|---|
| Eigene Kennung | Benutzernummer 20000–49999, dauerhaft an App und Unterzeichner gebunden |
| Eigener Dateibaum | System nur lesend, eigene Daten unter `/data`, nichts Ausführbares dort |
| Rechte | aus dem signierten Manifest; Kamera, Mikrofon und Ähnliches fragt das System nach |
| Zwischenspeicher | eigener Cache-Ordner je App, im Store freigebbar |
| Grenzen | Speicher und Prozesszahl aus `[limits]` |
| Netz | nur mit dem Recht `network` |
| Dateien der Person | nur, was sie im Auswahlfenster „Dateien“ wählt; der Rahmen nennt die App, die fragt |

Zuständig ist der Starter `ultar-launcher`. Er prüft Pakete, legt Zellen an und nimmt Rechte zurück.

- **Eine Person, ein Bestand.** Ohne angemeldete Person startet keine App. Dateien, App-Daten und Rechte gehören der Person, die vorn ist;
  die der anderen liegen unter `/data/ultar/people/`, wo nur der Starter hinkommt. Beim Wechsel tauscht er sie aus. Bricht der Tausch ab,
  liegt danach trotzdem genau eine Person ganz vorn (Linux, 25.12.2026; Wechsel am Gerät, 25.12.2026).
- **Abmelden, Neustart, Ausschalten** warten auf die offenen Apps, am Rechner (`ultar-desktop`, `model/leave.rs`) wie am Handy (`ultar-mobile`,
  `app_leave.rs`): Jede wird gebeten zu schließen, eine mit Ungespeichertem fragt selbst. Am Handy kommt sie dafür nach vorn, eine nach der
  anderen; „Trotzdem“ beendet ohne Warten, „Bleiben“ gar nicht (Linux mit echtem Compositor, 25.12.2026). Danach hat jede Zelle 3 s
  (`stop_grace_ms`); bringt sie gerade eine Datei in die der Person zurück, wartet der Starter bis zu 60 s (`instances/stop.rs`).
- **Eine App, die von selbst endet,** ein Absturz oder ein Fehler beim Start, wird der Person gesagt: „… wurde unerwartet beendet“ mit
  „Erneut öffnen“; hatte sie noch kein Fenster gezeigt: „… konnte nicht geöffnet werden“, ebenso, wenn der Starter sie gar nicht startet
  (Tafel `AppFell`; `unexpected.rs`). Höchstens einmal je App und Minute, und nicht bei einem gewollten Ende: Code 0, `SIGTERM`, Abmelden,
  „Beenden“ in „Aufgaben“ oder ein geschlossenes Fenster. Lehnt eine App des Systems eine Datei ab und sagt der Person selbst, warum, endet sie
  mit Code 79 (`EXIT_TOLD`), und der Starter schweigt; so macht es Ultar Office. Welche App Fenster hat und welches die Person gerade
  schließt, erfährt der Starter vom Compositor über die Hülle (`shell.windows`, `windows.rs`). Bei einem Windows-Programm, das offen war,
  zählt nur ein Signal: Seine Endcodes sagen nichts. Eine Android-App beendet sich auch selbst mit `SIGKILL`; reicht ihr der Speicher nicht, sagt das ihr Dienst
  (Linux, 25.12.2026).
- **Was vor der Trennung da war, gehört dem ersten Verwalter:** Dateien und App-Daten (Starter) ebenso wie die Anordnung des Startbildschirms am
  Handy, die bis dahin unter `default` lag (`model::home::adopt`). Meldet sich zuerst jemand anderes an, bleibt sie liegen und wird niemandem
  gezeigt. Ein Gerät ohne Konto schreibt weiter dorthin (Linux, 25.12.2026).
- **Aufräumen** (Einstellungen: Downloads, Papierkorb, Zwischenspeicher; ab Werk aus) nimmt alte Dateien der Person, die vorn ist, gleich welche
  App sie schrieb, höchstens einmal am Tag. Das Alter zählt ab dem Tag, an dem eine Datei hierher kam oder zuletzt geschrieben wurde: Ein Foto
  von 2011, heute kopiert, ist neu (`clean::here_since`). Was keine glaubwürdige Zeit trägt (Uhr noch nicht gestellt), bleibt (Linux, 25.12.2026).
- **Das Datum geht mit:** Entpacken, Kopieren und Verschieben auf ein anderes Laufwerk in „Dateien“ (`fs/dates.rs`) und das Zurückholen einer
  Datensicherung behalten es, auch bei Ordnern. Zip und RAR bis Version 4 nennen oft nur eine Uhrzeit ohne Zeitzone; sie gilt als hiesige.
- **Zweite Datei.** Ist eine App schon offen, öffnet die nächste Datei ein weiteres Fenster oder das vorhandene nimmt sie an.
- **Neuer Schlüssel eines Herausgebers** gilt nur, wenn der alte ihn unterschrieben übergibt (`ultar_pkg::handover`). Sonst ist es eine andere App.
- **Große Pakete** liest der Starter stückweise: Ultar Office mit 98 MiB brauchte am Gerät höchstens 47 von 64 MiB (25.12.2026).

## Apps des Systems

Liste mit Rechten, erzeugt aus den Manifesten: [referenz/APPS.md](../referenz/APPS.md). Was ins Desktop-Abbild kommt, legt
`tools/vm/system-apps.sh` fest; was der Store anbietet, `tools/release/apps.list`.

### Browser

Die Seiten zeichnet WebKit in einem eigenen Prozess (`external/wpe-host`). Sein einziger Weg nach außen ist das Tor des Browsers
(`apps/ultar-web/src/privacy/gate.rs`): Es löst jeden Namen selbst auf und lässt nur Adressen im Internet durch, auch nach einer
Weiterleitung und wenn ein Name seine Adresse wechselt.

Liegt eine Adresse auf diesem Gerät oder im Heimnetz, lädt der Browser sie nicht von selbst und sagt an der Stelle der Seite, warum (Tafeln
`BrowserRefused`, `BrowserLocalOffer`). Das gilt für getippte und angeklickte Adressen und für Weiterleitungen. Ebenso, wenn erst das Tor merkt,
dass ein Name ins Heimnetz zeigt oder die Seite nicht antwortet (Tafel `BrowserUnreachable`): Es merkt sich je Seite, ob es sie erreicht hat
(`gate_sites.rs`), und das Fenster fragt danach, sobald das Laden endet. WebKit zeigte dort nur eine leere Seite.
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/refused.rs`); am Gerät offen (OFFEN-PLAN 2.10b).

**Zertifikate.** Nimmt die Engine das Zertifikat einer Seite nicht an, lädt sie die Seite nicht und schickt ihr auch keine Anfrage. Sie meldet
dem Fenster, was daran falsch ist und von wann bis wann es gilt (Ereignis 122 des Protokolls). An der Stelle der Seite steht dann der eine
Grund, der zählt, in Alltagssprache (`engine/certificate.rs`; Tafeln `BrowserCertificate`, `BrowserCertificateClock`): zurückgezogen, Uhr
dieses Geräts falsch, für einen anderen Namen, abgelaufen, unbekannter Aussteller, fälschbar. „Zurück“ hat den Fokus und führt zur Seite
davor, sonst zur Startseite.

Einen Weg an der Karte vorbei gibt es nicht, auch keinen versteckten: Wer auf dem Weg zur Seite mitliest, erzeugt genau dieses Bild. Die Person
kann beides nicht unterscheiden, und wer die Warnung wegklicken könnte, täte es gerade dann. Beheben kann es nur, wer die Seite betreibt. Geräte
im Heimnetz sind ein anderer Fall (unten). Ob ein Zertifikat zurückgezogen ist, erfährt die Engine nur, wenn die Seite es selbst mitschickt
(OCSP-Stapling); beim Aussteller nachzufragen, verriete ihm, welche Seite die Person öffnet.
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/certificate.rs`; mit dem echten WebKit `tools/release/web-check.sh`: unbekannter Aussteller,
anderer Name, abgelaufen, zurückgezogen, falsche Uhr; keine Anfrage kam an); am Gerät offen (OFFEN-PLAN 2.25).

**Seiten im Heimnetz.** Router, Drucker und Netzspeicher öffnet der Browser, wenn die Person es will: Die Karte bietet „Im Heimnetz öffnen“
an, der Systemdialog fragt einmal je Adresse (Tafel `BrowserLocalAsk`), und das Ja gilt, bis der Browser endet, oder von jetzt an (`home.tsv`
im Profil, zurücknehmen im Blatt der Seite). Dieses Gerät selbst öffnet er nie.

Das Tor einfach für diese Adresse zu öffnen, wäre falsch: Dann erreichte sie auch jede Seite aus dem Internet, als Bild, mit `fetch`, durch
eine Weiterleitung oder einen Namen, der plötzlich dorthin zeigt. Das Tor der Internet-Seiten bleibt deshalb, wie es ist. Jede erlaubte Adresse
bekommt stattdessen

- ein eigenes Tor (`gate_home.rs`), das nur zu dieser einen IP-Adresse führt, nicht zu anderen Geräten, nicht zu diesem Gerät, nicht ins
  Internet; ein Name zählt nur, solange er dorthin zeigt;
- einen eigenen Tab der Engine mit eigener, flüchtiger Netz-Sitzung (`uw_tab_create_home`, Befehl 22 des Protokolls), die nur dieses Tor kennt:
  keine Kekse, kein Speicher und keine Verbindung gemeinsam mit anderen Seiten.

| Fall | Was der Browser tut |
|---|---|
| Eine Seite oder andere App nennt die Adresse | öffnet nie von selbst, auch nicht nach „immer“; der Knopf führt nur zur Startseite des Geräts, denn `…/reboot` in einem Link wäre sonst ein Befehl |
| Ein erlaubter Name zeigt auf ein anderes Gerät | gilt als neue Adresse, der Browser fragt wieder |
| Eine Seite im Heimnetz führt hinaus | ihr Weg endet am Gerät; die Adresse öffnet sich auf Wunsch in einem eigenen Tab |
| Das Gerät hat ein selbst ausgestelltes Zertifikat | gilt nur, wo die IP-Adresse selbst steht, und bis der letzte Tab dieses Geräts schließt; das Blatt der Seite sagt, dass niemand dafür bürgt. Unter einem Namen führt die Karte zur Adresse (Tafel `BrowserCertificateHome`); zeigt das Gerät dort plötzlich ein anderes, steht das da |
| Das Gerät bedient nur eine Verbindung zugleich | WebKit hält eine auf Vorrat und wartete ewig. Schweigt das Gerät auf einer neuen Verbindung 1 s, schließt das Tor eine alte, auf der nichts mehr aussteht (`gate_turns.rs`) |
| Der Browser geht über Tor | nur IP-Adressen, keine Namen: Die Frage nach dem Namen ginge an Tor vorbei |
| Das Gerät hat eine öffentliche IPv6-Adresse (die hat in IPv6 jedes) | gehört ebenso zum Heimnetz: Schickt dieses Gerät dorthin von einer eigenen Adresse mit derselben ersten Hälfte (/64), ist es ein Nachbar (`Net::is_near`) |

„Immer“ gilt für die Adresse, nicht für das Netz: In einem fremden WLAN steht hinter derselben Adresse ein anderes Gerät, und wenn die Person
sie eintippt, öffnet es sich ohne Frage.
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/local.rs`; mit dem echten WebKit `tools/release/web-check.sh`: Eine Internet-Seite versucht es
vor und nach der Freigabe mit Bild, `fetch`, Rahmen, Formular, WebSocket, Weiterleitung und umgebogenem Namen, und weder im Heimnetz noch an
diesem Gerät kommt etwas an); QEMU mit dem Gerätepaket, 25.12.2026 (`tools/geraet-oberflaeche/ablaeufe/browser.txt`: Karte, Frage im
Systemdialog, Ablehnen, einmal, immer, selbst ausgestelltes Zertifikat; öffentliche IPv6-Adressen dort noch nicht); am Gerät offen
(OFFEN-PLAN 2.10b).

**Tracking-Schutz.** WebKit blockiert nach den Regeln aus EasyList und EasyPrivacy, die das Bündel der Engine mitbringt. Der Engine-Prozess
sagt dem Fenster beim Start und bei jeder Änderung, ob seine Liste wirkt (`engine::Filter`, Ereignis 121 des Protokolls). Nur dann steht da
„an“. Fehlt sie, sagen Startseite, Schild, Einstellung und Seitenblatt „keine Filterliste vorhanden“, und der Schalter ist aus und gesperrt
(Tafeln `BrowserNoFilter`, `BrowserNoFilterSetting`). Die Reader-Engine hat keine Liste. Übersetzt ist die Liste schon im Bündel; sie wirkt,
bevor die erste Seite lädt. Passt die Übersetzung nicht zur Liste, übersetzt das Gerät sie beim Start, und das Fenster sagt so lange „wird
vorbereitet“. Wie die Listen ins Bündel kommen: [LIEFERUNG.md](../LIEFERUNG.md).
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/protection.rs`; mit dem echten WebKit `web-check.sh`: Von drei Trackern einer Seite wird mit
Liste keiner gefragt, ohne Schutz jeder); QEMU mit dem Gerätepaket, 25.12.2026 (`browser.txt`: Von fünf Bildern einer Seite kommt nur das
gewöhnliche an, ohne Schutz alle fünf); am Gerät offen (OFFEN-PLAN 2.10b).

**Die Sprache der Person bleibt im Fenster.** Jeder Seite sagt der Browser, die Person spreche Englisch (`privacy/persona.rs`). Was WebKit selbst
in eine Seite schreibt, kann die Seite lesen oder an seiner Breite messen. In der Sprache der Person verriete es sie, deshalb spricht dort,
wo es geht, das Fenster:

| Stelle | Umsetzung |
|---|---|
| Rückfragen einer Seite, Auswahllisten, Dateiauswahl, Kontextmenü | zeichnet das Fenster (`app/page_ui.rs`, `page_context.rs`) |
| Ein Formular wird nicht abgeschickt | Eine Meldung des Fensters sagt, was dem markierten Feld fehlt (`app/forms.rs`, Ereignis 123). Der Wirt erfährt es von einem Skript, das die Seite nicht sieht, und blendet WebKits englische Blase aus (`uw_form.c`). `validationMessage` bleibt Englisch. Eigene Worte der Seite stehen als solche da: „Die Seite sagt …“ |
| Knöpfe „Choose File“, „Submit“, „Reset“ ohne eigene Beschriftung | bleiben Englisch: Die Seite kann ihre Breite messen |
| Videosteuerung („Loading…“, „Error“, „Live Broadcast“) | bleibt Englisch: Die Worte sind fest in WebKit eingebaut, erst ein eigener Bau von WebKit änderte sie |

Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/forms.rs`; mit dem echten WebKit `web-check.sh`: 24 Formulare, jeder Grund kommt einmal an, die
Blase ist weg, die Seite liest dieselben Worte wie zuvor); am Gerät offen (OFFEN-PLAN 2.26).

### Kalender

Die App `ultar-calendar` zeigt Monat und Termine; die Termine selbst hält der Dienst `ultar-calendard`, je Person eine geprüfte Datei mit
höchstens 4096 Einträgen. Er kennt Serien, ganze Tage, Zeitzonen und Erinnerungen und läuft nur, wenn jemand fragt oder eine Erinnerung
bevorsteht. Eine `.ics`-Datei liest die App in ihrer Zelle (`ultar-ical`): Der Dienst sieht die fremde Datei nie, und nichts kommt in den
Kalender, bevor die Person „Übernehmen“ drückt. Eine beschädigte Datei überschreibt er nicht. Was eine Datei an Serien verlangt, hat Grenzen für
Zeit und Speicher (N-85, N-104, N-105).
Beleg: Linux und QEMU/KVM mit dem Gerätepaket, 25.12.2026; am Gerät offen (OFFEN-PLAN 11.14).

### Bilder

`ultar-images` zeigt JPEG, PNG, GIF, WebP, BMP, TIFF und SVG; was eine Datei ist, sagt ihr Inhalt, nicht ihr Name.

| Teil | Umsetzung |
|---|---|
| Jede Bilddatei, Foto wie Zeichnung | liest ein zweiter Prozess derselben App ohne Rechte (`reader.rs`, `apps/ultar-apart`): kein Programm, keine Datei, höchstens 20 s und drei Viertel des Speichers der App, damit dem Fenster immer etwas bleibt. Stürzt er ab, nimmt er zu viel Speicher oder braucht er zu lange, sagt das Fenster, dass dieses Bild nicht gezeigt werden kann, und lebt weiter |
| Tempo | Datei und Bildpunkte liegen im geteilten Speicher (`ultar_sys::memory`) und werden nicht kopiert. Seine Größe steht fest, bevor der Leser anfängt (256 MB für die Bildpunkte), und wächst nicht; er ist gegen jede Änderung versiegelt, bevor die andere Seite hineinsieht. Für jede Datei gibt es einen eigenen Prozess, und der nächste steht schon bereit. Geht die Person weiter, endet der alte sofort |
| Vorschaubilder in „Dateien“ | ebenso (`ultar-files`, `fs/pictures.rs`), auch Schnellansicht und „Text lesen“. Dort liest ein Prozess die Bilder eines Ordners nacheinander; ein Bild, das ihn beendet, bleibt ohne Vorschau, die nächsten haben ihre |
| Kein zweiter Prozess | Lässt sich keiner starten, liest das Fenster selbst; „Bilder“ schreibt das ins Protokoll |
| Zuschneiden, Drehen, Schwärzen | nur im Speicher; „Speichern unter“ schreibt über das Auswahlfenster eine neue Datei (ein JPEG bleibt eines, sonst PNG) ohne Angaben zu Ort und Kamera. Bevor etwas verloren geht, fragt die App |
| Diaschau | ganzer Bildschirm, hält ihn wach, überspringt Unlesbares |
| Als Hintergrund | Die App rechnet das Bild auf die Größe des Bildschirms (`shell.wallpaper_room`) und gibt der Hülle nur Bildpunkte in einem Speicher-Deskriptor (`shell.wallpaper`, höchstens 4096 × 2304). Die Hülle liest keine Bilddatei. Sie behält die Punkte je Person (`/data/ultar/desktop/<person>/wallpaper.rgb`) und stellt `appearance.wallpaper.mode` um |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-images -p ultar-apart -p ultar-files`, `ultar-desktop --test e2e_wallpaper`). Mit dem
Gerätepaket auf dem Ultar-Kern in QEMU, 25.12.2026 (`tools/kern-test/apps-funktion.sh`): anzeigen, nächstes Bild des Ordners, zwei kaputte
Dateien; Zuschneiden und Speichern in QEMU nur, als noch das Fenster selbst las. Am Gerät offen (OFFEN-PLAN 9.12, 9.20).

### PDF

`ultar-pdf` zeigt, durchsucht, beschriftet, unterschreibt, schwärzt und druckt PDF-Dateien. Eine Änderung hängt es an die Datei an
(`ultar-office`, `pdfedit`); nur beim Schwärzen entsteht sie neu.

| Teil | Umsetzung |
|---|---|
| Wer das Dokument liest | ein zweiter Prozess derselben App ohne Rechte (`apart.rs`, `apps/ultar-apart`): Öffnen, Lesezeichen, Felder, Seiten, Worte, Bilder für den Drucker, jede Änderung und die Suche des Helfers über alle Dokumente. Im Fenster liegen nur die Bytes und was sie bisher ergaben |
| Eine Seite, an der er endet | weil er abstürzt, zu viel Speicher will (mehr als drei Viertel dessen, was die App hat) oder länger als 20 s rechnet: Sie bekommt ein Kreuz, der Vorleser sagt „Diese Seite kann nicht angezeigt werden“, und nach ihr wird nicht mehr gefragt. Ein neuer Prozess öffnet das Dokument und zeichnet die übrigen. Blättert die Person weiter, wartet die nächste Seite höchstens 3 s auf eine, die nicht fertig wird |
| Eine Änderung, an der er endet | (Grenze: 5 Minuten) kommt nicht zustande, und das Fenster sagt es. Das Dokument und alles, was vorher eingetragen wurde, bleiben; Speichern braucht den Leser nicht |
| Speicher | Dokument und neue Datei liegen im geteilten Speicher (`ultar_sys::memory`). Seine Größe steht fest, bevor der Leser anfängt, und wächst nicht: beim Anhängen 64 MB mehr als das Dokument. Der Prozess selbst darf keine Datei länger machen, als dieser Speicher ist |
| Neue Datei | gilt nur, wenn sie mit den alten Bytes beginnt (beim Schwärzen prüft der Leser sie, siehe unten) |
| Kein zweiter Prozess | Lässt sich keiner starten, liest das Fenster selbst und schreibt das ins Protokoll |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-pdf`; `--test apart` mit einer Seite, die allen Speicher will, einer, die nie endet, und einem
Leser, der beim Ändern abstürzt, hängt oder ohne Ende schreibt). Mit dem Gerätepaket auf dem Ultar-Kern in QEMU, 25.12.2026
(`tools/kern-test/apps-funktion.sh`, Teil „kaputt“): `zuviel.pdf` will mehr Speicher, als die App hat, `zulang.pdf` endet nie; das Fenster
lebt, und die Seite danach steht nach höchstens 3 s da. Am Gerät offen (OFFEN-PLAN 9.20).

### Medien

`ultar-media` spielt Musik, H.264 in MP4 und MKV und die AVI-Videos der Kamera (`platform/ultar-playback`, alles in Software).

| Teil | Umsetzung |
|---|---|
| Untertitel als Text | Spuren in MP4 und MKV oder eine Datei daneben (`.srt`, `.vtt`, `.ass`, `.ssa`); die Zeile steht unter dem Film |
| Untertitel als Bilder | Blu-ray (PGS: Spur in MKV oder `.sup`) und DVD (VobSub: Spur in MKV oder `.idx` mit `.sub`). `platform/ultar-subpictures` liest sie ohne fremden Code; ein Bild hat höchstens 4096 Punkte je Seite und 4 Millionen im Ganzen. Sie liegen an der Stelle der Scheibe über dem Film, in kleinen Fenstern größer. Suchen und Malen laufen neben dem Fenster |
| Grenze der Arbeit | Alle Spuren eines Films und die Dateien daneben teilen sich bei der Suche eine Summe (`effort.rs`): Jeder Schritt und jedes gelesene oder ausgepackte Byte kostet etwas, zusammen höchstens zehn Sekunden Rechenzeit. Ist sie verbraucht, endet die Suche, und was bis dahin gefunden ist, steht zur Wahl. Ein Film von drei Stunden mit 32 Spuren braucht weniger als die Hälfte. Das Lesen einer Zeile hat eine eigene Grenze (eine halbe Sekunde) |
| Bild des Films | Form, Drehung und Farben sagt der H.264-Strom oder der Kopf der Spur, und so wird der Film gezeigt: von DVD breiter als seine Punkte, vom hochkant gehaltenen Handy aufrecht (`shape.rs`, `look.rs`). Bis Full HD bleibt jeder Punkt, 4K wird halbiert; das Fenster glättet beim Verkleinern und Vergrößern |
| Wiedergabeliste | rollt für sich: ab 640 Punkten Breite an der Seite, sonst unter dem Spieler. In einem Ordner mit Hunderten Dateien zeigt sie die 200 um die laufende |
| Werkzeuge | unter 1024 Punkten nur die Zeichen; was an ist, hat ein zweites Zeichen daneben. Am Handy zwei Zeilen |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-subpictures -p ultar-playback -p ultar-media`; ffmpeg liest die Prüfdateien und zeigt dasselbe Bild;
Fuzz-Ziel `subpictures` in `tools/fuzz`); Film und Untertitel mit dem Gerätepaket in QEMU/KVM; Film mit Ton am Gerät offen (OFFEN-PLAN 9.7a).

### Drucken

Apps mit „Drucken“ setzen die Seiten selbst (`apps/ultar-printing`) und reichen PDF oder PWG-Raster über eine Pipe an `ultar-printd`.

- Der Dienst liest kein Dokument. Er spricht IPP Everywhere, nur im Heimnetz, und fragt vor jedem Drucker und jedem Auftrag im Systemfenster.
- Kann der Drucker verschlüsseln, merkt sich der Dienst beim Hinzufügen seinen Schlüssel und nimmt danach nur noch ihn. Zeigt er einen anderen,
  fragt das System, bevor etwas gesendet ist. Kann er es nicht, steht das im Dialog.
- Ohne echten Drucker prüfen: `python3 tools/druck/ersatzdrucker.py` ist ein Drucker als Programm. Er meldet sich im Netz, legt jeden Auftrag ab
  und beschreibt ihn in einer Zeile.

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-print -p ultar-printing`) und QEMU/KVM mit dem Gerätepaket gegen den Ersatzdrucker; am Gerät offen
(OFFEN-PLAN 11.20).

### Digital signieren

Der PDF-Leser hält keinen Schlüssel: Er schickt `ultar-docsignd` nur die Prüfsumme des Dokuments, die Person bestätigt im Systemfenster.

| Teil | Umsetzung |
|---|---|
| Schlüssel | je Person einer (ECDSA P-256), beim ersten Ja erzeugt, nur im Ordner des Dienstes; der Dienst hat kein Netz |
| Zeitstempel | Einstellung `privacy.time_stamp` je Person, ausgeliefert leer: dann ohne Zeitstempel, und der Leser sagt es. Den Weg ins Netz hat `ultar-stampd`; hinaus geht nur eine Anfrage nach RFC 3161 |
| Wem geglaubt wird | Die Person trägt nur die Adresse ein. Die Stelle, zu der die erste Antwort führt, merkt sich der Dienst; führt eine spätere woandershin, bleibt die Signatur ohne Zeitstempel, bis die Adresse neu eingetragen ist (`docsign.forget_provider`). Mit `http://` kann schon die erste Antwort von jemand anderem kommen; das steht dann unter dem Feld (Tafel `SettingsTimeStampPlain`) |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-docsign`, Prüfpartner und eine Antwort von OpenSSL; der Hinweis `ultar-settings --test
security_page`); gegen einen echten Anbieter noch nicht gelaufen.

### Dokument und Tabelle

`ultar-doc` und `ultar-sheet` lesen und schreiben Word- und Excel-Dateien mit eigenem Code (`apps/ultar-office`). Sie gehören zum
Handy-Abbild; der Desktop hat dafür Ultar Office.

| Teil | Umsetzung |
|---|---|
| Was verloren ginge | `docx::lossy_features` und `xlsx::lossy_features` nennen beim Öffnen jeden Teil, den das Modell nicht trägt. Die Tabelle zeigt ihn in einer eigenen Ansicht (Inhalte, Aussehen, was bleibt), aus der Leiste jederzeit wieder; das Dokument in einer Meldung |
| Original | vor dem ersten Speichern als „….original.xlsx“ oder „….original.docx“ daneben. Ist dort kein Platz (einzeln übergebene Datei, `.xlsm`), fragt „Speichern“ nach einer neuen Datei |
| Sehr lange Listen | ein Blatt zeigt höchstens 1 048 576 Zeilen und 16 384 Spalten. Eine CSV mit mehr wird ganz geöffnet, das sagt beim Öffnen eine Meldung, und ganz als Text gespeichert; auch die Wiederherstellungskopie hält jede Zelle an ihrem Platz. Als `.xlsx` (dort nennen sie andere Programme beschädigt) und zum Drucken ist sie „zu groß“ |
| Grenzen | geöffnet werden 4 Mio. Zellen und 64 MB Text. Texte stehen in der `.xlsx` wie bei Excel einmal (`xlsx/strings.rs`), Blätter werden stückweise geschrieben und gelesen (`xlsx/package.rs`): Was gespeichert wird, lässt sich hier wieder öffnen (`ultar-sheet/tests/large.rs` misst Zeit und Speicher) |
| Ziffern, die keine Zahl sind | „01067“, „-0815“, „007.50“, Rufnummern mit Plus („+4930…“, ab sieben Ziffern) und ganze Zahlen mit mehr Stellen, als eine Zahl fasst, sind Text (`sheet::literal`): im Blatt, in der `.xlsx`, in der Wiederherstellungskopie. CSV → `.xlsx` → CSV gibt dieselben Ziffern. `=A1+1` und `COUNTIF` nehmen ihren Zahlwert, `SUM` lässt sie aus wie Excel, beim Sortieren stehen sie zwischen den Zahlen |
| Aussehen ohne Inhalt | Farbe und Format leerer Zellen und die Höhe leerer Zeilen werden gelesen und gespeichert, höchstens 1 Mio. leere Zellen je Datei. Das erste Format der Datei ist das schlichte: Andere Programme geben es jeder Zelle ohne eigenes |
| Viele Zellen | je 256 Zellen ein Block (`cells.rs`); Kopien einer Mappe teilen ihre Blöcke, eine Änderung danach nimmt nur den einen. So schreibt ein eigener Faden die Mappe, wie sie beim Beginn war: die Wiederherstellungskopie immer (`recover.rs`), das Speichern ab 20 000 Zellen und in übergebene Dateien (`saving.rs`, `ultar_pick::Saves`). Was danach eingegeben wird, bleibt ungesichert; eine Kopie, die niemand mehr braucht, erscheint nicht. Mit 4 Mio. Zellen wartet das Fenster 2 ms, vorher die ganze Zeit (5 bis 15 s); der Speicher erreicht 428 statt 553 MB, beim Wiederherstellen 703 statt 960 von 1024 MB (Linux, 25.12.2026) |
| Eine Zelle in der letzten Ecke | macht den benutzten Bereich 17 Milliarden Plätze groß. `SUM`, `COUNT`, `MAX`, `COUNTBLANK` und ihre Verwandten fassen nur belegte Zellen an; was jeden Platz der Reihe nach braucht (`VLOOKUP`, `SUMIF`, Rechnen mit Blöcken), ist ab 4 Mio. Plätzen `#NUM!`; Speichern als CSV, Kopieren und Füllen sagen, dass es zu viel ist |
| Formeln | Tabellenspalten und benannte Bereiche werden beim Lesen zu Zellen (`xlsx/names.rs`). Wo ein Wert gefragt ist, gilt der in der eigenen Zeile oder Spalte; wo viele gefragt sind, rechnet die Formel Feld für Feld (`sheet_blocks.rs`) |
| Prüfdateien | von Excel und Word selbst gespeichert, aus Apache POI (`apps/ultar-office/tests/fixtures/poi`, Apache-Lizenz 2.0). Kaputte und feindliche: Word, Excel, PDF (lesen, ändern, schwärzen), `.ics` und Archive laufen als Fuzz-Ziele `office`, `pdf`, `ics`, `archives` (`tools/fuzz`); Eingaben, die einmal etwas fanden, liegen in `tools/fuzz/regressions` und laufen bei jeder Änderung an den Lesern mit |
| Zeit am Gerät | `tools/kern-test/buero-zeit.sh proben` baut die Zeitprüfungen als Programme ohne Bibliotheken; am Gerät misst `sh geraet-medien.sh zeit` Öffnen, Rollen, Tippen und Speichern gegen die Vorgaben |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-office -p ultar-sheet -p ultar-doc`); Zeiten nur in QEMU/KVM, am Gerät offen (OFFEN-PLAN 9.14).

### Bilder, Medien und Drucken am Gerät prüfen

`tools/kern-test/geraet-medien.sh` läuft in Ultar als root und braucht den Ordner `proben` daneben (`geraet-medien-proben.py`). `vor` legt
Prüfdateien in die Ordner der Person, `auf text|film|drucken|word|excel|powerpoint` öffnet sie, `nach` liest ab, was die Apps daraus gemacht
haben. Letzte Zeile: „GERAET-MEDIEN: ALLES OK“. Medien und Bilder schreiben dafür ins Protokoll, wie lange gespielt, wie viel Ton angenommen
und wie viele Textzeilen gelesen wurden, nie einen Namen.

## Eine App bauen

1. Crate unter `apps/ultar-<name>` mit `ultar-app.toml` und `locales/{ar,en,de}.ftl` anlegen; `apps/ultar-pdf` ist ein gutes Vorbild.
2. Zustand, Logik und Ansicht trennen; Dienste nur in `service.rs` ansprechen.
3. Rechte klein halten. Dateien über die Auswahl des Systems öffnen, nicht über Ordnerrechte.
4. Regel für die App in `bus-policy.toml` ergänzen; ein Test hält Regeln und Manifeste zusammen.
5. Tests für Logik, Ablauf und Darstellung in drei Sprachen.
6. Paket `.uap` bauen und signieren (`tools/release/build-apps.sh`).

Verbindliche Regeln: [referenz/APP-REGELN.md](../referenz/APP-REGELN.md).

Was mehrere Apps brauchen, liegt in eigenen Kisten: Rechtschreibung mit F7 in `apps/ultar-spelling` (Editor, Dokument, Tabelle),
Dateiauswahl in `ultar-pick`. Beim Speichern unter einem Namen steht die Tastatur im Namensfeld; die Eingabetaste speichert. Geschrieben
wird auf einem eigenen Faden; solange steht „wird gespeichert“ unten im Fenster, und das Schließen wartet darauf.

## Apps aus der Werkstatt

Der App-Builder setzt sie aus geprüften Bausteinen zusammen (`apps/ultar-appkit`) und signiert sie mit dem Schlüssel des Geräts;
sie heißen `local.<name>` und laufen im Profil `app.standard`, ohne Netz und ohne Ordner der Person.

| Fähigkeit | Weg |
|---|---|
| Tabelle einlesen | die Person wählt die Datei in „Dateien“; Spalten nach Namen, Vorhandenes bleibt, vor dem Übernehmen eine Frage |
| Tabelle oder PDF ablegen | die Person wählt den Ort; die Datei heißt nach App und Inhalt („Mein Lager - Artikel.xlsx“), Beträge stehen in ihrer Sprache, Text aus der App wird nie zur Formel |
| Code scannen | Kameradienst, zwei gleiche Bilder nacheinander zählen; das System fragt die Person und nennt die App „auf diesem Gerät gebaut“ |

Installiert wird über `launcher.install_made`, das nur der App-Builder rufen darf: Der mitgegebene Schlüssel gilt für dieses eine Paket,
dessen Name mit `local.` beginnen muss, und ein Verwalter bestätigt es im Systemdialog („Diese App hat dieses Gerät selbst gebaut“).
Die Frage nennt den Namen, den die Person gewählt hat (`[form] names`, aus dem Bauplan), und dahinter die Kennung.
Vertraut wird dem Schlüssel danach nirgends; eine neue Fassung kommt nur mit demselben. Andere Geräte nehmen das Paket nicht an.

**Gleiche Namen.** Installierte Apps teilen sich alle Personen eines Geräts, jede signiert mit ihrem eigenen Schlüssel. Bauen zwei eine App „Lager“,
lehnt der Starter die zweite ab, bevor er jemanden fragt (`ERROR_NAME_TAKEN`), auch wenn die erste entfernt ist und ihre Daten noch da sind. Der
App-Builder sagt, dass der Name jemand anderem gehört, und bietet „Lager 2“ an; mit dem neuen Namen bekommt das Projekt eine eigene Kennung, und
beide Apps liegen nebeneinander. Der Helfer hört denselben Grund und schlägt einen Namen vor (Linux mit echtem Starter, 25.12.2026).

Die Rechte leitet `kit.rs` aus dem Bauplan ab: Kamera und Dateiauswahl bekommt nur, wer den Baustein hat. Die Kamera darf im
Standardprofil nur eine App dieses Geräts anmelden (`Profile::of`), keine aus dem Store.

## Datensicherung

`apps/ultar-backup` sichert die Bereiche der Person (Dokumente, Bilder, Videos, Musik, Schreibtisch, Downloads, persönlicher Ordner)
auf ein Laufwerk, nicht die Daten der Apps und nicht die Einstellungen.

- **Format:** `Ultar-Backup/<Zufallsname>/` im offenen Format von restic, geschrieben mit `rustic_core`. Jedes Stück liegt einmal da,
  gepackt und verschlüsselt; Namen und Inhalte sind auf dem Laufwerk nicht zu lesen.
- **Schlüssel:** Die Passphrase (mindestens 10 Zeichen) öffnet die Sicherung überall. Das Gerät behält den Schlüssel, nicht die
  Passphrase, im Datenbereich der App (`backup.json`, nur für die App lesbar).
- **Von selbst:** Ein Hintergrundprogramm folgt `backup.enabled`, `.schedule`, `.time` und `.keep_versions`. Ist das Laufwerk nicht da,
  sichert es, sobald es wieder da ist, und erinnert nach einigen Tagen. Es sieht nur die Dateien der Person, die vorn ist.
- **Wahl des Laufwerks** (`offer.rs`): Was ein Laufwerk ist, sagt der Laufwerksdienst (`volumes.state`), nicht der Ordner. Angeboten
  werden nur beschreibbare Laufwerke der Person mit mindestens 80 MiB Platz, keine Startpartitionen: erst was sich abziehen lässt (das
  mit dem meisten Platz ist gewählt), dann eingebaute. Reicht der Platz nicht für die gewählten Bereiche, sagt es das und ist nicht wählbar.
- **Lesen vom Laufwerk:** Die acht zuletzt gelesenen Packdateien bleiben offen (`drive.rs`), denn der Kern liest eine Datei unter 64 MiB
  beim Öffnen ganz. Das Tor SICHERUNG liest für 38 MB 168 MB (FAT) und 223 MB (exFAT, 25.12.2026) und lässt höchstens das Siebenfache zu.
- **Fehler:** Die Person liest einen Satz, das Protokoll nennt Stelle und Grund (`ultar-backup: "data/…" on the drive: …`). Zu wenig
  freier Arbeitsspeicher ist ein eigener Satz, kein „Das Laufwerk antwortet nicht mehr“ (`fault.rs`).
- **Abbruch:** Jede Datei bekommt ihren Namen erst, wenn sie auf dem Laufwerk steht, die Fassung zuletzt. Bricht ein Lauf ab, bleiben
  die früheren Fassungen, wie sie waren.
- **Zurückholen:** immer ein ganzer Bereich in einen neuen Ordner der Dokumente; überschrieben wird nichts.
- **Mehrere Geräte an einer Sicherung:** Jedes hat eine zufällige Kennung in seinen Fassungen (`Kept::device`) und räumt nur die
  eigenen auf. Ein neues Gerät verdrängt die Fassungen eines verlorenen nicht. Daneben steht, verschlüsselt wie der Rest, der Name,
  den die Person dem Gerät gab (`sharing.device_name`).
- **Andere Geräte:** Liegen Fassungen anderer Geräte in der Sicherung, stehen sie auf der ersten Seite: Name, Zahl, Zeitraum, Größe
  der neuesten. „Entfernen“ fragt nach, löscht genau diese Fassungen (nie eine des eigenen Geräts) und gibt den Platz sofort frei.
  Solange ein anderer Lauf an derselben Sicherung ist, geht es nicht; bricht es ab, räumt der nächste Lauf den Rest weg
  (`Kept::uncleared`). Fassungen von vor dem 25.12.2026 haben keinen Namen und heißen „Gerät ohne Namen“; ein neu eingerichtetes
  Gerät findet dort auch seine eigenen früheren. Tafeln: Entwurf, Freigabe des Inhabers steht aus.

Netzfreigabe und Ultar-Konto als Ziel fehlen.

## Kamera

| Teil | Umsetzung |
|---|---|
| Bilder | `/dev/ultar/kamera` … `kamera4` (je mit `-voll`) → `ultar-camerad`, der einzige Halter des Rechts `camera` → Strom an die App (`ultar-camstream`) |
| Mehrere Kameras | Die App fragt mit der Nummer und erfährt die Anzahl. Der neue Strom beginnt, bevor der alte endet: „Nur diesmal“ gilt weiter |
| Zoom | die Mitte des Bildes, vergrößert (1×, 2×, 4×); bei 1× bleibt das Foto das Bild der Kamera, sonst wird die Mitte neu gepackt |
| Codes | `ultar-codes` liest QR, EAN-13, EAN-8, UPC-A, Code 128 und Code 39 |
| Webadresse | Frage mit dem Namen der Seite, dann `launcher.resolve` und `launcher.start`; Warnung ohne Verschlüsselung, bei einem Namen vor „@“ und bei fremden Buchstaben |
| WLAN-Code | `settings://wifi/join?…` (`ultar-bus`, `NetCode`): Die Einstellungen fragen, erst dann wird verbunden. Das Kennwort steht im Aufruf und im Feld des Dialogs, nie im Bild, in der Zwischenablage oder im Protokoll |

Im Reiter „Dokument“ liest „Text erkennen“ das Blatt, das die Kamera zeigt, geradegerückt wie eine Seite, und bietet den Text zum
Kopieren an. Die gescannten Seiten liest der Dienst nebenher; ihre Worte liegen im PDF unsichtbar über dem Bild. Wer speichert, bevor
alles gelesen ist, wartet kurz oder nimmt „Ohne Text speichern“ (`app_text.rs`; Linux, 25.12.2026).

Anordnung: Fenster ab 760 Punkten in einer Zeile, darunter eine eigene Zeile für Zoom und Selbstauslöser, unter 480 Punkten Höhe
alles neben dem Bild (`apps/ultar-camera/src/app_bar.rs`). Eine Kamera mit beweglichem Objektiv wird noch nicht gesteuert.

## Schwärzen

Was die Person schwärzt, ist danach nicht verdeckt, sondern weg. Sie tippt Wörter an oder zieht Bereiche auf.

| App | Was geschieht | Code |
|---|---|---|
| PDF-Leser | Die Seite wird gezeichnet, geschwärzt und als Bild an ihre Stelle gesetzt; die sichtbaren Worte außerhalb der Flächen bleiben als unsichtbarer Text. Die unsichtbare Textschicht eines Scans geht ganz weg, denn niemand sieht, was sonst noch in ihr steht; „Text erkennen“ liest die geschwärzte Seite neu aus ihrem Bild. Die Datei entsteht neu, nur aus dem, was noch gebraucht wird: ohne frühere Fassungen, alte Seite, Links, Notizen und Felder dieser Seite, Strukturbaum und Signaturen; ohne Bilder und Schriften, die nur sie zeigt (auch wenn sich die Seiten ein `/Resources` teilen), ohne angehängte Dateien und Beschreibungen (XMP, `/PieceInfo`). Lesezeichen und Eigenschaften, die ein geschwärztes Wort wiederholen, nennen es nicht mehr | `ultar-office` `pdfedit/redact.rs`, `ultar-pdf` `edit_black.rs` |
| Bilder | Die Bildpunkte werden übermalt; gespeichert wird eine neue Datei | `ultar-images` `app_black.rs` |

Bevor der PDF-Leser die neue Datei nimmt, öffnet er sie wieder: Ist eine Fläche nicht schwarz oder ein Wort darin noch lesbar, gibt es
keine Datei. Bis zum Speichern bringt „Rückgängig“ alles zurück. Beleg: Linux, 25.12.2026, auch an Dateien aus Chrome und LibreOffice.
Die Tafeln sind Entwürfe (`design/entwuerfe/texterkennung.py`); die Freigabe des Inhabers steht aus.

## Programme anderer Systeme

| Art | Weg | Beleg |
|---|---|---|
| Linux `.deb` | Linux-Bereich auf Basis von Ubuntu, Wayland und X11 | QEMU/KVM, 25.12.2026: `mousepad` und `nedit` (X11) geöffnet, beschrieben, größer und kleiner gezogen, geschlossen, entfernt |
| Windows `.exe`, `.msi` | Wine im Linux-Bereich, gemeinsame Vorlage (rund 390 MB je App) | QEMU/KVM, 25.12.2026: 7-Zip aus seiner `.msi` und Notepad++ aus seiner `.exe` ebenso |
| Android `.apk` | Android-Laufzeit (ART); 256 MB Heap ab 4 GiB Speicher, darunter kleiner | QEMU mit dem Gerätepaket (25.12.2026): Baustein aus dem Store, eigene Prüf-App mit der echten Laufzeit einbauen, vier Rechtefragen, Mitteilung, entfernen |

`ultar-foreign` erkennt die Datei am Inhalt, ein Verwalter bestätigt die Installation, und jedes Programm bekommt seine eigene Zelle.
Einen unsicheren Modus gibt es nicht. Die Laufzeiten sind signierte Komponenten aus dem Store. Auch diese Programme bekommen Dateien nur
über das Auswahlfenster des Systems. Von 17 Angriffen eines Linux-Programms aus seiner Zelle kamen 16 nicht durch; der letzte, viele
Prozesse starten, endet an der Grenze der Zelle (256) (QEMU/KVM, 25.12.2026).

| Was ein Programm in seiner Zelle vorfindet | |
|---|---|
| `/usr`, `/etc` … | der Linux-Bereich, nur lesbar; seine Dateien gehören root, auch nach dem Start des Dienstes (`owners_kept` in `foreign.toml`) |
| `/data` | sein eigener Ordner. Verknüpfungen darin legt es selbst an, und nur es selbst folgt ihnen (Entscheidung E-11) |
| `/dev` | `null`, `zero`, `random`, `urandom`, eigene Terminals; `stdin`, `stdout`, `stderr`, `fd`; `shm` ist sein eigenes `/tmp` |
| Fenster | die Brücke `ultar-wayland`; zieht die Person am Rand, erfährt das Programm „wird gezogen“, sonst bliebe Wine bei seiner Größe |
| Signale | Prozesse derselben Kennung dürfen einander wecken und beenden, wie unter Linux (Entscheidung E-12); Wines Server braucht das |
| Datei der Person | eine Kopie im eigenen Ordner; was das Programm darin speichert, kommt ganz oder gar nicht in die Datei zurück, auch wenn die Zelle gerade endet (Abmelden, Ausschalten). Geht das nicht, bleibt es in `Ultar-unsaved` in seinem Ordner, und eine Mitteilung nennt Datei und Ordner: am Ende des Programms, sonst nach der nächsten Anmeldung (`ultar-launcher`, `unsaved.rs`) |
| Einstellungen von GTK | eine Datei im eigenen Ordner (`GSETTINGS_BACKEND=keyfile`), denn einen Sitzungsbus gibt es nicht |

Der Dienst läuft als eigener Benutzer, nicht als root. In seinen Zellen richtet er Geräteknoten und Rechte so ein, dass die App sie
lesen darf, obwohl seine eigene Umaske streng ist.

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Windows-Programme mit fester Adresse über 4 GiB und ohne Umzugsdaten starten nicht; andere werden verschoben | OFFEN-PLAN 2.22 |
| Notepad++ ließ sich mit dem Gerätepaket einbauen, endete aber beim Start (QEMU/KVM, 25.12.2026). Ein abgebrochener erster Start blieb halb liegen, das ist behoben; der Lauf damit steht aus | OFFEN-PLAN 2.19 |
| Die Titelleiste großer Windows-Fenster bleibt grau, auch wenn sie benutzt werden (Wine zeichnet sie) | OFFEN-PLAN 2.19 |
| Mit der echten Android-Laufzeit lief bisher nur die eigene Prüf-App, keine fremde | OFFEN-PLAN 3.1 |
| Eine Android-App startet in 24 bis 27 Sekunden, weil das Startabbild der Laufzeit jedes Mal neu entsteht; im Fenstertitel steht der Paketname | OFFEN-PLAN 2.23 |
| Linux-Programme mit Qt 6 blieben bis zum 25.12.2026 beim ersten Malen stehen (N-144). Der Kern ist berichtigt; ein Qt-Programm lief damit noch nicht | OFFEN-PLAN 2.20 |
| Kein Programm eines anderen Systems wurde am Gerät installiert und benutzt; dort wurde nur das Angebot im Store geprüft | OFFEN-PLAN 2.20, 2.21a |
| Ultar Office: Öffnen, Ändern und Speichern am Gerät | OFFEN-PLAN 11.4 |
| Drucken: nur gegen einen Ersatzdrucker geprüft | OFFEN-PLAN 11.20 |
| Kamera in einer gebauten App und Sicherung auf einen echten Stick am Gerät | OFFEN-PLAN 11.13, 11.23 |
| Browser: Hat eine Seite im Internet ein ungültiges Zertifikat, bleibt sie zu, aber das Fenster nennt den falschen Grund („funktioniert nicht mehr“) | OFFEN-PLAN 2.25 |
| Browser: Knöpfe und Hinweise, die die Engine selbst zeichnet („Choose Files“, Formulare), sind englisch | OFFEN-PLAN 2.26 |
| Browser: Ein Gerät im Heimnetz, das nur eine verschlüsselte Verbindung zugleich annimmt, kann beim Öffnen hängen, weil WebKit eine zweite auf Vorrat öffnet | OFFEN-PLAN 2.27 |
| Browser: Hat ein Haushalt mehrere IPv6-Teilnetze (Gastnetz, zweiter Router), gilt das andere weiter als Internet | OFFEN-PLAN 8.6 |
| Stürzt ein Leser für fremde Punktbilder („Bilder“) oder PDFs ab, endet das Fenster: Beide lesen im eigenen Prozess (N-142) | OFFEN-PLAN 9.20 |
| Tabelle: Ein Format, das eine ganze Spalte oder Zeile hat, wird nicht gelesen und geht beim Speichern verloren. „50%“ aus einer CSV zeigt und speichert sie als 0,5 | – |

## Prüfen

```bash
tools/kern-test/launcher-e2e.sh       # Starter und Zellen
tools/kern-test/apps-funktion.sh      # Funktion, Rechte, Absturz der System-Apps
tools/kern-test/foreign-e2e.sh        # Programme anderer Systeme
cargo test -p werkstatt-e2e           # gebaute App: Tabelle, Kamera, Ablegen
cargo test -p ultar-backup            # Sicherung: Fassungen, Abbruch, Schaden, Fenster

tools/kern-test/foreign-app-kern.sh   # ihr Fenster auf dem Kern
tools/foreign/geraet-fremd.sh         # am Gerät
tools/kern-test/kamera-e2e.sh         # Kamera am Kern, auch zwei zugleich
cargo test -p ultar-camera            # Fenster mit gespielter Kamera
cargo test -p ultar-pdf -p ultar-images --test black   # Schwärzen; geprüft an der geschriebenen Datei
bash tools/fuzz/run.sh office pdf ics archives   # fremde Dokumente und Archive mit Zufallseingaben, eine Minute je Ziel
```

## Vertiefung im Archiv

[Starter](../archiv/integration/ultar-launcher.md) · [Store](../archiv/integration/ultar-store.md) ·
[Fremd-Apps](../archiv/integration/ultar-foreign.md) · [Browser](../archiv/integration/ultar-web.md) und
[Engine](../archiv/integration/wpe-engine.md) · [Dateien](../archiv/integration/ultar-files.md) ·
[PDF](../archiv/integration/ultar-pdf.md) · [Bilder](../archiv/integration/ultar-images.md) ·
[Medien](../archiv/integration/ultar-media.md) · [Drucken](../archiv/integration/ultar-print.md) · [Telefon](../archiv/integration/ultar-phone.md) ·
[Kamera](../archiv/integration/kamera-app.md)
