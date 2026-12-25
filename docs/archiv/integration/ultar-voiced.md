# ultar-voiced – Sprachsteuerung „Hey KM“ für den Helfer

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Rückfrage mit PIN nach fremder Stimme, 5.6; Schalter und Wörter je Person, 1.6) / 24.12.2026 (Laden abwarten, Zwischensatz), Zweig `offen/w4-ayo`, Linux / 21.12.2026 · geprüft gegen `main` 93c369e (Sperre über `lock.state`, Modelle ohne Neustart, Zweig `offen/fn5-helfer`, Linux 21.12.2026); davor 13.12.2026 `main` ca194da0 (Whisper auf der NPU: Zweig `offen/4.5c-npu-modelle`) · Beleg: Linux (Prozess-Tests mit Fake-Karte und synthetischer Sprache; Whisper auf der NPU server1 .17); am Gerät läuft der Dienst (Leerlauf-Last gemessen 05.12.2026), Sprachsteuerung selbst unbelegt

## Zweck

Der Dienst `ultar-voiced` (Nutzer 842) lässt die Person den
Helfer (`ultar-agentd`) mit der Stimme bedienen: Weckwort sagen, Anfrage sprechen, die Antwort
wird vorgelesen. Arabisch zuerst, dann Englisch und Deutsch. Alles läuft auf dem Gerät.

## Aufbau

Crate `system/services/ultar-voiced`: `pipeline.rs` (Zustandsmaschine), `service.rs` und `service_calls.rs`
(Bus-Seite), `vad.rs`, `mfcc.rs`, `features.rs`, `detect.rs` (Weckwort), `speech.rs`, `whisper.rs`, `http.rs`,
`npu_whisper.rs`, `npu_tokens.rs`, `logmel.rs` (Whisper auf der NPU), `espeak.rs`, `engine.rs`, `models.rs`, `state.rs`.
Dienstdatei `rootfs/etc/ultar/services/voiced.toml`: Nutzer 842, Kernrecht `compute` (nur der Knoten der NPU), läuft dauernd (`restart = "always"`), Speichergrenze 3 GB.
**NPU-Bau:** der Dienst im Abbild ist statisch und kann den Level-Zero-Lader nicht nachladen (`ultar-hal-npu`
lehnt im statischen Bau ab, statt abzustürzen). `scripts/build-npu-dienste.sh` baut ihn ein zweites Mal gegen das
Paket `grafik-laufzeit` (dessen Lader und C-Bibliothek, `libgcc_s` daneben); `tools/vm/make-vmware.sh` legt das mit
`NPU_DIR=<ordner>` nach `/usr/lib/ultar/npu`. Sind dieser Bau und die Pakete `grafik-laufzeit` und `npu-laufzeit` da,
übergibt der statische Dienst beim Start an ihn (`ultar_hal_npu::handover`, gleiche Argumente; `ULTAR_NPU_BAU=0`
schaltet ab), sonst schreibt er wie bisher mit `whisper-server` ab.

### Ablauf einer Anfrage

```
audio.mic ─► Vad (10-ms-Schritte, anpassbare Rauschgrenze) ─► Segmenter (Pause 300 ms)
          ─► Weckwort (DTW über MFCC)  ─► Signalton (audio.play)
          ─► Aufnahme (Ende nach 1,2 s Stille, Start-Timeout 6 s, höchstens 15 s)
          ─► Sprecherprüfung (Stimmabdruck)  ─► Whisper (NPU, sonst whisper-server, 127.0.0.1)
          ─► agent.ask_voice  ─► eSpeak NG ─► audio.play
```

Die Zeit wird in Abtastwerten gezählt; die Zustandsmaschine (`pipeline.rs`) entscheidet nur,
der Dienst (`service.rs`) führt aus.

Der Helfer hat 120 s zum Antworten und dazu die Zeit, die sein Modell zum Laden braucht (`LOAD_TIME`, seit
24.12.2026, OFFEN-PLAN 11.24 a; vorher sagte die Sprache nach 120 s „antwortet nicht“, während das Modell noch lud).
Nach 10 s ohne Antwort sagt der Dienst einmal „Einen Moment, ich denke noch nach.“ (ar/de/en). Test `tests/patience.rs`.

