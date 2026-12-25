# ADR: Aufruf weckt Dienst, Ruhe beendet Dienst

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Zustand „ruht“, Pfadmuster, unveränderte Meldungen, `tell`, Zweig `offen/w4-kernb`) / 24.12.2026 (Meldungen enden mit ihrem Sender, `launcher.rests`, „Öffnen“ weckt, Messskript; Zweig `offen/w4-kern`; Auslöser im letzten Augenblick, Ruhe während eines Halters, Zweig `offen/w4-kernb`; Wecker einer angehaltenen Gruppe, Zweig `offen/w3-kern`) / 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Linux (Stufe 1, 02.12.2026); QEMU (Leichtschlaf im Kern, `schlaftest`); am Gerät ungeprüft

Status: **angenommen; Stufe 1 gebaut; Leichtschlaf für Apps wird ausgeschaltet ausgeliefert (`rootfs/etc/ultar/launcher.toml`, `[sleep] enabled = false`) – `docs/OFFEN-PLAN.md` 3.2, 3.6, 1.2b** · gehört zu
[dienste-bei-bedarf.md](dienste-bei-bedarf.md)

## Vorgabe

Das System hält nichts bereit, was niemand braucht: fast alles darf schlafen. Einfache **Auslöser** wecken, was
gebraucht wird; **Ruhe** beendet es wieder. Das System verwaltet sich dabei selbst und bleibt nachvollziehbar. Was
gerade jemand braucht – Ton, Netz, Mikrofon, Kamera, eine Benachrichtigung, auch für ein fremdes Programm – bleibt,
solange es gebraucht wird. Ein fremdes Programm (Beispiel: ein Nachrichten-Programm als APK) darf nur leicht schlafen,
damit ein Anruf oder eine Nachricht ankommt.

## Entscheidung

Drei Zustände, eine Regel je Übergang – im Vermittler (`busd`), im Dienstverwalter (`init`) und im Dienst-Baukasten
(`ultar-svckit`), nicht in jedem Dienst einzeln:

| Zustand | Bedeutung | kostet |
|---|---|---|
| **wach** | Prozess läuft und bietet seinen Namen am Bus an | Speicher, Rechenzeit |
| **Leichtschlaf** | Prozess bleibt, ist angehalten; sein Halter wacht für ihn | Speicher |
| **Tiefschlaf** | kein Prozess; die Dienstdatei nennt, was ihn weckt | nichts |

### 1. Auslöser (Dienstdatei)

```toml
manual = true            # startet nicht von selbst
wake = ["call:ocr"]      # ein Aufruf des Bus-Dienstes `ocr` weckt ihn
idle_stop = 120          # nach 120 s, in denen ihn niemand brauchte, geht er
```

Vier Arten (03.12.2026):

| Auslöser | Weckt, wenn | Wer bemerkt es |
|---|---|---|
| `call:<Bus-Dienst>` | jemand den Dienst ruft und niemand ihn anbietet | Vermittler (Abschnitt 2) |
| `topic:<Thema>` | auf dem Thema etwas veröffentlicht wird, bei einem behaltenen Thema: etwas anderes als zuvor | Vermittler: fragt den Dienstverwalter je Thema höchstens alle 30 s (`init.wake` mit `topic:<Thema>`); ist seitdem ein Dienst gegangen, fragt er bei der nächsten Veröffentlichung sofort – der Gegangene hört das Thema nicht mehr selbst |
| `path:<absoluter Pfad>` | der Pfad erscheint (Gerät gesteckt); beim Systemstart vorhanden zählt als erschienen. Ein `*` am Ende des letzten Teils (`/media/*`, `/dev/ultar/hci*`) steht für Geräte ohne festen Namen: jeder neue Eintrag weckt, einer, der noch da ist, nicht | Dienstverwalter, sieht alle 2 s nach |
| `timer:<n>s\|m\|h` | die Zeit um ist (10 s bis 7 Tage; zählt ab Systemstart, dann ab jedem Auslösen) | Dienstverwalter |

