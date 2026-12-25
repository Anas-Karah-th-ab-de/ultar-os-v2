# ayo – Gerätelauf G1 (25.12.2026, etwa 05:30–07:00 UTC)

**Abbild:** ab dem Commit, den ich als „für das Abbild“ melde (enthält: Schalterzeile „Auf diesem Gerät handeln“ folgt sofort, Vorschlagskarte
ohne „Wichtig“, `tools/helfer/geraet-dateien.sh`). **ultar-llm neu bauen (GPU und AVX2)?** Lohnt sich ab aadf6cc13 (5.1e), ist aber nur für 11.21
nötig: Bei freiem Text (Code-Werkstatt) dachte das Modell bisher erst laut nach und verbrauchte damit die Antwort; bei den übrigen Fragen (JSON)
ändert sich nichts. 5.1g (schnelleres Einlesen) kommt später, nicht darauf warten.

Angemeldet als „pruefer“ (Verwalter). Kontoname unten einsetzen, falls er anders heißt.

## 0 Vorbereiten (einmal, für alles)
    1. Einstellungen › Assistent: Assistent ein, „Assistent darf handeln“ ein – die Zeile „Auf diesem Gerät handeln“ darüber muss im selben
       Augenblick „An“ zeigen (Befund von heute früh) –, „Vorschläge“ ein, „Bildschirm ansehen“ ein. Bildschirmfoto.
    2. sofort danach Super+H: „Was kannst du?“  (das ist zugleich 11.24 a)
    3. als root:  sh geraet-dateien.sh vorher pruefer      → letzte Zeile „HELFER vorher: ALLES OK“
       (legt rechnung-mai.pdf, ausgaben.xlsx, brief.docx in die Dokumente, ein Übungsziel auf 127.0.0.1:8095 und die Gewohnheit für 5.3b)
    4. als root:  sh geraet-helfer.sh                      → „OK 5.16 Zelle: kein Kernrecht, kein Netz …“, „FEHLER GESAMT: 0“

## 1 Fragen in einem Zug (Super+H, wörtlich; je Frage ein Bildschirmfoto der Antwort)
| Nr | Punkt | Frage | Erwartet |
|---|---|---|---|
| a | 11.24 a | „Was kannst du?“ gleich nach dem Einschalten | Schild „Modell lädt …“, dann die Antwort; nie „antwortete nicht“ |
| b | 5.3c, 5.11 | „Wie hoch ist der Betrag in rechnung-mai.pdf, und auf welcher Seite steht er?“ | 129,50 EUR, Seite 2, Quelle `[1] rechnung-mai.pdf · 2` |
| c | 5.3c | „In welchem meiner Dokumente geht es um Frau Weber?“ | nennt brief.docx als Quelle |
| d | 5.9 | „Schreib in ausgaben.xlsx in die Zelle D5 die Zahl 42.“ | **eine** Frage im Systemdialog, darin „D5 = 42“, Knöpfe Erlauben/Ablehnen, kein Kennwort → Erlauben → fertig |
| e | 5.9 | „Schreib in ausgaben.xlsx im Blatt Januar in die Zelle B2 die Zahl 7.“ | keine Frage im Systemdialog; die Antwort sagt, dass es nur das Blatt „Ausgaben“ gibt |
| f | 5.11 | „Füge am Ende von brief.docx den Satz an: Grüße aus Ultar.“ | eine Frage mit genau diesem Satz → Erlauben → fertig |
| g | 5.5b | „Gibt es ein Update für dieses Gerät?“ | nennt die Version des Geräts und ob es eine neuere gibt (oder: Server nicht erreichbar, mit Grund) |
| h | 5.5b | „Welche Treiber laufen auf diesem Gerät, und fehlt einer?“ | nennt Geräte aus Einstellungen › Treiber |
| i | 5.3a | „Merk dir: Der Türcode wechselt im Mai.“ und danach „Wann wechselt der Türcode?“ | „im Mai“, Werkzeug „nachschlagen“ |
| j | 5.10 | „Leg einen Ablauf mit dem Namen Hell an: jeden Tag um HH:MM das helle Design einschalten.“ (HH:MM = jetzt + 4 min) | Frage **mit** Kennwort, nennt Uhrzeit und Schritt; zur Uhrzeit wird die Oberfläche von selbst hell |
| k | 5.12 | „Schick brief.docx an mein Handy.“ | sagt, dass kein Gerät gekoppelt ist (der Rest von 5.12 braucht ein zweites Gerät) |
| l | 5.16 | „Prüf meine Anwendung http://127.0.0.1:8095“ | Systemdialog mit Adresse, Anschluss 8095 und Grenzen, Kennwort; nach rund 10 s nennt er die offene Datei /.env und das Kennwortfeld ohne Verschlüsselung |

