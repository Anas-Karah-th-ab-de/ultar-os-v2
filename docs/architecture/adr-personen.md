# ADR: Eine Person zur Zeit, Trennung durch Tausch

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

### Was wem gehört

| je Person | geräteweit |
|---|---|
| Dateibereiche (Dokumente, Downloads, Bilder, Musik, Videos, Schreibtisch, Papierkorb) | installierte Apps und ihre Programme, Benutzer-IDs der Apps |
| Daten jeder App | Netz, Bluetooth, Drucker, Verbund, Updates |
| Rechte, die sie Apps gegeben hat (auch „Immer“ für Kamera und Mikrofon), Freigaben an Apps und Geräte | Modelle des Helfers |
| Einstellungen ihrer Seiten, Kalender, Kontakte, Unterschriften, Helfer-Verlauf | geräteweite Einstellungen (Strom, Uhr, Datenschutzschalter, …) |
| Notizen, Aufgaben, Abläufe, „Gewohnt“ und Vorschläge des Helfers, sein Cloud-Schlüssel mit Wahl und Zähler, die Sprachsteuerung (Schalter, gelernte Wörter, Stimmabdruck) | |
| Leiste, Verknüpfungen, „Zuletzt“, Zwischenablage samt Verlauf, Mitteilungen | |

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

Ist niemand vorn, startet keine App (`launcher`-Fehler 17) und der Starter gibt keine Datei heraus: was dann vorn liegt,
gehört noch der letzten Person. Ist `state` beschädigt oder ein Tausch weder zu beenden noch zurückzunehmen, bleibt das
Tor zu, bis es gelingt.

### Wer es sagen darf

`launcher.person_front` und `person_end` nur `system.sessiond` (Scheinmethode `launcher.session`),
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

- `cargo test -p ultar-launcher people` (Einheit): jeder Schritt eines Tauschs und jeder Schritt der Reparatur danach
  abgebrochen – immer ein Eigentümer, am Ende eine Person ganz (89 Paare).
- `tests/people.rs` (echte Zellen als root), `tests/people_bus.rs` (Broker), `tests/people_kill.rs` (`SIGKILL` vor jeder
  der 14 Änderungen auf der Platte: 8-mal zurückgenommen, 6-mal beendet). Linux, 25.12.2026.
- Gegenproben (Linux, 25.12.2026): ohne den Vermerk `in B`, ohne Wiederherstellung, ohne Tor, ohne Tausch, ohne Rechte je
  Person, ohne Prüfung des Rufers wird je mindestens eine dieser Prüfungen rot.

## Offen

OFFEN-PLAN 1.6

## Verlauf

- 24.12.2026: Entscheidung der Sitzung (Welle 4), Tausch im Starter gebaut.