Ein Thema weckt, ohne dass etwas aufbewahrt wird: der geweckte Dienst bekommt den Wert eines **behaltenen** Themas beim
Abonnieren; ein Ereignis eines nicht behaltenen Themas ist vorbei, bevor er zuhört. Ein laufender Dienst wird von
Thema, Pfad und Zeit nicht noch einmal gestartet – außer er endet innerhalb von 2 s nach dem Auslöser mit Erfolg: dann war
er schon am Gehen und hat ihn nicht mehr gehört, und der Verwalter startet ihn gleich noch einmal (`Unit::wanted`, seit
24.12.2026; vorher ging ein Auslöser in diesem Augenblick verloren, bei `timer:1h` für eine Stunde). Jede andere Art wird **abgelehnt** – eine Dienstdatei kann keinen
Auslöser nennen, der dann still nie feuert. Schlafen darf nur, wer `manual` ist und nicht
dauernd gehalten wird (`restart` nicht `always`/`essential`).

### 2. Aufruf weckt (Vermittler + Dienstverwalter)

1. Ein Aufruf trifft auf einen Namen, den niemand anbietet. Der Vermittler prüft **zuerst** das Recht des Rufers
   (Bus-Regeln): wer nicht rufen darf, weckt nichts und erfährt nichts.
2. Der Vermittler **behält** den Aufruf (höchstens 20 s, höchstens 64 Aufrufe / 4 MiB insgesamt) und fragt den
   Dienstverwalter: `init.wake {service, caller}` – mit seiner eigenen Kennung `system.busd`, die keine Verbindung
   tragen kann (wer sie vorzeigt, wird abgewiesen). Je Name höchstens eine Frage in 2 s.
3. Der Dienstverwalter startet **den einen** Dienst, dessen Datei `call:<Name>` nennt, und schreibt ins Journal
   `wake <dienst> by=<rufer> service=<name>`. Antworten: *kommt* · *niemand* (der Vermittler merkt sich das 30 s, der
   Rufer bekommt sofort „unbekannter Dienst“ wie bisher) · *geht nicht* (nach Abstürzen aufgegeben, System fährt
   herunter – es wird nichts zurückgegeben, was der Verwalter entzogen hat).
4. Meldet der Dienst seinen Namen an, gehen die behaltenen Aufrufe in ihrer Reihenfolge an ihn. Der Rufer merkt nur,
   dass die erste Antwort länger dauert. Geht der Rufer vorher, verfällt sein Aufruf.

Wer nur etwas mitteilt und keine Antwort braucht, ruft mit `Client::tell`: der Aufruf weckt wie jeder andere, der Rufer wartet nicht
auf den Start (ein Programm, das dem Verbund sagt, was in ihm offen ist, stand sonst so lange still).

Ohne Dienstverwalter am Bus (Tests, Werkzeuge) ändert sich nichts: unbekannt bleibt unbekannt.

### 3. Ruhe beendet (Baukasten)

Ein Dienst mit `idle_stop` gilt als **gebraucht**, solange ein Aufruf läuft, Arbeit auf einem Hilfsfaden läuft, oder er
es selbst sagt (`Service::in_use` – offener Tonstrom, laufende Aufnahme, eine Verbindung, die er für ein Programm
hält). Ereignisse abonnierter Themen zählen nicht (ein geschwätziges Thema hält niemanden wach). Die Ruhe beginnt, wenn
der Gebrauch **endet**; solange er dauert, sieht die Schleife nur zu ihren Ticks nach (seit 24.12.2026: vorher lief sie ohne
Pause, sobald ein Halter oder ein Hilfsfaden länger brauchte als `idle_stop` – 5 Millionen Durchläufe in 2 s, Prüfung
`ultar-svckit/tests/held.rs`; ausgeliefert betraf das einen langen Druck- oder Lesevorgang).

**Das Ende heißt „ruht“ (25.12.2026).** Der Dienstverwalter schreibt es in die Ende-Zeile (`exit volumed … code=0 … at rest`; die
Startprüfungen lassen nur solche Enden zu) und nennt den Dienst in `init.status` `resting` statt `done` oder `stopped` – so auch den,
der noch gar nicht gebraucht wurde. Ein Start aus der Ruhe zählt nicht in `restarts`. Vorher sah ein ruhender Dienst für den Helfer und
die App Aufgaben aus wie einer, der immer wieder abstürzt.

Was der nächste Start wissen muss, legt der Dienst in `Service::leaving` unter `/run/ultar/<dienst>` ab. Ein Programm mit
eigener Schleife (`updated`, `sysdialog`) benutzt dieselben Teile von Hand: `quiet::Quiet` und `quiet::give_back`.

