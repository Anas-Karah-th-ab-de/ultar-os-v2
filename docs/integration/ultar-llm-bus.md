# ultar-llm-bus – das Sprachmodell am Systembus

Stand: 13.12.2026 · geprüft gegen `main` 66d11fd0 (Wartezeit je Token und 32 KiB: Zweig `claude/project-thread-3zg0mr` auf `main` 2c01804, Linux 13.12.2026) · Beleg: Linux (10.12.2026: 10 Unit-Tests und 5 Tests als echter Prozess am Testbus gegen einen Ersatz des Modell-Dienstes grün); gegen den echten Modell-Dienst und am Gerät nicht gelaufen

## Zweck

Helfer (`ultar-agentd`) und Verbund (`ultar-mesh`) sprechen nur über den Bus. Der Modell-Dienst
`ultar-llm` hat eine eigene Buchse (`/run/ultar/llm/llm.sock`, HTTP mit JSON) und entscheidet selbst,
womit er rechnet (Prozessor, iGPU, NPU). Dieser Dienst verbindet beide, ohne `ultar-llm` zu ändern.
Er schaltet außerdem den Modell-Dienst ein und aus, je nachdem ob die Person den Assistenten eingeschaltet hat.

Die Buchse hat Modus 0660 und Gruppe `llm`; nur dieser Dienst (Benutzer `llmbus`) ist Mitglied (`ids.toml`,
`[members] llm`). Vorher fehlte die Mitgliedschaft: der Verbindungsaufbau scheiterte still, der Zustand blieb
„kein Modell“, und der Helfer kannte nur feste Befehle, obwohl `model.gguf` lag und `ultar-llm serve` lief (G1, 16.12.2026).

## Aufbau

Crate `system/services/ultar-llm-bus` (`src/backend.rs` Weg zum Modell-Dienst, `src/service.rs` Bus-Seite,
`src/choice.rs` Modellwahl, `src/place.rs` Modellordner der Person).

### Vertrag (`ultar_bus::messages::llm`)

| Name | Art | Inhalt |
|---|---|---|
| `llm.state` | Thema, gehalten | `ready`, `model`, `class` (klein, mittel, groß) |
| `llm.complete` | Aufruf | `system`, `prompt`, `max_tokens` → `ok`, `text` |

### Im Abbild

Benutzer 835 ohne Kernrechte, `rootfs/etc/ultar/services/llmbus.toml` (läuft dauernd, `restart = "always"`),
Bus-Identität `system.llmbus` (darf `llm` anbieten und `llm.state` veröffentlichen). Der Modell-Dienst `ultar-llm`
und seine Dienstdatei `llm` (`rootfs/etc/ultar/services/llm.toml`: Benutzer 810, Recht `compute`, `manual = true`,
`switch = "system.llmbus"`) sind seit 03.12.2026 im Abbild-Bau (`tools/vm/make-vmware.sh`: `PROGRAMS`,
`SERVICES_UP`).

## Verhalten und Grenzen

- Alle 10 s fragt der Dienst `/health` und `/v1/models`. Bereit heißt: der Modell-Dienst antwortet
  und ein Modell ist da. Es zählt das geladene Modell, sonst das größte vorhandene.
- Klasse nach Dateigröße: bis 1,7 GB klein, bis 5,8 GB mittel, darüber groß.
- `llm.complete` geht als `/v1/chat/completions` weiter; Wartezeit `think_time(max_tokens)`: 110 s, bei vielen erbetenen Token 0,1 s je Token (die Werkstatt des Helfers bittet um 4096 Token → 410 s); Antwort höchstens 32 KiB (seit 13.12.2026, vorher 16 KiB).
- Läuft der Modell-Dienst nicht, heißt der Zustand „kein Modell“ und jeder Aufruf endet mit `ok = false`.
- Die Anfrage geht mit `"stream": false` an den Modell-Dienst (`src/backend.rs`): die Antwort kommt als Ganzes,
  `llm.complete` hat kein Teilstück.

### Der Modell-Dienst läuft, wenn die Person ihn eingeschaltet hat

