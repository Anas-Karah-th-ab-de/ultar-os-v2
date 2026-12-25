# ultar-audiod: der Tonserver (Mischer, Mikrofon, Anruf-Vorrang, Echo-Unterdrückung)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Lage der Karte statt Uhr, Sprechpausen der Echo-Unterdrückung, 8.4: Zweig `offen/w4-treiber`, Linux) · 21.12.2026 (Kamera-Mikrofon mit Systemfrage, Servo-Host entfernt; Zweig `offen/ent1-entscheidungen`) · 21.12.2026 (Klingeln, 8.4: Zweig `offen/fn6-verbund-netz`, Linux) · 21.12.2026 (gespeicherte Mikrofonwahl, Zweig `offen/fn4-treiber`, Linux) / 05.12.2026 · geprüft gegen `main` 93c369e bzw. 4eee87dd (Regel `audio.ring`: `main` 93c369e) · Beleg: Linux (Tests mit Fake-Karte und `snd-aloop`); QEMU (USB-Tonkarten, CI auf .8); Ton-Ausgabe am Gerät unbelegt

## Zweck

`ultar-audiod` ist neben Lautstärke, Stumm und Ausgang der **einzige Halter** des Kernel-Knotens
`/dev/ultar/pcm` (48 kHz, 16 bit, Stereo, Recht `sound`). Alle anderen Programme spielen und
nehmen über **einen eigenen Strom-Socket** auf; der Server mischt, senkt, verteilt das Mikrofon
und entfernt auf Wunsch das Echo. Kein anderer Dienst und keine App hält das Recht `sound`
(`system/core/ultar-init/tests/shipped_services.rs::only_the_sound_server_keeps_the_sound_right`).

## Aufbau

* **Ein Engine-Thread** (`src/engine.rs`) hält die Karte, nimmt Verbindungen an, mischt, liest das
  Mikrofon und schreibt an die Clients. Der Bus-Dienst (`src/service.rs`, `src/sound.rs`) ruft
  ihn über einen Kanal; Ereignisse (Mikrofon-Blöcke, Zustand, fertige Klänge) kommen über
  `Poster` zurück.
* **Karte** (`src/device.rs`): `NodeDevice` (der Kernel-Knoten, `O_NONBLOCK`), `FileDevice` (zwei
  Dateien, Entwicklung und Tests: `--play-file`, `--capture-file`). Fehlt die Karte, werden
  Ströme mit `NoDevice` abgelehnt (der Client läuft still); sie wird alle 2 s neu gesucht.
* **Taktung**: Schritte von 5 ms (beschäftigt) oder 20 ms (leer). Der Knoten des Ultar-Kerns sagt seit dem 25.12.2026,
  wo sein Ton ist (`ioctl` `PCM_POSITION`, vier Zähler in Frames: Platz des nächsten geschriebenen, gespielt,
  aufgenommen, gelesen; `Device::position`): die Warteschlange der Karte wird nach diesem Füllstand auf 60 ms
  (`QUEUE_SEEN`) gehalten – so lang war sie vorher wirklich, denn der Treiber stellt dem ersten Ton 50 ms Stille voran.
  Eine Karte, die nichts sagt (Dateien, ALSA), wird wie bisher nach der Uhr auf 10 ms gehalten.
* **Ausgang und Mikrofon** (`src/nodecards.rs`, `src/inputs.rs`): die Tonknoten des Ultar-Kerns – die eingebaute
  Karte, `pcm-usb<N>` (spielt und nimmt auf) und `mic-usb<N>` (nimmt nur auf). Ohne Wahl nimmt der Dienst ein
  reines Mikrofon-Gerät, wenn eines steckt, sonst die Karte, die spielt.
* **Eine Karte läuft nur, solange sie gebraucht wird** (25.12.2026). Vorher hielt der Dienst jede Karte vom Start an
  offen, und der Kern startete dabei immer beide Richtungen: am G1 nahm das USB-Mikrofon ununterbrochen auf (rund 1000
  Unterbrechungen je Sekunde), obwohl niemand hörte. Jetzt:
  * **Mikrofon** (auch das eingebaute und das eines Headsets): `Device::listen` öffnet es, sobald jemand hört – ein
    Aufnahme-Strom, eine Leihe über den Bus, die Pegelanzeige der Einstellungen, ein Gespräch –, und schließt es
    1 s nach dem Letzten (`LINGER`, damit eine kurze Pause der Sprachsteuerung keinen Neustart kostet), beim Ausschalten des
    Hauptschalters sofort. Ein Gespräch über ein Headset öffnet dessen Mikrofon und kein anderes.
  * **Ausgabe**: nach 10 s ohne Ton (`REST`; ein offener, stiller Strom zählt nicht als Ton) hält `Device::rest` die Karte an und
    schließt den Knoten. Der nächste Ton startet sie wie beim ersten Mal, hinter dem Vorlauf des Treibers: der Anfang fehlt nicht.
    Eine ruhende Karte, die gezogen wird, merkt der Dienst beim Blick alle 2 s; offene Ströme spielen in der nächsten weiter.
  * Der Kern führt beide Richtungen getrennt (`ton-treiber.md` „Richtungen“).

Im Abbild (`rootfs/etc/ultar/services/audiod.toml`): Benutzer 823, Gruppe 830, Recht `sound`, Zustand in
`/data/ultar/audio`, `--streams system.calld:829,system.mediad:824,app.browser:launcher,app.media:launcher,app.camera:launcher,app.foreign:profile`.