### Bus-Vertrag (`ultar-bus/src/messages/voice.rs`)

| Name | Art | Zweck |
|---|---|---|
| `voice.state` | Thema, gehalten | Schalter, Phase, Training (je 3 Aufnahmen), Sprache, Modell(e), Fehler |
| `voice.set_enabled`, `voice.set_language`, `voice.set_model` | Aufruf | Einstellungen (Einstellungs-App) |
| `voice.enroll`, `voice.forget`, `voice.test` | Aufruf | Training, Vergessen, Test des Weckworts |
| `voice.set_locked` | Aufruf | Zustand der Sperre von Hand (Tests); im System folgt der Dienst `lock.state` |
| `sysdialog.owner` | Aufruf an den Systemdialog | „Warst du das?“ nach einer fremden Stimme (`AskOwner{doubt: Voice}`); Antwort ja oder nein, ohne Freigabe |
| `audio.capture` | Aufruf an audiod | Mikrofonstrom an/aus |
| `audio.mic` | Thema (nicht gehalten) | PCM16-Blöcke, 16 kHz mono |
| `audio.play` | Aufruf an audiod | Ton abspielen; Antwort, wenn fertig |
| `agent.ask_voice` | Aufruf an agentd | gesprochene Anfrage (`text`, `locked`) |

Das Training sendet **nie** Ton über den Bus: der Dienst nimmt die Aufnahmen selbst vom
Mikrofonstrom, die Einstellungen zählen nur mit.

Dazu gehören in `rootfs/etc/ultar/bus-policy.toml` die Regel `system.voiced`, `voice.*` für `app.settings` und
`audio.mic` für `system.audiod`; in `rootfs/etc/ultar/ids.toml` der Nutzer `voiced = 842`.

### Entscheidungen und Lizenzen

| Aufgabe | Wahl | Lizenz | Wie eingebunden |
|---|---|---|---|
| Spracherkennung auf der NPU | Whisper als drei vorab übersetzte Netze (`tools/npu/whisper.py`), Level Zero über `ultar-hal-npu`, Paket `npu-laufzeit` | MIT (Lader, Treiber) | im Dienst; Netze beim ersten Bedarf geladen, nach 120 s Leerlauf freigegeben; vor `whisper-server` (`engine::Fallback`) |
| Spracherkennung | whisper.cpp 1.9.6 (`whisper-server`, CPU, SSE4.2 und seit 24.12.2026 ein zweiter Bau für AVX2) | MIT | eigener Prozess, nur bei Bedarf gestartet, nach 120 s Leerlauf beendet; Rückfall ohne NPU oder ohne Netze |
| Modelle | `ggml-tiny.bin`, `ggml-base.bin`, `ggml-small.bin`, `ggml-medium.bin` (Whisper-Gewichte von OpenAI); für die NPU `npu/whisper-<name>-{enc,kv,dec}.blob` mit `whisper-<name>.json` und `-vocab.json` | MIT | Dateien in `/data/ultar/models/voice` und `…/voice/npu` (Dienstdatei `--models`, `--npu-models`, seit 13.12.2026; Rolle `stt-npu` im Modellpaket), kommen mit einem signierten Modellpaket (Netz oder USB-Stick, `architecture/adr-modellpakete.md`), nicht im Paket |
| Sprachausgabe | eSpeak NG 1.52.0 | GPL-3.0-or-later | eigener Prozess (CLI), Text über stdin, WAV über stdout; nicht gelinkt |
| Weckwort / Geheimwort | eigene Vorlagen-Erkennung (MFCC + DTW), in Rust | eigen | im Dienst |
| Stimmabdruck | eigener Mittelwert/Streuung der MFCC, in Rust | eigen | im Dienst |

Gründe:

