# Dienste: gebündelt und nur bei Bedarf

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (`updated` merkt sich seinen Zustand, Zweig `offen/w3-kern`) / 23.12.2026 (Zahl der Dienste) / 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (Messung 02.12.2026, server3); Wecken und Schlafen der Dienste am Gerät ungeprüft (`docs/OFFEN-PLAN.md` 1.2b, 3.6)

Vorgabe des Inhabers (02.12.2026): Das System hält nicht viele Dienste im Hintergrund bereit. Es startet, was die Person
gerade braucht. Verwandte Dienste gehören in ein Bündel; ein **Hauptdienst** ruft seine **Unterdienste** – so geht das
System strukturiert vor und sein Handeln bleibt nachvollziehbar.

## Regeln für jeden neuen Dienst

1. **Kein Dauerläufer ohne Grund.** Ein Dienst läuft nur dauernd, wenn ohne ihn Start, Anmeldung, Bild, Ton, Netz oder
   Sicherheit nicht gehen. Alles andere steht in seiner Dienstdatei mit `manual = true`.
2. **Ein Hauptdienst je Bündel.** Unterdienste sind von außen nur über ihren Hauptdienst oder eine eigene Bus-Regel
   erreichbar und haben keine Rechte, die der Hauptdienst nicht braucht.
3. **Aufruf weckt, Ruhe beendet.** Der Unterdienst nennt in seiner Dienstdatei, was ihn weckt (`wake = ["call:<name>"]`)
   und nach wie viel Ruhe er geht (`idle_stop`). Niemand schaltet von Hand: der Vermittler behält den Aufruf, der
   Dienstverwalter startet, der Dienst geht selbst ([adr-wecken-und-ruhe.md](adr-wecken-und-ruhe.md)). Fehlt der
   Unterdienst auf dem Gerät, sagt der Hauptdienst das („kann hier nicht lesen“).
4. **Was gebraucht wird, bleibt.** Ein Dienst, der etwas für jemanden hält (Tonstrom, Mikrofon, Verbindung,
   Benachrichtigung – auch für ein fremdes Programm), sagt das (`in_use`) und wird nicht beendet.
5. **Nachvollziehbar.** Jedes Wecken steht im Journal des Dienstverwalters mit dem, der rief
   (`wake ocrd by=system.captured service=ocr`), jedes Gehen im Protokoll des Dienstes (`svc.leave`); `init.status`
   zeigt, was läuft.
6. **Keine Frage ohne Gegenüber.** Ein Hauptdienst bietet eine Fähigkeit nur an, wenn es das Gerät oder Programm dazu
   gibt (keine Kamera → kein Kameradienst, keine Nachfrage).

## Stand