### Strom-Protokoll (`system/core/ultar-audio-stream`, Crate `ultar-audio-stream`)

Ein Programm verbindet sich mit **seinem** Socket `<stream-dir>/<Identität>.sock`
(`/run/ultar/audio/system.calld.sock`, …). Der Socket ist die Identität
– anders als bei den Bus-Sockets: `audiod` besitzt die Sockets (Modus `0666`, jeder darf verbinden) und
fragt beim `accept` die Peer-Credentials des Kernels (`SO_PEERCRED`, `ultar-service::peercred`).
Die Benutzer-ID des Peers muss die des Sockets sein (`system.calld` = 829, `system.mediad` = 824,
`rootfs/etc/ultar/ids.toml`), sonst wird die Verbindung ohne Antwort geschlossen
(`Stats::wrong_peer`). Meldet der Kernel keine Credentials (älterer Kern), wird jeder abgewiesen (fail closed).

| Byte | Hello (16 Byte, vom Client) |
|---|---|
| 0–3 | Magie `UAS1` |
| 4 | Klasse: 0 Medien, 1 Hinweis (Prompt), 2 Klingeln, 3 Anruf |
| 5 | Richtung: 0 spielen, 1 aufnehmen, 2 beides |
| 6 | Kanäle: 1 oder 2 |
| 7 | Echo-Unterdrückung (0/1, nur für die Aufnahme) |
| 8–11 | Abtastrate (8000 … 96000 Hz, little endian) |
| 12–13 | Lautstärke in Promille (1000 = unverändert, höchstens 2000) |
| 14–15 | 0 |

Antwort (8 Byte): `UASR`, Status (0 ok, 1 verweigert, 2 keine Karte, 3 falsches Hello, 4 zu viele
Ströme), 3 Byte 0. Danach trägt die Verbindung **rohes PCM** (16 bit, little endian, verschränkt)
im erklärten Format, in beide Richtungen. Der Server wandelt die Rate (gefensterter Sinc,
`src/resample.rs`, Verstärkung bei 0 Hz genau 1) und die Kanäle. Höchstens 16 Ströme.

Niemand hält niemanden auf: der Server liest einen Client nur, solange dessen Puffer Platz hat
(sonst „würde blockieren“, der Client wirft weg, wie am Kernel-Knoten); einem Aufnahme-Client, der
nicht liest, werden die **ältesten** 200 ms verworfen. Ein toter oder stehender Client wird
entfernt, die anderen laufen weiter (Test `a_client_that_dies_or_stops_reading_never_holds_up_the_others`).
Der Client (`client::Stream`) ist nicht blockierend, begrenzt seinen Rückstau auf 200 ms und zählt,
was er verwirft.

#### Entscheidung: rohes PCM über den Socket, nicht ein Ring im gemeinsamen Speicher

Ein `memfd`-Ring braucht `SCM_RIGHTS` (Deskriptor über den Socket reichen), `mmap` und damit
`unsafe`-Code in jedem Client und im Server; die Dienste verbieten `unsafe`
(`#![forbid(unsafe_code)]`). Der Gewinn wäre ein Kopiervorgang weniger. Gemessen
(`system/core/ultar-audio-stream/tests/cost.rs`, Release-Build, ein Kern, Entwicklungsserver):
eine Sekunde 48-kHz-Stereo (1 920 000 Byte) über den Socket zu schieben und zu lesen kostet
**0,10 ms je Sekunde Ton**, also weit unter 1 % eines Kerns. Der Ring spart nichts, was zählt;
der Socket gibt dazu kostenlos Rückdruck, Lebenszeichen (EOF) und die Peer-Credentials.

### Mischer (`src/mix.rs`)

* Summe aller Ströme in 48 kHz Stereo mit `f32`, je Strom eine Lautstärke; die Summe läuft durch
  einen weichen Begrenzer (unverändert bis 0,8, danach `tanh` gegen, nie über 1,0): kein
  Überlauf, kein Knacken.
* **Ohne Knacken**: Anfang, Ende und Unterlauf werden über 96 Frames (2 ms) ein- und ausgeblendet.
  Ein Strom beginnt erst nach einem Polster von 20 ms; läuft er trocken, wächst sein Polster um
  10 ms je Unterlauf bis höchstens 80 ms (Test `a_stream_that_runs_dry_gets_a_bigger_cushion_and_never_clicks`:
  größter Sprung zwischen zwei Abtastwerten bleibt klein).
* Ein Strom endet erst, wenn sein Rest gespielt ist; der Platz je Strom ist begrenzt (100 ms Frames).

### Bus-Vertrag (`ultar_bus::messages::audio`)

- `audio.state` (gehalten), `audio.set_volume`, `audio.set_mute`.
- `audio.outputs` / `audio.set_output`: Ausgang wählen.
- `audio.inputs` / `audio.set_input`: Mikrofon getrennt vom Ausgang wählen (`src/inputs.rs`, `src/service.rs`), in den
  Einstellungen unter „Ton“. Die Wahl steht in der Zustandsdatei (`mixer.rs` `Saved::input`, seit 24.12.2026) und gilt nach
  einem Neustart weiter; eine leere Kennung überlässt sie wieder dem Dienst.