- **whisper.cpp** läuft ohne Python und ohne GPU, hat ein kleines HTTP-Programm (`/inference`)
  und versteht Arabisch. Der Dienst spricht es mit einem minimalen eigenen HTTP/1.1-Client
  (`http.rs`), keine neue Rust-Abhängigkeit.
- **eSpeak NG** ist klein, ohne Modelldateien (Daten im Paket), mit arabischer Stimme
  (`espeak-ng --voices=ar`). Er klingt synthetisch; für Antworten des Helfers genügt das. Die
  GPL gilt für den Prozess und das Paket, nicht für Ultar-Code: es wird nicht gelinkt, die
  Schnittstelle ist die Befehlszeile. Wer eine andere Lizenz braucht, tauscht das Paket
  (`Speaker`-Trait in `engine.rs`).
- **Weckwort ohne Fremdbibliothek.** Es gibt keine zugelassene Weckwort-Bibliothek im
  Arbeitsbereich; neue Crates sind nur im Notfall erlaubt. Daher vergleicht der Dienst die
  Aussprache der Person mit ihren eigenen Aufnahmen (Dynamic Time Warping über mittelwertfreie
  MFCC c1..c12). Der Schwellwert entsteht aus dem Abstand der drei Trainingsaufnahmen
  (Faktor 1,35, Untergrenze 1,0).

### Pakete (`tools/ultar-paketbau/pakete/`)

- `whisper/paket.toml`: ninja 1.13.2, cmake 4.5.1 als Werkzeug-Teile, dann `whisper-cpp` 1.9.6
  (nur CPU, Ziele `whisper-server` und `whisper-cli`). Prüfungen: `whisper-server --help`
  enthält `--inference-path`, `whisper-cli --help` enthält `--language`. Seit 24.12.2026 (OFFEN-PLAN 3.17)
  zweimal gebaut: `bin/` (SSE4.2, jeder PC) und `bin/avx2/` (AVX2, FMA, F16C, BMI2); der Dienst startet den
  zweiten, wenn das Paket ihn hat und Prozessor **und** Kern ihn tragen (`whisper::fastest`, Einheitstest).
- `espeak-ng/paket.toml`: eSpeak NG 1.52.0 (ohne MBROLA, Sonic, PCAudio, SpeechPlayer, Async).
  Prüfungen: `--voices=ar` nennt „Arabic“, `-v ar --stdout hello` liefert „RIFF“.

- `npu-laufzeit/paket.toml`: Level-Zero-Lader 1.34.0 und Intels NPU-Treiber 1.39.1 (ohne Compiler) für Whisper auf
  der NPU (Fachdokument `intel-npu.md`). Prüfung: `ze-probe` findet die NPU des Bau-Rechners (server1 .17, 13.12.2026: `NPU-LAUFZEIT: ALLES OK`).

Die Pakete werden am Zielpräfix (`/pkg/whisper`, `/pkg/espeak-ng`, `/pkg/npu-laufzeit`) gebaut und sind mit
`sha256` der Quellen fixiert.

### Einstellungen

Einstellungen > Assistent > „Sprachsteuerung“: Schalter (aus), Sprache (ar/en/de), Modell
(nur installierte), Training von Weckwort, Geheimwort (gesperrter Bildschirm) und Stimme
(je 3 Aufnahmen, einzeln vergessbar), Test-Knopf, Datenschutz-Hinweis, Hinweis „Eine andere Stimme
wurde abgelehnt · Im Systemdialog mit deiner PIN bestätigen“, solange die Frage offen ist. Texte in ar/en/de
(`app.settings.voice.*`), Klick-Tests in `apps/ultar-settings/tests/voice.rs`.

## Verhalten und Grenzen

### Grundsätze

- **Aus, bis die Person es einschaltet.** Ohne Einschalten (`voice.set_enabled`) fragt der
  Dienst den Mikrofonstrom nicht einmal an (`audio.capture` wird nicht gerufen) und verwirft
  jeden Block von `audio.mic` ungelesen. Das zeigt der Test
  `it_is_off_and_deaf_until_the_person_switches_it_on_and_trains_the_word`.
