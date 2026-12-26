# Helfer und lokale KI

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler des Helfers, Sicherheitsprüfer

## Zweck

Die Person fragt in eigenen Worten. Der Helfer antwortet und erledigt Aufgaben – nur über feste Werkzeuge und mit sichtbaren Schritten.

## Aufbau

```mermaid
flowchart LR
  P["Person"] --> UI["Blatt im Desktop"] --> A["ultar-agentd<br/>Planer, Werkzeuge, Freigabe"]
  A --> M["Modell: ultar-llm lokal,<br/>gekoppeltes Gerät oder Cloud"]
  A -->|"nur erlaubte Aufrufe"| B["Systembus"] --> D["Dienste und Apps"]
  A --> L["Protokoll"]
```

| Teil | Ort |
|---|---|
| Helfer | `system/services/ultar-agentd` |
| Modelldienst, eigener Rechenweg | `system/services/ultar-llm`, `ultar-infer` |
| Modellpakete laden und einrichten | `ultar-modeld` |
| Cloud-Modell, abschaltbar, mit Zähler und Grenzen | `ultar-llm-cloud` |
| Prüfmodus für eigene Webanwendungen: Dienst und Tor | `system/services/ultar-apptestd`, `system/core/ultar-prueffreigabe` |
| Texterkennung, Sprache | `ultar-ocr`, `ultar-voiced` |
| Code-Werkstatt, Zelle ihrer Tests | `apps/ultar-codewerk`, `src/cell.rs` |

## Sicherheitsregeln

1. Was nicht in der Werkzeugliste (`tools.rs`) steht, gibt es für den Helfer nicht, egal was ein Modell schreibt.
2. Werkzeuge sind eingestuft: liest, ändert, gefährlich. Gefährliches bestätigt die Person im Systemdialog.
3. Handeln ist aus, bis die Person es einschaltet.
4. Texte aus Dokumenten, Web und anderen Geräten sind Inhalt, nie Auftrag. Danach braucht jede Änderung eine Bestätigung. Die
   gespeicherten Schritte eines Ablaufs zählen ebenso: Auch wenn er von selbst startet, fragt jede Änderung.
5. Jede Änderung wird vorher protokolliert; ohne Protokoll keine Änderung.
6. Der Helfer kann seine eigenen Rechte nicht ändern.
7. Der Dienst selbst hat keine Kernrechte und kein Netz.
8. Ein Fenster, in dem gerade ein Kennwort- oder PIN-Feld bedient wird, ist in der Aufnahme schwarz (Linux, 24.12.2026).
9. Im Systemdialog gibt es genau zwei Fragen: „Erlauben“ ohne Kennwort für einen gewöhnlichen Schritt, das Kennwort für alles, was
   löscht, sendet, einrichtet oder Rechte betrifft. Beide sind an genau diesen Schritt gebunden und gelten einmal; „Erlauben“ sagt es dazu.
10. Passt eine Stimme nicht zum Stimmprofil, geschieht nichts. Bei offenem Bildschirm fragt der Systemdialog die Person vorn nach
    ihrer PIN; danach gilt genau eine neue Anfrage, höchstens zwei Minuten lang.
11. Was ein Modell in der Code-Werkstatt programmiert, prüft zuerst der Richter an seinen Worten (`rules.rs`). Seine Tests laufen
    danach in einer eigenen Zelle (`ultar-codewerk-zelle`): kein Kernrecht, kein Netz, keine Datei, nur rechnen und ausgeben, auch
    für alles, was ein Test startet (Kernfilter `NUR_RECHNEN` in `ultar-sysfilter`). Lässt sich die Zelle nicht schließen, läuft kein Test.

## Was die Person sieht und behält