- `audio.routes` / `audio.set_call_device {output, input}` / `audio.set_app_output {app, output}` (`messages/audio_routes.rs`,
  nur `app.settings`): siehe „Mehrere Ausgaben“.

Mikrofon über den Bus (für die Sprachsteuerung), wie `voice.rs` es festlegt:

* `audio.capture {on}` ist eine **Leihe von 60 s**; `ultar-voiced` erneuert sie alle 20 s. Läuft sie
  ab (voiced stirbt), geht das Mikrofon aus.
* `audio.mic`: Blöcke zu 320 Abtastwerten, 16 kHz mono (nicht gehalten).
* `audio.mic_state` (`MicState {in_use, users}`, gehalten): die Shell kann „Mikrofon in
  Gebrauch“ anzeigen; sie umfasst Bus-Leihen **und** Strom-Aufnahmen. Die Regel der Shell abonniert
  das Thema.
* `audio.play {samples, rate}`: ein Klang als Hinweis; die Antwort kommt, wenn er gespielt ist.

`audio.streams` (`AudioStreams {apps}`, gehalten, nur bei Änderung): die Starter-Kennungen der Programme mit
offenem Strom (Wiedergabe oder Aufnahme) – ein fremdes Programm mit seiner eigenen Kennung, nicht als
`app.foreign`; nur der Starter abonniert es (Leichtschlaf, `docs/integration/ultar-launcher.md` „Light sleep“).

### Mehrere Ausgaben (OFFEN-PLAN 8.2c T2, seit 24.12.2026)

* `src/engine/sides.rs`: neben der Standardausgabe bis zu 4 weitere (`Side`), jede mit eigener Karte, eigenem Mischer und
  eigener Warteschlange (`engine/play.rs` `Queue`). Ein Strom spielt dort, wohin `Outs::wanted` ihn schickt: zuerst die Ausgabe
  seiner App, sonst für Anruf und Klingeln die Ausgabe der Anrufe, sonst die Standardausgabe. Laufende Ströme ziehen um, ohne
  dass das Programm etwas merkt; eine Karte, die verschwindet, gibt ihre Ströme an die Standardausgabe zurück.
* Ein Anruf oder Klingeln senkt Medien auf **allen** Ausgaben (`duck_together`); die Echo-Unterdrückung kennt, was jeder
  Lautsprecher spielt (`pass_sides`).
* Mikrofon der Anrufe: das gewählte, sonst das der Ausgabe der Anrufe (ein Headset), sonst das Standardmikrofon. Was sich vor dem
  Anruf in der Karte staute, wird verworfen.
* `src/routes.rs`: die Wahl steht in `audio-routes` im Zustandsordner und bleibt auch, wenn das Gerät nicht steckt; gemeldet
  und angewandt wird nur, was da ist. Lautstärke und Stumm je Karte gelten auch dort.
* Tests: `engine_sides_tests` (8), `tests/routes_process.rs` (2, echter Prozess, zwei Dateien als Karten: Anruf auf B, Musik auf
  A, Umzug im Lauf, Wahl nach Neustart), Einstellungen `--test sound_routes` (4).

### Clients

| Client | Strom | Umsetzung |
|---|---|---|
| `calld` (SIM, ID, Mesh-Relais) | Klasse Anruf, beides, 16 kHz mono, Echo-Unterdrückung | `src/pcm.rs`: `PcmAudio` ist ein Strom; `--audio SOCKET` (Standard `/run/ultar/audio/system.calld.sock`); Mesh-Gast: `StreamTap` (48 kHz mono, Anruf, Echo-Unterdrückung); `--mesh-modem-pcm` bleibt ein eigener Knoten (Modem, kein Mikrofon) |
| `mediad` (dort abspielen) | Medien, spielen, 48 kHz mono | `StreamSink`; `--there-sink SOCKET`; kein Recht `sound` |
| `voiced` | Bus: `audio.capture`/`audio.mic`/`audio.play` | Leihe wird alle 20 s erneuert; Prozess-Test gegen den **echten** `audiod` |
| `apps/ultar-camera` | Medien, aufnehmen, 48 kHz mono | `src/mic.rs`; Ton eines Videos nur nach Ja im Systemdialog (siehe unten „Mikrofon der Kamera-App“) |
| `apps/ultar-web` | Medien, spielen | `src/media/sink.rs`; Manifest ohne Kernel-Recht |

**Mikrofon der Kamera-App** (OFFEN-PLAN 4.1c, Entscheidung des Inhabers 21.12.2026, `src/mic_apps.rs`): die App hat
den Socket `app.camera.sock` (`app.camera:launcher`), aber selbst kein `audio.capture`. Die Bus-Regel `app.camera.mic`
(kein Programm hat diese Kennung, wie `app.foreign.mic`) sagt nur, dass sie überhaupt aufnehmen darf; dann lässt die
Engine ihren Aufnahme-Strom nur zu, solange die Person es erlaubt (die Benutzer-ID der App steht dann in den
`Members` ihres Sockets; Zurücknehmen beendet eine laufende Aufnahme wie bei `app.foreign`). Vor einer Aufnahme ruft
die App `audio.prepare_mic`; beim ersten Mal fragt `audiod` im Systemdialog (`sysdialog.permission`, Mikrofon, auf einem
Hilfsfaden). „Immer“ gilt für die Person, die es sagte, und steht in `/data/ultar/audio/people/<konto>/mic-apps` (eine Kennung
je Zeile; seit 25.12.2026, OFFEN-PLAN 1.6; geht mit einem entfernten Konto), „Dieses Mal“ gilt bis zum Ende
ihrer Ströme, „Nein“ und keine Antwort behalten nichts. Die Frage trägt den Grund `dialog.permission.video_sound`;
Desktop und Telefon zeigen dafür zwei Knöpfe („Video ohne Ton“ = Nein, „Erlauben“ = Immer; Tafeln CameraMic,
CompactCameraMic). Die Einstellungen (`app.settings`) lesen die Liste mit `audio.mic_apps` und nehmen „Immer“ mit
`audio.forget_mic` zurück; das beendet auch eine laufende Aufnahme (`end_revoked`).

