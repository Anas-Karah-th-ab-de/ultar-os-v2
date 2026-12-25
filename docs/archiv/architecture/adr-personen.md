# ADR: Eine Person zur Zeit, Trennung durch Tausch

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Zweig `offen/w4-personen`) · geprüft gegen `main` f875087bb · Beleg: Linux (echte Prozesse, `kill -9` an jeder Stelle, 25.12.2026); am Gerät ungeprüft

Status: **angenommen – Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar** · gehört zu `docs/OFFEN-PLAN.md` 1.6

## Zweck

Ein Gerät mit zwei Konten hatte bis hierher eine Sperre, aber keine Trennung: die Dateibereiche
(`/data/ultar/areas`) und die Daten der Apps (`/data/ultar/appdata`) galten für das Gerät. Der einzige Schutz war,
dass sich nach der ersten Person bis zum Neustart niemand anders anmelden konnte (G1, Paket 9018: „Nur die Person,
der diese Sitzung gehört, kann sie entsperren.“). Diese Sperre darf erst fallen, wenn die Dateien und Daten jeder
Person getrennt sind – auch nach einem Absturz oder Stromausfall mitten im Wechsel.

## Aufbau

### Entscheidung

1. **Eine Person zur Zeit.** „Abmelden“ und „Benutzer wechseln“ beenden die Apps der Person geordnet (Rückfrage mit
   den Namen der offenen Apps; jede App bekommt ihre normale Frist zum Sichern). Danach darf sich jede Person mit
   Konto anmelden. Bei bloßer Sperre kommt nur die Person zurück, der die Sitzung gehört (S-1).
2. **Trennung durch Tausch.** An den beiden Orten, die alle Dienste kennen, liegen immer nur die Dateien und
   App-Daten der Person **im Vordergrund**. Die der anderen liegen unter `/data/ultar/people/<uid>/`, `0700`, nur für
   den Starter erreichbar. Beim Wechsel tauschen die Einträge den Platz (`rename`), nichts wird kopiert.
3. **Reihenfolge.** `sessiond` nennt eine neue Person erst (`session.state`), wenn der Starter ihre Dateien
   bereitgestellt hat. Gelingt das nicht, bleibt der Sperrbildschirm mit dem Grund.
4. **Der Bestand gehört dem ersten Verwalter** (kleinste Benutzer-ID mit Verwalterrecht).
5. **Ohne angemeldete Person startet keine App,** wer immer fragt (auch root mit `ulaunch`); gesperrt mit angemeldeter
   Person geht alles weiter wie bisher.

### Was wem gehört

| je Person | geräteweit |
|---|---|
| Dateibereiche (Dokumente, Downloads, Bilder, Musik, Videos, Schreibtisch, Papierkorb) | installierte Apps und ihre Programme, Benutzer-IDs der Apps |
| Daten jeder App | Netz, Bluetooth, Drucker, Verbund, Updates |
| Rechte, die sie Apps gegeben hat (auch „Immer“ für Kamera und Mikrofon), Freigaben an Apps und Geräte | Modelle des Helfers |
| Einstellungen ihrer Seiten, Kalender, Kontakte, Unterschriften, Helfer-Verlauf | geräteweite Einstellungen (Strom, Uhr, Datenschutzschalter, …) |
| Notizen, Aufgaben, Abläufe, „Gewohnt“ und Vorschläge des Helfers, sein Cloud-Schlüssel mit Wahl und Zähler, die Sprachsteuerung (Schalter, gelernte Wörter, Stimmabdruck) | das Ultar-Konto des Geräts |
| Leiste, Verknüpfungen, „Zuletzt“, Plätze der Fenster, Mitteilungen, Zwischenablage (sie gehört der App, aus der kopiert wurde, und endet mit ihr; einen Verlauf gibt es nicht) | |
| Anrufliste, gesperrte Nummern, Klingeln | Leitungen (SIM, Ultar-Nummer), Notfallangaben |
| Empfangsordner für Dateien anderer Geräte, beobachtete Ordner | gekoppelte Geräte: sie sehen und senden, was der Person gehört, die vorn ist |
| Bericht und Tagebuch des Prüfmodus | Netz, Ordner und Mikrofonschalter fremder Programme (Einstellungen › Apps) |

### Der Tausch (`system/core/ultar-launcher/src/people/`)

