# ultar-print – Drucken auf Netzwerkdruckern im Heimnetz

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (IPPS mit gemerktem Schlüssel, Seiten, beidseitig, Farbe, Drucken aus Editor, Dokument, Tabelle und Bildern; Zweig `offen/w4-medien`, Linux) / 17.12.2026 · geprüft gegen `main` mit Zweig `claude/project-thread-4a93zy` (GH-1: Suche im Heimnetz) · Beleg: Linux (Unit- und Prozesstests mit echtem Broker, echtem Programm und nachgebautem IPP-Drucker; PWG-Raster des Lesers mit `ippevepcl`/`ippeveps` aus CUPS 2.4 gelesen, 10.12.2026; mDNS-Suche gegen einen über mDNS angekündigten Testdrucker im Container, 17.12.2026); gegen einen echten Drucker, am Gerät und auf dem Ultar-Kern nicht gelaufen

## Zweck

Ultar OS hatte keinen Druckweg (OFFEN-PLAN 11.20). Der Dienst `ultar-printd` druckt auf
Netzwerkdrucker, die IPP Everywhere sprechen (treiberlos, PWG 5100.14; fast jeder Netzwerkdrucker
der letzten Jahre), mit PDF oder PWG-Raster als Auftragsformat, verschlüsselt (IPPS), wo der
Drucker es kann. Drucken können PDF-Leser, Editor, Dokument, Tabelle und Bilder (Strg+P); Dialog
und Rasterung sind eine Bibliothek (`apps/ultar-printing`).

## Aufbau

```
 App (pdf, editor, doc, sheet, images) ── print.printers / .add / .remove / .discover ──▶ ultar-printd (854)
   │  Druckdialog ultar-printing                                                          │ ── sysdialog.print ──▶ Systemdialog
   │  print.print { Drucker, Name, Format, Seiten, Bereiche, Kopien, Farbe, Seiten je     │ ◀─ Ja / Nein ─────────
   │  Blatt } + Lese-Ende einer Pipe; ein Schreib-Thread füllt sie: PDF oder PWG-Raster   │
   ◀── Sent{job} | Declined | NoPrinter | BadJob | Unreachable | Refused | Busy | KeyChanged
                                                        │ IPPS (TLS, gemerkter Schlüssel), sonst IPP, nur Heimnetz
                                                        ▼
                                                   Netzwerkdrucker      /data/ultar/print/printers2.state
```

| Teil | Ort |
|---|---|
| Vertrag | `ultar_bus::messages::print`: `Printers` → `PrintersReply`; `AddPrinter { address }` → `AddOutcome` (`Added`, `Declined`, `BadAddress`, `NotLocal`, `Unreachable`, `NotAPrinter`, `Full`, `Busy`); `RemovePrinter { id }`; `PrintJob { printer, document, format, pages, copies, color, duplex, short_edge, ranges }` + ein Deskriptor → `PrintOutcome`; Frage des Dialogs `AskPrint` (mit `connection`: `Unknown`, `Encrypted`, `Open`, `NewKey`) → `PrintAnswer` (`sysdialog.print`); `Discover` → `DiscoverReply { found }` (höchstens 16 `Found { name, address }`) |
| Dienst | `system/services/ultar-print`: `address.rs` (getippte Adressen, Heimnetz-Prüfung), `ipp.rs` (RFC 8010/8011: `Get-Printer-Attributes`, `Print-Job`), `http.rs` (POST, Auftrag in Stücken, Antwort höchstens 1 MiB), `tls.rs` (rustls mit Graviola, Prüfung allein am Schlüssel), `describe.rs` (Antwort des Druckers → `Printer`, seine verschlüsselten Wege), `work.rs` (Hinzufügen und Auftrag neben der Schleife), `store.rs` (höchstens 16 Drucker mit ihrem Schlüssel), `discover.rs` (mDNS/DNS-SD mit `mdns-sd` =0.23.0, MIT/Apache), `service.rs` |
| Raster | `ultar-office` `pwg.rs` (PWG 5102.4: Kopf 1796 Byte, Zeilenwiederholung und Lauflängen, Duplex/Tumble, gedrehte Rückseite) und `pdf.rs` `render_print` (RGB oder Grau nach BT.601, höchstens 40 Mio. Pixel je Seite) |
| Druckdialog | `apps/ultar-printing`: `port.rs` (`PrintPort`, `BusPrinter`, Pipe und Schreib-Thread), `dialog.rs` (`Printing`, Wahl → Auftrag), `steps.rs` (Schritte auf eigenen Threads), `view.rs` (Bedienelemente), `pages.rs` („1-3, 5“), `raster.rs` (gewählte Seiten als PWG-Raster), `ink.rs`/`text.rs` (gesetzter Text und einfacher Text als PDF-Seiten) |
| Apps | je ein `print.rs` (`apps/ultar-pdf`, `-doc`, `-sheet`, `-editor/src/app`, `-images/src/app_print.rs`); eigene Seiten: Dokument `export.rs`, Tabelle `paper.rs`, Bilder `paper.rs`, Editor `ultar_printing::text` |
| Systemdialog | Frage `Print` in `ultar-dialog-core`, Desktop (`dialog/view.rs`) und Handy (`dialog/questions.rs`): Drucker hinzufügen (Adresse) oder Auftrag (App, Dokument, Drucker, Seiten, Kopien) |
| Verdrahtung | `rootfs/etc/ultar/ids.toml` (`printd = 854`), `services/printd.toml`, `services/bus.toml` und `services/logd.toml` (eigene Sockel, Gruppe 854), `bus-policy.toml` (Regeln `system.printd`, `app.pdf`, `app.editor`, `app.doc`, `app.sheet`, `app.images`), `tools/vm/make-vmware.sh` |

