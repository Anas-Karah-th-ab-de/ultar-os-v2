# Entscheidungen

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: alle, die wissen wollen, warum etwas so gebaut ist

Neue Entscheidungen kommen oben in die passende Tabelle. Eine überholte Entscheidung bleibt stehen und nennt ihre Nachfolgerin.

## Technik

| Nr | Datum | Entscheidung | Grund | Folge und Preis |
|---|---|---|---|---|
| E-11 | 25.12.2026 | Eine App legt in ihren eigenen Daten Verknüpfungen auf der Platte an, und nur sie folgt ihnen | Windows-Programme und Browser brauchen sie; ein Dienst darf nie einer Spur folgen, die eine App gelegt hat | für jeden anderen endet der Pfad dort mit `EACCES`. Entscheidung der Sitzung, vom Inhaber änderbar. [Mehr](archiv/integration/zell-chown.md) |
| E-10 | 25.12.2026 | Ein Fenster, um das gerade niemand gebeten hat, geht hinter dem benutzten auf | niemand soll in ein Fenster tippen, das von selbst kam | wer im Auftrag der Person startet, muss das Zeichen mitgeben; die Leiste zeigt wartende Fenster. Entscheidung der Sitzung, vom Inhaber änderbar. [Mehr](archiv/integration/ultar-compositor.md) |
| E-09 | 24.12.2026 | Den Schlüssel eines Herausgebers wechselt nur eine Übergabe, die der alte Schlüssel unterschrieben hat | eine fremde App soll nie als Update einer anderen gelten | geht der alte Schlüssel verloren, ist es eine andere App. Entscheidung der Sitzung, vom Inhaber änderbar |
| E-01 | 30.11.2026 | Hybrid-Kern mit einzelnen Rechten statt Neubau als Mikrokern | Linux-Programme sollen laufen, der privilegierte Teil soll trotzdem schrumpfen | Treiber ziehen einzeln aus dem Kern; bis dahin bleiben große Teile privilegiert. [Mehr](archiv/ARCHITECTURE-DECISION-SECURITY.md) |
| E-02 | 13.12.2026 | Treiber als eigene Prozesse hinter der IOMMU | ein Treiberfehler soll nicht das System übernehmen | Neustart möglich; Startplatte und Intel-Grafik zuletzt. [Mehr](archiv/architecture/adr-treiber-benutzermodus.md) |
| E-03 | 05.12.2026 | Warten je Objekt statt eines Zählers für das ganze System | Kerne waren im Leerlauf zu 86 % beschäftigt | Leerlauf am Gerät rund 97 %; jede Quelle muss ihre Änderung melden. [Mehr](archiv/architecture/adr-warten-je-objekt.md) |
| E-04 | 02.12.2026 | Dienste starten durch Aufruf und enden nach Ruhe | nichts bereithalten, was niemand braucht | Dienste müssen ihren Zustand sichern. [Mehr](archiv/architecture/adr-wecken-und-ruhe.md) |
| E-05 | 13.12.2026 | Sprachmodelle nur als signierte Pakete ohne Programme | Modelle aus fremden Quellen sind sonst ungeprüft | eigener Lieferweg nötig. [Mehr](archiv/architecture/adr-modellpakete.md) |
| E-06 | 05.12.2026 | Installer und Konsole aus dem Kern entfernt | weniger privilegierter Code | Prüfungen brauchen einen eigenen Testkern. [Mehr](archiv/architecture/kern-altlast-3.7.md) |
| E-07 | 21.12.2026 | `/data` mit Prüfsumme je Block | Verschlüsselung allein erkennt Veränderungen nicht | 5,9 % Platz; alte Installationen brauchen einen Umstieg |
| E-08 | 21.12.2026 | WPE WebKit als einzige Browser-Engine, Servo aufgegeben | nur eine Engine pflegen | große Fremdkomponente |

## Produkt

| Nr | Datum | Entscheidung |
|---|---|---|
| P-01 | 21.12.2026 | Release 1 umfasst Desktop-Alltag, Verbund, Helfer und Programme anderer Systeme |
| P-02 | 20.12.2026 | Release 1 heißt 0.9.9, nicht 1.0.0 |
| P-03 | 20.12.2026 | Zielgruppen sind Behörden, Unternehmen, Entwickler und Betreiber lokaler KI; das Handy gehört nicht zur Positionierung |
| P-04 | 14.12.2026 | Das Galaxy A30 wird nicht weiter unterstützt |
| P-05 | 21.12.2026 | Netzlaufwerke und Ton über Bluetooth sind zurückgestellt |
| P-06 | 24.12.2026 | Eigene geschlossene Lizenz für das Projekt; die AGPL-Frage bei Ultar Office wird nicht weiter verfolgt |

## Lieferung

| Nr | Datum | Entscheidung |
|---|---|---|
| L-01 | 12.12.2026 | Geliefert wird nur über GitHub in ein privates Repository; das Portal reicht durch |
| L-02 | 15.12.2026 | Signiert wird auf einem eigenen Rechner, nicht auf GitHub |
| L-03 | 23.12.2026 | Eigene Offline-Wurzel für die Startkette; Geräte mit alter Wurzel werden neu installiert |
| L-04 | 24.12.2026 | Alle früheren Dokumente liegen im Archiv; gepflegt wird nur noch der schlanke Satz unter `docs/` |

## Eine Entscheidung eintragen

Nummer fortlaufend, ein Satz je Spalte, Nachteile nennen. Braucht sie mehr als eine Zeile, kommt die Begründung in das passende
Dokument unter `technik/` und die Zeile verweist darauf.
