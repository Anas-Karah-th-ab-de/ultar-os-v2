# Dienste: gebündelt und nur bei Bedarf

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
| Helfer | `llmbus` | `llm` (Sprachmodell) | schon so (schaltet nach der Einstellung „Assistent“), aber nach der **Einstellung**, nicht nach dem Gebrauch |
| Kamera | – | – | kein Dienst: die Kamera-App liest nur, solange ihr Fenster offen ist |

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

## Was dafür noch fehlt

1. **Gebaut (02.12.):** Aufruf weckt Dienst, Ruhe beendet Dienst – allgemein in Vermittler, Dienstverwalter und
   Baukasten ([adr-wecken-und-ruhe.md](adr-wecken-und-ruhe.md)).
2. **Halter füllen** (`in_use`) in `audiod`, `netd`, `notifyd`, `foreign`, bevor diese Dienste schlafen dürfen; dann die
   Bündel der Tabelle oben einzeln umstellen und je am Gerät prüfen.
3. **Weitere Auslöser:** `topic:` (z. B. gekoppeltes Gerät meldet sich), `path:` (Gerät gesteckt), `timer:` (`updated`).
4. **Leichtschlaf für Programme** (fremdes Nachrichten-Programm meldet Anruf): braucht Anhalten/Fortsetzen einer Zelle
   und „Daten angekommen“ im Kern – siehe ADR, Stufe 3.
5. **Sichtbar machen:** `init.status` mit Bündeln; Einstellungen › System zeigt, was gerade warum läuft.
6. **Gruppen-Grenze:** `busd` steht mit `ocrd` bei 32 Gruppen (Grenze des Kerns). Bündel sollten sich künftig einen
   Bus-Sockel teilen (ein Sockel je Bündel, Kennung je Dienst über das Start-Token).