Gehen verliert keinen Aufruf: Der Dienst gibt **zuerst den Namen zurück** und wartet auf die Bestätigung des
Vermittlers (`Client::release`); alles, was vorher unterwegs war, wird noch beantwortet; macht ihn ein später Aufruf
wieder gebraucht, nimmt er den Namen zurück und bleibt. Sonst endet er mit Erfolg (kein Neustart, zählt nicht als
Fehler). Ein Aufruf **nach** der Rückgabe weckt ihn neu – kommt er, während der Prozess noch endet, startet der
Verwalter ihn gleich danach wieder (`wake_again`).

### 4. Halter – „solange es gebraucht wird“ (Stufe 2, Vorgabe vom 02.12., noch nicht gebaut)

`in_use` ist der Anschluss dafür; die Dienste müssen ihn füllen, bevor sie schlafen dürfen:

| Dienst | gebraucht, solange |
|---|---|
| `audiod` | ein Strom offen ist (Wiedergabe, Mikrofon) – auch der eines fremden Programms |
| `netd` | eine Verbindung besteht oder aufgebaut wird; ein Programm eine Netz-Zusage hält |
| Kamera | ein Fenster die Kamera offen hat |
| `notifyd` | eine Benachrichtigung sichtbar ist oder ein Kanal eines schlafenden Programms bei ihm liegt |
| `foreign` | ein fremdes Programm läuft **oder leicht schläft** |

Anfragen fremder Programme (über `foreign`/Zelle) sind gewöhnliche Aufrufe: sie wecken und halten wie jede andere.

### 5. Leichtschlaf für Programme (Stufe 3: Kern gebaut 03.12.2026, Starter-Teil und Meldungen gebaut 04.12.2026 – ausgeschaltet ausgeliefert)

Ziel: ein fremdes Nachrichten-Programm meldet einen Anruf, ohne dauernd zu laufen.

- Der **Starter** (`launcher`) hält die Zelle eines Programms an, wenn es kein Fenster zeigt und nichts hält (kein Ton,
  keine Aufnahme, kein Ladevorgang); er weckt sie bei: Fenster wird gezeigt · Antippen seiner Benachrichtigung ·
  **Daten auf seiner Netzverbindung** · sein gestellter Wecker.
- Die Verbindung des Programms bleibt im Kern offen; „Daten angekommen“ ist der Auslöser. **Im Kern gebaut**
  (`groups/freeze.rs`): `cgroup.freeze` (`1` hält die Gruppe und alles darunter an, `0` setzt fort; ein laufender
  Faden hält beim nächsten Zeitgeber-Takt, ein Aufruf wird erst beendet), `cgroup.events` nennt `frozen`,
  `ultar.wake` wird `1`, sobald ein Netz-Socket oder ein verbundener Unix-Socket eines angehaltenen Prozesses etwas
  zu lesen hat; im selben Moment geht ein Geräteereignis `change` (Subsystem `ultar-group`, `GROUP=<Pfad>`) hinaus –
  einmal je Schlaf. Eine angehaltene Gruppe lässt sich beenden (`cgroup.kill`); die festen Gruppen und die eigene
  Gruppe lassen sich nicht anhalten. Prüfung `user/schlaftest.c`.