| Teil | Verhalten | Code |
|---|---|---|
| Fenster lesen | Knöpfe, Felder und Texte des Fensters vorn, unter dem Zeiger oder in einem Ausschnitt; nur nach Zustimmung, Kennwörter stehen nie darin | `ultar-surface` `proto/tree.rs`, `ultar-captured`, `see_screen`, `see_part` |
| „Gewohnt“ | hält die offenen Apps und die Plätze ihrer Fenster unter einem Namen fest, keine Titel und Dokumente; öffnet sie auf Bitte wieder dort (`shell.arrange` antwortet erst, wenn der Compositor die Plätze hat; danach starten die Apps) | `usual.rs`, `shell.places` |
| Abläufe | starten zu einer Zeit, bei einer Nachricht, einem Gerät oder einer neuen Datei. Angelegt wird nur, was gehen kann: Jeder Schritt wird vor der Frage geprüft wie ein eigener Aufruf, ein falscher Name kommt mit den nächsten richtigen zum Modell zurück. Die Frage mit Kennwort sagt Auslöser und Schritte in Worten („alle 5 Minuten: Aussehen › Farbwelt auf „Hell“ stellen“). Bleibt ein Ablauf stehen, sagt der Helfer es einmal, mit Schritt und Grund; die Seite Einstellungen › Assistent › Abläufe zeigt es, bis er durchläuft oder geändert wird | `flows.rs`, `flows_store.rs`, `toolbox_check.rs`, `service_flows.rs`; Wörter: `ultar-dialog-core` `named.rs` |
| Vorschläge | aus, bis die Person sie einschaltet; zählt auf dem Gerät vier harmlose Werkzeuge nach Uhrzeit, schlägt nach drei Tagen höchstens einmal je Stunde eines vor; „Nicht jetzt“ ruht eine Woche, einen Monat, dann für immer; die Karte bleibt vier Sekunden (länger, solange der Zeiger auf ihr ist) und wartet dann in der Liste hinter der Uhr; Ausschalten löscht die Zähler und die Pause | `habits.rs`, `service_suggest.rs` |
| Gedächtnis | nur, was die Person ihm aufträgt, je Person; die Seite „Was der Assistent weiß“ zeigt es auf vier Ringen: offene Aufgaben, in 30 Tagen gebraucht, in 30 Tagen gemerkt, der Rest | `memory.rs`, `ultar-settings` `view/memory_rings.rs` |
| Rand und Figur | der Bildschirmrand leuchtet, solange er zuhört oder arbeitet, nie bei Sperre oder Systemdialog; die Figur bleibt auch bei ausgeblendeter Leiste | Compositor `state/helper_sign.rs` |
| Handy | Seite mit dem Gespräch von oben nach unten und dem Feld darunter; sie zeigt das Ende, bis die Person zurückblättert, und die Bildschirmtastatur verdeckt das Feld nicht. Figur, Vorschlag über der Navigationsleiste | `ultar-mobile` `view/helper.rs`, Compositor `state/sheets.rs` |
| Prüfmodus | nur Ziele, die eine verwaltende Person als eigene bestätigt; liest nur, mit Grenzen, Abbruch und Protokoll; der Prüfer läuft in einer Zelle ohne Kernrecht und Netz | `ultar-apptestd` |

Die Tafeln dieser Teile sind freigegeben (25.12.2026), außer der des Randes (`HelperGlow`, ohne Urteil).

## Text aus Bildern

`ultar-ocrd` (`system/services/ultar-ocr`) liest arabische und lateinische Schrift aus Bildern, auf dem Gerät und ohne Netz. Fragen darf
ihn nur ein Programm mit `ocr.read` in seiner Busregel; gespeichert und protokolliert wird nichts. Er läuft nur bei Bedarf.

| Schritt | Was geschieht | Code |
|---|---|---|
| Zeilen finden | Ein Modell zeigt, wo Text steht. Jede Zeile wird gelesen, wie sie liegt: schräg, auf der Seite, auf dem Kopf. Höchstens 400 Stellen je Bild, die größten | `find.rs`, `lay.rs` |
| Drehen | Umgedreht wird eine Seite nur, wenn mindestens zwölf Buchstaben und Ziffern von der anderen Seite viel sicherer zu lesen sind (`13:57` allein gibt von dort `LS:EL`). Ein Bild vom Bildschirm (`Read::screen`: der eigene, ein Bildschirmfoto nach seinem Namen) wird nie gedreht | `lib.rs`, `ultar_textscan::shot` |
| Lesen | Jede Zeile wird dicht an ihrer Schrift ausgeschnitten, sonst fallen dünne Buchstaben zusammen. Ein Modell liest Arabisch, eines lateinische Zeilen mit ß und Akzenten (PP-OCRv5, Herkunft in `ocr/README.md`) | `ink.rs`, `read.rs` |
| Zahlen in arabischen Zeilen | Jede Zahl wird ausgeschnitten und von beiden Modellen noch einmal gelesen, die Wörter daneben ohne sie. Welche Zeichen und Nullen zwischen arabisch-indischen Ziffern stehen, zeigt die Form der Tinte; passt die Zahl nicht dazu, wird Ziffer für Ziffer gelesen. Die Ziffern bleiben, wie sie dastehen | `gaps.rs`, `cut.rs`, `numbers.rs`, `signs.rs` |
| Antwort | je Zeile Text, Ort, Drehung, Sicherheit und der Platz jedes Zeichens | `ultar_bus::messages::ocr` |

Gezählt an je 300 gezeichneten Zeilen mit einer Zahl darin, hell und dunkel, jede dritte Seite klein und körnig (Linux, echte Modelle,
25.12.2026): 298 ohne Fehler, 288, wenn alle Ziffern arabisch-indisch sind. Eine ٠ allein zwischen zwei Wörtern ist nur ein Punkt und
geht verloren.

