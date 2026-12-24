# ultar-print – Drucken auf Netzwerkdruckern im Heimnetz

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 17.12.2026 · geprüft gegen `main` mit Zweig `claude/project-thread-4a93zy` (GH-1: Suche im Heimnetz) · Beleg: Linux (Unit- und Prozesstests mit echtem Broker, echtem Programm und nachgebautem IPP-Drucker; PWG-Raster des Lesers mit `ippevepcl`/`ippeveps` aus CUPS 2.4 gelesen, 10.12.2026; mDNS-Suche gegen einen über mDNS angekündigten Testdrucker im Container, 17.12.2026); gegen einen echten Drucker, am Gerät und auf dem Ultar-Kern nicht gelaufen

## Zweck

Ultar OS hatte keinen Druckweg (OFFEN-PLAN 11.20). Der Dienst `ultar-printd` druckt auf
Netzwerkdrucker, die IPP Everywhere sprechen (treiberlos, PWG 5100.14; fast jeder Netzwerkdrucker
der letzten Jahre), mit PDF oder PWG-Raster als Auftragsformat. Erste App mit Drucken ist der
PDF-Leser (`apps/ultar-pdf`, Strg+P).

## Aufbau

```
 PDF-Leser (app.pdf) ── print.printers / print.add / print.remove ──▶ ultar-printd (854)
   │  print.print { Drucker, Name, Format, Seiten, Kopien } + Lese-Ende einer Pipe   │ ── sysdialog.print ──▶ Systemdialog
   │  ein Schreib-Thread füllt die Pipe: PDF-Bytes oder PWG-Raster                     │ ◀─ Ja / Nein ─────────
   ◀── Sent{job} | Declined | NoPrinter | BadJob | Unreachable | Refused | Busy ──────┘
                                                        │ IPP/1.1 über HTTP (Port 631), nur Heimnetz
                                                        ▼
                                                   Netzwerkdrucker      /data/ultar/print/printers.state
```

| Teil | Ort |
|---|---|
| Vertrag | `ultar_bus::messages::print`: `Printers` → `PrintersReply`; `AddPrinter { address }` → `AddOutcome` (`Added`, `Declined`, `BadAddress`, `NotLocal`, `Unreachable`, `NotAPrinter`, `Full`, `Busy`); `RemovePrinter { id }`; `PrintJob { printer, document, format, pages, copies, color, duplex }` + ein Deskriptor → `PrintOutcome`; Frage des Dialogs `AskPrint` → `PrintAnswer` (`sysdialog.print`); `Discover` → `DiscoverReply { found }` (höchstens 16 `Found { name, address }`) |
| Dienst | `system/services/ultar-print`: `address.rs` (getippte Adressen, Heimnetz-Prüfung), `ipp.rs` (RFC 8010/8011: `Get-Printer-Attributes`, `Print-Job`), `http.rs` (POST, Auftrag in Stücken, Antwort höchstens 1 MiB), `store.rs` (höchstens 16 Drucker), `discover.rs` (mDNS/DNS-SD mit `mdns-sd` =0.23.0, MIT/Apache), `service.rs` |
| Raster | `ultar-office` `pwg.rs` (PWG 5102.4: Kopf 1796 Byte, Zeilenwiederholung und Lauflängen) und `pdf.rs` `render_print` (RGB oder Grau nach BT.601, höchstens 40 Mio. Pixel je Seite) |
| Leser | `apps/ultar-pdf/src/print.rs` (`PrintPort`, `BusPrinter`, Pipe und Schreib-Thread), `print_build.rs` (Knopf „Drucken“, Dialog) |
| Systemdialog | Frage `Print` in `ultar-dialog-core`, Desktop (`dialog/view.rs`) und Handy (`dialog/questions.rs`): Drucker hinzufügen (Adresse) oder Auftrag (App, Dokument, Drucker, Seiten, Kopien) |
| Verdrahtung | `rootfs/etc/ultar/ids.toml` (`printd = 854`), `services/printd.toml`, `services/bus.toml` und `services/logd.toml` (eigene Sockel, Gruppe 854), `bus-policy.toml` (Regeln `system.printd` und `app.pdf`), `tools/vm/make-vmware.sh` |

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
  Formaten, Farbe, Duplex und Auflösungen und behält das in `printers.state` (0600, atomar).