- **Im Starter gebaut (04.12.2026, `system/core/ultar-launcher/src/sleep/`, Einzelheiten
  `docs/integration/ultar-launcher.md` „Light sleep“):**
  - *Schalter:* `[sleep] enabled = false` in `/etc/ultar/launcher.toml` ist der ausgelieferte Stand
    (`grace_s = 30`, `max_wakes_per_minute = 6`); eingeschaltet wird nach dem Gerätetest.
  - *Wer:* nur das Fenster (`ui`) eines fremden Programms (Profil `app.foreign`). System-Apps, Store-Apps und
    **jeder Hintergrunddienst** (`[service]`, Recht `background`) werden nie angehalten – diese Entscheidung nennt
    für sie keinen Leichtschlaf.
  - *Wann:* das Programm hat ein Fenster gezeigt, das Fenster ist weg, 30 s vergehen ohne Fenster und ohne Halter
    (Tonstrom, Übertragung). Ein Programm, das noch nie ein Fenster gezeigt hat (startet noch, für den Hintergrund
    gestartet), bleibt wach.
  - *Wecken:* Fenster wird gezeigt · ein Halter beginnt · Anfrage an das Programm (Start/Öffnen des laufenden
    Programms, Stop, hartes Ende, Entfernen, Recht entziehen, Herunterfahren – **immer vor** der Anfrage, ein
    angehaltenes Programm verschluckt keine) · Daten auf einer Verbindung (Ereignis `ultar-group`, gegengeprüft an
    `ultar.wake` der eigenen Gruppe; ohne Ereignis-Socket sieht der Zeitgeber einmal je Sekunde nach).
  - *Drossel:* mehr als 6 Weckrufe durch Daten in 60 s → das Programm bleibt **wach**, bis sein Fenster wieder
    gezeigt und weggelegt wurde, und steht im Journal (`launcher.sleep.throttled`). Wach kostet Strom; angehalten
    ginge der Anruf oder die Nachricht verloren, die die Daten ankündigen.
  - *Ohne die Kern-Dateien* (Linux: kein `ultar.wake`) oder wenn das Anhalten scheitert, bleibt die Zelle wach; das
    Programm sieht davon nichts. Eine von einem früheren Lauf angehalten hinterlassene Gruppe wird bei jedem Start
    freigegeben, auch bei ausgeschaltetem Schalter.
- **Die zwei Meldungen (gebaut 04.12.2026):** beide sind behaltene Themen mit der **ganzen** Menge der
  Starter-Kennungen (sortiert, jede einmal, höchstens 64), gesendet nur bei Änderung der Menge; nur der Starter darf
  sie abonnieren (welches Programm gerade ein Fenster zeigt oder Ton spielt, geht kein anderes Programm etwas an).
  - `shell.windows { apps }` – Programme mit mindestens einem nicht verkleinerten Fenster; Sender ist die
    Oberfläche (`system.shell`, Rechner und Telefon) aus der Fensterliste des Compositors.
  - `audio.streams { apps }` – Programme mit offenem Tonstrom (Wiedergabe oder Aufnahme); Sender ist `audiod`. Ein
    fremdes Programm wird mit seiner **eigenen** Kennung genannt (Nutzerkennung der Verbindung, nachgeschlagen in
    `launcher.list`), nicht als `app.foreign`.
  - *Sichere Seite:* ohne gültige Fenster-Meldung schläft nichts; ohne gültige Ton-Meldung gilt jedes Programm als
    „hält Ton“. Verbindung zum Bus weg oder neu, unlesbare oder ungültige Meldung, verlorene Nachrichten: der
    Starter vergisst alles, weckt alle Zellen und wartet, bis beide Meldungen neu da sind.
  - *Der Sender ist weg (gebaut 24.12.2026):* beide Themen enden mit ihrem Sender. Stirbt die Oberfläche oder der
    Tonserver, während der Bus weiterläuft, wirft der Vermittler die letzte Meldung weg und sagt es dem Starter; der
    weckt alle Zellen (Fenster) oder nimmt an, dass jedes Programm Ton hält (Ton), bis der Nachfolger neu gemeldet hat.
- **Offen:**
  - Halter „Ladevorgang“ (`Seen::Transfer`): niemand liefert ihn. **Seit 24.12.2026 steht ein Hochladen trotzdem nicht still:**
    `ultar.wake` wird auch `1`, wenn eine Verbindung, die beim Anhalten nichts mehr annahm (64 KiB unterwegs), wieder
    Platz hat (`groups/freeze.rs` `FULL`). Bei einem langen Hochladen greift danach die Drossel: das Programm bleibt wach.
  - *Gestellter Wecker (Kern gebaut 24.12.2026):* `ultar.wake` wird auch `1`, wenn ein Warten mit Frist oder ein `timerfd` der
    Gruppe endet, das beim Anhalten noch mindestens 60 s vor sich hatte (`groups/freeze.rs` `ALARM_MS`, `proc/alarms.rs`);
    kürzere Fristen sind Haushalt des Programms und wecken nicht. Der Starter behandelt das wie ankommende Daten (auch die Drossel).
    `setitimer`/`alarm` zählen nicht mit.
  - *Gemessen und entschieden:* G1, 25.12.2026, `tools/kern-test/geraet-schlaf.sh` mit sechs Apps im Hintergrund: 16 089 mW
    wach, 15 981 mW angehalten (108 mW, 0,7 %), Rechenzeit der Apps 0,3 % → 0,0 %. Der Leichtschlaf bleibt deshalb ab Werk
    aus (`[sleep] enabled = false`; Entscheidung der Sitzung vom 25.12.2026, vom Inhaber änderbar); für Geräte mit Akku
    steht der Schalter bereit. Vor dem Einschalten dort ansehen: Signale an Stufe 1 in der angehaltenen Gruppe,
    Event-Socket als Nutzer 805, Wayland-Brücke und Compositor bei angehaltenem Programm.
  - Bis zum Einschalten bleibt ein fremdes Programm mit Hintergrund-Recht **wach** – es wird nicht behauptet,
    dass Anrufe im Schlaf ankommen.