**Hauptschalter „Mikrofon“** (`privacy.microphone`, Einstellungen › Datenschutz, OFFEN-PLAN 11.12, seit 23.12.2026):
aus heißt, niemand hört das Mikrofon – die Karte wird nicht gelesen, ein Strom, der nur aufnimmt, endet sofort und
wird neu mit `Denied` abgewiesen, `audio.capture` und `audio.watch_level` antworten „nein“, `audio.prepare_mic` fragt
niemanden. Ein Gespräch (Duplex) läuft weiter und sendet Stille. Wieder an gelten die Antworten der Person wie vorher;
was die Karte inzwischen gesammelt hat, wird verworfen. Der gespeicherte Wert wird beim Start auf einem Hilfsfaden
gelesen und bis zur ersten Antwort bei jedem Takt (5 s) erneut; bis dahin gilt „an“ (wie bei der Kamera).

Die **Einstellung Mono** (`accessibility.mono_audio`) wirkt im Mischer von `audiod` (beide Kanäle in jeden
Lautsprecher, für alle Ströme); `audiod` liest und abonniert sie über den Bus. Der Kernel-Schalter
`/dev/ultar/pcm-mono` wird nicht benutzt.

### ALSA-Zugang auf Linux (`ultar-hal-linux`, `sound/pcm.rs`)

* `--alsa-play /dev/snd/pcmC0D0p [--alsa-capture /dev/snd/pcmC0D0c]` statt `--device` (Ultar-Kern)
  oder `--play-file` (Dateien). `AlsaDevice` (`src/device.rs`) ist ein `Device` wie die anderen.
* `Pcm` (`ultar-hal-linux::sound::pcm`): ein Strom, 48 kHz, S16_LE, zwei Kanäle, verschachtelt,
  nicht blockierend. Ein `HW_PARAMS`-Aufruf (Periode 480 Frames = 10 ms, Ring 1920 Frames, sonst
  überlässt er es dem Treiber), die Samples laufen über `read(2)`/`write(2)`; Unter- und
  Überläufe (`EPIPE`, `ESTRPIPE`) werden mit `PREPARE` behoben und gezählt (`xruns`).
  `unsafe` nur in `sound/pcm_ioctl.rs` (vier Ioctls ohne Zeiger: `HW_PARAMS`, `DELAY`, `PREPARE`,
  `DROP`), wie beim Steuerungscode in `sound/ioctl.rs`. Keine neue Abhängigkeit, kein `libasound`.

## Verhalten und Grenzen

### Vorrang und Absenken

Nur **Medien** werden abgesenkt; Anruf, Klingeln und Hinweise nie. Es gilt die stärkste aktive Klasse
(aktiv: Ton im Puffer oder in den letzten 300 ms):

| Aktiv | Medien um | Nachweis |
|---|---|---|
| Anruf | −15 dB | `a_call_ducks_media_by_15_db_and_media_comes_back`; Prozess-Test: gemessen **−15,0 dB** |
| Klingeln (eingehender Anruf) | −12 dB | `a_ring_and_a_prompt_duck_media_less_than_a_call` |
| Hinweis (Signalton, gesprochene Antwort) | −9 dB | derselbe Test |

Das Absenken dauert 10 ms, das Zurückkehren 250 ms (kein Pumpen). Sprachsteuerung blockiert
niemanden: ihr Zuhören ist ein reines Aufnahme-Abonnement ohne eigenen Ton; ihre Hinweise sind die
Klasse „Hinweis“ und werden auch während eines Anrufs gespielt (nur Medien werden gesenkt).

### Rechte

Was ein Programm darf, steht in `rootfs/etc/ultar/bus-policy.toml` als Pseudo-Methoden der Regel
seiner Identität (`Policy::may_call(identität, "audio", methode)`), nicht in einer zweiten Liste:

| Pseudo-Methode | erlaubt |
|---|---|
| `audio.play` | Klassen Medien und Hinweis spielen |
| `audio.ring` | Klingeln spielen |
| `audio.call` | Anruf-Strom (Klasse Anruf) |
| `audio.capture` | **das Mikrofon**: Aufnahme-Strom oder Bus-Aufruf `audio.capture` |

Wer das Recht nicht hat, bekommt `Denied`. Ein reiner Wiedergabe-Client kann nicht aufnehmen, auch
nicht „im Duplex“. Aktuell: `system.calld` (`audio.call`, `audio.capture`, `audio.ring`), `system.mediad`
(`audio.play`), `system.voiced` (`audio.capture`, `audio.play`), `app.browser` und `app.media` (`audio.play`).
Beweis: `engine_tests::rights_decide_who_plays_what_and_who_records`,
`tests/sound_process.rs` (echter Prozess: `app.nobody` verweigert in allen Fällen, Medien-Client
kann nicht aufnehmen, Bus-Aufruf ohne Recht → `PermissionDenied`).