- **Vor dem Weckwort wird nichts aufgenommen.** Der Ton läuft nur durch einen kurzen
  Äußerungspuffer (höchstens 3 s) und wird beim nächsten Sprechpause verworfen. Erst nach dem
  Weckwort entsteht eine Aufnahme der Anfrage (höchstens 15 s); sie wird nach der Weitergabe
  verworfen. Es gibt keinen Pfad, der Ton auf die Platte schreibt.
- **Nur das Training bleibt.** Gespeichert werden die Merkmalsfolgen der trainierten Wörter
  (Weckwort, Geheimwort) und der Stimmabdruck (24 Zahlen) in `/data/ultar/voice` (Modus 0600,
  CRC, atomar). Keine Aufnahmen, keine Texte.
- **Nichts verlässt das Gerät.** Spracherkennung und Sprachausgabe sind lokale Prozesse.
  Der Erkennungsserver bindet nur an `127.0.0.1`. Seine Ausgabe wird nicht protokolliert (sie
  enthielte das Gesagte).

### Je Person (seit 25.12.2026, OFFEN-PLAN 1.6)

Schalter, Sprache, Modellwahl und alles Gelernte (Weckwort, Geheimwort, Stimmabdruck) gehören der Person, die sie
eingerichtet hat: `/data/ultar/voice/people/<konto>/settings|enrollment` (`Store::turn_to`, `ultar_svckit::person`).
Der Dienst folgt `session.state`: kommt eine andere Person nach vorn, gelten ihre Werte, und nichts der vorigen – kein
Wort, keine angefangene Aufnahme, keine Bestätigung; für sie ist die Sprachsteuerung aus, bis sie sie selbst
einschaltet. Ist niemand vorn, ist sie aus. Die erste Person vorn übernimmt, was bis dahin für das Gerät galt (auch
die Wahl „Hey KM“ beim Installieren). Bei bloßer Sperre bleibt es die Person der Sitzung (ihr Geheimwort weckt).
Wird ein Konto entfernt (`account.removed`), gehen Schalter, Wörter und Stimmabdruck mit ihm.
Test `each_person_has_their_own_words_and_switch`.

### Gesperrter Bildschirm

Die Sperre meldet ihren Zustand (siehe unten). Solange gesperrt ist, weckt **nur das Geheimwort**; das
Weckwort „Hey KM“ ist taub. Die Anfrage geht als `agent.ask_voice { locked: true }` an den
Helfer; dieser öffnet dann nur harmlose Lese-Werkzeuge (`Limits.locked`, siehe
`ultar-agentd/src/tools.rs`, ohne `see_screen`, `notifications`, `settings_list`,
`setting_get`, `what_did_you_do`, `devices`, `storage`). Nichts wird verändert.
Die Sperre meldet ihren Zustand über das gehaltene Thema `lock.state` (`LockStatus`, veröffentlicht nur von
`system.lock`: Desktop `platform/ultar-desktop/src/app/lock_follow.rs`, Handy `platform/ultar-mobile/src/program/lock_bus.rs`);
der Dienst folgt ihm (`src/service.rs`, `event`; Bus-Regel `system.voiced` abonniert `lock.state`). Der Aufruf
`voice.set_locked` bleibt für Tests; im System ruft ihn niemand, und das ist so gewollt (gelesen 21.12.2026, Test
`only_the_lock_screen_says_whether_the_session_is_locked` in `ultar-busd`).

### Fremde Stimme

Passt die Anfrage nicht zum Stimmabdruck, wird nichts weitergegeben. Der Dienst sagt in der
Sprache der Person „Du bist nicht der Standardnutzer.“ (ar/en/de). Bei offenem Bildschirm fragt dann der
**Systemdialog** „Warst du das?“ (`sysdialog.owner`, seit 25.12.2026, OFFEN-PLAN 5.6; Datei `src/service_owner.rs`):

- Gefragt ist die Person vorn (`session.state`) nach **ihrer PIN**, ohne PIN nach ihrem Kennwort – nicht der
  Verwalter. Das Geheimnis geht vom Dialog an `auth.verify`, nie an den Sprachdienst; der erfährt nur ja oder nein.