## Verhalten und Grenzen

Entscheidungen (selbst getroffen nach Sicherheit und Leistung, Auftrag des Inhabers vom 10.12.2026):

- **Der Dienst liest kein Dokument.** Die App hat das Dokument in ihrer Zelle schon gelesen; sie
  gibt PDF-Bytes oder das von ihr gezeichnete PWG-Raster über eine Pipe weiter. Der Dienst parst
  keinen fremden Inhalt, er reicht die Bytes nur durch (höchstens 1 GiB je Auftrag). Kommt kein
  einziges Byte (Dokument nicht lesbar), wird der Drucker gar nicht erst gerufen (`BadJob`).
- **Nur Heimnetz.** Angenommen werden private IPv4-Netze (RFC 1918), IPv4 link-local (ohne
  169.254.169.254) und IPv6 ULA (`fc00::/7`), auch als IPv4-gemappte Adressen. Ein Name wird vor jedem
  Hinzufügen und jedem Auftrag neu aufgelöst, nur lokale Adressen werden genutzt. So kann keine App den
  Dienst als Weg ins Internet oder (außer in Tests, `--allow-loopback yes`) zu Diensten dieses Geräts
  benutzen. Apps selbst haben kein Netz.
- **Ohne Ja nichts.** Hinzufügen und jeder Auftrag fragen die Person im Systemdialog; „Abbrechen“ hat
  den Fokus, keine Antwort in 58 s gilt als Nein. Bei Nein wird der Drucker nicht kontaktiert. Ein
  Auftrag zur Zeit (`Busy`).
- **Adresse statt Suche.** Drucker werden über ihre Adresse hinzugefügt (`192.168.1.20`,
  `drucker.fritz.box`, `[fd00::20]:631`, `ipp://host[:port][/pfad]`; ohne Port 631, ohne Pfad
  `/ipp/print`). Beim Hinzufügen fragt der Dienst den Drucker (`Get-Printer-Attributes`) nach Name,
  Formaten, Farbe, Duplex, Rückseite, Seitenbereichen und Auflösungen und behält das mit seinem
  Schlüssel in `printers2.state` (0600, atomar; eine alte `printers.state` wird übernommen).