`--streams system.calld:829,system.mediad:824` nennt zu jeder Identität die Benutzer-ID; `audiod`
ist in **keiner** Gruppe der Clients (eine Gruppe von `calld`/`mediad` würde auch deren Bus- und
Log-Sockets (`0660`) öffnen). Beweis: `engine_tests::a_peer_with_another_user_id_is_not_the_identity_and_is_closed`,
`shipped_services::the_sound_server_knows_its_clients_by_user_id_and_shares_no_group_with_them`.

`audio.ring` hat in `bus-policy.toml` genau `system.calld` (Regel des Anrufdienstes; er spielt den Klingelton als
Strom der Klasse `ring`, `ultar-call/src/ring.rs`). Beleg Linux (21.12.2026): `tests/shipped_rights.rs` – mit der
ausgelieferten Regel darf `calld` klingeln, anrufen und aufnehmen, `mediad`, `voiced`, Browser, Telefon-App,
Verbund und Fremde dürfen nicht klingeln, `mediad` nur spielen. Das Klingeln des echten Anrufdienstes über den echten
Tonserver ist in QEMU/KVM an der Tonkarte belegt (24.12.2026, siehe „Prüfung“), am Gerät nicht.

### Echo-Unterdrückung (`src/aec.rs`, `src/aec/`)

Reines Rust, ohne neue Bibliothek; 16 kHz, Block 128 (8 ms), 16 Partitionen (**128 ms** Echoweg), eigene
Radix-2-FFT. Nur für Ströme mit `echo_cancel` (Anrufe). Als Gegenstelle dient, was die Karte tatsächlich gespielt
hat (Spiegel der Warteschlange), nicht, was die Clients schickten. Drei Teile:

* **Echoweg** (`aec/path.rs`): partitionierter Block-Frequenzbereich-Filter, zweimal gehalten. Der eine lernt mit
  jedem Block, der andere wird benutzt und übernimmt den Stand des lernenden erst, wenn der eine Weile besser war:
  redet hier jemand, verlernt der eine, und niemand hört es. Die Schrittweite folgt dem Rest-Echo (wie viel der
  Echo-Schätzung sich im Rest wiederfindet; J.-M. Valin 2007).
* **Zwei Takte** (`aec/drift.rs`): Lautsprecher der einen, Mikrofon der anderen Karte (Kamera, USB) laufen nie ganz
  gleich schnell; das Echo wandert, bei 100 ppm um 1,6 Abtastwerte je Sekunde. Der gelernte Echoweg zeigt es selbst
  (Drehung seiner Phase gegen den Stand von 0,8 s Sprache vorher); die Gegenstelle wird um so viel langsamer oder
  schneller gelesen (`Resampler::trim`), höchstens 500 ppm. Eine Karte mit einem Takt zeigt keine Bewegung und
  bleibt unberührt. Dazu zählen die Paare von Gegenstelle und Mikrofon, nicht ihre Ankunft: die Warteschlange der
  Karte darf sich um ihre 200 ms füllen, ohne dass die Zuordnung bricht.
* **Dämpfer** (`aec.rs` `Damper`): was der Filter übrig lässt (verzerrender Lautsprecher, die ersten Sekunden), wird
  leiser gestellt, solange hier niemand redet; höchstens um 26 dB, ohne zusätzliche Verzögerung.

**Welches Stück der Lautsprecher spielte, während das Mikrofon ein anderes hörte** (`src/align.rs`), sagen die Zähler
der Karte, wo sie es kann (alle Tonknoten des Ultar-Kerns, `PCM_POSITION`): jeder geschriebene Frame hat seine Nummer
(auch die Stille, die der Treiber einem verspäteten Schreiber voranstellt), `gespielt − aufgenommen` verbindet beide
Zählungen, je Ausgabe und je Mikrofon (`Ear`: das allgemeine und das eigene der Gespräche). Ein Blick allein liegt um
das daneben, was eine Karte auf einmal zählt (ein Paket, ein Schub ihrer DMA); die Gerade durch die Blicke der letzten
10 s trifft auf unter 3 Frames (0,06 ms) genau und kennt damit auch den Taktunterschied zweier Karten. Die Gegenstelle
wird entlang dieser Geraden gelesen, auch zwischen den Frames: der Echoweg steht still, und `aec/drift.rs` hat nichts zu
suchen (`Aec::set_paired`; beide Regler zugleich arbeiteten gegeneinander: 12 statt 38 dB bei −200 ppm). Weicht ein
Blick fünfmal nacheinander um über 10 ms ab, ist die Karte neu angelaufen, und die Gerade beginnt neu. Die Gegenstelle ist
die Summe dessen, was alle Ausgaben in diesem Augenblick spielten, 8 ms zu früh angelegt, damit ein Echo nie vor seinem
Ton liegt. Sagt eine der Karten oder das Mikrofon seine Lage nicht (ALSA, Dateien), gilt für alle die Uhr des Systems,
und `aec/drift.rs` misst den Taktunterschied am Echo. Auch dann bleibt das Echo weg; aber die Schlange vor dem
Lautsprecher folgt der Karte nicht: bei 2 % langsamerem Takt wuchs sie in 6 s auf 180 ms (mit Lage: 60 ms), bei
schnellerem lief sie leer (`engine_place_tests.rs`).

