# Prüfmodus für eigene Anwendungen (`ultar-apptestd`, `ultar-prueffreigabe`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 · Zweig `offen/w4-ayo` · Beleg: Linux (Tests unten); Ultar-Kern in QEMU: siehe „Prüfung“; kein Gerät

## Zweck

Eine Person nennt eine Anwendung, die ihr gehört; ein Verwalter bestätigt im Systemdialog genau, was geprüft wird. Danach
sieht ein Werkzeug nach, welche Anschlüsse offen sind und was die Webseiten der Anwendung verraten, und sagt zu jedem Fund,
wie wichtig er ist und was hilft. Es wird nur gelesen: kein Kennwort wird probiert, nichts geschrieben, keine Lücke benutzt.
Kein Fremdwerkzeug (OFFEN-PLAN 5.16: statt Nmap ein eigener Prüfer in Rust).

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Tor | `system/core/ultar-prueffreigabe` | entscheidet je Anfrage, ob sie gedeckt ist; öffnet nichts (`place.rs`, `grant.rs`, `gate.rs`) |
| Dienst | `system/services/ultar-apptestd` (Benutzer 880, `netz = "an"`, kein Kernrecht) | Freigabe, Tor, Protokoll und **jede** Verbindung (`plan.rs`, `run.rs`, `journal.rs`, `service.rs`) |
| Zelle | `ultar-apptest-cell` (dasselbe Paket, `src/cell`) | liest die Antworten von außen; ein eigener Prozess ohne Netz, Dateien und Kernrecht, mit einem Deskriptor |
| Vertrag | `ultar-bus` `messages/apptest.rs`, Texte `locales/apptest` | `apptest.start`, `stop`, `report`, Zustand `apptest.state` |
| Oberfläche | Einstellungen › Freigaben › „Eigene Anwendung prüfen“ (`settings://sharing/app-test`) | Adresse, Anschlüsse, Anhalten, Funde, Protokoll |
| Helfer | Werkzeug `test_app` (`toolbox_apptest.rs`) | fragt denselben Dienst; ohne Adresse: was die letzte Prüfung fand |

Ablauf: Wunsch lesen → Namen auflösen → `sysdialog.authenticate` mit Namen, Adressen, Anschlüssen und Grenzen (die Freigabe
ist an genau diese Angaben gebunden, einmal, eine Minute) → Zelle starten → je Wunsch der Zelle: Name **neu** auflösen →
`Gate::ask` → Verbindung zur Adresse aus dem `Permit`, nie zum Namen → Bytes hin und her, ohne sie zu lesen.

Die Zelle spricht mit dem Dienst über ein Socketpaar (`wire.rs`: verbinden, senden, lesen, Weiterleitung, Fund). Sie hält nie
selbst eine Verbindung; TLS und HTTP liegen in ihr, darunter nur diese Fragen. Vor dem ersten Byte gibt sie ab: jedes
Kernrecht, das Netz (`PR_ULTAR_NET_OFF`, nachgefragt), gefährliche Systemaufrufe, Speicher über 256 MiB. Kennt der
Ultar-Kern einen dieser Schritte nicht, liest sie nichts.

## Verhalten und Grenzen

- **Ohne Freigabe kein Netz.** Fragen darf nur `app.settings` und `system.agentd` (`bus-policy.toml`); nie eine App oder ein
  gekoppeltes Gerät. Eine Prüfung zurzeit. „Anhalten“ wirkt sofort; ein Ja, das danach kommt, zählt nicht.
- **Im Internet nur mit Code:** führt ein Name zu einer öffentlichen Adresse, fragt die Zelle zuerst nur nach
  `/.well-known/ultar-test.txt`. Steht dort nicht der Code der Person (je Person und Name fest, aus einem Geheimnis im Ordner
  der Person), endet die Prüfung mit dem Hinweis, was wohin gehört. Bis dahin lässt der Dienst höchstens drei Verbindungen
  zum Anschluss der Adresse zu. Eigenes Gerät und privates Netz (auch 100.64/10): die Bestätigung genügt.
- **Ziele:** höchstens 8, jeder Host genau genannt (kein Muster, keine Unterdomänen), je Ziel höchstens 8 Adressen und 8
  Anschlussbereiche. Nie: 0.0.0.0/8, Rundruf, Multicast, link-lokale Adressen (dort antworten Cloud-Anbieter mit Schlüsseln).
- **Auflösung:** führt der Name auch nur zu einer nicht freigegebenen Adresse, wird abgelehnt (DNS-Rebinding).
  `::ffff:a.b.c.d` zählt als `a.b.c.d`; Zahlenformen wie `0x7f.1` gelten nicht als Host.