- Mit der richtigen PIN sagt der Dienst „Danke. Ruf mich noch einmal und sag deine Anfrage.“; die **nächste** Anfrage
  gilt einmal ohne Stimmprüfung, höchstens zwei Minuten lang und nicht über eine Sperre hinweg. Die abgelehnte Anfrage
  selbst wird nie nachgeholt: niemand sieht im Dialog, was die fremde Stimme wollte.
- Es steht immer nur eine Frage da; nach „Abbrechen“ oder ohne Antwort (55 s) kommt eine Minute lang keine neue.
- Auf gesperrtem Bildschirm wird nur abgelehnt und nicht gefragt: dort verlangt die Sperre selbst die PIN.
- Fragen darf nur `system.voiced` (Bus-Regel und der Dialog selbst, `may_ask_owner`). Den früheren Aufruf
  `voice.owner_confirmed` gibt es nicht mehr: ihn rief niemand, und wer `voice.*` rufen durfte, hätte damit die
  Stimmprüfung ohne PIN umgangen. Kommt ein Dienst für Fingerabdruck oder Gesicht, antwortet er in demselben Dialog.

Belegt (Linux): `ultar-voiced` `another_voice_is_refused_aloud_until_the_person_typed_their_pin`,
`a_refused_voice_puts_no_question_over_a_locked_screen`, `parts.rs`; `ultar-dialog-core`
`is_it_you_asks_the_person_in_front_for_their_own_pin`; `ultar-desktop` `tests/consent.rs`, `ultar-mobile`
`tests/dialog_clicks.rs`; `ultar-busd` `only_voice_control_doubts_who_is_there_and_only_the_dialog_answers`.

### Leerlauf

Ein Modell, das der Modellpaket-Dienst während des Laufs installiert oder entfernt, gilt ohne Neustart (Test
`choices_are_checked_and_a_missing_model_is_said`, Linux 21.12.2026). Die Hauptschleife läuft im 1-s-Takt (`TICK` in
`src/service.rs`) und prüft dabei die Modelldateien – auch wenn die
Sprachsteuerung aus ist. Am Gerät (05.12.2026) verbraucht `ultar-voiced` im Leerlauf rund 3 % eines Kerns.

### Messung der Spracherkennung (Whisper small und base, Arabisch zuerst)

Dauertest `tests/real_speech.rs`: eSpeak NG spricht neun typische Anfragen (fünf Arabisch, zwei
Englisch, zwei Deutsch; Arabisch zusätzlich mit Vokalzeichen), `whisper-server` schreibt sie ab,
der Test gibt Wortgenauigkeit (1 minus Wortabstand durch Wortzahl, nach Normalisierung) und Zeit je
Aufnahme aus. Er tut nichts, solange `ULTAR_WHISPER` nicht auf das `whisper-server`-Programm zeigt
(dazu `ULTAR_WHISPER_MODELS`, `ULTAR_ESPEAK`, optional `ULTAR_WHISPER_MODEL_NAMES`, Standard
`small,base`); der Aufruf steht im Kopf der Datei. Gemessen auf dem Testserver .18 (16 Kerne, mit
`nice -n 10`, 4 Threads, Modelle `ggml-small.bin` und `ggml-base.bin`, mehrsprachig):

| Modell | Arabisch | Arabisch mit Vokalzeichen | Englisch | Deutsch | Zeit je Aufnahme |
|--------|----------|---------------------------|----------|---------|------------------|
| small  | 0 %      | 0 %                       | 75 %     | 38 %    | 16,5 s           |
| base   | 0 %      | 0 %                       | 38 %     | 12 %    | 4,1 s            |

Einzelwerte (Anfrage, gehört), small: „افتح الإعدادات“ gehört als „وقتها“; „كم الساعة“ als
„كيلومي تسأل“; „أطفئ الواي فاي“ als „فالويفة“; Englisch „Turn the wifi off“ als „Turn the Wi-Fi
on.“ (75 %). Alle 14 Zeilen stehen in der Ausgabe des Tests (`--nocapture`).