**Bis zum 25.12.2026 wirkte die Unterdrückung bei Sprache nicht:** gemessen war sie nur mit gleichförmigem Rauschen
(52 dB). Mit Sätzen und Pausen hielt die Erkennung des Doppelsprechens jedes Wort für jemanden auf dieser Seite, der
Filter lernte nicht weiter, und vom Echo gingen 1 bis 3 dB weg; bei 100 ppm Taktunterschied blieben auch bei Rauschen
nur 12 dB.

Messungen (Linux, 25.12.2026, `aec/tests.rs`; Räume synthetisch, Sprache: die Sätze der Sprachsteuerungs-Tests, eSpeak
NG, mit Pausen):

| Fall | Ergebnis (gefordert) |
|---|---|
| Rauschen, nach 5 s | 79 dB (> 30 dB); Raumwechsel nach 4 s, 6 s später: 82 dB (> 25 dB) |
| Sprache, Sekunde 1 / 2–3 / 4–8 / 9–15 | 17 / 29 / 32 / 40 dB (> 12 / 15 / 25 / 35 dB) |
| Zwei Takte, +100 und −100 ppm | gefunden 100,0 und −100,1 ppm (± 10); Sekunde 4–8: 21 und 17 dB (> 12), 16–23: 47 und 48 dB (> 30) |
| Beide reden, so laut wie das Echo | Stimme −0,3 dB (> −3,5), 17 dB über dem Rest (> 6), Echo in ihren Pausen −55 dB (> 20) |
| Doppelsprechen über Rauschen | nahe Stimme 17 dB über dem Rest (> 12), in den Pausen 26 dB (> 15) |
| Verzerrender Lautsprecher (tanh, 2,5-fach) | 26 dB (> 25) |
| Warteschlange der Karte füllt sich auf 200 ms | 38 dB (> 30), kein Abtastwert verloren |
| Durch die Engine (Raum mit zwei Reflexionen), nach 9 s | > 20 dB gefordert |
| Sprechpausen (0,7 s Ton, 0,3 s Stille), nach der dritten | 75 dB (> 26) |
| Karte mit 2 % langsamerem / schnellerem Takt, die ihre Lage sagt, 6 s | 85 / 161 dB (> 20) |
| Stillstand der Engine von 300 ms (Karte läuft leer) | 161 dB (> 20) |
| Musik in den Lautsprechern, Anruf im Headset mit eigener Uhr (0 / +100 / −200 ppm), 8 s | 49 / 45 / 38 dB (> 30); nach der Uhr des Systems 52 dB bei +100 ppm |
| Gegenstelle still | nichts wird verändert (auf 10⁻⁶) |

Zum Vergleich gegen WebRTC AEC3 (Rust-Portierung `sonora-aec3` 0.3.0, nur gemessen, nicht eingebaut; gleiche Räume
und Sätze): AEC3 ist in der ersten Sekunde leiser (33 statt 17 dB), danach gleichauf; reden beide, dämpft es die
Stimme um 3 bis 10 dB und lässt sie nur 1 bis 4 dB über dem Rest, der eigene Filter um 0,5 bis 3,5 dB und 4 bis
14 dB darüber. Es wären vier Kisten mit rund 200 `unsafe`-Stellen – deshalb der eigene Weg (Entscheidung der Sitzung
vom 25.12.2026, vom Inhaber änderbar).

Grenzen der Echo-Unterdrückung:

* Echoweg über 128 ms (große Räume, Bluetooth-Lautsprecher mit Verzögerung) wird nicht erfasst.
* Ist das Echo viel lauter als die Stimme hier, wird sie mit ihm leiser.
* Alles ist mit **synthetischen Räumen** gemessen, nicht mit einem echten Lautsprecher und Mikrofon.

### Latenz

Budget: Wiedergabe ≤ 40 ms, Aufnahme ≤ 30 ms. Gemessen wird nur, was Software verantwortet
(Engine mit Schritten von 5 ms in virtueller Zeit, Karte als Fake):

* **Wiedergabe**: vom Eintreffen der Bytes bis zum Stand in der Karten-Warteschlange
  **20,0 ms** (Polster 10 ms + Warteschlange 10 ms + Schritt 5 ms; Test
  `the_latency_of_a_stream_is_inside_the_budget`, fordert ≤ 40 ms, Start des Tons ≤ 4 Schritte).
* **Aufnahme**: höchstens ein Schritt (5 ms) plus die halbe Filterbreite des Umtasters (12
  Abtastwerte der niedrigeren Rate: 0,75 ms bei 16 kHz); mit Echo-Unterdrückung ein Block (8 ms).
  Das ist **berechnet, nicht gemessen**.
* Nicht enthalten: der Puffer des Treibers (auf dem Ultar-Kern 60 ms, `QUEUE_SEEN`, davon 50 ms Stille vor dem ersten
  Ton) und der Wandler der echten Karte.

### Browser-Zelle

`app.browser:launcher` in `--streams`: `audiod` fragt die Benutzer-ID der App beim Starter (Aufruf `list` des
Dienstes `launcher`, alle 60 s,
   bis dahin alle 5 s); keine feste ID. `ultar-web` legt den Socket als `audio.sock` in den
   Ordner der Seitenzelle und leitet ihn mit einem Relay (`media/relay.rs`) unter der Benutzer-ID
   des Browsers an `app.browser.sock` weiter (die Seitenzelle war die des am 21.12.2026 entfernten Servo-Hosts; der
   WPE-Host baut keine Zelle und spielt direkt in `app.browser.sock`).
