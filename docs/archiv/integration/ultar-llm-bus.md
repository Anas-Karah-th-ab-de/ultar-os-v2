# ultar-llm-bus – das Sprachmodell am Systembus

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (`llm.state` sagt, dass das Modell lädt, Zweig `offen/w4-ayo`, Linux) / 24.12.2026 (Laden zählt nicht als Denkzeit, OFFEN-PLAN 11.24 a, Zweig `offen/w3-helfer`, Linux) / 23.12.2026 (Abbruch beim Einlesen auch im Rechenkern `infer`, Zweig `offen/prod-hlf2` auf `main`-Schnitt 5b958fc7d) / 23.12.2026 (Gründe statt Schweigen, `llm.cancel`, Zweig `offen/prod-helfer` auf `main` e344c63c, Linux) / 21.12.2026 · geprüft gegen `main` 93c369e (Antwort Stück für Stück, Zweig `offen/fn5-helfer`, Linux 21.12.2026); davor 13.12.2026 `main` 66d11fd0 (Wartezeit je Token und 32 KiB: Zweig `claude/project-thread-3zg0mr` auf `main` 2c01804, Linux 13.12.2026) · Beleg: Linux (10.12.2026: 10 Unit-Tests und 5 Tests als echter Prozess am Testbus gegen einen Ersatz des Modell-Dienstes grün); gegen den echten Modell-Dienst und am Gerät nicht gelaufen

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
`src/until.rs` Wartezeit, `src/seen.rs` Zustand, `src/choice.rs` Modellwahl, `src/place.rs` Modellordner der Person).

### Vertrag (`ultar_bus::messages::llm`)

| Name | Art | Inhalt |
|---|---|---|
| `llm.state` | Thema, gehalten | `ready`, `model`, `class` (klein, mittel, groß), `loading` (das Modell wird gerade geladen; Version 2 seit 25.12.2026) |
| `llm.complete` | Aufruf | `system`, `prompt`, `max_tokens` → `ok`, `text`, `trouble` (Antwort Version 2 seit 23.12.2026: warum es keine gibt) |
| `llm.cancel` (seit 23.12.2026) | Aufruf | beendet alle Antworten, auf die der Aufrufer wartet (`Trouble::Stopped`) → `stopped` |
| `llm.complete_stream` (seit 21.12.2026) | Aufruf | wie `llm.complete`, dazu `stream` (Nummer des Aufrufers) → die ganze Antwort wie bei `llm.complete` |
| `llm.piece` (seit 21.12.2026) | Thema, nicht gehalten | `stream`, `seq` (ab 0), `text` (ganze Zeichen, höchstens 512 Bytes): die nächsten Worte, solange das Modell schreibt |

### Im Abbild

Benutzer 835 ohne Kernrechte, `rootfs/etc/ultar/services/llmbus.toml` (läuft dauernd, `restart = "always"`),
Bus-Identität `system.llmbus` (darf `llm` anbieten und `llm.state` veröffentlichen). Der Modell-Dienst `ultar-llm`
und seine Dienstdatei `llm` (`rootfs/etc/ultar/services/llm.toml`: Benutzer 810, Recht `compute`, `manual = true`,
`switch = "system.llmbus"`) sind seit 03.12.2026 im Abbild-Bau (`tools/vm/make-vmware.sh`: `PROGRAMS`,
`SERVICES_UP`).

## Verhalten und Grenzen

- Alle 10 s fragt der Dienst `/health` und `/v1/models`. Bereit heißt: der Modell-Dienst antwortet
  und ein Modell ist da. Es zählt das geladene Modell, sonst das größte vorhandene.
- **Lädt oder fehlt** (seit 25.12.2026, `src/seen.rs`): `loading` folgt `/health` `"engine": "loading"`. Antwortet der
  Modell-Dienst nicht rechtzeitig (3 s je Blick), obwohl er da ist, gilt weiter, was er zuletzt konnte, höchstens
  `LOAD_TIME`: Beim Laden eines großen Modells ist die Platte so beschäftigt, dass auch die Modellliste wartet; am G1
  (24.12.2026) fiel das Schild des Helfers dadurch für ein bis zwei Minuten auf „Nur feste Befehle“. Weg ist der Dienst nur,
  wenn seine Buchse niemand hat. Während des Ladens und eine Sekunde nach jeder Frage wird nachgesehen, nicht erst mit der
  nächsten 10-s-Runde. `agent.state` reicht `loading` weiter (Version 2), das Blatt des Helfers zeigt „Modell lädt …“.
- Klasse nach Dateigröße: bis 1,7 GB klein, bis 5,8 GB mittel, darüber groß.
- `llm.complete` geht als `/v1/chat/completions` weiter; Wartezeit `think_time(max_tokens)`: 110 s, bei vielen erbetenen Token 0,1 s je Token (die Werkstatt des Helfers bittet um 4096 Token → 410 s); Antwort höchstens 32 KiB (seit 13.12.2026, vorher 16 KiB).
- **Laden zählt nicht als Denkzeit** (seit 24.12.2026, OFFEN-PLAN 11.24 a; `src/until.rs`, `tests/loading.rs`): solange
  `/health` `"engine": "loading"` meldet, beginnt die Wartezeit nicht; sie läuft ab dem Ende des Ladens. Das Laden selbst hat
  seine eigene Grenze (`ultar_bus::messages::llm::LOAD_TIME`, 300 s). Wer auf eine Antwort wartet, nimmt
  `llm::answer_time(max_tokens)` aus dem Vertrag (Denken + Laden + Weg): Helfer, Verbund (`mesh_model::answer_time`,
  geliehenes Modell, auch der Helfer eines anderen Geräts) und Sprache rechnen damit; die Hüllen schlagen `LOAD_TIME`
  auf. Vorher verbrauchte ein großes Modell (über 100 s Laden) die 110 s, und die erste Frage blieb unbeantwortet.