Folgerungen:

- Mit der eSpeak-Stimme versteht auch `small` kein einziges arabisches Wort vollständig (0 %).
  Die gehörten Wörter klingen oft ähnlich („كمي أسارة“ für „كم الساعة“): das Modell hört etwas
  Ähnliches, aber die Stimme ist zu künstlich. Dass die Vokalzeichen nichts ändern, spricht
  dafür, dass die Grenze die eSpeak-Stimme ist, nicht allein das Modell. **Das sagt deshalb nicht,
  wie gut Whisper echte arabische Menschenstimmen erkennt; das ist weiterhin ungemessen** und
  braucht aufgenommene Sprecher (Hochdeutsch/Hocharabisch und Dialekt, Mikrofon, Raum).
- Sicher ist nur der Rang: `tiny` und `base` sind für Arabisch ungeeignet (schon Englisch fällt bei
  `base` auf 38 %); `small` ist die untere Grenze. Empfehlung: Standard `small` (so ist es: ohne
  Wahl nimmt der Dienst `small`, dann `base`, dann `tiny`), für Arabisch nicht darunter, und wo der
  Speicher reicht `medium` (1,5 GB; nicht gemessen) – Settings zeigt dazu den Hinweis „Für Arabisch
  Small oder größer“.
- Die Zeit ist ein ernstes Problem: etwa 16,5 s je kurzer Anfrage mit `small` auf 4 Threads eines
  PC-Servers (Whisper rechnet immer ein 30-s-Fenster), `base` etwa 4 s. Auf einem Telefon wäre es
  langsamer. Ein Sprachbefehl mit `small` ist so für den Alltag zu träge. Unprobierte Wege, in der
  Reihenfolge der Erwartung: mehr Threads, quantisierte Modelle (zum Beispiel `small` mit
  5-Bit-Gewichten, etwa ein Drittel der Größe), iGPU/NPU (Paket `IGPU-NPU`). Bis das gemessen ist,
  ist die Arabisch-Erkennung des Pakets nicht alltagstauglich nachgewiesen.

### Grenzen

1. **Keine echten Menschenstimmen.** Alle Aufnahmen sind Synthese oder Töne. Wie gut das
   Weckwort bei echten Stimmen, Räumen, Mikrofonen und Lärm funktioniert, ist ungemessen und
   braucht ein Mikrofon mit Personen. Erwartung: brauchbar für eine Person in ruhiger
   Umgebung, anfällig für Falsch-Alarm und Verpasst in Lärm.
2. **Der Stimmabdruck ist ein schwacher Test, kein Schloss.** Er trennt deutlich verschiedene
   Stimmen, nicht ähnliche: in den Aufnahmen wird eine zweite männliche eSpeak-Stimme
   angenommen (26,4 bei Schwelle 40,0). Er ersetzt weder Passwort noch Fingerabdruck; wird die
   eigene Stimme abgelehnt, hilft die PIN im Systemdialog (Abschnitt „Fremde Stimme“). Das Geheimwort ist ebenfalls kein
   Geheimnis gegen Mithörer: wer es mithört und ähnlich spricht, weckt den Helfer; die Sperre
   lässt dann nur harmloses Lesen zu.
3. **Mikrofonstrom: nur mit Fake-Karte bewiesen.** `audio.capture`, `audio.mic` und
   `audio.play` bedient der echte `ultar-audiod` (`docs/integration/ultar-audiod.md`);
   der Prozess-Test läuft gegen ihn mit einer Fake-Karte. Mit einem echten Mikrofon ist es
   nicht gelaufen (Kernel: keine Aufnahme-Abtastrate getrennt von der Wiedergabe, siehe dort).
   Die Anfrage `audio.capture` ist eine Leihe von 60 s; voiced erneuert sie alle 20 s.