Eine Prozess-ID 0 ist eine gültige Antwort des Kerns (der Peer lebt in einem Pid-Namensraum, den `audiod` nicht
sieht; `ultar_sys` `raw_ucred.rs`, Tests `raw_tests.rs`): entschieden wird nach der Benutzer-ID, die der Kern beim
`connect` festhält, nie nach der Prozess-ID.

### Stille hinter dem letzten Ton

Die Karte läuft in einem Ring ihres Treibers um (HDA, AC'97: 341 ms), und der Treiber löscht Gespieltes nur beim
Schreiben. Hinter dem letzten Ton schreibt der Dienst deshalb 400 ms Stille (`engine/play.rs` `TAIL`); vorher
wiederholte die Karte das letzte Stück jedes Tons dreimal je Sekunde, bis wieder etwas spielte (QEMU 24.12.2026;
Test `the_cards_ring_is_silent_after_the_last_sound`).

### Medien-App

`app.media:launcher`: der Medienspieler spielt an `app.media.sock` (Regel `audio.play`, keine Aufnahme). Bis zum
24.12.2026 ging er an den Socket des Browsers und wurde dort wegen seiner anderen Benutzer-ID abgewiesen: **jede
Datei lief ohne Ton**.

### Grenzen des Kerns

* `SO_PEERCRED` und Benutzer-IDs gibt es im Ultar-Kern (`cred.rs`, `uds.rs`, Option 17): die
  Prüfung von `audiod` gilt dort wie auf Linux, Anrufe, Medien und Sprachsteuerung behalten ihren
  Ton. Ein älterer Kern ohne die Option
  (vier Nullbytes) führt dazu, dass `audiod` jeden Client abweist (fail closed).
* `/dev/ultar/pcm` hat **keine getrennten Raten** für Aufnahme und Wiedergabe: 48 kHz in beide Richtungen.

### Weitere Grenzen

* Die Auswahl der ALSA-Karte (`pcmC<N>D<M>`) steht in `audiod.toml` nicht fest; sie hängt von der Maschine ab. Andere
  Raten als 48 kHz weist der ALSA-Zugang ab (keine Umrechnung dort).
* SIM-Sprachpfad: kein Modem-PCM-Pfad im System.

## Prüfung

* **25.12.2026, Linux:** `cargo test -p ultar-audiod --lib` (108 Tests) mit Karten eigener Uhr, die verspäteten Schreibern
  Stille voranstellen und ganze Pakete zählen, einzeln und zu zweit (`engine_place_tests.rs`), der Zuordnung
  (`align.rs`) und Karten, die Öffnen, Schließen und Ruhen zählen (`engine_rest_tests.rs`: das Mikrofon läuft nur, solange
  jemand hört; der Hauptschalter schließt es sofort; nach 10 s Stille ruht die Ausgabe, und ein Ton danach kommt vom ersten
  bis zum letzten Frame an; eine im Ruhen gezogene Karte). Am Knoten des Kerns prüft `pcmtest` die Zähler und die
  Richtungen (`ton-treiber.md`).

Am 05.12.2026 nicht neu ausgeführt; Zahlen aus dem Baum gezählt.

* **QEMU/KVM 24.12.2026** (`tools/kern-test/apps-funktion.sh`, Teil `ton`; emulierte HDA-Karte, QEMU schreibt mit, was
  sie spielt): aus den Zellen des Starters gemessen, spielt der Browser nur an `app.browser.sock`, die Medien-App nur
  an `app.media.sock`, die Kamera nimmt ohne Ja nicht auf, der Editor kommt an keinem Socket herein; die Medien-App
  (421 Hz) und eine Tondatei im Browser (660 Hz, Lese-Engine) sind an der Karte zu hören. Ein Anruf der Modem-Attrappe
  klingelt an der Karte (1,9 s), nach dem Ende des Anrufs ist sie still (vor der Stille hinter dem letzten Ton: rot).

* `stream` (6 + Kostenmessung): Hello/Antwort, Client, Rückstau.
* `ultar-audiod --lib` (108 Tests): Mischer (Summe, Begrenzer, Lautstärke, viele Ströme, Absenken),
  Aufnahme (Verteilung an Clients mit eigener Rate), Rechte, Engine (Ströme mehrerer Programme,
  toter/stehender Client, kein Gerät, 16 Ströme, Latenz, Echo durch die Engine, Unregelmäßigkeit
  ohne Knacken), Echo-Unterdrückung (Rauschen, Sprache, zwei Takte, beide reden, Verzerrung, Raumwechsel).
* `tests/sound_process.rs`: der echte Prozess auf einer Fake-Karte; **Anruf, Medien und
  Sprachsteuerung gleichzeitig**, Rechte, Mikrofon-Zustand, Absenken gemessen mit einer
  Tonanalyse (−15,0 dB).
* Engine und Mischer: `set_mono` (Kanäle in beiden Lautsprechern, wieder aus), die wachsende Vorlaufmenge
  nach Unterläufen (+480 Frames je Unterlauf bis 3840), Aufnahme-Unterlauf (stille Karte erfindet nichts,
  der Strom geht weiter) und -Überlauf (was sich in der Karte staute, während niemand aufnahm, wird
  verworfen).
* `ultar-voiced/tests/process.rs`: echte `ultar-voiced`- und `ultar-audiod`-Prozesse.
* `ultar-call`, `ultar-mediad` (Stand-in-Server mit Hello und Antwort), `ultar-web`:
  Strom-Sinks gegen einen Stand-in-Server; `ultar-init`: nur `audiod` hält `sound`.
* `audio.inputs`/`audio.set_input`: 2 Tests in `src/inputs.rs`.
* ALSA: Einheitentests (Ioctl-Nummern gegen die Kopfdatei des Kerns, Aufbau der `snd_pcm_hw_params`, Treiber
  mit anderer Rate wird abgewiesen, Datei/fehlender Knoten sind Fehler) und mit der echten Kernel-Karte
  `snd-aloop` auf 192.168.100.12 (`ULTAR_ALSA_LOOP=<Kartennummer>`, sonst übersprungen):
  `ultar-hal-linux/tests/pcm_loopback.rs`: 880 Hz hin und zurück, **881 Hz, Spitze 16383**, kein Xrun;
  Unterlauf wird behoben (`xruns` = 1, danach nimmt der Strom wieder Samples), `flush` leert den Ring.
  `ultar-audiod/tests/alsa_process.rs`: der **echte `ultar-audiod`-Prozess** mit `--alsa-play` und
  `--alsa-capture` auf der Loopback-Karte: ein Medien-Client spielt 1 kHz, am anderen Ende der
  Karte kommen **0,500** Amplitude an; ein Ton am anderen Ende der Mikrofon-Seite erreicht einen
  aufnehmenden Client mit **0,500** (je 2 s gemessen). `snd-aloop` wurde nur auf .12 geladen und danach
  wieder entladen.
* Kamera-Mikrofon: `tests/camera_mic_process.rs` (Linux 21.12.2026, echter Dienst, Starter und Systemdialog als
  Stand-ins): vor dem Ja und nach „Nein“ wird der Aufnahme-Strom von `app.camera.sock` mit `Denied` abgewiesen;
  „Dieses Mal“ lässt aufnehmen (Mikrofon kommt an) und endet mit dem letzten Strom; „Immer“ wird behalten und nicht
  erneut gefragt; Gegenprobe ohne `app.camera.mic` in der Regel: nie Aufnahme, keine Frage. `src/mic_apps.rs`
  Einheitentests (Datei, „Dieses Mal“, Kennungen). `always_is_taken_back_in_settings_and_a_running_recording_ends`:
  Einstellungen sehen die Kamera in `audio.mic_apps`, `audio.forget_mic` beendet die laufende Aufnahme, die nächste
  fragt wieder; die Kamera selbst darf `audio.forget_mic` nicht rufen (Bus-Regel).
* Hauptschalter: `tests/camera_mic_process.rs` (`the_privacy_switch_takes_the_microphone_from_every_app`,
  `a_switch_stored_as_off_is_off_after_a_restart`), `src/engine_mic_tests.rs`
  (`the_master_switch_ends_recordings_and_a_call_sends_silence`), Linux 23.12.2026.
* Browser: der Test mit dem echten Servo-Host (`tests/browser_sound.rs`) ist mit dem Host am 21.12.2026 entfernt
  (Entscheidung des Inhabers: WPE ist die einzige Engine, OFFEN-PLAN 2.10); Ton des WPE-Hosts siehe
  `integration/wpe-engine.md`.
* Mikrofonwahl über Neustarts (4.1a, 21.12.2026): `audio.set_input` legt die Wahl in die Zustandsdatei
  (`Saved.input`, leer = der Dienst wählt), `with_inputs` gibt sie nach dem Start an die Kartenwahl zurück; ein
  gewähltes, aber nicht gestecktes Mikrofon fällt wie bisher auf die Vorgabe zurück (`inputs::active`). Zustandsdateien
  von vorher (ohne das Feld; die Bus-Kodierung ist nicht selbstbeschreibend) liest `Saved::load` in der alten Form
  weiter, Lautstärken und Ausgabe bleiben. Tests `service::input_choice_tests` (2; Gegenprobe: ohne Speichern kommt
  nach dem Neustart das USB-Mikrofon statt der Wahl). Die Auswahlzeile in den Einstellungen gab es schon
  (`ultar-settings` `view/sound.rs`, `tests/sound.rs`).
* Nicht belegt: eine echte Lautsprecher-/Mikrofon-Hardware, Hotplug der ALSA-Karte, Ton-Ausgabe am Beelink.

## Offen

- siehe OFFEN-PLAN 4.1a – Mikrofon getrennt wählen: Lauf am Gerät.
- siehe OFFEN-PLAN 1.2b – Ton-Ausgabe am Gerät prüfen; 4.7d – HDA mit Unterbrechung, Lauf mit Wiedergabe.
- siehe OFFEN-PLAN 8.2c – T2 mit zwei echten Tonkarten am Gerät (T3–T6 gestrichen).
- siehe OFFEN-PLAN 4.2c und Abschnitt D – Ton über Bluetooth (zurückgestellt).
- siehe OFFEN-PLAN 4.1c – Ton im Kamera-Video (4.1b USB-Audio-Klasse 2.0: Erledigt, Gerätetest entfällt).
- siehe OFFEN-PLAN 8.4 – Tonserver.