| Bündel | Hauptdienst | Unterdienst | Stand |
|---|---|---|---|
| Sehen | `captured` (Bildschirmfoto) | `ocrd` (Texterkennung) | **gebaut 02.12.**: `wake = ["call:ocr"]`, `idle_stop = 120`; `captured` ruft nur noch. Mit echtem Vermittler und echtem `ocrd` geprüft, am Gerät ungeprüft |
| Person | – | `calendard` (Kalender) | **gebaut 02.12.**: `wake = ["call:calendar"]`, `idle_stop = 60`. Mit echtem Vermittler und echtem Dienst geprüft (auch: der weckende Aufruf kennt schon, wer vorn ist) |
| Person | – | `contactsd` (Kontakte) | **gebaut 02.12.**: `wake = ["call:contacts"]`, `idle_stop = 60`; eigener Nutzer 847 und eigene Bus-Identität `system.contactsd` (seit die Gruppengrenze des Kerns 48 ist). Mit echtem Vermittler und echtem Dienst geprüft (`ultar-contactsd/tests/woken.rs`), unter `ultar-init` ungeprüft |
| Sehen | – | `captured` selbst | **gebaut 02.12.**: `wake = ["call:capture"]`, `idle_stop = 60` |
| Helfer | – | `llmcloud` | **gebaut 02.12.**: startet mit dem System (sagt einmal, ob ein Cloud-Modell nutzbar ist), schläft nach 120 s Ruhe, `call:llmcloud` weckt |
| Helfer | `llmbus` | `llm` (Sprachmodell) | schon so (schaltet nach der Einstellung „Assistent“), aber nach der **Einstellung**, nicht nach dem Gebrauch |
| Kamera | `foreign` (ruft `camera.prepare` nur für eine erlaubte Android-App) | `camerad` (Kamera für Apps aus anderen Systemen) | **gebaut 02.12.**: `wake = ["call:camera"]`, `idle_stop = 30`, bleibt solange jemand verbunden ist (`in_use`). Mit echtem Vermittler und echtem Dienst geprüft (bleibt über die Ruhezeit, geht danach von selbst), Wecken über den Dienstverwalter und am Gerät ungeprüft. Die Kamera-App liest weiter selbst, solange ihr Fenster offen ist |
| Helfer | `agentd` (startet über `launcher.start`, Rolle `Service`) | `ultar-office-agent` (Dienst `office` in der Zelle von Ultar Office) | **gebaut 03.12.**: `restart = "never"`, geht selbst nach 120 s Ruhe; der Helfer lässt ihn bei Bedarf starten. Der Starter kennt für App-Dienste kein Wecken durch Aufruf und startet ihn deshalb zusätzlich einmal nach der Anmeldung. Mit echtem Vermittler und Ersatz-Starter geprüft, unter `ultar-launcher` ungeprüft |
| Papier, Aufgaben | – | `docsignd`, `printd`, `taskd` | `wake = ["call:docsign"]`, `["call:print"]`, `["call:tasks"]`; `idle_stop` 60, 120, 60 s (Dienstdateien, 23.12.2026) |

Neun der 68 Dienstdateien haben damit ein `wake` (23.12.2026), alle mit `call:`. Die Auslöser `topic:`, `path:` und `timer:`
sind gebaut und geprüft, aber von keinem ausgelieferten Dienst benutzt.

**Warum `updated` noch kein Zeitgeber-Dienst ist (geprüft am Code, 23.12.2026):** Er hielt drei Dinge nur im Speicher, die nach
dem Schlafen falsch wären: ob das Netz getaktet ist (`update.network`; unbekannt gilt als getaktet, die automatische
Aktualisierung bliebe also aus), welche Datenträger er schon angeboten hat (jedes Wecken böte denselben Stick neu an) und
dass eine Fassung bereitliegt. **Seit 24.12.2026** legt er sie ab
(`ultar-update/src/runstate.rs`, dazu die Zahl der Anfragen ohne Rechte): in `/run/ultar/updated` (`--run-dir`), nicht auf der
Platte – nach einem Systemstart kann das Netz ein anderes sein. Fehlt noch: der Dienst selbst muss in Ruhe gehen können
(er benutzt den Baukasten `ultar-svckit` nicht, also `Client::release` von Hand), dann `wake =
["call:update", "timer:1h", "topic:volumes.state"]` und Schlafen nur in der Ruhephase, nie während Laden, Schreiben oder
Probestart. Gewinn: 4,9 MB.

## Dauerläufer heute (38) und Vorschlag

**Bleiben dauernd (Grundlage):** `bus`, `logd`, `devd`, `seat`, `authd`, `sessiond`, `settingsd`, `launcher`,
`compositor`, `displayd`, `powerd`, `netd`/`net`, `audiod`, `notifyd`, `updated` (könnte ein Zeitgeber werden).

**Vorschlag: bei Bedarf, je unter einem Hauptdienst** (noch nicht umgesetzt – jeder Punkt ist ein eigener, zu
prüfender Schritt):