4. **Modelle.** Die Whisper-Modelle sind nicht im Paket; sie kommen mit einem signierten
   Modellpaket der Ersteinrichtung (`ultar-modelpack`, `architecture/adr-modellpakete.md`) nach
   `/data/ultar/models/voice` (nur der Installationsdienst schreibt dort; ohne `--models` gilt
   weiter `/data/ultar/voice/models`). Das Modell
   `small` (466 MB, etwa 1 GB RAM) ist der Standard und für Arabisch die Untergrenze; `tiny`
   und `base` taugen dafür nicht. Auf dem Prozessor dauert eine Anfrage etwa 16 s; auf der NPU (server1 .17,
   Core Ultra 9 285H) 0,7–0,8 s mit `small` (Netze 584 MB). Die NPU rechnet in fp16: für dieselben Abtastwerte
   dieselben Wörter wie openvino-genai auf dem Prozessor; gegen whisper.cpp nicht verglichen.
5. **Auslieferung.** `tools/vm/make-vmware.sh` baut `ultar-voiced` mit und legt
   Programm und `voiced.toml` ins Abbild (der Dienst startet, ist aber aus, bis die Person ihn
   in den Einstellungen einschaltet). Die Pakete `whisper` und `espeak-ng` und die Modelle
   kommen nicht ins Abbild; ohne sie meldet der Dienst „keine Spracherkennung“ bzw.
   „keine Sprachausgabe“.

## Prüfung

- Whisper auf der NPU unter dem **Ultar-Kern** am Beelink (14.12.2026, Fernprüfkern, `npu_transcribe` als
  Zusatzprogramm des Selbsttests): „Schalte das WLAN aus!“ / „Turn the Wi-Fi off.“, `small` 0,48–0,50 s je Anfrage
  (erste mit Laden 3,9 s). Der Dienst im Abbild ist statisch gebaut und kann den Treiber nicht laden; er braucht
  einen Bau gegen `grafik-laufzeit` wie `ultar-llm` (offen, OFFEN-PLAN 4.5c).
- Übergabe an den NPU-Bau (server1 .17, 14.12.2026): statischer `ultar-voiced` (`crt-static`), NPU-Bau aus
  `scripts/build-npu-dienste.sh` unter `/usr/lib/ultar/npu`, beide Pakete in `/pkg`: `strace -e execve` zeigt den
  Wechsel auf `/usr/lib/ultar/npu/ultar-voiced` mit denselben Argumenten; mit `ULTAR_NPU_BAU=0` kein Wechsel. Der
  NPU-Bau braucht nur `libc`, `libm` (Paket) und `libgcc_s` (daneben). Einheit: `handover`-Test in `ultar-hal-npu`.
- Whisper auf der NPU am Beelink (server3 .68, Ubuntu, 13.12.2026): `cargo run --release -p ultar-voiced --example
  npu_transcribe -- <netze> <aufnahme.wav> <sprache> [modell]` mit dem Paket `npu-laufzeit` in `/pkg`: `small`
  0,32–0,36 s je Anfrage (erste mit Laden 1,0–1,2 s), `base` 0,12 s; „Turn the Wi-Fi off.“, „What time is it?“,
  „Schalte das WLAN aus!“. Modellpaket: `tools/npu/whisper-modelpack.sh` schneidet die Netze (Stufe `extra`, Rolle
  `stt-npu`); signiert, geprüft und installiert liest der Dienst sie aus `voice/npu/`.
- Whisper auf der NPU (server1 .17, 13.12.2026): `ULTAR_WHISPER_NPU=<ordner mit den Netzen> cargo test -p ultar-voiced
  --test real_speech -- --nocapture` schreibt die eSpeak-Anfragen auf der NPU ab: `small` Englisch 75 %, Deutsch 38 %,
  Arabisch 10 % (Vokalzeichen 0 %), 0,7–0,8 s je Anfrage; `base` 0,2–0,3 s. Für dieselben Abtastwerte gibt der Rust-Weg
  denselben Text wie openvino-genai auf dem Prozessor und dieselbe Rechnung in Python; Log-Mel gegen numpy ≤ 1e-5.
  Einheit: Log-Mel (Filterbank, Ton, Stille), Byte-Token, Schleifenschutz, Rückfall NPU → Server, Modellkatalog mit
  NPU-Netzen.

