# ultar-mesh – integration notes

KM Code Craft · Ultar OS v2 · 2026-11-24 · replaces `system/services/ultar-verbund` (v1, kept until this is wired in)

The device mesh: the person's own devices find each other, are paired once with a six-digit code and hand
work over – an activity ("continue on the other device"), files, the clipboard, computing jobs.
Mining is not part of it.

## The two rules the owner set

1. **Nothing arrives unasked.** The receiving device always asks its person (`mesh.handoff_incoming`,
   answered with `mesh.handoff_answer`). Before the answer nothing is written and nothing is opened.
2. **The sender chooses when several devices can take it.** `mesh.handoff_send` without a target answers
   `Choose(targets)`; the shell shows the list and sends again with the chosen device. With exactly one
   possible device it goes there directly (and is still asked there).

## Devices are described by what they can do

`Capability`: screen, input, audio-out, audio-in, files, apps, clipboard, compute. `DeviceKind` (phone,
tablet, desktop, server, board, tv, speaker, other) is for the icon only – no decision reads it.
On the wire kinds and capabilities are words; unknown words and unknown frames are ignored, not refused.
A TV (screen + sound) or a speaker (sound) therefore joins with the same protocol and is offered only what
it can take. What is missing for them is a *stage*, not a new protocol (see "Not done").

## What exists

| Part | File | Tests |
|---|---|---|
| Bus contract `mesh.*` | `system/core/ultar-bus/src/messages/mesh.rs` | – |
| Device id (from the key), kinds, capabilities | `src/device.rs` | 4 |
| Wire frames (JSON, one frame per Noise message, max 60 000 bytes) | `src/wire.rs` | 3 |
| Encrypted channel: Noise XX 25519 / ChaCha20-Poly1305 / BLAKE2s, both sides prove their key | `src/secure.rs` | 3 |
| Trust store, rights per device, pairing (SPAKE2 over the code, bound to both static keys, 5 attempts, 5 min) | `src/trust.rs`, `src/pairing.rs` | 4 + 6 |
| Where an activity can go and how it arrives (`State` · `File` · `RemoteView`) | `src/handoff.rs` | 5 |
| Offers sent and received, timeouts, flood limit (4 open offers per device) | `src/offers.rs`, `src/received.rs` | 9 |
| File transfer: 32 KiB pieces, acknowledged, part file, size + SHA-256 before the name is given, names cannot leave the inbox | `src/transfer.rs` | 3 |
| Clipboard: text up to 16 KiB, confidential entries never leave, no echo | `src/node.rs` | in handoff tests |
| Computing jobs: exactly one result per job, silence 8 s → requeue, 4 strikes → out, stragglers twice, own device as reserve, lending side answers a repeated id from memory | `src/compute.rs`, `src/runtime.rs` | 6 + 1 |
| Lending the language model: a device announces the class of its model, a paired device with the right `Model` lets it think (`mesh.think`, `mesh.models`); prompt and answer in the encrypted channel | `src/model.rs`, `src/lending.rs` | 3 + 1 |
| Mesh key bound to the device key: statement checked against the channel's static key, device key kept per paired device, refused without it afterwards (`docs/DEVICE-IDENTITY.md` §4.1) | `src/binding.rs`, `src/trust.rs` | 3 + 2, `tests/binding.rs` 11 |
| Network: announcements (UDP 47810 broadcast), channels (TCP 47810), `--peer` for networks without broadcast | `src/net.rs` | 1 (two devices find each other) |
| Relay for devices in other networks: the account server forwards ciphertext, the Noise channel runs end to end inside it (`--relay`, `--relay-token-file`); the login carries the mesh key binding (`--binding-file`), without one the device does not sign in | `src/relay.rs` | 2 + 3 (stand-in relay) |
| What may be sent: only regular files inside the shared folders, links followed (`--share`) | `src/transfer.rs` | 1 |
| What a job may run: only a program by bare name inside the jobs folder (`--jobs`); without the folder no job runs | `src/runtime.rs` | 1 |
| Where a job of another device runs: in a cell the launcher builds, or not at all; its cell is ended when the asking device leaves; a job that runs is not started twice ("Jobs in a cell" below) | `src/job_cell.rs`, `src/runtime.rs` | 1 + `tests/job_cell.rs` 2 |
| Service on the bus (`ultar-svckit`), binary `ultar-mesh` | `src/service.rs`, `src/bin/ultar-mesh.rs` | 1 (two real services) |