```text
/data/ultar/areas/*                      Person im Vordergrund
/data/ultar/appdata/*                    Person im Vordergrund
/data/ultar/people/state                 wessen Dateien vorn liegen, wie weit ein Wechsel ist
/data/ultar/people/<uid>/areas|appdata   alle anderen
/data/ultar/people/<uid>/grants|shares   Rechte der Apps, Freigaben dieser Person
```

Getauscht werden die **Einträge** der beiden Ordner, nicht die Ordner selbst: diese liegen in einem Verzeichnis von
root, das der Starter nicht beschreiben darf (sein Dateirecht reicht nur bis zu eigenen Einträgen und denen der Apps,
SECURITY-AUDIT V-06), und Dienste, die sie beobachten, sehen weiter denselben Ordner.

`state` hat vier Phasen; jede wird ganz oder gar nicht geschrieben und vor dem nächsten Schritt festgemacht (`fsync`):

| Zeile | bedeutet | nach `kill -9` oder Stromausfall |
|---|---|---|
| `front A` | alles vorn gehört A | nichts zu tun |
| `out A B` | A wird weggeräumt; was vorn liegt, gehört A | zurück: A liegt wieder ganz vorn |
| `in B` | von A liegt nichts mehr vorn; B wird hingelegt | fertig: B liegt ganz vorn |
| `front B` | alles vorn gehört B | nichts zu tun |

Damit hat jeder Eintrag vorn zu jedem Zeitpunkt genau einen Eigentümer. Vor `in B` sieht der Starter noch einmal nach,
dass wirklich nichts mehr da liegt; bleibt etwas übrig, nimmt er den Wechsel zurück. Getauscht wird erst, wenn **keine
Zelle mehr läuft** (auf dem Ultar-Kern folgen Einhängungen dem Namen: eine App, die weiterliefe, sähe die Dateien der
nächsten Person), und erst, wenn sich eine **andere** Person anmeldet – Abmelden allein räumt nur die Apps weg.

Ist niemand vorn, startet keine App (`launcher`-Fehler 17, „Niemand ist angemeldet“) und der Starter gibt keine Datei
heraus: was dann vorn liegt, gehört noch der letzten Person. Das gilt vom ersten Start einer neuen Installation an. Ist `state` beschädigt oder ein Tausch weder zu beenden noch zurückzunehmen, bleibt das
Tor zu, bis es gelingt.

### Was ein Wechsel beendet

„Abmelden“ und „Benutzer wechseln“ fragen zuerst, wenn Apps offen sind, und nennen sie; danach bittet der Rechner jede App, ihre
Fenster zu schließen, und eine App mit Ungespeichertem fragt selbst (am Handy endet sie mit der normalen Frist). Dann enden:

- alle Zellen, auch die Dienste der Apps und fremde Programme; Wiedergabe und Aufnahme damit auch;
- Anrufe der Person, außer einem Notruf; ein verpasster Anruf wartet auf die nächste Person, und eine Nummer, die irgendwer hier
  gesperrt hat, klingelt auch dann nicht, wenn niemand vorn ist;
- Abläufe und offene Fragen des Helfers, sein Blatt; offene Systemfragen gelten als „nein“;
- der Blick eines anderen Geräts auf diesen Bildschirm, was in den Apps zum Weitermachen angeboten war, der Eintrag der geteilten
  Zwischenablage;
- verschlüsselte Laufwerke, die jemand mit seinem Kennwort geöffnet hat: der Laufwerksdienst schließt sie, der Kern vergisst den
  Schlüssel (`ultar-volumed/src/unlock.rs`, `zu <name>` in `crypt_laufwerk.rs`); ist noch eine Datei darauf offen, versucht er es
  weiter. Ein Datenträger ohne Verschlüsselung bleibt eingehängt, er gehört zum Gerät;
- die Oberfläche selbst: Rechner und Handy beginnen für jede Person mit einer neuen Hülle und deren eigenem Ordner.

Mitteilungen gehen mit der Person und sind wieder da, wenn sie zurückkommt; was das Gerät selbst sagt, gilt für alle.

### Ein Konto wird entfernt

Reihenfolge in `accountd` (nach dem Kennwort eines Verwalters), jeder Schritt lässt sich wiederholen:

1. Die Anmeldung geht zuerst: ab dann kommt niemand mehr mit diesem Konto herein.
2. `launcher.person_remove`: die App-Daten, Rechte und Freigaben werden gelöscht. Dateien: „Löschen“ löscht sie, „Behalten“ legt
   sie dem Verwalter unter Dokumente › „Dateien von <Name>“ hin. Die App-Daten bekommt nie jemand.
3. Der Benutzerordner wird gelöscht oder, bei „Behalten“, dorthin gelegt, wo nur Verwalter hinkommen.
4. Name und Benutzer-ID werden nie wieder vergeben, und `account.removed` nennt den Namen (behaltenes Thema): jeder Dienst, der
   unter `people/<name>` etwas hält, löscht es – auch einer, der gerade ruht, er wird davon geweckt.

Scheitert Schritt 2, bleibt das Konto in der Liste, kann sich nicht anmelden, und ein zweites „Entfernen“ macht dort weiter.

### Regel für neue Dienste

Ein Dienst, der etwas für eine Person ablegt, hält es in `people/<Kontoname>/` unter seinem Zustandsordner
(`ultar_svckit::person`: `own_folder`, `InFront`, `forget_removed`), folgt `session.state` und hört `account.removed`; ruht er,
nennt seine Dienstdatei `topic:account.removed`. Das Tor `policy_people_tests` in `ultar-busd` hält das fest: wer `session.state`
hört, hört auch `account.removed` oder steht mit Grund in der kurzen Liste derer, die nichts ablegen.

### Was vor der Anmeldung läuft

Apps gehören zur Sitzung einer Person. Starten lassen können Oberfläche (auch `oeffne` der Entwickler-SSH), `ulaunch`,
Aufgabenverwaltung, Verbund, Helfer und einige Apps selbst; alle bekommen vor der Anmeldung dieselbe Absage. Ohne Person läuft
nur, was keine App ist und nichts von jemandem sieht:

- Systemdialoge, das Anrufband und der Notruf (Dienste, nicht Apps); Erinnerungen des Kalenders sind Mitteilungen;
- Rechenaufträge eines gekoppelten Geräts (`launcher.job_run`): eigene Zelle ohne Bereich, ohne Daten, ohne Netz;
- die Einrichtung vom Installationsmedium (ein Dienst, dort gibt es noch keinen Starter für Personen).

Eine Ausnahme: ein Gerät **ganz ohne Konto** (ein Handy, das ohne Einrichtung aufgespielt wurde) hat niemanden, der sich anmelden
könnte. Sagen Kontendienst und Anmeldedienst beide, dass es kein Konto gibt, meldet der Sitzungsdienst das dem Starter
(`launcher.person_none`), und Apps starten; mit der ersten Anmeldung ist das vorbei.

### Wer es sagen darf

`launcher.person_front`, `person_end` und `person_none` nur `system.sessiond` (Scheinmethode `launcher.session`),
`launcher.person_remove` nur `system.accountd` (`launcher.people`). Das Tor im Starter öffnet und schließt nur auf diese
Aufrufe, nie auf ein veröffentlichtes Thema.

## Verhalten und Grenzen

- **Keine gleichzeitig laufenden Sitzungen.** Der Wechsel beendet die Apps. Zwei Personen nebeneinander brauchen
  eigene Bereiche je Zelle, eigene Verbindungen je Dienst und einen Compositor je Sitzung – Großes nach Release 1.
- **Keine eigene Verschlüsselung je Person.** Die Datenpartition ist als Ganzes verschlüsselt; die Trennung hält der
  Starter. Wer root ist oder den Kern überwindet, sieht alle Personen.
- Ein **Verwalter** sieht die Dateien der anderen nicht: weder in der Dateien-App noch über den Helfer. Beim Entfernen
  eines Kontos mit „Dateien behalten“ bekommt er die Dateien, nie die App-Daten.
- **Entfernte Apps** verlieren ihre Daten bei allen Personen; eine neu installierte App beginnt bei jeder Person mit
  den Rechten, die eine Installation gibt.
- Verworfen: Bereiche je Person fest in jede Zelle einhängen (jeder Dienst, der `/data/ultar/areas` liest, müsste die
  Person kennen – zwanzig Stellen, jede ein möglicher Fehler); Dateien der Person als Eigentümer geben (die Apps
  laufen unter eigenen IDs, die Dateien gehören der App, die sie schrieb); Kopieren beim Wechsel (Zeit und Platz).