Alle Tests laufen ohne Mikrofon; am 05.12.2026 nicht neu ausgeführt.

- Einheit (`cargo test -p ultar-voiced --lib`, 42 Tests): VAD, Segmentierung, MFCC, DTW, Vorlagen,
  Zustandsmaschine (Weckwort, Anfrage, Sperre, Fremdstimme, Training, Test), HTTP-Client,
  Whisper-Antwort, eSpeak-Aufruf, Texte in drei Sprachen, Speicherdatei (0600, defekte Datei
  → Standard).
- Prozess (`tests/process.rs`): das echte `ultar-voiced` am Bus mit dem **echten `ultar-audiod`**
  auf einer Fake-Karte (zwei Dateien: Aufnahme rein, Wiedergabe raus) und einem Stand-in für
  agent, einem Stand-in-Whisper-Server (HTTP) und einem Stand-in-eSpeak: aus bis zum
  Einschalten; Training; Anfrage bis zur Antwort; anderes Wort weckt nichts; gesperrt nur
  Geheimwort und `locked: true`; Fremdstimme abgelehnt und gesprochen, dann
  `owner_confirmed`; Ausschalten stoppt den Strom.
- Echte eSpeak-Sprache (`tests/fixtures.rs`, Aufnahmen mit dem gebauten Paket erzeugt,
  16 kHz): dasselbe Wort wird erkannt (Abstand 4,4 und 4,6 bei Schwelle 7,0), andere Wörter,
  auch das ähnliche „Hey Kim“ (14,1), und andere Stimmen (17,3 und 22,2) nicht. Stimmabdruck:
  die eigene Stimme (19,8 bei Schwelle 40,0) wird angenommen, weibliche und kindliche Stimme
  (41,9 und 47,4) werden abgelehnt.
- Sperre: `a_locked_screen_leaves_only_harmless_looking_open` (Einheit, agentd),
  `a_spoken_request_acts_but_on_a_locked_screen_nothing_is_changed` (Prozess, agentd).
- Die echten Programme, einmal von Hand auf dem Testserver mit dem Code des Dienstes
  gefahren (kein Dauertest, weil er die Pakete unter `/pkg` und ein Modell braucht): der
  gebaute `whisper-server` mit dem Modell `tiny` schrieb die eSpeak-Aufnahme „Turn the wifi
  off“ als „Turn the Wi-Fi off.“ ab (etwa 2,6 s auf einem ausgelasteten Server, zweimal
  gleich); eSpeak NG sprach Arabisch, Englisch und Deutsch und lieferte WAV in einen Pipe mit
  unbekannter Länge (größte Längenangabe im Kopf); der Dienst liest das (Test
  `a_streamed_wav_of_unknown_length_runs_to_the_end`, der Stand-in-eSpeak der Prozesstests
  schreibt dasselbe Format). Arabische Erkennung ist damit nicht gemessen.
- Klick-Tests der Einstellungen: `apps/ultar-settings/tests/voice.rs`.

## Offen

- siehe OFFEN-PLAN 3.12 und Hinweis unter Abschnitt 5 – Leerlauf-Last von `ultar-voiced` am Gerät (ext4 ohne
  Zwischenspeicher macht jede Dateiprüfung teuer).
- siehe OFFEN-PLAN 3.6 – Dauerläufer auf Start bei Bedarf umstellen.
- siehe OFFEN-PLAN 5.6 – Sprachsteuerung.
- siehe OFFEN-PLAN 5.14 – Modellpakete der Ersteinrichtung (whisper-Modelle).
- siehe OFFEN-PLAN 4.5c – Whisper auf der NPU am Gerät: der ganze Dienst mit Übergabe im Labor (bisher das
  Beispiel `npu_transcribe` unter dem Ultar-Kern), Auslieferung von `npu-laufzeit` und des Modellpakets.