- Nach dem Einschalten fragt der Dienst alle 0,1 s (höchstens 10 s), bis der Modell-Dienst antwortet; der Zustand
  „bereit“ kommt damit gleich und nicht erst mit der nächsten 10-s-Runde.
- Läuft der Modell-Dienst nicht, heißt der Zustand „kein Modell“ und jeder Aufruf endet mit `ok = false`.
- **Warum es keine Antwort gibt** (`Trouble`, OFFEN-PLAN 5.1e): `Missing` (keine Modelldatei), `Damaged` (beschädigt
  oder nicht rechenbar), `Memory`, `Resting` (Akku, Hitze), `TooLong` – so nennt es `ultar-llm` in `error.reason`
  (`service.rs` `Fault`); `Gone` (Dienst nicht da, oder die Verbindung endete mitten in der Antwort: abgestürzt), `Slow`
  (Zeit um), `Stopped` sieht dieser Dienst selbst. Nach jedem Fehler wird der Zustand sofort neu gelesen.
- **Abbruch bis in den Rechenkern:** auch `llm.complete` geht seit 23.12.2026 mit `"stream": true` an den Modell-Dienst.
  `llm.cancel` schließt dessen Verbindung (höchstens 0,2 s später); `ultar-llm` prüft bei jedem Stück und sonst alle
  0,5 s (SSE-Kommentarzeile), ob noch jemand zuhört, und hört auf zu rechnen – mit llama.cpp auch zwischen den Blöcken
  eines langen Prompts, im eigenen Rechenkern `infer` nach je 64 Token des Prompts (seit 23.12.2026, OFFEN-PLAN 7.35 c).
- `llm.complete_stream` (OFFEN-PLAN 5.1b) geht mit `"stream": true`: der Modell-Dienst schickt Server-Sent Events
  (`data: {…delta.content…}`, am Ende `data: [DONE]`, `ultar-llm` `src/http.rs`); `Backend::complete`
  liest Zeile für Zeile (`stream_line`), der Dienst sammelt die Worte zu Stücken (`Pieces`: höchstens 512 Bytes oder
  150 ms) und veröffentlicht sie als `llm.piece` mit der Nummer des Aufrufers, in Reihenfolge. Die Antwort auf den
  Aufruf ist der ganze Text; bricht der Strom ab (Fehlerzeile, kein `[DONE]`, Zeit um), ist sie `ok = false`, auch wenn
  schon Stücke kamen. Höchstens 32 KiB wie sonst.
- Bus-Regel: nur `system.llmbus` veröffentlicht `llm.piece`, nur `system.agentd` folgt dem Thema und ruft
  `llm.complete_stream` (Test `only_the_helper_reads_an_answer_while_the_model_writes_it`). Der Helfer selbst nutzt den
  Aufruf noch nicht: seine Antworten sind JSON-Schritte; die Worte auf der Karte fehlen (OFFEN-PLAN 5.1b).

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
Am 10.12.2026 mit `cargo test --locked -p ultar-llm-bus` alle 15 grün (Linux). Seit 21.12.2026 dazu
`stream_line` (Zeilen des Stroms), `Pieces` (Stücke aus ganzen Zeichen, in Reihenfolge) und als Prozess
`an_answer_arrives_piece_by_piece_and_whole` (Stücke ergeben zusammen die Antwort; Abbruch mitten im Strom → keine
Antwort). Gegen den echten `ultar-llm` nicht gelaufen.

Gründe und Abbruch (23.12.2026, Linux, server3, grün): `tests/process.rs`
`why_there_is_no_answer_is_told_and_the_next_one_comes` (acht Gründe, danach geht jede nächste Anfrage; Buchse weg →
sofort `Gone`) und `a_stopped_answer_comes_back_at_once_and_is_no_longer_computed`; `ultar-llm` `tests/faults.rs` (echter
Dienst mit Test-Engine: fehlt, beschädigt, Speicher, Abbruch gibt das Modell frei, Absturz mitten in der Antwort und
Neustart). Mit echtem Modell: siehe `ultar-agentd.md`, „Eingeschleuste Anweisungen“.

## Offen

- siehe OFFEN-PLAN 5.1b – Antwort Stück für Stück: der Helfer und seine Karte.
- siehe OFFEN-PLAN 5.1c – `ultar-llm` und Dienstdatei am Gerät nachsehen.
- siehe OFFEN-PLAN 5.1a – Modell als Vorgabe.
- siehe OFFEN-PLAN 5.14 – Modellpakete der Ersteinrichtung (signiert, Netz oder USB-Stick).