## Prüfung

- **Durchlauf mit den echten Diensten** (`tools/personen-e2e`: Vermittler, Einstellungen, Anmeldung, Starter, Konten und Sitzung mit
  der ausgelieferten Regeldatei, als root mit echten Zellen; Linux 25.12.2026, 7 von 7): A schreibt Datei und App-Daten; B findet
  davon weder aus der Zelle derselben App noch in den Ordnern, aus denen Auswahl, Suche und Helfer lesen, etwas, keine Freigabe und
  nicht das Aussehen von A; A hat danach alles wieder; „Immer“ für die Kamera gilt nur für A; ein neues Konto meldet sich sofort an; ein entferntes hinterlässt nur Dateien; der Sitzungsdienst startet neu und die
  gesperrte Sitzung bleibt A; der Starter wird 24-mal zu zufälliger Zeit mitten im Wechsel mit `kill -9` beendet: niemand bekam
  etwas Fremdes, und wer nicht hereinkam, kam nach dem Neustart herein. Gegenprobe darin: ohne Starter kommt niemand herein.
- `cargo test -p ultar-launcher people` (Einheit): jeder Schritt eines Tauschs und jeder Schritt der Reparatur danach
  abgebrochen – immer ein Eigentümer, am Ende eine Person ganz (89 Paare).
- `tests/people.rs` (echte Zellen als root), `tests/people_bus.rs` (Broker), `tests/people_kill.rs` (`SIGKILL` vor jeder
  der 14 Änderungen auf der Platte: 8-mal zurückgenommen, 6-mal beendet). Linux, 25.12.2026.
- `cargo test -p ultar-busd`: `account.removed` hört jeder, der es muss, und weckt, wer ruht (siehe „Regel für neue Dienste“).
- Je Dienst ein Test, in dem jemand wechselt und ein Konto entfernt wird (`tests/person.rs` o. ä. in `ultar-settingsd`, `-call`,
  `-camerad`, `-audiod`, `-folderwatch`, `-contactsd`, `-calendard`, `-docsign`, `-agentd`, `-voiced`, `-llm-cloud`, `-notifyd`,
  `-mesh`, `-volumed`, `-apptestd`, `-foreign`).
- **Tore unter dem Ultar-Kern** (QEMU, 25.12.2026): `LAUNCHER` (zwei Personen, sieben harte Abbrüche des Starters, niemand vor
  der ersten Anmeldung), `APPS` und `HELFER` ALLES OK; `PERSONEN` (`tools/kern-test/personen.sh`): Stromausfall mitten im Wechsel
  über einer Platte mit flüchtigem Schreibpuffer, 80 Zustände, davon 52 mitten in einem Wechsel – danach liegen immer genau die
  Sachen einer Person vorn, ganz, und die der anderen weggeräumt, ganz (0 Fehler).
- **Am Gerät** (G1, 25.12.2026, Stand 91c1bbad3): zweite Person anlegen und sofort anmelden, „Benutzer wechseln“ und „Abmelden“
  mit der Liste der offenen Apps, getrennte Dokumente in beide Richtungen.
- Gegenproben (Linux, 25.12.2026), jede macht mindestens eine dieser Prüfungen rot: ohne den Vermerk `in B`, ohne
  Wiederherstellung, ohne Tor, ohne Tausch, ohne Rechte je Person, ohne Prüfung des Rufers; Tor vor der ersten Anmeldung offen;
  Sitzungsdienst meldet „kein Konto“, ohne den Anmeldedienst zu fragen; die Sperre hebt sich nach der Frist über jedem
  Schreibtisch; kein Dienst folgt der Person, kein Dienst hört `account.removed` oder löscht darauf; die Regeldatei weckt dafür
  niemanden; ein Konto geht, ohne dass der Starter seine Dateien nimmt; Laufwerke und Anrufe überleben den Wechsel.

## Offen

OFFEN-PLAN 1.6

## Verlauf

- 24.12.2026: Entscheidung der Sitzung (Welle 4), Tausch im Starter gebaut.
- 25.12.2026: Sitzungsdienst, Sperrbildschirm, Hüllen und alle Dienste je Person; Konto entfernen bis in die Dienste; Durchlauf mit
  echten Diensten.