- **Suche im Heimnetz (GH-1, 17.12.2026).** Ist noch kein Drucker eingerichtet, sucht der
  Druckdialog von selbst; „Hinzufügen“ sucht erneut. Der Dienst fragt 3 s lang per mDNS nach
  `_ipp._tcp.local.` (`print.discover`) – er fragt nur, kündigt nie etwas an und meldet sich danach
  ab. Ein Fund wird zu `ipp://host:port/pfad` (Pfad aus dem TXT-Eintrag `rp`, IPv4 zuerst), muss
  dieselbe Adressprüfung wie eine getippte Adresse bestehen und im Heimnetz liegen; der Name kommt
  aus `ty` oder dem Dienstnamen (höchstens 64 Zeichen). Ein Fund ist nur ein Vorschlag: Hinzufügen
  fragt wie bisher den Systemdialog. Dafür sendet der Kern IPv4-Multicast (224.0.0.0/4) direkt an
  die Gruppen-MAC 01:00:5e:… ohne ARP (`kernel/ultar-kern/src/socket.rs` `way_out`), und die Firewall
  öffnet UDP 5353 nur für den Nutzer 854 (`rootfs/etc/ultar/firewall`). Das hebt die APP-4-Entscheidung
  „Adresse statt Suche“ auf; das Tippen der Adresse bleibt.
- **Formatwahl im Leser.** Nimmt der Drucker PDF, geht die Datei so, wie sie gerade gezeigt wird
  (Änderungen eingeschlossen); sonst PWG-Raster mit 300 dpi (oder der nächsten Auflösung, die der
  Drucker kann), farbig nur bei Farbdruckern. Ein mit Kennwort geöffnetes Dokument verlässt das
  Gerät nur als Raster, nie als Datei.
- **Kein Dateirecht, kein Kern-Recht.** Eigener Nutzer 854, keine Gruppe außer der eigenen; auf dem
  Bus nur `register print` und `call sysdialog.print`. Nur `app.pdf` darf die vier Aufrufe nutzen und
  bei `print.print` einen Deskriptor übergeben. Startet beim ersten Aufruf, endet nach zwei Minuten
  Ruhe; 16 MiB, 16 Tasks.

Grenzen: die Suche findet nur IPP-Drucker, die sich per mDNS melden, und nur IPv4- oder IPv6-Adressen im Heimnetz (unter dem Ultar-Kern ungeprüft: Empfang der Multicast-Antworten); kein IPPS (TLS),
der Auftrag geht im Heimnetz unverschlüsselt; beidseitig kann der Dienst, der Leser bietet es nicht
an (das Raster der Rückseite müsste je Drucker gedreht werden); kein Seitenbereich, keine Papierwahl, kein Auftragsstatus nach
dem Senden; bricht das Zeichnen einer Rasterseite mitten im Auftrag ab, bekommt der Drucker einen
gekürzten Auftrag; eigene Adressen des Geräts im Heimnetz sind nicht ausgeschlossen (nur Loopback);
gedruckt wird nur aus dem PDF-Leser (Bearbeiter, Office und Bilder folgen, DESKTOP-SPEC §9).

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

Nicht geprüft: gegen einen echten Drucker oder CUPS-Server (`ippeveprinter` startet im Container
nicht: kein IPv6); am Gerät und auf dem Ultar-Kern (Dienststart als Nutzer 854, Namensauflösung,
Übergabe des Pipe-Deskriptors über den Bus auf dem Kern).

## Offen

- siehe OFFEN-PLAN 11.20 – Drucken: Reste (Suche im Netz, IPPS, Duplex, Drucken aus weiteren Apps, Beleg am Drucker).

## Verlauf

- 10.12.2026: angelegt (App-Welle 4, Zweig `claude/project-thread-6cyy4s`).
- 17.12.2026: Suche im Heimnetz über mDNS/DNS-SD (GH-1, `mdns-sd`), Kern sendet IPv4-Multicast.