- **Verschlüsselt, mit gemerktem Schlüssel** (Entscheidung der Sitzung vom 24.12.2026, vom Inhaber
  änderbar). Drucker im Heimnetz stellen ihr Zertifikat selbst aus; keine Stelle bürgt dafür. Beim
  Hinzufügen – die Person hat gerade Ja gesagt – sucht der Dienst den verschlüsselten Weg (`ipps://`
  aus `printer-uri-supported`, sonst derselbe Port und 443), merkt sich den SHA-256 des
  öffentlichen Schlüssels und nimmt von da an nur noch ihn. Der Drucker muss im Handschlag beweisen,
  dass er den Schlüssel hat; Namen, Daten und Aussteller zählen nicht. Zeigt er einen **anderen
  Schlüssel**, endet der Versuch, bevor etwas gesendet ist, und der Systemdialog fragt („weist sich
  anders aus als bisher“, „Dem neuen Schlüssel vertrauen“ in Rot, Fokus auf „Abbrechen“); Nein oder keine
  Antwort: nichts geht hinaus (`KeyChanged`), der alte Schlüssel bleibt. Ein Drucker, der einmal
  verschlüsselt hat, wird nie wieder offen benutzt.
- **Unverschlüsselt nur, wenn der Drucker nichts anderes kann** (dieselbe Entscheidung), und dann steht
  es da: im Druckdialog unter dem Drucker und in jeder Frage des Systemdialogs. Kann der Prozessor die
  Kryptografie nicht (`tls::available`), gilt der Drucker als einer, der nicht verschlüsselt.
- **Suche im Heimnetz (GH-1, 17.12.2026).** Ist noch kein Drucker eingerichtet, sucht der
  Druckdialog von selbst; „Hinzufügen“ sucht erneut. Der Dienst fragt 3 s lang per mDNS nach
  `_ipps._tcp.local.` und `_ipp._tcp.local.` (`print.discover`; derselbe Drucker nur einmal, verschlüsselt zuerst) – er fragt nur, kündigt nie etwas an und meldet sich danach
  ab. Ein Fund wird zu `ipp://host:port/pfad` (Pfad aus dem TXT-Eintrag `rp`, IPv4 zuerst), muss
  dieselbe Adressprüfung wie eine getippte Adresse bestehen und im Heimnetz liegen; der Name kommt
  aus `ty` oder dem Dienstnamen (höchstens 64 Zeichen). Ein Fund ist nur ein Vorschlag: Hinzufügen
  fragt wie bisher den Systemdialog. Dafür sendet der Kern IPv4-Multicast (224.0.0.0/4) direkt an
  die Gruppen-MAC 01:00:5e:… ohne ARP (`kernel/ultar-kern/src/socket.rs` `way_out`), und die Firewall
  öffnet UDP 5353 nur für den Nutzer 854 (`rootfs/etc/ultar/firewall`). Das hebt die APP-4-Entscheidung
  „Adresse statt Suche“ auf; das Tippen der Adresse bleibt.
- **Druckdialog** (Tafeln `PrintDialog`, `PrintDialogPhone`, `PrintKey`: Entwurf Welle 4, Freigabe des Inhabers
  steht aus). Drucker, Exemplare (1–99), Seiten (alle, diese, Auswahl „1-3, 5“, auch mit arabischen
  Ziffern und Komma), beidseitig (aus, an der langen, an der kurzen Kante wenden), Farbe oder
  Schwarzweiß. Was ein Drucker nicht kann, steht grau mit Grund in der Liste. Seiten, die es nicht gibt,
  werden am Feld gesagt; gedruckt wird dann nichts. Bei einer Seite entfallen Seiten und Beidseitig. In
  einem niedrigen Fenster rollen die Zeilen, „Abbrechen“ und „Drucken“ bleiben sichtbar.
- **Format.** Nimmt der Drucker PDF, geht die Datei so, wie sie gerade gezeigt wird (Änderungen
  eingeschlossen); sonst PWG-Raster mit 300 dpi (oder der nächsten Auflösung, die der Drucker kann). Ein
  Teil der Seiten geht als `page-ranges` an Drucker, die das können, sonst zeichnet die App nur die
  gewählten Seiten als Raster; ein Drucker, der weder Raster noch Bereiche nimmt, druckt nur das ganze
  Dokument. Ein mit Kennwort geöffnetes Dokument verlässt das Gerät nur als Raster, nie als Datei.