58 tests. `tests/network.rs` runs two runtimes over real sockets (pairing, a 1.5 MB document, restart
without a new code, jobs with and without permission, finding each other by announcements, meeting through
a stand-in relay that follows the server's frame rules). `tests/process.rs` starts two real `ultar-mesh`
binaries on two brokers with a stand-in launcher: switched on by the shell, paired, a document handed
over, accepted, opened through `launcher.start` at the same place (`file://…#line=3`).

## Handoff, step by step

1. An app (or the shell for it) reports what is in front: `mesh.set_activity { app, title, uri, file }`.
   An app may only speak for itself.
2. The shell asks `mesh.handoff_targets` or sends at once with `mesh.handoff_send`.
3. Stage per target: same app installed → `State` (the file travels if there is one, the place in it –
   `#…`/`?…` of the URI – is kept); else a device that keeps files → `File`; else, when this device can
   show its windows, a device with a screen → `RemoteView`.
4. Receiver: right `Handoff` (plain file: `Files`) is checked first; without it the offer is declined
   without bothering the person. Then `mesh.handoff_incoming`.
5. Accepted → pieces → verified file in the inbox → `launcher.start { app, uri }` (`File` stage: the
   opener app, default `files`). `mesh.handoff_progress` on both devices: Asked → Accepted → Opened, or
   Declined / Expired (60 s) / Failed.

## Rights

A freshly paired device may: offer activities, offer files, share the clipboard. Seeing the screen,
controlling, sound, computing and the language model are off until granted (`mesh.set_rights`). Unpaired devices can pair and
nothing else – every other frame is dropped.

## Wiring it in (not done here, on purpose)

Two other branches change the same shared files, so this branch adds new files only (plus one line each
in `Cargo.toml` and `messages/mod.rs`). To ship the service:

- `rootfs/etc/ultar/services/mesh.toml`: own user, **no kernel right**, `--state`, `--inbox`, `--name`, `--kind`.
- `rootfs/etc/ultar/ids.toml`: user `mesh`.
- `rootfs/etc/ultar/bus-policy.toml`:
  `system.mesh` registers `mesh`, publishes `mesh.*`, calls `launcher.list`, `launcher.start`,
  `sysdialog.handoff`;
  the shell and `app.settings` call `mesh.*` and subscribe `mesh.*`; `app.*` call `mesh.set_activity` only.
- Settings page "Mesh", quick-settings tile, the gesture on the phone shell and the window-menu entry on
  the desktop shell (each shell its own surface).
- Apps: Files, Browser, Text editor report their activity and accept `ULTAR_OPEN_URI` with a place.

## Decisions taken while building (please confirm)

1. **A device met through the relay is not trusted because of the account.** v1 trusted every device of
   the same account automatically; here the server only brings devices together and the six-digit code
   is still needed once. Reason: the server could otherwise add a device to the person's mesh.
2. Ports 47810 (UDP and TCP) instead of v1's 47800/47801, so both can run during the change-over.
3. Without `--share` nothing can be sent, without `--jobs` no job runs.

## Not done / not tested – honest list

- **Not wired into the system image.** Service file, user id, bus listener, log listener, bus policy and
  the image scripts are untouched: `build/btscan`, `build/net`, `build/settings2` and `build/appbus` change
  the same lines of `ids.toml`, `services/bus.toml`, `bus-policy.toml`, `service_files_tests.rs` and
  `make-vmware.sh`. The list above ("Wiring it in") is what has to be added once they are merged.
- **Hardly any surface.** Built: the question on the receiving device (desktop system dialog,
  `sysdialog.handoff`; the mesh asks through it and takes its answer). Not built: settings page,
  quick-settings tile, gesture, window-menu entry, the phone sheets, a command-line tool; no app reports
  its activity. Boards and description: `docs/ui/mesh.md` (approved 2026-11-24).
- **Relay token (done 2026-11-25).** `ultar-accountd` writes the device token after the person signs in to
  `/data/ultar/account-relay/relay.token` (group `accountrelay`, only it and the mesh service), the mesh reads
  it before every connection (`Login::token_file`), so the relay follows sign-in and sign-out without a
  restart. The relay protocol as the mesh uses it (role `dienst`, open frame with the sender's key) is
  checked against the release server by `server/cloud-e2e/tests/live_server.rs`.
- **Remote view, sound, calls and notifications across devices.** `RemoteView` is planned for in the
  stage logic and switched off (`Config::remote_view = false`): the compositor has no window sharing yet.
  A speaker or TV is found and paired but has nothing it can be handed (no "continue playing there" stage).
- **Device identity (bound 2026-12-04, see the Nachtrag at the end).** The mesh key is tied to the Ed25519
  device identity of `docs/DEVICE-IDENTITY.md` §4.1. The relay asks for the binding since 2026-12-04
  (second Nachtrag at the end). Open: no real device pair, not rolled out to the release server.
- **Files go through the launcher since 04.12.** (`--files launcher`, as shipped; "Files through the
  launcher" at the end). Without the flag the service opens files itself inside `--share` as before.
- **Jobs of other devices run in a cell (built 2026-12-04, "Jobs in a cell" at the end)** – never on
  the Ultar kernel so far. What this device computes itself of a run its own person asked for
  still runs with the service's user.
- Large files are hashed on the service loop (a 4 GiB file blocks it while hashing).
- **Real hardware**: the service runs in the image on the Beelink (seen 02.12.2026); pairing two real devices, the real account server and ARM64 are untested.
- The clipboard owner (compositor) does not call `mesh.clipboard_set` yet; computing jobs have no bus call.

Everything that is still open, in the order it should be finished: `docs/OFFEN-PLAN.md`.

## Nachtrag 24.11.2026: auf einem anderen Gerät handeln, Abbild

- `mesh.act { device, text }` → `{ ok, steps, by }` (`ultar_bus::messages::mesh_remote`): der Helfer
  hier bittet den Helfer eines gekoppelten Geräts. Das andere Gerät nimmt nur an, wenn es diesem Gerät
  das Recht „Dieses Gerät steuern“ gab; es ruft dann seinen eigenen Helfer (`agent.ask`). Während es
  eine solche Bitte ausführt, nimmt es keine zweite an und gibt keine weiter. Wartezeit 150 s.
- Im Abbild: Benutzer 833, `services/mesh.toml` (Ausgabe Desktop), Port 47810 (TCP, UDP) in
  `rootfs/etc/ultar/firewall`. Name des Geräts: `--name`, sonst `HOSTNAME`, sonst „device“.
- Tests: 60 (neu: `tests/remote.rs`, 2).

## Nachtrag 25.11.2026: was offen ist, je App

- Eine App meldet mit `mesh.set_activity`, was in ihr offen ist; der Verbund merkt es sich je App (höchstens 16).
- Die Hülle nennt mit demselben Aufruf die App im Vordergrund (App und Titel). Hat diese App selbst etwas
  gemeldet, gilt ihre Meldung (Ort oder Datei); sonst wird die App auf dem anderen Gerät einfach geöffnet,
  wenn sie dort installiert ist.
- Neu im Vertrag (`messages/mesh.rs`): `Grant` (anderer Name für `Right`, für Oberflächen-Code),
  `Peer::new`, `Peer::grants`, `Peer::set_grants`, `SetRights::of`.
- Tests: 61.

## Nachtrag 25.11.2026 (2): Kennungen, Ausgaben

- Eine Aktivität wird unter der Kennung geführt, die der Starter kennt (`launcher_id`: `org.ultar.files` → `files`).
  Der Bus-Name einer App ist dieselbe Kennung; nur unter ihr darf sie melden.
- Geräteart ohne `--kind`: aus `ULTAR_EDITION` (phone, desktop, server). Name ohne `--name`: `HOSTNAME`, sonst die Art.
- Die Dienstdatei gilt für Handy, Desktop und Server.

## Nachtrag 04.12.2026: Verbund-Schlüssel an die Geräte-Identität gebunden (OFFEN-PLAN 6.3)

Format, Dateien und Grenzen stehen in `docs/DEVICE-IDENTITY.md` §4.1; hier, was der Verbund tut.

- **Was gebunden ist.** Der Konto-Dienst signiert mit dem Geräteschlüssel (Ed25519)
  `"ultar-device-mesh-v1" ‖ 0 ‖ Geräteschlüssel ‖ Verbund-Schlüssel` und legt die Beglaubigung als Datei
  neben die Relais-Marke (`/data/ultar/account-relay/mesh.binding`, Gruppe `accountrelay`). Der Verbund
  liest sie vor jeder Verbindung (`--binding-file`), schreibt sie nie und zeigt sie nur vor, wenn sie für
  seinen eigenen Schlüssel gilt. Seinen öffentlichen Schlüssel legt er dem Konto-Dienst nach
  `/run/ultar/mesh/key.pub` (`--public-key-file`). Kein neuer Busaufruf, keine neue Busregel.
- **Auf der Leitung.** Neuer Rahmen `bind { device, proof }`, nur im schon aufgebauten Noise-XX-Kanal:
  nach `hello` an ein gekoppeltes Gerät und direkt nach dem Koppeln. Geprüft wird gegen den statischen
  Schlüssel, den die Gegenstelle in genau diesem Handshake bewiesen hat – eine in einen anderen Kanal
  kopierte Beglaubigung gilt dort nicht. Ein Fremder im Netz erfährt den Geräteschlüssel nicht (vor dem
  Koppeln wird er nicht gesendet). Ältere Fassungen lesen den Rahmen als `Unknown` und übergehen ihn.
- **Festhalten.** Der erste gültige Geräteschlüssel eines gekoppelten Geräts wird festgehalten
  (`<state>/peers.bound`). Anker ist das Koppeln mit dem sechsstelligen Code, nicht der Konto-Server.
- **Pflicht ab dann.** Ist für eine Gegenstelle ein Geräteschlüssel festgehalten, gilt sie auf jeder
  Verbindung ohne gültige Beglaubigung genau dieses Schlüssels als nicht gekoppelt: nichts wird
  angenommen, nichts gesendet, laufende Angebote, Abbild und Anrufe enden. Abgewiesen werden: fehlende
  Beglaubigung, fremder Geräteschlüssel, Beglaubigung für einen anderen Verbund-Schlüssel, abgeschnittene
  oder veränderte Beglaubigung. Zurück führt nur neues Koppeln mit dem Code (Rechte dann wieder Standard).
- **Ohne Konto.** Ein Gerät ohne Geräteschlüssel sendet nichts und koppelt und verbindet wie bisher.
- **Zurückgesetztes, entferntes, ersetztes Gerät.** Der Konto-Dienst löscht mit dem Geräteschlüssel auch
  die Beglaubigung; Gegenstellen mit festgehaltenem Schlüssel weisen das Gerät ab, bis neu gekoppelt ist.
  Abmelden allein behält Geräteschlüssel und Beglaubigung.
- **Übergang.** Die Datei `peers` behält ihr Format (sie ist in der Bus-Kodierung ohne Feldnamen
  geschrieben, ein neues Feld hätte alte Dateien unlesbar gemacht) – der festgehaltene Schlüssel liegt
  deshalb in der eigenen Datei `peers.bound`. Kopplungen von vorher gelten weiter; beim ersten Verbinden
  mit gültiger Beglaubigung wird der Schlüssel festgehalten. Ist `peers.bound` beschädigt, wird keine der
  gekoppelten Gegenstellen angenommen, bis neu gekoppelt ist (im Zweifel abweisen).
- **Tests.** `src/binding.rs` 3, `src/trust.rs` +2, `tests/binding.rs` 11 (zehn mit verdrahteten Knoten,
  einer über echte Sockets und den echten Noise-Kanal mit der Datei des Konto-Dienstes);
  `ultar-cloud` +2 (Format, Signatur), `ultar-accountd` `mesh_bind` 4 (schreiben, folgen, zurückziehen).
- **Offen.** (1) ~~Relais und Konto-Server verlangen die Beglaubigung noch nicht~~ – gebaut, siehe
  den folgenden Nachtrag. (2) Am echten Gerätepaar nicht erprobt; im Abbild sind nur
  die Dienstdateien vorbereitet (`services/mesh.toml`, `services/accountd.toml`), nicht gebaut und nicht
  gestartet. (3) Die Beglaubigung ist statisch (keine Frische, kein Ablauf): wer Verbund-Schlüssel **und**
  Beglaubigungsdatei vom Gerät kopiert, kann sich weiter ausweisen. (4) Wird die Datei zurückgezogen,
  endet eine schon stehende Verbindung nicht; erst die nächste wird abgewiesen. (5) Die Einstellungen
  zeigen ein abgewiesenes Gerät als „nicht gekoppelt“, ohne den Grund zu nennen.

## Nachtrag 04.12.2026 (2): Das Relais verlangt die Beglaubigung (OFFEN-PLAN 6.3, Server-Teil)

Bisher ordnete das Relais einen Verbund-Schlüssel dem Konto allein über die Relais-Marke zu: wer die
Marke erbeutet hatte, konnte einen beliebigen eigenen Schlüssel unter dem Konto eintragen. Jetzt:

- **Server** (`server/ultraos-server/src/mesh_binding.rs`, `verbund.rs`). Eintragen
  (`POST /v1/verbund/geraet`) und Anmelden am Relais (`/v1/verbund/relais`) verlangen im neuen Feld
  `beglaubigung` die Zeile der Beglaubigungsdatei (`ultar-device-mesh-v1 <Geräteschlüssel> <Signatur>`).
  Angenommen wird sie nur, wenn sie für genau den gesendeten Verbund-Schlüssel gilt (`verify_strict`,
  schwache Schlüssel und alles mit falscher Länge abgewiesen, höchstens 160 Byte) **und** ihr
  Geräteschlüssel ein aktives Gerät **dieses** Kontos ist – bei einer Geräte-Marke genau das Gerät der
  Marke. Sonst wird nichts eingetragen und keine Verbindung angenommen:
  `binding_required` (keine Beglaubigung gesendet) oder `binding_invalid` (alles andere); HTTP 403 mit
  `{"error":"<code>"}`, am Relais `{"typ":"fehler","text":"beglaubigung","code":"<code>"}`.
- **Kein Vertrauensanker.** Der Server bürgt weiterhin für nichts zwischen Geräten: ein über das Relais
  getroffenes Gerät ist nicht gekoppelt, der Code bleibt der Anker. Die Prüfung verhindert nur das
  Eintragen eines fremden Schlüssels mit einer erbeuteten Marke.
- **Entferntes oder ersetztes Gerät.** Seine Beglaubigung zählt nicht mehr (abgewiesen), sein Eintrag
  steht ab dem Entfernen nicht mehr in der Geräteliste und wird beim nächsten Eintragen/Anmelden
  irgendeines Geräts des Kontos gelöscht. Dasselbe gilt für Einträge von vor der Beglaubigung (niemand
  bürgt für sie); ein solcher Eintrag in einem fremden Konto hält den Schlüssel auch nicht mehr fest.
  Dafür merkt sich der Server je Eintrag das bürgende Gerät (`verbund_geraete.geraet`, Schema 4).
- **Verbund** (`src/relay.rs`). `Login::binding_file` (aus `--binding-file`): die Datei wird wie die Marke
  vor jeder Verbindung gelesen und im Anmelde-Text mitgesendet. Fehlt sie oder gilt sie nicht für den
  eigenen Schlüssel, meldet sich das Gerät **nicht** an (es wird nichts gesendet). Warum das Relais nicht
  steht, sagt `Relay::state()` / `Net::relay_state()`: `Offline`, `Online`, `NoToken`, `NoBinding`,
  `TokenRefused`, `BindingRefused`; der Dienst schreibt jeden Wechsel ins Protokoll
  (`mesh.relay_no_binding`, `mesh.relay_binding_refused`, …).
- **Kein Wiederholungssturm.** Netzfehler und abgewiesene Marke: wachsende Pausen wie bisher (1 s bis
  30 s). Abgewiesene Beglaubigung: kein neuer Versuch, bis sich Marke oder Beglaubigungsdatei ändern
  (einmal je Sekunde lokal gelesen), spätestens nach 10 Minuten.
- **Übergang.** Das Relais ist ohne Konto nicht nutzbar (die Marke kommt vom Konto), und wer angemeldet
  ist, hat einen Geräteschlüssel – deshalb ist die Beglaubigung Pflicht, ohne Schonfrist. Das Protokoll
  zwischen Verbund und Relais hat keine Versionsnummer; die Fassungen unterscheiden sich am Feld:
  ein alter Verbund sendet es nicht, bekommt `binding_required` und versucht es mit seinen bisherigen
  Pausen weiter (höchstens alle 30 s), bis er aktualisiert ist. Ein neuer Verbund an einem alten Server
  wird angenommen (der Server übergeht das Feld). Der alte Dienst `ultar-verbund` (v1) sendet keine
  Beglaubigung und wird vom neuen Server abgewiesen.
- **Eine Prüfung, drei Orte.** Signiert wird in `ultar-cloud`, geprüft im Verbund und im Server. Der
  Server ist ein eigener Arbeitsbereich ohne gemeinsamen Code mit den Geräte-Crates (wie schon bei den
  Transkripten in `identity.rs`), die Anordnung der Bytes steht deshalb dort noch einmal. Zusammen hält
  sie ein Referenzwert in den Tests aller drei Crates (Geräteschlüssel-Saat `[1; 32]`,
  Verbund-Schlüssel `[7; 32]`) und `server/cloud-e2e/tests/mesh_binding.rs` (der Geräte-Client signiert,
  der echte Server prüft).
- **Tests.** Server: `src/mesh_binding.rs` 3, `src/migrate.rs` +1, `tests/verbund_binding.rs` 5
  (gültig → eingetragen; fehlend, leer, fremdes Konto, unbekannter Geräteschlüssel, anderer
  Verbund-Schlüssel, abgeschnitten, verändert, zu lang, anderes Gerät als das der Marke → abgewiesen ohne
  Eintrag, je über HTTP und Relais; entferntes Gerät; Eintrag ohne Bürgen), `tests/accounts.rs`
  angepasst. Verbund: `src/relay.rs` +1, `tests/relay.rs` 3 (sendet mit und trifft sich; ohne Datei keine
  Anmeldung; Abweisung wird nicht wiederholt, neue Datei sofort). `cloud-e2e` `mesh_binding` 1.
- **Offen.** (1) Nicht auf den echten Server ausgerollt; dort gilt bis dahin die alte Regel. Reihenfolge:
  zuerst die Geräte (neuer Verbund läuft auch am alten Server), dann der Server – Schema 4 lässt kein
  Zurück auf das alte Binary zu (vorher sichern, `DEPLOY.md` §8). (2) Eine schon stehende
  Relais-Verbindung endet nicht, wenn ihr Gerät entfernt wird; erst die nächste Anmeldung wird
  abgewiesen. (3) Der Zustand des Relais steht im Protokoll und in `Relay::state()`, noch nicht in
  `MeshState` auf dem Bus – die Einstellungen zeigen ihn nicht. (4) `live_server.rs` (Prüfung gegen den
  echten Server) sendet die Beglaubigung, ist aber nicht gelaufen. (5) Die Beglaubigung bleibt statisch
  (siehe oben): wer Marke, Verbund-Schlüssel **und** Beglaubigungsdatei vom Gerät kopiert, kommt weiter
  hinein.

## Nachtrag 04.12.2026 (3): Jobs in a cell (OFFEN-PLAN 6.5)

A computing job of a paired device used to run with the rights of the mesh service. Now the mesh
never executes a program for another device: it asks the launcher, which builds a short-lived
cell for each job – the way an app's cell is built, with less in it.

| | |
|---|---|
| Who builds the cell | `ultar-launcher` (`src/jobs.rs`), over the bus: `launcher.job_run {job, program, args}` → `{end, code, output}`, `launcher.job_stop {job}`. Contract: `ultar_bus::messages::launcher` (`launcher_jobs.rs`). Only `system.mesh` may call (bus policy, and the pseudo method `launcher.jobs`) |
| What the mesh sends | a number of its own for the job, the program's bare name, the arguments. No path, no limit, no wish for a network – there is no field for one |
| Network | none: a network namespace of its own (its loopback only). A job cannot ask for more; there is no "network for jobs" yet |
| Files | read-only: the system view every app sees and the jobs folder at `/app`. No file area of the person, no data directory (an empty directory of the launcher the job cannot enter), no socket directory (no bus, no compositor, no sound). Writable: the private `/tmp` of the cell, in memory, bounded (`tmp_mb`), gone with the cell |
| Identity | a user of its own per place (`uid_first` + place; `ids.toml` `[ranges] jobs = 50000-50015`), no supplementary group, every kernel right dropped, no new privileges |
| Limits | memory group `cells/job-<place>` with `memory.max` and `pids.max`; time limit `seconds` (at most 600) – then the cell is ended; at most `max_running` cells at once (more are refused, the asking device tries elsewhere) |
| End | the answer goes out when the group is empty; what the program left running went with its cell. A group that does not empty keeps its place: nothing is started beside a leftover. A launcher that starts again ends the cells of its previous run by their groups |
| No cell | every isolation feature is required strictly (`accept_missing` does not count): without ids, cell, groups or the network namespace – and without `[jobs]`, without the program in the folder, with a folder or program others may write – the call fails and the mesh answers `JobRefused`. A job is never run without a cell instead |
| The asking device leaves | link down, or the mesh switched off: the mesh calls `job_stop`, the cell is ended, the result is neither sent nor remembered (a job of the same id asked later runs anew) |
| Result | as before: `JobDone {id, code, output}` – `code` only from a program that ended by itself; ended by a limit, a signal or a stop: `None`. Output: standard output, line by line, at most 16 KiB |

Configuration: `launcher.toml` `[jobs]` (`programs`, `uid_first`, `max_running`, `memory_mb`, `pids`,
`tmp_mb`, `seconds`) and `--jobs DIR` of the mesh service, which must name the same folder (the mesh
looks there before it asks; the launcher runs only what is in its own). **Shipped: nothing is lent.**
The launcher's table is there, but the mesh service starts without `--jobs` and nobody makes
`/data/ultar/jobs`; lending needs the owner's decision, the folder (root's, not writable by others)
and the right "compute" for the paired device.

Tests – what ran, and where:

* `ultar-launcher/tests/jobs.rs` (10; **Linux, as root, with a group tree of the kernel** – elsewhere
  each test says "NOT CHECKED" and checks nothing): result comes back; a file of the host every user
  may read is not there, nothing is writable but `/tmp`, user 50000, second process of its own
  process space, only `lo`, no `/areas`, no `/run`; the time limit ends the cell; a job over its
  memory limit is ended; what a job leaves running ends with its cell; stop by its caller only, and
  by the shutdown; places are bounded; what is not a closed regular file of the folder is refused;
  over a real broker only an identity with `launcher.jobs` runs and stops jobs; and – everywhere –
  without a cell the job is refused and does not run bare.
* The same 10 **on the Ultar kernel** (device .70, 2026-12-04; the test program and the launcher
  built static, copied to `/tmp`, run as root with `ULTAR_TEST_HELPER=<the copied launcher>
  ULTAR_JOBS_TREE=/sys/fs/cgroup`): **9 pass, 1 fails on one line.** Real there: the probe answers
  cell + net + device binds + barrier (87), the group `cells/job-<place>` is made and removed, user
  50000, second process of its own process space, nothing writable but `/tmp`, the host's file not
  readable, no `/areas`, `/run`, `/home`, `/etc`; time limit, memory limit, leftover processes,
  stop, shutdown, places, the bus rule. Not there:
  * `a_job_reaches_nothing_outside_its_cell` fails at "only `lo`": the kernel's `/proc/net/dev`
    lists the host's interfaces to every process (`kernel/ultar-kern/src/net.rs` `dev_text`,
    `procfs.rs` `"dev"`), whatever its network namespace, and never `lo`. The isolation itself
    holds – a process after `unshare(CLONE_NEWNET)` on the device: `127.0.0.1:<host port>`
    `ECONNREFUSED`, a LAN address `ENETUNREACH`, both reachable before. What the kernel lacks: the
    list per namespace (`lo` alone in a namespace of its own). The assertion stays as it is.
  * the link in the jobs folder is not checked there (the test says so): the kernel lets the host
    make a link only in a tmpfs (`isolation/calls.rs` `sys_symlink`), `/tmp` of the device is none.
    The rule itself is checked on Linux (here and in `src/jobs_tests.rs`).
  The first run on the device had failed in 9 of 10 with `Platform(Cell)`: the test program asked
  the launcher binary at the path of the machine that built it, which the device does not have –
  no probe, so "no cell", and the job was refused as it must be. Not a fault of the cell or the
  kernel. Since then a probe without an answer says why (`launcher.probe_failed` with `step` and
  `errno`), and `launcher.job_ended` names the step a cell did not get past (`step`, `errno`).
  Still not run on the device: the launcher and the mesh as the real services on the real bus.
* `ultar-launcher/src/jobs_tests.rs` (6): the table's bounds, the answer per kind of end, the folder
  rule, the output bound, the isolation features, the shipped files (ids range, policy).
* `ultar-mesh/tests/job_cell.rs` (2; two runtimes on real sockets, a stand-in for the launcher's
  cells): no cell and "cannot build one" → refused, the asking device computes itself; with cells
  the result comes from the lending device; the asking device leaves → its cell is stopped, nothing
  remembered.

Not proven:

* **The Ultar kernel.** Nothing of this ran in QEMU or on a device: building the cell there, the
  group below `cells/` (the kernel puts a new cell into `cells/cell-<pid>` by itself – how that meets
  the group the launcher moves stage 1 into is unseen), the end at the memory limit, `cgroup.kill`.
* **Mesh and launcher together** as two real services on the real bus (each side is tested against
  the contract, not against the other).
* Linux only: a job over its memory limit may swap instead of being ended (no swap limit is set;
  the test switches swap off for its own group tree; the Ultar kernel has no swap).
* A job's processor time is not bounded apart from the time limit (no `cpu.max`).

## Nachtrag 04.12.2026 (4): Files through the launcher (OFFEN-PLAN 6.1)

In the image the person's file areas (`/data/ultar/areas`) are reachable for the launcher only, so the mesh
could neither read a file to send nor put a received one where Files shows it. Now, with `--files launcher`
(shipped in `services/mesh.toml`), the mesh still reaches no folder – it gets **open descriptors** over the
bus (`src/file_gate.rs`; launcher side `ultar-launcher/src/handover.rs`; bus rule `pass_fd`,
`docs/integration/ultar-bus.md`).

| | |
|---|---|
| Sending | **Since 05.12. only against a ticket** (section "A file is sent only when the person chose it" at the end; on 04.12. the mesh named any place). The person chooses the file, the launcher opens it `O_RDONLY` – a regular file of one of the person's areas (not the trash), every folder on the way opened one name at a time with `O_NOFOLLOW`, at most 4 GiB – and answers with the descriptor and the name. Anything else: no file, the send ends as "nothing to send" |
| Receiving | Only after the person accepted (unchanged): `launcher.file_receive { name, size }` makes a hidden part file in the **downloads** (`.ultar-part-<n>`, `O_CREAT \| O_EXCL`, mode 0660, the person's files group) and answers with a write-only descriptor and a ticket. The mesh writes the pieces and checks size and SHA-256 as before, then `launcher.file_keep { ticket, keep: true }`: the launcher checks the size again and gives the file a free name (`name`, `name (2).ext`, …) – it takes the name by making it (`O_EXCL`) and moves the part file onto its own empty file, so nothing is ever replaced and a link under that name is not followed. The answer is the `files://downloads/…` URI, which is what is opened |
| Ended early | Declined: nothing is made. Wrong hash, cancelled, silence, link down, the transfer dropped for any other reason: `file_keep { keep: false }` removes the part file. A launcher that starts removes part files of its previous run; one nobody ended is removed after 24 hours |
| Names | checked twice: `transfer::safe_name` in the mesh, `file_name_ok` in the launcher (one path part, not hidden, no control character, at most 120 characters) |
| Bounds | 4 GiB per file, 8 files being received at once (more: refused) |
| Who may | `launcher.file_send`, `file_receive`, `file_keep` and the pseudo method `launcher.files`: `system.mesh` only. The descriptor is passed by the launcher (`pass_fd` in its rule); the mesh has no `pass_fd` |

What the mesh can do with it: read the one file it named, or write the one new file. It cannot list, cannot
open a neighbour, cannot write to a file that exists. What it could still do on 04.12. – closed on 05.12., see the section at the end: **name any file of the person's
areas for reading** – the launcher cannot know which file the person meant, it only refuses what is no file
of the areas. That is as much as `--share` gave over the shared folders and less than access to the areas;
closing it needs the choice itself to arrive as a descriptor (Files, or the picker, passing the open file to
`mesh.send_file`) – done 05.12. with a ticket for the open file instead of the descriptor itself.

Tests (04.12., Linux x86-64, green):

* `ultar-mesh/tests/files_gate.rs` (4): two paired nodes; on each device a real broker with the launcher's
  real hand-over code behind it and its own areas. A 100 000-byte file goes from one person's documents into
  the other's downloads, under a free name beside an older file of the same name, nothing before the yes;
  a link, a folder, `..`, a path outside the areas (even inside the old shared folder) is not sent; without
  `pass_fd` on the sending side nothing is offered, on the receiving side the accepted offer fails and no
  file shows; declined or broken off: the downloads are empty again.
* `ultar-launcher/tests/handover.rs` (7): the descriptor is read-only (writing fails) or write-only (reading
  fails), is no folder (`openat` through it fails), the refusals, the bounds, the free name.
* `cargo test -p ultar-mesh` whole: 137 tests, 0 failed.

Not proven / open:

* **Not on the Ultar kernel, not in an image, not on a device.** There: `openat` with `O_NOFOLLOW`,
  `O_EXCL`, `fchown` to the files group, `renameat` in the areas, and `SCM_RIGHTS` between launcher and mesh
  through the real broker.
* **The real two services together.** The launcher's code and the mesh's code met in the tests on real
  brokers, but not `ultar-launcher` and `ultar-mesh` as processes; `--files launcher` itself (the flag and
  `MeshService::start`) is covered by no test.
* Nobody offers "send to device" for a file in a surface yet (05.12.: Files has the command and the logic,
  no menu entry – section at the end); `mesh.send_file` is called by the helper and by that command.
* The place in a file (`#line=…`) is not carried into the `files://` URI of a received file.
* If the broker drops the launcher's answer (a policy without `pass_fd`) or the mesh dies while receiving, the hidden part file stays until
  the launcher's next start or 24 hours.
* The administrator's rule (`launcher.*`) includes `launcher.files`.
* Large files are still hashed on the service loop.

## Nachtrag 04.12.2026 (4): the kernel lists a namespace's own interfaces (OFFEN-PLAN 6.5 a)

Branch `offen/kern-fd`. In a network namespace of its own `/proc/net/dev` now shows `lo` only (before:
every card of the device with its counters, never `lo`); see `docs/integration/zell-netz.md`. `tests/jobs.rs`,
built static, on the kernel in QEMU with `ULTAR_TEST_HELPER` and `ULTAR_JOBS_TREE=/sys/fs/cgroup`: 10 of 10
(before 9; `a_job_reaches_nothing_outside_its_cell` failed at "only `lo`"). Not run on a device.

## Nachtrag 05.12.2026: A file is sent only when the person chose it (branch `offen/apps-auswahl`)

Until now the mesh could ask the launcher for **any** file of the person's areas (`launcher.file_send { place }`);
whether the person chose it nobody checked, and an app could name any file as its activity. Now:

1. **The choice** is made in one of two places, both of them the Files window:
   * "Send to device" in Files: Files calls `launcher.file_ticket { place, service: "system.mesh" }`. Only
     `app.files` may (bus rule, and the pseudo method `launcher.choice` beside it, so a rule that names the
     call by mistake makes nobody a speaker for the person).
   * the picker: `launcher.pick_ticket { service, start }` – the launcher starts the Files window as for
     `launcher.pick`, and the caller gets a ticket instead of a descriptor: it never holds the file. Only
     `system.agentd` may (the helper's tool `send_file` no longer takes a path).
2. **The ticket** (`ultar-launcher/src/handover.rs`, `Handover::ticket`/`issue`): the launcher opens the file
   at that moment (`O_RDONLY`, the same walk without links as before) and keeps the **open file** under 32 hex
   digits from the kernel's random bytes. It is bound to that file – not to its name: what is put under the
   name afterwards is not sent – and to the service named; good once; 60 seconds (`TICKET_SECONDS`); at most
   16 wait at once (`MAX_TICKETS`). A ticket is made only for a service that holds `launcher.files`, and
   never for the caller itself.
3. **Sending**: `mesh.send_file { device, ticket }` → the mesh's file gate → `launcher.file_send { ticket }`.
   The launcher hands over the kept descriptor if the ticket exists, is the caller's and not too old – and
   removes it. `file_send` takes **no place any more**; a place, an unknown, a used, an old or another
   service's ticket all give nothing.
4. **Activities**: an app's `mesh.set_activity { file }` is a plain place. With the file gate (as shipped) it
   opens nothing any more: handing over an activity that carries a file ends as "nothing to hand over"
   (`SendOutcome::NoActivity`). Activities without a file (a web page, a place in an app) are untouched.

**"Send to device" in Files** (`apps/ultar-files`): `App::send_targets` lists the devices that are paired,
connected and keep files (`mesh.state`); `App::send_to_device(device)` offers the one selected plain file by
the way above and says in a notice whether the device was asked. A picker window sends nothing.
**There is no menu entry**: `docs/DATEIEN-EXPLORER-PLAN.md` plans "Senden an ▸ … Verbund-Gerät" for the
context menu, but its boards (stage D0) are not approved, and the one board that shows sharing
(`design/boards/b9.py`, "Weitergeben") is the shell's sheet on a phone, not a Files menu. So only the command,
its logic, the bus rule and tests are built; nothing new is visible.

Bus policy: `app.files` – `launcher.file_ticket`, `launcher.choice`, `mesh.send_file`, subscribe `mesh.state`;
`system.agentd` – `launcher.pick_ticket`; `system.mesh` unchanged (it has neither ticket call).

Tests (05.12., Linux x86-64, green):

* `ultar-launcher/tests/handover.rs` (11): without a ticket nothing (a place, an empty or made-up ticket);
  a ticket made for another service nothing; the file under the name was swapped after the choice – the chosen
  one is sent; a second use nothing; after its time nothing (`a_ticket_whose_time_is_over_gives_nothing`);
  no ticket for a folder, the trash, a path outside; 16 at once; the picker's ticket (no descriptor for the
  asker, cancelled, a folder); an app cannot redeem, neither an app nor the mesh can make one.
* `ultar-launcher` unit test on the shipped policy: only the mesh sends, only Files speaks for the choice, no
  ticket for a service that may not send or for the caller itself.
* `ultar-mesh/tests/files_gate.rs` (5), two devices with real brokers and the launcher's real code: the file
  the person chose in Files arrives; the mesh naming a place, an activity with a file, another service's
  ticket send nothing; a ticket is good once.
* `ultar-files`: `tests/send.rs` (2) and one unit test of the device list. `ultar-busd` `policy_tests.rs`:
  who may make, redeem and pass on a ticket. `cargo test -p ultar-mesh -p ultar-agentd`: green.

Counter-checks (each fault built in, the named test red, then taken back):

| Fault | Test that went red |
|---|---|
| `Handover::send` does not compare the service | `a_file_is_sent_only_against_the_ticket_of_the_persons_choice` |
| `Handover::send` keeps the ticket after use | the same |
| tickets never expire | `a_ticket_whose_time_is_over_gives_nothing` |
| `Purpose::Edit` opens without `O_NOFOLLOW` | `to_edit_an_app_gets_exactly_the_chosen_existing_file_for_reading_and_writing` |
| a ticket may be made for the caller itself | `by_the_shipped_policy_only_the_mesh_sends_and_only_files_speaks_for_the_choice` |
| `app.editor` gets `launcher.file_ticket` in the shipped policy | `a_ticket_for_sending_a_file_is_made_for_the_persons_choice_and_redeemed_by_the_mesh` |
| every app (`app.*`) may call `launcher.pick` in the shipped policy | `open_files_come_from_the_launcher_alone_and_only_with_three_answers` (now `…_with_four_answers`) |
| a picker window of Files may send | `a_picker_window_sends_nothing` (`ultar-files/tests/send.rs`) |
| the mesh opens a path itself when the gate refuses | `the_mesh_sends_nothing_the_person_did_not_choose` (`ultar-mesh/tests/files_gate.rs`) |

**Not proven / open:**

* **Not on the Ultar kernel, not in an image, not on a device**; launcher, mesh, Files and helper not together
  as real processes.
* Handing over an activity with a file did not work with tickets alone – **closed, next section** (the
  only app that reported a file as a place was the spreadsheet app; the reader, the document app and
  Files reported an address without a file).
* The helper's `send_file` now waits for the person in the Files window (up to ten minutes); how the helper
  shows that it waits was not looked at, and no test drives the tool against a real launcher.
* No menu entry for "Send to device" (no approved board); several files at once, a folder and a drive are
  not sent.
* Files itself is trusted to report the person's choice (as it is for `files.picked`); it is still not
  drawn in the compositor's trusted frame.
* Without the gate (`--files launcher` not given, not shipped) the mesh opens paths in its shared folders as
  before; the field of `mesh.send_file` is then such a path.
* The administrator's rule (`launcher.*`) includes `launcher.choice` and `launcher.files`; it still cannot
  make a ticket for itself.

## Nachtrag 05.12.2026 (2): The open file travels with the activity

"Continue on another device" for a document is the person's gesture on a file they already chose – it is
open in the app. The mesh still names no file, and neither does the app:

1. **The app offers** the saved file it shows: `launcher.file_offer` with its open descriptor as the proof
   (`docs/integration/file-picker.md`, last section). The answer is an offer id; the app reports it as the
   activity's file: `mesh.set_activity { app, title, uri, file: <offer> }`. `editor`, `doc`, `sheet`, `pdf`
   do this (the editor reports an activity for the first time; `sheet` offers only while there are no
   unsaved changes, the others offer the saved state). Files reports the folder it shows, without a file,
   as before.
2. **The person hands over**: the shell (desktop and phone) and the helper's `continue_on` call
   `launcher.file_offer_arm` and then `mesh.handoff_send` as before.
3. **The mesh** passes the activity's file to its gate, `launcher.file_send { ticket: <offer> }`. The
   launcher hands the file over if the offer is the mesh's and the person just asked – once per gesture,
   within 60 seconds. On the other device nothing changed: asked there, received into the downloads under
   a free name, opened with `launcher.start` in the same app or the opener.

What the mesh can reach now: a file an app shows and offered, in the minute after the person's gesture, once.
What an app can make travel: a file the person chose for it, never another. A place or a made-up id as the
activity's file sends nothing (`NoActivity`), with or without the gesture.

Tests (05.12., Linux x86-64, green): `ultar-mesh/tests/files_gate.rs` now 7, two paired nodes, on each a real
broker with the launcher's real code: `the_file_open_in_an_app_goes_with_its_activity_when_the_person_hands_over`
(the editor gets the file from the picker – the test is the Files window –, offers it through
`ultar_pick::offer`, nothing before the gesture, then the 60 000 bytes arrive in the other device's downloads
and are opened by their `files://downloads/…` URI; a second send without a new gesture: nothing) and
`an_app_gets_no_offer_for_a_file_it_was_not_handed` (a file of the areas nobody chose for it, a file outside,
a folder, a device; a named place or a made-up id as the activity's file). `cargo test -p ultar-mobile
-p ultar-desktop -p ultar-agentd`: green.

Counter-checks (fault built in, test red, taken back):

| Fault | Test that went red |
|---|---|
| the descriptor's device and inode are not compared | `an_app_offers_only_a_file_the_person_chose_for_it_…` (launcher), `an_app_gets_no_offer_for_a_file_it_was_not_handed` (mesh) |
| an offer goes without the person's gesture | `an_app_offers_only_…` |
| the gesture is not used up | `an_app_offers_only_…` |
| a file chosen for one app counts for every app | `an_app_offers_only_…` |
| `file_discard` removes a file that is not empty | `a_new_file_the_app_does_not_want_is_removed_while_it_is_empty` |
| a save that was given up replaces the file all the same | `saving_into_a_file_handed_over_replaces_it_whole_or_not_at_all` |
| `Kept::save` writes in place when the launcher refuses | `an_app_saves_through_the_launcher_and_a_refused_save_leaves_the_file_whole` |
| every app may say "the person asked" (policy) | `an_app_proves_its_file_by_descriptor_and_only_the_shell_and_the_helper_let_it_go` |

**Not proven / open:**

* **Not on the Ultar kernel, not in an image, not on a device; not with the real apps, shell, launcher and
  mesh as processes together.** The end-to-end test drives the mesh node and the launcher's code; the
  shells' one added call is covered by their existing tests only in that nothing broke.
* The phone shell sets its own activity (app and title, no file) right before it hands over
  (`ultar-mobile/src/program/bus.rs`, as before): from the phone the app's offered file does not travel
  until the phone shell passes the app's activity on. Not changed here.
* The dialog on the receiving side and what the browser and Ultar Office report (6.4) are untouched.
* Unsaved changes do not travel (`editor`, `doc`, `pdf` offer the saved file; `sheet` offers nothing
  while there are changes). The place in the file is still not carried into the received file's URI.
* The gesture arms the next offer the mesh redeems, whichever app made it; the mesh redeems the one of the
  activity in front. An offer stays until the launcher restarts (it is a place, no open file).
* An app asks the launcher on its window's thread when it shows another file (at most 300 ms).