- Schalter: `assistant.enabled` (Einstellungen › Assistent), Voreinstellung **aus** (Entscheidung des Inhabers,
  25.11.2026).
- `ultar-llm-bus` liest die Einstellung beim Start (`settings.get`) und folgt `settings.changed`; es sagt dem
  Dienst-Verwalter `init.switch { service: "llm", on }`.
- `init.switch` ist eng und erhöht kein Recht:
  - Die Dienstdatei nennt **die eine** System-Identität, die schalten darf (`switch = "system.llmbus"`).
    Der Dienst-Verwalter prüft den Aufrufer selbst dagegen, zusätzlich zur Bus-Regel. Für jeden anderen
    Aufrufer – auch den Verwalter – und für jeden anderen Dienst heißt die Antwort „unbekannt“.
  - Eine Dienstdatei mit `switch` wird nur angenommen, wenn der Dienst auf Anforderung startet
    (`manual = true`), als eigener Benutzer läuft und **kein** Kernrecht hat. Apps, Platzhalter und leere
    Namen sind als Schalter nicht erlaubt.
  - Der Aufruf startet oder beendet nur; er setzt den Absturz-Zähler nicht zurück (anders als `init.control`),
    und ein Dienst lässt sich höchstens alle 2 s schalten.
  - Jeder Schaltvorgang und jede Ablehnung steht mit Aufrufer im Protokoll des Dienst-Verwalters.
- Aus: der Modell-Dienst wird beendet, `llm.state` meldet „kein Modell”, der Helfer fällt auf ein verliehenes
  Modell oder die kleinste Hilfe zurück.

### Die Modellgröße der Person (`assistant.model`)

- Der Dienst liest `assistant.model` beim Start (`settings.get`) und folgt `settings.changed`.
- Gewählt wird das größte installierte Modell der gewählten Klasse (klein/mittel/groß, dieselben
  Größenklassen wie `llm.state`); es bekommt das `model`-Feld jeder Weitergabe und steht in `llm.state`.
- Ist keine Modell der Klasse installiert, bleibt die eigene Wahl des Modell-Dienstes (das geladene,
  sonst das größte installierte); der Zustand meldet weiterhin, was wirklich da ist.

### Der Modellordner der Person (`assistant.model_place`)

- Der Modell-Dienst hat keine Bus-Verbindung. `ultar-llm-bus` prüft den Pfad der Einstellung und schreibt ihn in
  eine kleine Datei im eigenen Ordner (`--place-file`, `/run/ultar/llmbus/model-place`); `ultar-llm` liest sie bei
  jeder Modellsuche und prüft den Pfad noch einmal (`system/services/ultar-llm/src/place.rs`).
- Erlaubt sind nur Ordner unter `/data/ultar/models`, `/data/ultar/agent`, `/run/ultar/media` und `/media`. Ein
  Pfad, der die Prüfung nicht besteht, wird nie geschrieben; die Datei wird stattdessen geleert.

## Prüfung

`system/services/ultar-llm-bus`: 10 Unit-Tests (`backend.rs` 5: Größen zu Klassen, HTTP-Antwort, fehlender
Modell-Dienst; `place.rs` 3; `choice.rs` 1; `service.rs` 1) und 5 Tests als echter Prozess am Testbus gegen einen
Ersatz der Buchse (`tests/process.rs`: Zustand und weitergereichter Aufruf, ohne Modell-Dienst, Schalter,
Modellgröße, Modellordner). Im Dienst-Verwalter: wer schalten darf und welche Dienstdatei `switch` haben darf.
Am 10.12.2026 mit `cargo test --locked -p ultar-llm-bus` alle 15 grün (Linux).

## Offen

- siehe OFFEN-PLAN 5.1b – Antwort Stück für Stück (Vertrag für Teilstücke am Bus).
- siehe OFFEN-PLAN 5.1c – `ultar-llm` und Dienstdatei am Gerät nachsehen.
- siehe OFFEN-PLAN 5.1a – Modell als Vorgabe.
- siehe OFFEN-PLAN 5.14 – Modellpakete der Ersteinrichtung (signiert, Netz oder USB-Stick).