- **Rückseiten im Raster** nach PWG 5102.4 (`pwg-raster-document-sheet-back`): `flipped` spiegelt an der
  langen Kante die Zeilenfolge, an der kurzen jede Zeile; `rotated` dreht an der langen, `manual-tumble`
  an der kurzen Kante um 180°; `normal` lässt sie. `CrossFeedTransform`/`FeedTransform` und
  Duplex/Tumble stehen im Seitenkopf.
- **Was die Apps drucken.** Editor: der Text wie im Fenster (auch ungespeichert), A4, feste Schrift, je
  Zeile eigene Leserichtung, oben der Name, unten die Seite; mehr als 2000 Seiten werden abgelehnt.
  Dokument: dieselben Seiten wie der PDF-Export. Tabelle: der benutzte Teil des gezeigten Blatts mit
  Breiten, Farben und Zahlenformaten; zu breit → quer, etwas breiter → verkleinert (höchstens auf 60 %),
  noch breiter → auf weiteren Seiten; fixierte Zeilen und Spalten kommen auf jeder Seite wieder; eine
  Zahl, die nicht in ihre Spalte passt, steht als `###`; ein Blatt von rechts nach links beginnt rechts.
  Bilder: wie im Fenster gedreht, so groß wie die Seite erlaubt, kleine nicht vergrößert.
- **Fenster und Auftrag.** Solange die Daten eines Auftrags noch übergeben werden, bleibt das Fenster
  beim Schließen offen und sagt es (`print.wait`) – sonst bekäme der Drucker ein halbes Dokument.
- **Kein Dateirecht, kein Kern-Recht.** Eigener Nutzer 854, keine Gruppe außer der eigenen; auf dem
  Bus nur `register print` und `call sysdialog.print`. Nur `app.pdf`, `app.editor`, `app.doc`,
  `app.sheet` und `app.images` dürfen die fünf Aufrufe nutzen und bei `print.print` einen Deskriptor übergeben. Startet beim ersten Aufruf, endet nach zwei Minuten
  Ruhe; 16 MiB, 16 Tasks.

Grenzen: die Suche findet nur IPP-Drucker, die sich per mDNS melden, und nur IPv4- oder IPv6-Adressen im
Heimnetz (unter dem Ultar-Kern ungeprüft: Empfang der Multicast-Antworten); keine Papierwahl (A4, Dokument
und PDF mit ihrer eigenen Größe), kein Auftragsstatus nach dem Senden; bricht das Zeichnen einer
Rasterseite mitten im Auftrag ab, bekommt der Drucker einen gekürzten Auftrag; eigene Adressen des Geräts im
Heimnetz sind nicht ausgeschlossen (nur Loopback).

## Prüfung

- `ultar-bus`: Vertrag (Methodennamen, Hin- und Rückweg).
- `ultar-print`, Unit (9): getippte Adressen mit IPP-Vorgaben, nur das Heimnetz zählt, ein Drucker
  wird aus seiner Antwort beschrieben, Anfragen nach RFC 8010, `Print-Job` nennt Format, Kopien und
  ein-/beidseitig, Antworten werden vorsichtig gelesen, Auftrag in Stücken und Antwort zurück, Längen und
  schlechte Antworten, gespeicherte Drucker (Nummern, Erneuern, Grenze 16).
- `ultar-print`, Prozess (`tests/process.rs`, 2): echter Broker, echtes Programm, nachgebauter
  IPP-Drucker auf 127.0.0.1 und Systemdialog – falsche und fremde Adressen fragen niemanden, Nein
  erreicht den Drucker nicht, Ja fragt den Drucker und behält ihn, der Auftrag kommt Byte für Byte
  mit Ticket an (Format, Name, beidseitig, Farbe, Kopien), ohne Daten / leere Daten / zu viele Kopien /
  unbekannter Drucker abgewiesen; andere Apps dürfen weder drucken noch Drucker hinzufügen.
- `ultar-print` `discover.rs` (4, 17.12.2026): ein Fund wird zur IPP-Adresse (Pfad aus `rp`, Name
  aus `ty`), fremde Netze und kaputte Einträge fallen weg, ein über einen zweiten mDNS-Dienst
  angekündigter Testdrucker wird wirklich gefunden.