| Bündel | Hauptdienst | wird Unterdienst | Auslöser |
|---|---|---|---|
| Helfer | `agentd` | `llm`, `llmcloud`, `voiced` (Grenze 3 G!) | erste Frage; „Hey KM“ nur, wenn eingeschaltet |
| Sehen | `captured` (selbst bei Bedarf) | `ocrd`, `screend` | Bildschirmfoto, Text lesen, Fernansicht |
| Verbund | `mesh` | `screend`, `verbund` | ein gekoppeltes Gerät meldet sich |
| Telefon | `call` | `ril`, Modem | nur Geräte mit Mobilfunk; Anruf |
| Geräte | `devd` | `btd`, `volumed`, `fingerabdruck`, `gnss`, `osk` | Bluetooth an, Datenträger gesteckt, Fingerabdruck eingerichtet, Ortung gefragt, Berührbildschirm ohne Tastatur |
| Person | `sessiond` | `accountd`, `calendard`, `mediad`, `foreign` | Konto-Einstellungen offen, Kalender geöffnet, etwas spielt, fremdes Programm installiert |

## Befund 02.12.: wo der Speicher wirklich liegt

Vor dem Umstellen nachgesehen (Quelltext, nicht gemessen):

- `llm` lädt das Modell erst bei der ersten Frage und **entlädt es selbst** nach Ruhe (Handy 300 s, Rechner 1800 s) oder
  unter Speicherdruck (`ultar-llm/src/service.rs`). Der große Speicher ist dort also schon „bei Bedarf“.
- `voiced` ist ohne Einschalten aus; `whisper` und eSpeak sind eigene Prozesse, die nur für eine Aufnahme starten und
  nach Ruhe enden. Die 3-G-Grenze ist die Obergrenze für diesen Fall, kein Dauerverbrauch.
- `audiod` und `notifyd` (je 16 M Grenze) werden nicht nur über den Bus erreicht (Tonströme über eigenen Sockel,
  Benachrichtigungen liegen im Speicher): sie bleiben Grunddienste; schlafen könnten sie erst mit einem `path:`-Auslöser
  bzw. mit abgelegten Benachrichtigungen.
- Zuletzt veröffentlichte Zustände (behaltene Themen) bleiben im Vermittler, auch wenn der Dienst gegangen ist – ein
  schlafender Dienst nimmt der Oberfläche also nichts weg.

Folge: Was bleibt, sind viele kleine Dauerläufer (je wenige MB) und ihr **regelmäßiges Aufwachen** (z. B. `llmbus` alle
10 s). Welche davon sich lohnen, entscheidet eine Messung im gestarteten System (Speicher und Aufwachen je Dienst), nicht
die Vermutung. Erst messen, dann je Dienst umstellen.

## Messung 02.12. am Gerät (server3, Ultar-Kern, 90 s nach dem Start, Anmeldebild)

Belegt gesamt: **310 MB** (MemTotal − MemFree), 37 Prozesse, Summe ihrer Arbeitsspeicher 191 MB, Last 0.00.
Aufwachen je Prozess ist am Ultar-Kern noch nicht messbar (`/proc/<pid>/status` hat keine Kontextwechsel, `stat` keine
Rechenzeit) – das fehlt dem Kern.

| Gruppe | Prozesse | MB |
|---|---|---|
| Bild und Oberfläche | `compositor` 32,6 · `desktop` 25,3 · `lock` 20,5 · `sysdialog` 9,2 | 87,6 |
| Grundlage | `logd` 8,5 · `busd` 6,2 · `settingsd` 5,0 · `devd` 3,3 · `launcher` 3,2 · `init` 3,0 · `netd` 2,8 · `audiod` 2,4 · `devd-seat` 2,4 · `authd` 2,3 · `displayd` 2,3 · `sessiond` 2,3 · `notifyd` 2,2 · `powerd` 2,2 | 48,1 |
| könnte schlafen | `updated` 4,9 · `mesh` 4,2 · `accountd` 3,9 · `calld` 3,9 · `llm-cloud` 3,5 · `foreign` 2,9 · `agentd` 2,4 · `voiced` 2,3 · `mediad` 2,3 · `btd` 2,2 · `volumed` 2,2 · `captured` 2,2 · `screend` 2,1 · `llm-bus` 2,1 · `calendard` 2,1 | 43,2 |
| Entwicklerzugang | `sshd` 4,2 | 4,2 |