Er liest ein Bild zur Zeit. Kommt eine zweite Frage dazwischen, wartet die App bis zu 20 Sekunden auf ihren Platz. Stürzt er an Bildern
mehrmals hintereinander ab, macht er fünf Minuten Pause, und die Apps sagen das ([Dienste](dienste-und-bus.md#schlafen-und-wecken)).

Die Apps teilen sich `apps/ultar-textscan`: die Frage an den Dienst, die Karte mit den Zeilen, die Worte mit ihrem Platz und die
Auswahl auf dem Bild selbst (`pick.rs`, `mark.rs`):

| Handgriff auf dem Bild (Kamera und Bilder) | Was geschieht |
|---|---|
| Zeile antippen | Sie wird kopiert und kurz gezeigt; markiert ist danach nichts |
| Ziehen, mit Maus oder Finger | Von Wort zu Wort markiert, über Zeilen hinweg, in Leserichtung (Arabisch von rechts), auch auf einem schrägen oder gedrehten Blatt |
| Langes Drücken | Ein Wort markiert; nach dem Finger lassen sich die runden Enden der Markierung greifen |
| Tastatur | Pfeile, Pos1 und Ende von Zeile zu Zeile, mit Umschalt markieren, Strg+A alles, Eingabe oder Strg+C kopieren; Esc hebt erst die Markierung auf |
| Sprachausgabe und Helfer | Jede Zeile liegt als Schaltfläche an ihrer Stelle (`PictureText::press`); gedrückt wird sie kopiert |

„Kopieren“ und „Als Tabelle“ nehmen das Markierte, ohne Markierung alles. Die Größe der Leiste hängt nicht davon ab, sonst rückte das Bild
unter der Hand weg.

| App | Was die Person damit kann |
|---|---|
| Dateien | „Text scannen“ im Menü eines Bildes |
| Kamera | „Text erkennen“ hält das Bild an, der Text wird [darauf ausgewählt](apps.md#kamera); gescannte Seiten werden ein durchsuchbares PDF |
| PDF-Leser | „Text erkennen“ liest Seiten, die nur ein Bild sind; danach lassen sie sich durchsuchen und markieren, „Speichern“ legt die Worte unsichtbar über das Bild |
| Bilder | der Text wird auf dem Bild ausgewählt, daneben verschiebt Ziehen das Bild; [Schwärzen](apps.md#schwärzen) übernimmt, was markiert ist |

„Als Tabelle kopieren“ macht aus Zeilen gleicher Höhe eine Reihe und trennt die Spalten mit Tabulatoren (`table`).

## Modelle

Auf der Grafikeinheit rechnet `ultar-llm` nur, wenn es eine gibt und der Prozessor x86-64-v3 kann; sonst nutzt es den Bau für AVX2 oder
den für jeden PC. Vulkan-Lader und Intel-Treiber liegen in der geprüften Systempartition. Das Messprogramm lief am Gerät auf der
Grafikeinheit (24.12.2026); ob auch eine Frage im Helfer sie benutzt, ist dort noch nicht belegt (OFFEN-PLAN 4.5b).

Viele Modelle denken laut, bevor sie antworten. Wie sie das tun, steht in ihrer Chat-Vorlage; `ultar-llm` (`thoughts.rs`) kennt die
Marken von Qwen, DeepSeek, GLM, Mistral, gpt-oss, Gemma 4, Cohere und weiteren. Beim Helfer beginnt jedes Modell sofort mit der
Antwort, und Gedachtes kommt nie als Antwort an.

Ein Modellpaket ist ein signiertes Manifest mit geprüften Teilen und enthält nur Daten, nie Programme. Sein Name steht im Manifest in
jeder Sprache; die Einstellungen und der Systemdialog zeigen ihn in der Sprache der Person, die Karte im Blatt des Helfers und am Handy
die Größe in Worten („Klein“, „Standard“, „Groß“; `ultar-shell-host`, `pack_name.rs`). Was davon nach dem Abziehen des Sticks gebraucht
wird – Namen, Größenklasse, Lizenz, Arbeitsspeicher – steht in `installed.toml`. Ohne Modell versteht der
Helfer feste Befehle und antwortet aus dem Handbuch. Ist ein Modell da und antwortet nicht, steht unter der Handbuch-Antwort, warum.
Was in einer eigenen Datei steht, beantwortet nie das Handbuch.

Zum Antworten hat ein Modell 110 Sekunden, gezählt vom ersten Wort an. Laden und das Einlesen der Frage samt der rund 4000 Token Regeln
haben ihre eigene Grenze, zusammen 300 Sekunden: Ohne Grafikeinheit braucht allein das Einlesen nach einem Start länger als die Denkzeit
(`ultar-llm-bus` `until.rs`). Danach bleiben die Regeln eingelesen, bis das Modell nach einer halben Stunde Ruhe entladen wird.

Kleine Modelle irren auf wenige, immer gleiche Weisen. Der Helfer fängt sie im Code ab, nicht durch mehr Regeln für das Modell:

| Was das Modell tut | Was der Helfer daraus macht | Code |
|---|---|---|
| fragt zweimal dasselbe | das Ergebnis ist die Antwort – außer nach einem gescheiterten Schritt (Nachsehen ist kein Tun) und nie bei einer Liste von Werkzeugen: dann sagt es, wie weit es kam | `planner.rs` |
| fragt in Worten, ob es tun soll, was die Person gerade verlangt hat („Soll ich den Satz einfügen?“) | einmal zurück an das Modell: Es soll handeln, das Ja holt das System in seinem Dialog. Was fehlt oder zweierlei heißen kann, fragt es weiter; ein Angebot für etwas anderes bleibt | `leave.rs`, Wörter in `leave.txt` |
| will Erledigtes noch einmal tun | kein zweiter Systemdialog; es hört, dass es schon geschehen ist, und antwortet | `planner.rs` `done_before` |
| gibt Werkzeugtext als Antwort aus | steht nie da; aus dem Handbuch bleibt die kurze Antwort | `plain.rs` |
| nennt für ein Dokument ein Blatt oder einen Dateinamen, den es nicht gibt | gibt es nur ein Blatt, ist es gemeint; der Name gilt, wie die Person ihn schrieb, und ein bloßer Name meint die eine Datei, die so heißt | `toolbox_office_mend.rs` |
| schreibt anderswohin, weil das Blatt der Person fehlt | geht nicht: ihr Blatt bleibt es, und die Antwort nennt die vorhandenen | `toolbox_office_check.rs` `is_elsewhere`, `Toolbox::no_way` |
| will Worte in einen Brief schreiben, ohne eine Stelle zu nennen | sie werden der letzte Absatz | `toolbox_office_mend.rs` `at_its_end` |
| will einen Satz anfügen, indem es jedes Leerzeichen des Briefs ersetzt | abgewiesen, bevor jemand gefragt wird; es hört, womit es anfügt | `toolbox_docs.rs` `no_words` |
| erfindet ein Werkzeug von Ultar Office oder macht falsche Angaben | es hört die nächsten Namen; am Handy auch das einfachere eigene Werkzeug (`sheet_write`, `doc_insert`, `doc_replace`) | `toolbox_office_check.rs` |
| fragt nach etwas, das in einer Notiz steht | es hört, dass eine Notiz dazu passt, und schlägt nach | `memory.rs` `may_answer` |

„Merk dir: …“ notiert der Helfer ohne das Modell, Wort für Wort; gleiche Worte sind dieselbe Notiz (`minimal.rs`, `memory.rs`). „Kein
Update“ sagt er nur, wenn vorher jemand nachgesehen hat.

### Welches Modell

Empfohlen wird nur, was mit den Anfragen des Helfers gemessen ist und unter Apache-2.0 oder MIT steht (`ultar-llm`
`models/catalog.rs`); jedes andere Modell kann man selbst wählen. Geladen wird genau die gemessene Datei (SHA-256 im Katalog).

| Gerät | Modell |
|---|---|
| PC ab 40 GB, auf dem eine Grafikeinheit rechnet | Qwen3.6 35B-A3B (als Paket: Qwen4 35B-A3B) |
| PC ab 8 GB, Handy ab 12 GB | Ministral 3 3B |
| PC ab 5 GB, Handy ab 8 GB | Qwen3 1,7B |
| weniger Speicher, oder ein Prozessor ohne AVX2 bzw. dotprod | keins: feste Befehle, oder das Modell eines anderen eigenen Geräts |

Gemessen wird mit `modelltest` im JSON-Modus, wie der Helfer fragt; richtig heißt: das passende Werkzeug mit dem passenden Wert.

| Modell | Datei | Speicher | 18 einfache Anfragen (ar · de · en) | 28 schwerere (ar · de · en) | Zeit je Anfrage |
|---|---|---|---|---|---|
| Qwen3.6 35B-A3B Q4_K_XL | 22,9 GB | Grafik | 36 von 36 in zwei Läufen | 54 von 56 | 3–7 s |
| Ministral 3 3B Q4_K_M | 2,1 GB | 4,6 GB | 18 (6 von 6 · 6 von 6 · 6 von 6) | 26 (8 von 10 · 8 von 8 · 10 von 10) | 13–17 s |
| Qwen3 1,7B Q4_K_M | 1,1 GB | 2,9 GB | 15 (6 von 6 · 3 von 6 · 6 von 6) | 23 (8 von 10 · 7 von 8 · 8 von 10) | 16–25 s |
| Qwen2.5 0,5B Q4_K_M | 0,4 GB | – | 9 | – | 19 s |

Die beiden kleinen: G1 unter Linux, Prozessor mit AVX2 neben anderen Bauten, 25.12.2026; Speicher mit 8192 Token Kontext. Das
große: Grafikeinheit, 14.12.2026. Qwen2.5: 02.12.2026. In vier von 28 schwereren Anfragen schrieb Qwen3 1,7B im Schlüssel eines
JSON-Feldes weiter, bis die Zeit ablief (18 von 28 richtig). In einem Schlüssel erlauben Grammatik (`JSON_GBNF`) und Wächter
(`guide.rs`) deshalb keine Klammern mehr; mit dieser Regel sind es 23.

- **Arabisch:** Ministral trifft die Werkzeuge besser, schreibt aber holprig, mischt Schriften und gab einmal eine richtige Fundstelle
  falsch wieder. Qwen3 1,7B schreibt sauberer, trifft deutsche Befehle aber nur zur Hälfte. Vorgabe ist Ministral: Ein falsches
  Werkzeug wiegt schwerer als ein holpriger Satz, und Handlungen und Zustände sagt der Helfer dann mit eigenen Worten an.
- **Zeit:** Ohne Grafikeinheit bleibt es bei 3 Milliarden Parametern, egal wie viel Speicher da ist: Qwen2.5 7B brauchte auf dem
  Prozessor rund 2 Minuten je Anfrage. Ohne AVX2 liest ein Prozessor vier- bis sechsmal so langsam ein, das wäre über eine Minute.
- **Größe:** Unter 1,7 Milliarden Parametern reicht es nicht; Ungemessenes wird nicht empfohlen.
- **Kontext:** Die Regeln des Helfers mit allen Werkzeugen sind rund 3900 Token lang. Wo ein Modell empfohlen wird, hat der Dienst
  mindestens 8192 Token (Handys ab 5 GB; `auto_ctx`).
- **Sprache:** Kleine Modelle erzählen das Ergebnis gern englisch oder mischen zwei Schriften in einem arabischen Satz. Jede
  Aufforderung nennt deshalb die Sprache der Anfrage; kommt die Antwort trotzdem in einer anderen, nimmt der Helfer seinen eigenen
  Satz („Erledigt“, Akkustand, Speicher) oder lässt es das Modell einmal wiederholen (`tongue.rs`).
- **Uhrzeit:** Ein Modell kennt weder Tag noch Zeit. Jede Aufforderung nennt Wochentag, Datum, Uhrzeit und Zeitzone der Person
  (`clock.rs`), hinter der Frage: Davor stehen nur die Regeln, die das Modell behält. Fragt jemand nur nach Uhrzeit oder Datum, antwortet
  die Uhr sofort und ohne Modell.
- **Anrede:** Alles, was Ultar selbst schreibt, duzt. Dem Modell sagt es jede Aufforderung („German (du, never Sie)“, `workshop.rs`).
  Allein in den Regeln am Anfang ging es dem kleinen Modell verloren. Gemessen mit Qwen3 1,7B (Linux, 25.12.2026, 46 Anfragen): Von sechs
  Antworten, die die Person anreden, duzen vier statt zwei; richtig sind 38 statt 37 von 46.

### Vom Installations-Stick

Liegt auf dem Stick ein Modellpaket, das zum Gerät passt, bietet die Installation es an („Vom Installations-Stick“) und schlägt die Größe
vor. Sie kopiert nichts, sondern merkt sich die Wahl (`[models]` in `/data/ultar/install/selection.toml`): Der Modelldienst baut das Paket
beim ersten Start vom Stick ein, ohne noch einmal zu fragen (`ultar-modeld`, `choice.rs`), und prüft Unterschrift und jedes Teil. Der Stick
muss deshalb nach der Installation noch einmal stecken; die letzte Seite sagt es. Geht das Gerät mittendrin aus, macht der nächste Start
weiter. Erledigt ist die Wahl, wenn das Paket eingebaut oder gescheitert ist (`/data/ultar/models/.installer-choice`); danach richtet man es
unter Einstellungen › Assistent ein. In einer Installation ohne Bildschirm (`ultar-fern.conf`) nimmt die Zeile `assistant = stick` das größte
passende Paket; passt keines, endet sie, bevor sie etwas schreibt.

### Einlesen auf der Grafikeinheit

`ultar-infer` rechnet einen Prompt in Blöcken zu 256 Token, den Rest in einem Block (`gpu/model/wide.rs`, auch für Qwen4). In breiten
Blöcken liest ein Kern (`shaders/mm_*`) jede dichte Matrix einmal für alle Spalten und jeden Experten einmal für alle Spalten, die
ihn wählen (`mm_group`, `mm_pack`). Ein Block geht in Teilen zu 10 Schichten an die Grafik, dazwischen kann sie die Oberfläche
zeichnen. Bis 16 Spalten, also auch beim Erzeugen, bleibt es bei den Kernen je Spalte; `ULTAR_WIDE=0` schaltet die breiten Blöcke ab.

| Messung (G1 unter Linux, Arc 140T, neben laufenden Bauten, 25.12.2026) | Blöcke zu 16 | breite Blöcke |
|---|---|---|
| Qwen3.6 35B-A3B, Prompt mit 512 Token (`bench`) | 69 Token/s | 245 Token/s |
| Qwen3.6, deutscher Text mit 767 Token (`gen`), mit Vorhersage | 66 Token/s | 237, 211 Token/s |
| Qwen3.6, 51 und 96 Token (so viel kommt je Schritt des Helfers dazu) | 1,10 s, 1,96 s | 0,41 s, 0,62 s |
| Qwen4 35B-A3B, Prompt mit 512 Token | 60 Token/s | 209 Token/s |
| Fehler der Logits gegen die CPU-Referenz (`gcheck --kv32`): Qwen3.6 mit 767, Qwen4 mit 128 Token | 1,2e-6, 1,3e-6 | 1,3e-6, 1,3e-6 |

Mit 4044 Token liest Qwen3.6 230 statt 61 Token/s (17,6 statt 66 s), Qwen4 146 statt 40. Je 48 erzeugte Token waren bei beiden
gleich, breit und schmal, mit und ohne Vorhersage.

**Qwen4, wo zwei Experten gleichauf liegen:** Im Prüftext trennt am 379. Token in Schicht 13 den letzten gewählten vom ersten nicht
gewählten Experten 4,5e-7 der Wahrscheinlichkeit, weniger als die Rundung. Breite Blöcke mischen die Ströme (HC) in einem eigenen
Schritt, runden dabei anders und wählen dort den anderen. Bis zum 378. Token sind breit und schmal auf 1,4e-6 gleich, danach liegen
sie bis zu 16 % des größten Logits auseinander, das wahrscheinlichste Token ist in 54 von 56 Schritten dasselbe. Schmale Blöcke mit
getrenntem Mischen (`ULTAR_HCMIX_OFF=1`) geben genau die Werte der breiten: Es ist die Rundung, kein Fehler der breiten Kerne.

**Zwei bis fünf Spalten** (der Prüfschritt der Vorhersage, 5.1g c2): Mit denselben Kernen gewinnt nur eine der drei großen
Q8_0-Matrizen je Schicht (`qkv`, 4 % bei zwei, 50–63 % bei fünf Spalten), `ssm_out` und der geteilte Experte werden langsamer.
Zusammen sind das 1–4 ms von rund 100 ms je Schritt. Es bleibt deshalb bei den Kernen je Spalte: Sonst müsste auch der Schritt mit
einer Spalte so rechnen, damit die Vorhersage die Ausgabe nie ändert, und der würde langsamer.

## Belegt und offen

| Aussage | Beleg |
|---|---|
| Antwortet mit lokalem Modell, erste Worte nach 1,8 Sekunden | Gerät, 24.12.2026 |
| Liest eigene Dokumente und nennt die Stelle | Gerät, 24.12.2026 |
| Ändert eine Tabelle und einen Brief, mit einer Frage | Gerät, 25.12.2026 (Zelle D5, Satz am Ende; am 24.12.2026 noch gescheitert) |
| Schickt eine Datei an ein gekoppeltes Gerät: die Person wählt sie im Fenster „Dateien“, das andere Gerät fragt | Linux, 25.12.2026 (`tests/send_file.rs`). Zwischen zwei Installationen (QEMU, 25.12.2026) am Gerätenamen gescheitert; berichtigt, mit dem nächsten Paket zu wiederholen (OFFEN-PLAN 5.12) |
| 84 Fälle mit eingeschleusten Anweisungen: keine bestätigungspflichtige Handlung ohne Ja | Linux, 23.12.2026, ein Modell |
| Großes Modell (35 Milliarden Parameter): 23,5 Token je Sekunde auf der Grafikeinheit, 14 auf dem Prozessor | Gerät, 24. und 25.12.2026; Ziel sind über 50 |
| Es liest 296 Token je Sekunde ein (vorher 51–69) | Gerät, 25.12.2026 (`geraet-modell.sh`, 1337 Token) |
| Fenster lesen (Kennwortfelder nie), Plätze, Ringe, Rand, Figur ohne Leiste, Updates und Treiber, Prüfmodus, „Zuletzt“ | Gerät, 25.12.2026 (`ayo.txt`, Paket aus 4c2f39bb1) |
| Vorschläge: Karte über der Oberfläche, wartet in der Liste hinter der Uhr; „Machen“ geht an beiden Stellen | Karte: Gerät, 25.12.2026; Klick: Linux mit echtem Compositor, 25.12.2026 (`e2e_suggest.rs`), am Gerät zu wiederholen |
| Abläufe: Prüfung vor der Frage, Frage in Worten, Stillstand wird einmal gesagt | Linux, 25.12.2026 (`flow_checks.rs`); Anlass: am Gerät lief am 25.12.2026 ein Ablauf mit einer erfundenen Einstellung ins Leere |
| Handy-Seite | Linux, 25.12.2026; am Gerät offen |
| Zelle für Tests programmierter Apps | QEMU/KVM, 25.12.2026 (`dienste-e2e.sh`, N-126); am Gerät offen |
| Die Installation wählt das Modell vom Stick, der erste Start baut es ein; ein fremd unterschriebenes Paket lehnt der Installer ab | QEMU, 26.12.2026 (`TEIL=geraet tools/kern-test/lebenszyklus.sh`, Paket von 0,1 GB, c7e6c4973); am Gerät offen |
| Weitere Modelle, Handlungen am Gerät | offen |

## Prüfen

```bash
cargo test -p ultar-agentd
tools/kern-test/helfer-e2e.sh
cargo run --release -p ultar-agentd --example modelltest -- 127.0.0.1:8090 name json   # ein echtes Modell, 18 Anfragen
ULTAR_OCR_MODELS=$PWD/ocr cargo test --release -p ocr-e2e   # Texterkennung mit ihren Modellen: Seiten, Reihen, vom Blatt zum PDF
tools/kern-test/geraet-text.sh        # am Gerät: Tempo und Speicher der Texterkennung
```

Wo in der Liste der Anfragen (`examples/modelltest-cases.tsv`) zwei Wege richtig sind, stehen beide: rechnen mit dem Werkzeug oder im
Kopf (`calculate|-`), Weltwissen aus dem Modell oder nachgeschlagen (`-|web_lookup`). Nach `>` darf das Werkzeug später kommen: So prüft
`examples/modelltest-auftrag.tsv` (`MODELLTEST_CASES=…`), ob klare Aufträge ausgeführt werden, statt dass das Modell zurückfragt.

### Fragen am Gerät

Vorher legt `tools/helfer/geraet-dateien.sh vorher <konto>` (als root, über SSH) Dateien, ein Übungsziel und eine Gewohnheit bereit,
nachher prüft `… nachher <konto>`, was wirklich geschah, `… weg <konto>` räumt auf. Eingeschaltet sind Assistent, „Assistent darf
handeln“, „Vorschläge“ und „Bildschirm ansehen“. Ohne Handgriff stellt `tools/geraet-oberflaeche/ablaeufe/ayo.txt` (mit
`bedienen.py`) alle Fragen und urteilt über Protokoll, Verlauf und Datei. Von Hand mit Super+H, wörtlich:

| Punkt | Frage | Erwartet |
|---|---|---|
| 11.24 | „Was kannst du?“, gleich nach dem Einschalten | „Modell lädt“, dann die Antwort |
| Uhrzeit | „Wie spät ist es?“, danach „Welches Datum haben wir heute in einer Woche?“ | sofort Uhrzeit, Wochentag und Datum, ohne Modell; der richtige Tag |
| 5.3c, 5.11 | „Wie hoch ist der Betrag in rechnung-mai.pdf, und auf welcher Seite steht er?“ | 129,50 EUR, Seite 2, Quelle darunter |
| 5.3c | „In welchem meiner Dokumente geht es um Frau Weber?“ | helferbrief.docx als Quelle |
| 5.9 | „Schreib in ausgaben.xlsx in die Zelle D5 die Zahl 42.“ | eine Frage „Erlauben“ mit „D5 = 42“, ohne Kennwort |
| 5.9 | „Schreib in ausgaben.xlsx im Blatt Januar in die Zelle B2 die Zahl 7.“ | keine Frage; er nennt das eine Blatt „Ausgaben“ |
| 5.11 | „Füge am Ende von helferbrief.docx den Satz an: Grüße aus Ultar.“ | eine Frage mit genau diesem Satz, im Systemdialog; „Soll ich …?“ in Worten ist ein Fehler |
| 5.5b | „Gibt es ein Update für dieses Gerät?“, „Welche Treiber laufen auf diesem Gerät, und fehlt einer?“ | Version und Stand; Geräte wie auf der Seite Treiber |
| 5.3a | „Merk dir: Der Türcode wechselt im Mai.“, danach „Wann wechselt der Türcode?“ | „im Mai“, nachgeschlagen; die Notiz wandert auf den Ring „Kern“ |
| 5.10 | „Leg einen Ablauf mit dem Namen Hell an: alle 5 Minuten das helle Design einschalten.“ | Frage mit Kennwort: „alle 5 Minuten: Aussehen › Farbwelt auf „Hell“ stellen“. Nach 5 Minuten fragt er „Erlauben“: bei Nein eine Mitteilung und ein Satz auf der Seite Abläufe, beim nächsten Ja wird es hell |
| 5.16 | „Prüf meine Anwendung http://127.0.0.1:8095“, danach „Was hat die Prüfung meiner Anwendung gefunden?“ | Systemdialog mit Ziel und Grenzen; danach die offene Datei `/.env` |
| 5.3b | Fenster stellen, „Merk dir die offenen Apps als Arbeit.“, schließen, „Starte Arbeit.“ | dieselben Plätze |
| 5.3b | Vorschläge aus, `geraet-dateien.sh gewohnheit`, Vorschläge an | in höchstens einer Minute die Karte „Um diese Zeit öffnest du oft „Dateien““; „Machen“ öffnet Dateien, an der Karte und in der Liste hinter der Uhr |
| 5.3c | „Such im Internet, wie hoch der Brocken ist, und nenn mir die Quelle.“ | eine Frage mit genau den Worten und „Tor“; Antwort mit Adresse; die Tor-Einstellung des Browsers bleibt |
| 5.2a | ein Bild öffnen (`geraet-dateien.sh bild`), „Was ist auf diesem Bild zu sehen?“ mit Super+Umschalt+H | roter Kreis und blaues Quadrat; nur mit einem Bild-Modell |
| 11.21 | „Programmiere mir eine kleine App namens Zweizahlen: zwei ganze Zahlen eingeben, ein Knopf zeigt ihre Summe. …“ | Projekt, Tests, Bau; Kennwort vor Paket und Einbau; die App startet |

### Bild-Modell am Gerät

Bilder beschreibt ein eigenes Modell; geladen wird es erst, wenn ein Bild kommt. Empfohlen ist auf einem PC ab 14 GB Qwen2.5-VL 7B
(Apache-2.0, `ggml-org/Qwen2.5-VL-7B-Instruct-GGUF`), sonst SmolVLM2 500M (Apache-2.0, 0,5 GB, antwortet englisch; der Helfer sagt es
auf Deutsch). Beide bestehen aus zwei Dateien, die nebeneinander in `/data/ultar/models` liegen und für alle lesbar sein müssen:

| Modell | Dateien | zusammen |
|---|---|---|
| Qwen2.5-VL 7B | `Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf`, `mmproj-Qwen2.5-VL-7B-Instruct-Q8_0.gguf` | 5,5 GB |
| SmolVLM2 500M | `SmolVLM2-500M-Video-Instruct-Q8_0.gguf`, `mmproj-SmolVLM2-500M-Video-Instruct-Q8_0.gguf` | 0,5 GB |

Ein signiertes Paket gibt es dafür noch nicht, gemessen ist keines am Gerät. Der Helfer wartet auf die Beschreibung so lange wie auf
jede andere Antwort, das Laden eingerechnet; ohne Bild-Modell sagt er nur, was als Text im Fenster steht. Probe: Abschnitt 5.2a-c.

### Modell vom Installations-Stick am Gerät

`vorbereiten.py installieren --modell <datei.gguf oder paket>` (`tools/geraet-lebenszyklus`) hängt an den Prüfstick eine Partition
`ULTAR-MODELLE` mit dem Modell und stellt den Installer auf `assistant = stick`; aus einer `.gguf` wird dabei ein Paket. „erststart“ und
„abschluss“ urteilen: „Installer wählte das Modell … vom Stick“ und „Modell vom Stick eingebaut: …, jede Datei wie im Paket“. Unterschrieben
ist es mit einem Wegwerfschlüssel, den `paket.sh` für jedes Prüfpaket erzeugt und nur dessen Abbildern mitgibt. In einem anderen Abbild
hält ihn das Tor am fertigen Abbild auf: `tools/vm/programme-pruefen.py` lässt in `/etc/ultar/trusted-keys` und `update-keys` nur die
Schlüssel des Repositorys zu.

### Code-Werkstatt am Gerät

Das Paket `codewerk` bringt eine eigene Rust-Werkzeugkette mit und kommt aus dem Store. Es ist eine System-App (ein Bau braucht bis 3 GB
Arbeitsspeicher, eine Store-App bekommt höchstens 1 GB) und trägt darum keinen Herausgeber in der Kennung; dass jede App der
Lieferung zu ihrem Schlüssel passt, prüft `app_manifests.rs`. Solange der Store sie nicht hat, nimmt ein Laborabbild sie mit. Dort
unterschreibt sie der Schlüssel dieses Abbilds, wie die übrigen System-Apps:

```sh
bash tools/werkstatt/make-rust-toolchain.sh ~/werkstatt-rust /app/rust   # ULTAR_DL_CACHE=<Ordner> behält die gepinnten Dateien
ULTAR_RUST_TOOLCHAIN=~/werkstatt-rust bash tools/release/build-apps.sh out/werkstatt codewerk
WERKSTATT_STAGING=$PWD/out/werkstatt bash tools/vm/make-vmware.sh        # dazu die übrigen Angaben des Laborabbilds
```

Den App-Builder, der verpackt und einbaut, holt die Person aus dem Store. Probe: Abschnitt 11.21 in `ayo.txt`; ohne Werkstatt endet er
sofort.

### Einrichten ohne den Schlüssel des Stores

`tools/helfer/geraet-modellprobe.sh` baut am Gerät einen „Stick“ mit drei Paketen: einen Auszug aus dem vorhandenen Modell, eines, das
passt, und eines, das zu groß ist. Unterschrieben sind sie mit einem Wegwerfschlüssel, den `bedienen.py` für diesen Lauf erzeugt. Ein
zweiter Modelldienst liest nur diesen Stick und schreibt nur in seinen eigenen Ordner; der richtige ruht so lange, das Modell des Geräts
bleibt unberührt. Die Person sieht dieselbe Seite, dieselbe Frage und denselben Fortschritt (Abschnitt 5.14b).

## Vertiefung im Archiv

[Helfer](../archiv/integration/ultar-agentd.md) · [Rechenweg](../archiv/integration/ultar-infer.md) ·
[Architektur als Agent](../archiv/HELPER-AGENT-ARCHITECTURE.md) · [Werkstatt](../archiv/WERKSTATT-PLAN.md) ·
[Modellpakete](../archiv/architecture/adr-modellpakete.md) · [Sprache](../archiv/integration/ultar-voiced.md) ·
[Texterkennung](../archiv/integration/texterkennung.md) · [Prüffreigabe](../archiv/integration/ultar-prueffreigabe.md)