- **Weiterleitungen:** jede ist ein neues Ziel mit derselben Prüfung; höchstens 5 hintereinander. Führt eine hinaus, ist das ein
  Fund, keine Anfrage.
- **Grenzen:** üblich 10 Anfragen je Sekunde, 2 000 insgesamt, 15 Minuten; höchstens 50, 100 000, 480. Je Verbindung 3 s zum
  Aufbau, 20 s, 64 KiB hin, 1 MiB her; schweigt die Zelle 60 s, endet die Prüfung.
- **Was geprüft wird:** offene Anschlüsse (Gruß oder bekannte Nummer; Datenbanken und Verwaltung im Netz offen: dringend);
  Verschlüsselung, Zertifikat (Zeit, Name, Aussteller, Ende in 14 Tagen); fehlende Schutzkopfzeilen; Cookies ohne `Secure`,
  `HttpOnly`, `SameSite`; Versionsangaben; Kennwortfeld ohne TLS; fremde Seiten mit Anmeldung (CORS); `TRACE`; 15 Dateien, die
  nicht in den Webordner gehören (nur wenn ihr Inhalt passt); Ordnerlisten; Fehlerseiten mit Programminnerem. Rund 25
  Anfragen je Webserver, nur `GET` und `TRACE`.
- **Was nicht:** keine Anmeldung, keine Formulare, keine Eingaben mit Wirkung, kein Raten von Pfaden über die Liste hinaus.
  „Nichts gefunden“ heißt nicht „sicher“; die Seite sagt das.
- **Protokoll:** jede Entscheidung mit Zeit, Host, Anschluss und Urteil, **bevor** etwas hinausgeht (`journal`, 0600, höchstens
  16 MiB, das der vorigen Prüfung geht); ohne Protokoll keine Anfrage. Nie Pfade, Inhalte oder Zugangsdaten.
- **Je Person** (OFFEN-PLAN 1.6): Bericht, Protokoll und Geheimnis liegen in `/data/ultar/apptest/people/<konto>`; geht die Person,
  endet ihre Prüfung.
- Worte von außen (Kopfzeilen, Cookienamen) werden gekürzt und von Steuer- und Richtungszeichen befreit; das Modell bekommt sie
  als Daten. Das Tor kann nicht wissen, wem ein Rechner im eigenen Netz gehört – das bestätigt der Verwalter.
- Ohne AVX2/ADX (`runs_graviola`) gibt es kein TLS: eine `https`-Anwendung erscheint dann als „keine verschlüsselte Verbindung“.

## Prüfung

- `cargo test -p ultar-prueffreigabe`: Adressen, Bereiche, Grenzen; `tests/gate.rs` (Rebinding, Weiterleitungen, Tempo, Zahl, Zeit,
  Abbruch, Protokoll voll).
- `cargo test -p ultar-apptestd` (Linux, 25.12.2026: 32 grün): echte Zelle gegen das Übungsziel `tests/common/target.rs` –
  alles Falsche gefunden und am richtigen Ziel nichts, kein Schritt über die Freigabe hinaus, im Internet nur die Frage nach
  dem Code, Tempo, Zahl, Anhalten binnen einer Sekunde, TLS mit eigenem Zertifikat; echter Dienst am Bus mit den gelieferten
  Regeln: nichts vor dem Ja, spätes Ja zählt nicht, je Person, keine App.
- `cargo test -p ultar-settings --test app_test` (4), `-p ultar-agentd --test inventory` (Werkzeug `test_app`).
- Ultar-Kern: `tools/kern-test/dienste-e2e.sh` (Schritt `test_mode.rs`): die Zelle meldet „closed“, eine Prüfung ohne Ja schickt nichts,
  mit Ja findet sie die Fehler des Übungsziels.
- Gerät, ohne Handgriff: `tools/helfer/geraet-helfer.sh`, erwartet „OK 5.16 Zelle: kein Kernrecht, kein Netz“. Von Hand: das Übungsziel
  `cargo build -p ultar-apptestd --example practice-target`, danach in den Einstellungen `http://127.0.0.1:8095` prüfen.

## Offen

- siehe OFFEN-PLAN 5.16 – Lauf am Gerät.

## Verlauf

- 25.12.2026: Dienst, Zelle, Systemdialog, Seite, Werkzeug des Helfers, Übungsziel. Entscheidung der Sitzung vom 24.12.2026, vom
  Inhaber änderbar: eigener Prüfer statt Nmap; Verwalterkennwort je Prüfung; Code für Anwendungen im Internet. Tafel „Entwurf
  Welle 4, Freigabe des Inhabers steht aus“.
- 24.12.2026: Tor angelegt.