Lesart: Das System ist schon leicht. „Bei Bedarf“ bringt bei den kleinen Diensten höchstens rund **43 MB (14 %)**; dazu
`sysdialog` (9 MB, nur für einen Dialog nötig) und `lock` (20 MB, nur gesperrt/angemeldet-aus nötig) – zusammen bis
etwa **70 MB**. Reihenfolge nach Ertrag und Risiko: `sysdialog` → `lock` → `calld` (kein Mobilfunk am Gerät: gar nicht
starten) → reine Aufruf-Dienste (`accountd`, `llm-cloud`, `captured`, `screend`, `calendard`, `mediad`) → Dienste mit
Geräte-Auslöser (`btd`, `volumed`, `mesh`, `updated`: brauchen `path:`/`topic:`/`timer:`).

## Bewusst wach

- **`calld`** bleibt: Es hält die Verbindung für eingehende Anrufe über die Ultar-Rufnummer und ist der Weg, über den
  Programme (auch fremde, z. B. ein Nachrichten-Programm) Anrufe melden. Ein Telefondienst, der schläft, verpasst Anrufe.
  Schlafen dürfte er erst, wenn weder Konto noch Mobilfunk noch ein solches Programm da ist – und dann über einen
  Auslöser, der beim Anmelden des Kontos weckt.
- **`lock`** bleibt die ganze Sitzung verbunden (Sicherheit: eine gesperrte Sitzung ohne Sperrbild ließe sich nie
  entsperren).
- **`audiod`, `notifyd`, `netd`**: Grunddienste (siehe Befund).

## Regel für Dienste, die geweckt werden

Der Baukasten abonniert **zuerst** die Themen und meldet **dann** den Namen an; was die Themen schon gesagt haben
(behaltene Zustände wie „wer ist vorn“), ist verarbeitet, bevor der erste Aufruf beantwortet wird. Ohne das beantwortete
ein gerade geweckter Dienst den weckenden Aufruf unwissend (Prüfung `ultar-calendard/tests/woken.rs`: vorher „niemand
vorn“). Einstellungen sind kein behaltenes Thema: ein Dienst, der sie braucht, liest sie beim Start.

## Was dafür noch fehlt

1. **Gebaut (02.12.):** Aufruf weckt Dienst, Ruhe beendet Dienst – allgemein in Vermittler, Dienstverwalter und
   Baukasten ([adr-wecken-und-ruhe.md](adr-wecken-und-ruhe.md)).
2. **Messen** (Speicher und Aufwachen je Dienst im gestarteten System), dann nach Ertrag umstellen: zuerst reine
   Aufruf-Dienste, dabei regelmäßiges Nachsehen durch Ereignisse ersetzen. Halter (`in_use`) dort füllen, wo ein Dienst
   etwas für jemanden hält (`mediad`, `foreign`, `netd`).
3. **Gebaut (03.12.):** die Auslöser `topic:` (z. B. gekoppeltes Gerät meldet sich), `path:` (Gerät gesteckt), `timer:` (`updated`) –
   [adr-wecken-und-ruhe.md](adr-wecken-und-ruhe.md) Abschnitt 1. Offen: die Dienste selbst umstellen (`btd`, `volumed`, `mesh`,
   `updated`, `screend`, `mediad`, `sysdialog`) – je Dienst nach Messung, mit Halter (`in_use`).
4. **Leichtschlaf für Programme** (fremdes Nachrichten-Programm meldet Anruf): braucht Anhalten/Fortsetzen einer Zelle
   und „Daten angekommen“ im Kern – siehe ADR, Stufe 3.
5. **Sichtbar machen:** `init.status` mit Bündeln; Einstellungen › System zeigt, was gerade warum läuft.
6. **Gruppen-Grenze:** `busd` steht mit `camerad` und `contactsd` bei 34 Gruppen; die Grenze des Kerns wurde dafür von 32 auf 48
   angehoben (`kernel/ultar-kern/src/cred.rs`, `ultar-sys`, 02.12.) – am Gerät ungeprüft. Bündel sollten sich künftig einen
   Bus-Sockel teilen (ein Sockel je Bündel, Kennung je Dienst über das Start-Token).