- `ultar-office` `pwg.rs` (2) und `ultar-pdf` `tests/print.rs` (4; seit 17.12. auch „ein im Heimnetz
  gefundener Drucker wird mit einem Tipp hinzugefügt“): Strg+P, Drucker über die Adresse
  hinzufügen, Kopien, die Datei wie sie ist an einen PDF-Drucker; drei Rasterseiten an einen Drucker
  ohne PDF und „Nein“ ist Nein; ein Dokument mit Kennwort geht nur als Raster.
- Systemdialog: `ultar-mobile` `dialog_clicks` (Tippen nötig, keine Antwort ist Nein) und
  `dialog_render`, `ultar-desktop` `test_langs`/`screens` in ar/en/de.
- `ultar-busd` `policy_documents_tests.rs` und Dienstdateien; `ultar-init` Dienstdatei.
- Raster mit fremdem Werkzeug am 10.12.2026: `plain3.pdf` grau 150 dpi → `ippevepcl` (CUPS 2.4) las
  3 Seiten; `mixed.pdf` farbig → `ippeveps` las 2 Seiten 1239×1754×24 Bit.

- 24.12.2026 (IPPS, `tests/secure.rs`, 6; Prüfpartner mit Wegwerfzertifikaten aus `tests/fixtures/tls/`):
  ein Drucker, der verschlüsseln kann, wird nur verschlüsselt benutzt, auch wenn man ihn offen
  hinzufügt; einer, der offen nichts annimmt, wird verschlüsselt gefunden; einer, der es nicht kann, wird in
  jeder Frage genannt; ein anderer Schlüssel wird gefragt und vorher kommt kein Byte an; ein
  kopiertes Zertifikat ohne seinen Schlüssel ist kein Drucker; kein Rückfall auf unverschlüsselt.
- 24.12.2026 (Dialog, `ultar-printing`): Bibliothek 15 (Auftrag aus der Wahl, Seitenliste, Rückseiten,
  Text als Seiten, Buchstaben hinter Ligaturen), `tests/dialog.rs` 9 (jede Wahl mit Klick und Taste bis in den
  Auftrag, Rasterköpfe der Rückseiten, falsche Seiten, was der Drucker nicht kann, ein Dokument, das sich
  nicht setzen lässt, Neuaufbau des Fensters, ar/de/en auf Desktop, Handy und im niedrigen Fenster).
  Apps: `tests/print.rs` in Editor (2), Dokument (3), Tabelle (2), Bildern (2), PDF-Leser (4); Seiten der
  Tabelle `paper/tests.rs` (6), der Bilder `paper.rs` (2).
- Gegenproben (24./25.12.2026, WSL, `offen/w4-medien`): 21 Stellen einzeln zurückgebaut, jede machte ihren Test
  rot. Zwei waren zuerst grün und haben schärfere Tests bekommen: Knoten des Dialogs aus einem alten Baum
  (`tests/dialog.rs`, das Fenster zweimal neu aufgebaut) und was in einer Zelle der Tabelle gerade getippt wird.

Nicht geprüft: gegen einen echten Drucker oder CUPS-Server (`ippeveprinter` startet im Container
nicht: kein IPv6); am Gerät und auf dem Ultar-Kern (Dienststart als Nutzer 854, Namensauflösung,
Übergabe des Pipe-Deskriptors über den Bus auf dem Kern).

## Offen

- siehe OFFEN-PLAN 11.20 – Drucken: Beleg an einem echten Drucker.

## Verlauf

- 10.12.2026: angelegt (App-Welle 4, Zweig `claude/project-thread-6cyy4s`).
- 17.12.2026: Suche im Heimnetz über mDNS/DNS-SD (GH-1, `mdns-sd`), Kern sendet IPv4-Multicast.
- 24.12.2026 (Welle 4, `offen/w4-medien`): IPPS mit gemerktem Schlüssel, `ultar-printing` als gemeinsamer Druckdialog,
  Seiten/beidseitig/Farbe, Drucken aus Editor, Dokument, Tabelle und Bildern. Dabei behoben: der Dienst antwortete,
  bevor er wieder frei war (der nächste Aufruf bekam `Busy`); PDF-Ausgaben verloren beim Kopieren und Suchen den
  zweiten Buchstaben einer Ligatur (fi, لا).
