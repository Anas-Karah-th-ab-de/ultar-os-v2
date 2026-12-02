# Dienste: gebündelt und nur bei Bedarf

Vorgabe des Inhabers (02.12.2026): Das System hält nicht viele Dienste im Hintergrund bereit. Es startet, was die Person
gerade braucht. Verwandte Dienste gehören in ein Bündel; ein **Hauptdienst** ruft seine **Unterdienste** – so geht das
System strukturiert vor und sein Handeln bleibt nachvollziehbar.

## Regeln für jeden neuen Dienst

1. **Kein Dauerläufer ohne Grund.** Ein Dienst läuft nur dauernd, wenn ohne ihn Start, Anmeldung, Bild, Ton, Netz oder
   Sicherheit nicht gehen. Alles andere steht in seiner Dienstdatei mit `manual = true`.
2. **Ein Hauptdienst je Bündel.** Nur er schaltet seine Unterdienste: die Dienstdatei des Unterdienstes nennt ihn
   (`switch = "system.<haupt>"`), der Dienstverwalter (`init.switch`) lässt niemanden sonst zu.
3. **Einschalten beim ersten Gebrauch, ausschalten nach Ruhe.** Der Hauptdienst schaltet ein, wenn ein Auftrag den
   Unterdienst braucht, und nach einer Ruhezeit wieder aus. Fehlt der Unterdienst auf dem Gerät, sagt der Hauptdienst das
   („kann hier nicht lesen“) – er fragt nicht weiter und wartet nicht.
4. **Nachvollziehbar.** Jedes Ein- und Ausschalten steht im Journal des Dienstverwalters mit dem, der es wollte
   (`switch on ocrd by=system.captured`); `init.status` zeigt, was läuft. Ein Unterdienst hat keine Rechte, die sein
   Hauptdienst nicht braucht, und ist von außen nur über den Hauptdienst oder eine eigene Bus-Regel erreichbar.
5. **Keine Frage ohne Gegenüber.** Ein Hauptdienst bietet eine Fähigkeit nur an, wenn es das Gerät oder Programm dazu
   gibt (keine Kamera → kein Kameradienst, keine Nachfrage).

## Stand

| Bündel | Hauptdienst | Unterdienst | Stand |
|---|---|---|---|
| Sehen | `captured` (Bildschirmfoto) | `ocrd` (Texterkennung) | **gebaut 02.12.**: `ocrd` ist `manual`, `captured` schaltet es für eine Lesung ein (wartet bis 20 s auf den Start) und 2 min nach der letzten wieder aus. Am Gerät ungeprüft |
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

## Was dafür noch fehlt (allgemein)

Heute muss jeder Hauptdienst das Schalten selbst programmieren (wie `captured` und `llmbus`). Der allgemeine Weg:

1. **Aufruf startet Dienst:** Die Bus-Regel eines Unterdienstes nennt seine Dienstdatei; ruft jemand einen Dienst, der
   nicht läuft, bittet der Vermittler den Dienstverwalter um den Start und hält den Aufruf (höchstens einige Sekunden),
   bis der Dienst da ist.
2. **Ruhe beendet Dienst:** der Dienst-Baukasten beendet einen Unterdienst nach einer in der Dienstdatei genannten
   Ruhezeit selbst (sauberes Ende, kein Neustart).
3. **Bündel im Dienstverwalter:** `init.status` zeigt Hauptdienst und Unterdienste zusammen; Einstellungen › System
   zeigt, was gerade warum läuft.
4. **Gruppen-Grenze:** `busd` steht mit `ocrd` bei 32 Gruppen (Grenze des Kerns). Bündel sollten sich künftig einen
   Bus-Sockel teilen (ein Sockel je Bündel, Kennung je Dienst über das Start-Token) – sonst kann kein weiterer
   Dienstbenutzer mehr dazukommen.
