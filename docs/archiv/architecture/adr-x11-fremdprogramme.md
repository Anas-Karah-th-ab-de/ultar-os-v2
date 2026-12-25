# ADR: X11-Programme der Fremd-Apps – ein X-Server je Zelle, Fensterverwaltung in der Brücke

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 · Zweig `offen/w4-fremd` · Beleg: siehe [../integration/ultar-wayland.md](../integration/ultar-wayland.md), „Verification“

Status: **angenommen – Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar** (Auftrag: OFFEN-PLAN 3.21, „Xwayland je
Zelle mit kleiner Fensterverwaltung in der Brücke“) · gehört zu [../integration/ultar-wayland.md](../integration/ultar-wayland.md),
[../integration/ultar-foreign.md](../integration/ultar-foreign.md)

## Ausgangslage

Fremd-Apps sprechen in ihrer Zelle mit der Brücke `ultar-wayland`. Programme, die nur X11 können (Motif, Tk, Java/AWT, ältere
Electron- und SDL-Programme), starteten bisher gar nicht: es gab keine X-Anzeige.

## Entscheidung

1. **Ein X-Server je Zelle, erst wenn ihn ein Programm braucht.** Die Brücke hält `DISPLAY=:n` bereit und startet `Xwayland`
   (Paket des Linux-Bereichs) mit der ersten Verbindung, `-rootless`, ohne Grafikkarte, mit der Benutzer-Id der App. Kein
   gemeinsamer Server: unter X11 sieht jedes Programm die Tasten und Bilder jedes anderen am selben Server.
2. **Die Fensterverwaltung liegt in der Brücke** (`platform/ultar-wayland/src/x11`), nicht im Compositor: der Compositor kennt
   weiter nur Fenster über sein eigenes Protokoll, X11 vergrößert seine Angriffsfläche nicht.
3. **Neue Kiste `x11rb` 0.13** (mit `x11rb-protocol` und `gethostname`), Lizenz MIT/Apache-2.0, reines Rust, kein `unsafe` in der
   benutzten Auswahl (`default-features = false`, Erweiterungen `composite` und `xfixes`), keine Netzaufrufe: die Verbindung ist ein
   schon offener Socket zum eigenen X-Server. Ein eigener X11-Leser wären rund 1500 Zeilen Protokoll ohne Erprobung.

## Verworfen

- **Ein X-Schirm in einem Fenster** (Xwayland mit Wurzelfenster): keine einzelnen Fenster, keine Titelleiste, keine Größe je Programm.
- **Ein X-Server für alle Fremd-Apps:** hebt die Trennung der Zellen auf.
- **Fremde Fensterverwaltung in der Zelle:** ein weiteres Paket, das unsere Regeln (Tastenbesitz, Zwischenablage nur nach einer
  Handlung der Person) nicht kennt.

## Grenzen

Ziehen und Ablegen von und zu X11-Programmen (XDND), Systemleistensymbole und die Auswahl mit der mittleren Maustaste gibt es
nicht. X11-Programme zeichnen für eine Skalierung von 1; der Compositor vergrößert ihr Bild.