- **Antippen einer Benachrichtigung (gebaut 24.12.2026):** eine Benachrichtigung eines Android-Programms trägt den Knopf
  „Öffnen“ (`open_app`); die Oberfläche öffnet das Programm wie beim Klick auf sein Symbol – eine Start-Anfrage, die es
  weckt – und sagt es dem Absender.
- **Einstellungen:** `launcher.rests` nennt je fremdem Programm wach, schlafend oder gedrosselt und wie oft es seit seinem
  Start durch Daten oder seinen Wecker geweckt wurde; die Anzeige baut die Oberfläche (Plan 3.2 c).
- Grenze, damit nichts das System bremst: Hintergrund ist ein Recht im Manifest, sichtbar und abschaltbar in
  Einstellungen › Programme; wer zu oft weckt, wird gedrosselt und gemeldet.

## Sicherheit

- Wecken darf genau, wer rufen darf – kein neues Recht, keine neue Regel-Art.
- `init.wake` nimmt nur die Kennung des Vermittlers an; ein Programm kann damit nichts starten.
- Der Vermittler bleibt ohne Zeitgeber und ohne eigene Fäden: Abgelaufenes räumt der nächste Aufruf ab; der Rufer hat
  ohnehin seine eigene Frist.
- Alles ist begrenzt (Zahl, Bytes, Zeit, Fragen je Name) – eine Flut von Aufrufen an schlafende Namen kostet höchstens
  die Grenze.

## Verworfen

- **Jeder Hauptdienst schaltet selbst** (`init.switch`, so war `captured`→`ocrd` am Morgen des 02.12.): dieselbe Logik
  in jedem Dienst, Wettläufe beim Ausschalten, der Rufer muss den Dienstnamen des Verwalters kennen. `switch` bleibt
  für das, wofür es gemacht ist: nach einer **Einstellung** schalten (Assistent an/aus).
- **Sockel-Aktivierung wie systemd:** unser Bus hat einen Vermittler mit Rechten je Aufruf; der Aufruf selbst ist der
  bessere Auslöser als ein offener Sockel je Dienst (und kostet keine weitere Gruppe für `busd`).

## Geprüft (Rechner, 02.12.)

`ultar-bus` 6 Prüfungen (Reihenfolge, niemand/merken, geht nicht, nur Berechtigte, Grenzen, ohne Verwalter) ·
`ultar-init` Dienstdatei und Verwalter mit echten Prozessen (wecken, gehender Dienst kommt wieder, Herunterfahren) ·
`ultar-svckit` Ruhezeit · Ende-zu-Ende mit echtem Vermittler und echtem `ultar-ocrd`: Aufruf startet, zweiter Aufruf
ohne Neustart, nach 5 s Ruhe sauberes Ende, nächster Aufruf weckt wieder.
Seit 24.12.2026 dazu: Veröffentlichung direkt nach dem Gehen eines Dienstes (`ultar-bus` `wake_tests.rs`), Auslöser in der
letzten Sekunde eines Dienstes (`ultar-init` `supervisor_tests.rs`), Halter über die Ruhezeit hinaus (`ultar-svckit` `tests/held.rs`);
jede Prüfung ist ohne die Änderung rot. Seit 25.12.2026: `tools/wake-e2e` – echter `ultar-init` mit den ausgelieferten Dienstdateien und
Bus-Regeln, die umgestellten Dienste als echte Programme (Liste in [dienste-bei-bedarf.md](dienste-bei-bedarf.md)).
**Nicht geprüft:** am Gerät/in der VM mit echtem `init` als PID 1; Verhalten unter Speicherdruck.