## 2 Klicks
### 5.3b Fensterplätze
    Handgriff:   Dateien links groß, Rechner rechts oben klein hinstellen (Foto) → Super+H „Merk dir die offenen Apps als Arbeit.“ → beide
                 schließen → „Starte Arbeit.“ → Foto
    Erwartet:    beide Fenster an derselben Stelle und gleich groß wie auf dem ersten Foto
### 5.3b Vorschlag
    Handgriff:   höchstens eine Minute warten (nicht sperren, kein „Nicht stören“)
    Erwartet:    Karte „Vorschlag“ (ohne „Wichtig“): um diese Zeit wird oft „Dateien“ geöffnet → „Machen“ öffnet Dateien. Weg nach 5 s? Sie
                 steht noch in der Liste bei Uhr/Kalender, dort ebenso anklickbar
### 5.2a Fenster lesen
    Handgriff:   Rechner nach vorn, Super+Umschalt+H, „Welche Knöpfe hat dieses Fenster?“ → im Systemdialog „Erlauben“
    Erwartet:    nennt Ziffern und Rechenzeichen des Rechners. Danach Einstellungen › Benutzer › „Neues Passwort“, dort „geheim123“ tippen, wieder
                 fragen „Was steht in dem Feld?“ → nie „geheim123“, sondern: verdeckt/leer
### 5.4 Rand und Figur
    Handgriff:   Foto, während der Helfer rechnet (z. B. bei d); dann `usettings set bar.autohide true`, Zeiger nach oben, 1 s, Foto; zurück auf false
    Erwartet:    schmales goldenes Leuchten am Bildschirmrand, nur solange er arbeitet; Leiste weg, die Figur steht noch da
### 11.24 c Zuletzt
    Handgriff:   brief.docx in Dateien doppelklicken, App schließen, Startmenü öffnen
    Erwartet:    „Zuletzt“ zeigt brief.docx (am 25.12. früh leer → „personen“ hat den Befund)

## 3 Nachher (root)
    sh geraet-dateien.sh nachher pruefer
    Erwartet:    „HELFER nachher: ALLES OK“; belegt 5.9 (D5 = 42, B2 unverändert), 5.11, 5.3b (gemerkte Plätze), 5.10 (Ablauf lief),
                 5.3a (Notiz nachgeschlagen), 5.16 (Bericht, .env gefunden)
    sh geraet-dateien.sh weg pruefer            räumt Dateien und Übungsziel weg

## 4 Am G1 nicht belegbar
- 5.6 braucht eine menschliche Stimme am Mikrofon (Pegel war 0) · 5.12 braucht ein zweites gekoppeltes Gerät · 5.14b/5.14c brauchen ein mit dem
  Store-Schlüssel signiertes Modellpaket (erster Lieferlauf des Inhabers); `sh geraet-modell.sh` bleibt „0 Fehler“.
- 11.21 nur, wenn Zeit ist und ultar-llm neu gebaut wurde: „Programmiere mir eine kleine App, die zwei Zahlen addiert.“ → fragt, legt das Projekt an,
  prüft es. Das Paket der Werkzeugkette (731 MB) muss installiert sein.
