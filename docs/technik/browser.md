# Browser

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler, Sicherheitsprüfer

## Zweck

Der Browser zeigt fremde Seiten. Keine davon erreicht dieses Gerät, das Heimnetz oder die Dateien der Person, und keine erfährt, welche Sprache
die Person spricht.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Fenster | `apps/ultar-web` | Tabs, Adressfeld, Karten, Fragen, Downloads, Lesezeichen, Verlauf, Kennwörter; enthält keinen Code einer Engine |
| Engine | `external/wpe-host`, `system/hal/ultar-hal-wpe` | WebKit in eigenen Prozessen innerhalb der Zelle der App. Vor dem Start verzichtet es auf neue Rechte und filtert seine Systemaufrufe (`confine.rs`); die Bilder der Seiten kommen über geteilten Speicher |
| Reader-Engine | `apps/ultar-web/src/engine/reader` | einfache Ansicht, wenn das Bündel der Engine fehlt oder nicht startet |
| Tor | `apps/ultar-web/src/privacy/gate.rs` | der Weg ins Internet, für das Heimnetz `gate_home.rs` |
| Bündel | `tools/release/web-pc.sh` | baut die Engine samt Filterlisten ([Lieferung](../LIEFERUNG.md#browser-bündel)) |

Zelle, Rechte und Dateiauswahl gelten wie für jede App: [Apps](apps.md).

## Das Tor

Der einzige Weg der Engine nach außen ist das Tor des Browsers: Es löst jeden Namen selbst auf und lässt nur Adressen im Internet durch, auch
nach einer Weiterleitung und wenn ein Name seine Adresse wechselt.

Liegt eine Adresse auf diesem Gerät oder im Heimnetz, lädt der Browser sie nicht von selbst und sagt an der Stelle der Seite, warum (Tafeln
`BrowserRefused`, `BrowserLocalOffer`). Das gilt für getippte und angeklickte Adressen und für Weiterleitungen. Ebenso, wenn erst das Tor merkt,
dass ein Name ins Heimnetz zeigt oder die Seite nicht antwortet (Tafel `BrowserUnreachable`): Es merkt sich je Seite, ob es sie erreicht hat
(`gate_sites.rs`), und das Fenster fragt danach, sobald das Laden endet. WebKit zeigte dort nur eine leere Seite.
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/refused.rs`); am Gerät offen.

Ohne Verschlüsselung (`http`) fragt die Engine wie bei einem Proxy (`GET http://…`). Das Tor schreibt jede Anfrage in die Form für Server um
und führt je Verbindung genau eine (`gate_once.rs`): Die Antwort sagt der Engine, dass die Verbindung endet, und was dahinter kommt, geht
nicht hinaus. Denn manches Gerät behält eine Verbindung, obwohl es sie schließen soll. Dann ginge die nächste Anfrage ungelesen hinterher:
in der falschen Form, und an das erste Ziel, auch wenn sie samt Keks für ein anderes gemeint ist.
Beleg: gefunden am Referenzgerät mit einem kleinen Server im Heimnetz, 25.12.2026; behoben unter Linux, 26.12.2026 (`gate_home_tests.rs`: vier
Anfragen nacheinander, auch `POST` und ein anderer Port; mit dem echten WebKit `web-check.sh`: Der Router der Prüfung behält jede Verbindung, und
alle Anfragen kamen in der Form für Server an; beides rot gegen den Stand davor); am Gerät offen.

## Über das Tor-Netz

Schaltet die Person es in den Einstellungen des Browsers ein, geht ab dem nächsten Start jede Seite über das Tor-Netz (`platform/ultar-tor`, Arti).
Startet es nicht, geht nichts hinaus.

Arti legt seinen Zustand in einen Ordner im Profil. Könnte jemand anderes den Ordner oder einen darüber ändern, schöbe er dem Browser eigene
Knoten unter; dort startet Arti nicht. Der Ordner gehört deshalb der App allein (0700). Was darüber liegt, legt der Browser für seine Gruppe
offen an (umask 007, wegen der Dateibereiche der Person). In dieser Gruppe ist nur er: Sie gilt als vertraut, jede andere nicht (`folder.rs`).
Beleg: gefunden am Referenzgerät, 26.12.2026 (Tor startete nie); behoben unter Linux, 26.12.2026, mit Kennung, Gruppe und umask wie am Gerät
(`folder.rs`: eine fremde Gruppe und ein Ordner, den jeder ändern kann, werden abgewiesen); am Gerät offen.

## Zertifikate

Nimmt die Engine das Zertifikat einer Seite nicht an, lädt sie die Seite nicht und schickt ihr auch keine Anfrage. Sie meldet
dem Fenster, was daran falsch ist und von wann bis wann es gilt (Ereignis 122 des Protokolls). An der Stelle der Seite steht dann der eine
Grund, der zählt, in Alltagssprache (`engine/certificate.rs`; Tafeln `BrowserCertificate`, `BrowserCertificateClock`): zurückgezogen, Uhr
dieses Geräts falsch, für einen anderen Namen, abgelaufen, unbekannter Aussteller, fälschbar. „Zurück“ hat den Fokus und führt zur Seite
davor, sonst zur Startseite.

Einen Weg an der Karte vorbei gibt es nicht, auch keinen versteckten: Wer auf dem Weg zur Seite mitliest, erzeugt genau dieses Bild. Die
Person kann beides nicht unterscheiden, und wer die Warnung wegklicken könnte, täte es gerade dann. Beheben kann es nur, wer die Seite
betreibt. Geräte im Heimnetz sind ein anderer Fall ([unten](#seiten-im-heimnetz)). Ob ein Zertifikat zurückgezogen ist, erfährt die Engine
nur, wenn die Seite es selbst mitschickt (OCSP-Stapling); beim Aussteller nachzufragen, verriete ihm, welche Seite die Person öffnet.
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/certificate.rs`; mit dem echten WebKit `tools/release/web-check.sh`: unbekannter Aussteller,
anderer Name, abgelaufen, zurückgezogen, falsche Uhr; keine Anfrage kam an); am Gerät offen (OFFEN-PLAN 2.25).

## Seiten im Heimnetz

Router, Drucker und Netzspeicher öffnet der Browser, wenn die Person es will: Die Karte bietet „Im Heimnetz öffnen“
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
Systemdialog, Ablehnen, einmal, immer, selbst ausgestelltes Zertifikat; öffentliche IPv6-Adressen dort noch nicht); am Gerät offen.

## Tracking-Schutz

WebKit blockiert nach den Regeln aus EasyList und EasyPrivacy, die das Bündel der Engine mitbringt. Der Engine-Prozess
sagt dem Fenster beim Start und bei jeder Änderung, ob seine Liste wirkt (`engine::Filter`, Ereignis 121 des Protokolls). Nur dann steht da
„an“. Fehlt sie, sagen Startseite, Schild, Einstellung und Seitenblatt „keine Filterliste vorhanden“, und der Schalter ist aus und gesperrt
(Tafeln `BrowserNoFilter`, `BrowserNoFilterSetting`). Die Reader-Engine hat keine Liste. Übersetzt ist die Liste schon im Bündel; sie wirkt,
bevor die erste Seite lädt. Passt die Übersetzung nicht zur Liste, übersetzt das Gerät sie beim Start, und das Fenster sagt so lange „wird
vorbereitet“. Wie die Listen ins Bündel kommen: [Lieferung](../LIEFERUNG.md#browser-bündel).
Beleg: Linux, 25.12.2026 (`apps/ultar-web/tests/protection.rs`; mit dem echten WebKit `web-check.sh`: Von drei Trackern einer Seite wird mit
Liste keiner gefragt, ohne Schutz jeder); QEMU mit dem Gerätepaket, 25.12.2026 (`browser.txt`: Von fünf Bildern einer Seite kommt nur das
gewöhnliche an, ohne Schutz alle fünf); am Gerät offen.

## Die Sprache der Person bleibt im Fenster

Jeder Seite sagt der Browser, die Person spreche Englisch (`privacy/persona.rs`). Was WebKit selbst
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

## Das Fenster

Unter 600 Punkten Breite (Größenklasse „kompakt“: Handy, angedocktes Fenster) stehen in der Leiste nur Zurück, die Adresse und das Menü,
jedes 44 Punkte hoch. Vorwärts, Neu laden, Downloads und der Schutz der Seite stehen dann im Menü (`chrome/bars.rs`; Tafeln `BrowserCompact`,
`BrowserCompactMenu`).

| Fall | Was das Fenster tut |
|---|---|
| Die Person tippt in der schmalen Leiste | Die Adresse bekommt sie ganz (Tafel `BrowserCompactTyping`), bis Enter, Esc, Zurück oder ein Druck daneben |
| Die Adresse ist länger als das Feld | Zu sehen ist die Website, nicht das Ende: Dort schreibt eine Seite, was sie will, auch den Namen einer Bank. In der schmalen Leiste steht nur die Website; passt auch sie nicht, „…“ und ihr Ende. `http://` steht immer davor, wenn die Seite nicht verschlüsselt ist |
| Nicht alle Tabs haben Platz | Der gezeigte Tab und „+“ bleiben im Fenster, in jeder Breite; ein Knopf daneben öffnet die Liste aller Tabs (Tafel `BrowserTabs`) |
| Das Fenster bekommt eine andere Breite | Nur die zwei Leisten entstehen neu; Getipptes, offene Blätter und die Frage einer Seite bleiben |
| Ein anderer Tab kommt nach vorn, während eine Seite fragt | Die Seite bekommt „nein“; sie wartete sonst für immer, und keine andere könnte fragen |
| 64 Tabs sind offen, mehr hält die Engine nicht | Das Fenster sagt es und öffnet keinen weiteren, auch nicht für eine Seite oder eine andere App; die gezeigte Seite bleibt |
| Für einen eben geschlossenen Tab kommt noch ein Bild | wird verworfen. Schickt die Engine etwas, das kein Protokoll erlaubt, gilt sie als ausgefallen: Das Fenster bleibt und sagt es |
| Im Browser selbst geht etwas schief | Das Fenster bleibt mit allen Tabs, der Grund steht im Protokoll. Ließ sich etwas nicht speichern, sagt es das Fenster (`Browser::goes_on`) |

Beleg: Linux, 25. und 26.12.2026 (`apps/ultar-web/tests/`: `compact.rs` und `narrow_sheets.rs` bei 320, 360, 480 und 720 Punkten, auch von rechts
nach links; `page_ui.rs`, `many_tabs.rs`, `remote_engine.rs`; `anything.rs` mischt Tasten, Zeiger, Fenstergrößen und Ereignisse der Engine in
zufälliger Folge); am Gerät offen.
Die Tafeln des schmalen Fensters und der Zertifikate sind Entwürfe (`design/entwuerfe/browser.py`); die Freigabe des Inhabers steht aus.
Alle anderen des Browsers sind freigegeben (25.12.2026).

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Hat ein Haushalt mehrere IPv6-Teilnetze (Gastnetz, zweiter Router), gilt das andere weiter als Internet | OFFEN-PLAN 8.6 |
| Am Gerät liefen Seiten aus dem Internet, Lesezeichen, Verlauf, Kennwörter und die Probeseite (Auswahl, Dialoge, zwei Dateien, Rechtsklick, Einfügen: 8 von 8, 25.12.2026). Offen sind dort Zertifikate, Formulare, Tracking-Schutz und ein echter Router | OFFEN-PLAN 2.25, 2.26, 2.27 |

## Prüfen

```bash
cargo test -p ultar-web               # Fenster, Tore, Zertifikate, Formulare, Filter
tools/release/web-check.sh <Bündel>   # dasselbe mit dem echten WebKit, in einem Netz ohne Verbindung nach außen
```

Mit Schreibtisch, in einer virtuellen Maschine oder am Gerät: `tools/geraet-oberflaeche/ablaeufe/browser.txt`.

## Vertiefung im Archiv

[Browser](../archiv/integration/ultar-web.md) · [Engine](../archiv/integration/wpe-engine.md)
