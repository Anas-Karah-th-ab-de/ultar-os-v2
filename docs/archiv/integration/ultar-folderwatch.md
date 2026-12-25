# ultar-folderwatch: der Ordnerwächter (Auslöser „neue Datei in einem Ordner“ der Helfer-Abläufe)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 21.12.2026 · geprüft gegen Zweig `offen/ent3-beglaubigung-ausloeser` (PR #204, OFFEN-PLAN 5.10) · Beleg: Linux (.163, 21.12.2026: `cargo test --locked -p ultar-folderwatch` grün, Prozesstest am echten Bus); QEMU (.163, TCG, Ultar-Kern 0.9.8, 21.12.2026, Zweigstand e3c1c8c: `tools/kern-test/dienste-e2e.sh` „DIENSTE: ALLES OK“); Gerät unbelegt

## Zweck

Ein Ablauf des Helfers (`integration/ultar-agentd.md`, „Abläufe“) kann starten, wenn in einem Ordner der Person
eine neue Datei liegt. Der Helfer selbst bekommt dafür **keinen Dateizugriff**: der Ordnerwächter schaut in die
Ordner, die die Person in den Einstellungen gewählt hat, und sagt am Bus nur die **Kennung** des Ordners, in dem
etwas Neues liegt – keinen Pfad, keinen Namen, keinen Inhalt.

## Aufbau

- Crate `system/services/ultar-folderwatch`: `src/watch.rs` (was beobachtet wird, was neu ist; ohne Bus),
  `src/service.rs` (Busseite über `ultar_svckit`), `src/bin/ultar-folderwatch.rs`.
- Vertrag `ultar_bus::messages::folder_watch` (Dienst `folders`): `folders.watch { path }` →
  `Watching::{Id, NotAllowed, TooMany}`, `folders.unwatch { id }` → `Unwatched`, Thema `folders.added { id }`
  (nicht gehalten). Eine Kennung sind 16 Kleinbuchstaben-Hex (`is_id`), höchstens 32 Ordner (`MAX_WATCHED`).
- Im Abbild: `rootfs/etc/ultar/services/folderwatch.toml`, eigener Benutzer 864, Gruppe `userfiles` (836) zum
  Lesen der Bereiche, Wurzel `--root /data/ultar/areas`, Systemaufruf-Profil `app`, kein Kernrecht; Sockets in
  `bus.toml` und `logd.toml` (Gruppe 864), Kennungen in `ids.toml`.
- Busregeln (`bus-policy.toml`): `system.folderwatch` meldet `folders` an und veröffentlicht `folders.added`;
  nur `app.settings` ruft `folders.watch`/`folders.unwatch`; nur `system.agentd` abonniert `folders.added`.

## Verhalten und Grenzen

- Den Ordner wählt die Person im System-Auswahldialog (Einstellungen › Helfer › Abläufe, Auslöser „Neue Datei in
  einem Ordner“); die Einstellungen geben den Pfad an `folders.watch` und speichern im Ablauf nur Kennung und
  Anzeigenamen. Der Helfer kennt den Ablauf-Auslöser als `Trigger::Folder { id, name }`.
- Erlaubt sind nur echte Ordner unterhalb der Wurzel: jeder Pfadteil ein Ordner, kein Verweis (Symlink), kein
  `.`, `..` oder leerer Teil (Prüfung am Text vor jeder Normalisierung). Bei **jedem** Blick wird das erneut
  geprüft: ein später durch einen Verweis ersetzter Ordner wird nicht verfolgt.
- Alle 5 s (`LOOK_EVERY`) liest der Dienst die Namen in jedem Ordner (nur eine Ebene, höchstens 20 000 Namen);
  der erste Blick merkt nur, was da ist. Ein neuer Name ergibt einmal `folders.added { id }`. Ein unlesbarer
  Ordner beginnt von vorn, sobald er wieder lesbar ist.
- Was beobachtet wird, liegt je Person in einer Datei (`/data/ultar/folderwatch/people/<konto>/watched`, seit 25.12.2026,
  OFFEN-PLAN 1.6) und übersteht einen Neustart; beobachtet wird nur für die Person, die vorn ist. Die Liste eines entfernten
  Kontos wird gelöscht.
- Der Helfer startet den Ablauf nur, wenn er eingeschaltet ist, die Person dem Auslöser zugestimmt hat und das
  Gerät entsperrt ist (sonst wartet er); jeder Start steht im Prüfprotokoll (`integration/ultar-agentd.md`).
- Grenzen: Abfragen statt Kernel-Ereignissen (bis zu 5 s Verzug); umbenannte Dateien zählen als neu; entfernte
  Dateien werden nicht gemeldet.

## Prüfung

- Unit-Tests `src/watch.rs`: nur echte Ordner unter der Wurzel (Verweis, `..`, `/./`, außerhalb abgelehnt), ein
  neuer Name einmal und der erste Blick merkt nur, Höchstzahl und gespeicherte Liste übersteht Neustart.
- `tests/process.rs`: der Dienst am echten Bus – Ordner außerhalb abgelehnt, neue Datei kommt als Kennung allein.
- Helfer: `system/services/ultar-agentd/tests/flow_triggers.rs` (ohne Zustimmung oder bei fremder Kennung startet
  nichts; gesperrt wartet ein Ablauf bis zum Entsperren) und `src/flows_tests.rs` (ein Ordner nur mit eigener Kennung). Busregeln: `ultar-busd` `policy_agent_tests.rs`.
- Im System: `tools/kern-test/dienste-e2e.sh` (Beispiel `ultar-powerd/examples/dienstetest/helper.rs`) startet
  Ordnerwächter und Helfer mit ihren ausgelieferten Dateien unter `ultar-init` auf dem Ultar-Kern; Einstellungen
  legen einen Ablauf an, schalten ihn aus und löschen ihn, lassen einen Ordner der Bereiche beobachten und hören
  eine neue Datei als Kennung allein; ein Ordner außerhalb wird abgelehnt.

## Offen

- Kernel-Ereignisse statt Abfragen, sobald der Ultar-Kern dafür eine Schnittstelle hat.
- Gerätebeleg.

## Verlauf

- 21.12.2026: neu (OFFEN-PLAN 5.10, Zweig `offen/ent3-beglaubigung-ausloeser`).
