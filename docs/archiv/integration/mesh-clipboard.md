# Geteilte Zwischenablage zwischen gekoppelten Geräten (Verbund B5)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Ablauf nach 2 Minuten, Zweig `offen/w3-verbund`, Linux) / 21.12.2026 (Sperre, 6.10: Zweig `offen/fn6-verbund-netz`, Linux) / 05.12.2026 · geprüft gegen `main` 4eee87dd (6.10: `main` 93c369e mit dem Zweig) · Beleg: Linux (Ende-zu-Ende-Test mit echtem kopflosem Compositor und echtem `ultar-mesh`; auf einem Gerät nicht gelaufen)

## Zweck

Kopieren auf einem Ultar-Gerät, Einfügen auf dem gekoppelten Gerät – Text und Bilder; vertrauliche Einträge
verlassen das Gerät nie. Dieses Dokument beschreibt Compositor-Rolle, Verbund-Dienst, Einstellung, Hinweis
und die Tests. Dienst und Kopplung im Allgemeinen: `docs/integration/ultar-mesh.md`.

## Aufbau

```
App A (Fenster im Fokus)          Compositor A        ultar-mesh A  ~~ Noise ~~  ultar-mesh B       Compositor B        App B
 Strg+C  --SetSelection-->  merkt die Auswahl  --SelectionChange-->  liest Text/PNG      ...   Frame Clip / ClipImage   --BridgeSetSelection-->  bietet an  --SelectionOffer-->  Strg+V
                                              <--BridgeReadSelection--                                                                      <--ReadSelection--
```

* Der Compositor gibt die Auswahl sonst nur der App im Fokus (`state/transfer.rs`). Für den
  Verbund gibt es eine eigene, eng begrenzte Rolle: die **Zwischenablage-Brücke**.
* Der Verbund-Dienst (`ultar-mesh`, Benutzer 833) ist die einzige Brücke. Er verbindet sich nur,
  solange der Verbund eingeschaltet ist; ausgeschaltet liest nichts die Zwischenablage.
* Ohne Compositor-Socket (`--compositor`) oder ohne das Recht bleibt die Zwischenablage auf dem
  Gerät; der Dienst versucht es alle 2 s still erneut.

### Compositor: Recht `ui.clipboard-bridge`

| Was | Wert |
| --- | --- |
| Recht | `Rights::CLIPBOARD_BRIDGE` (Bit 512), Manifestname `ui.clipboard-bridge` |
| Vergabe | nur über `rootfs/etc/ultar/compositor-rights.toml`: `833 = "ui.clipboard-bridge"` (wie `ui.capture` für 825). Apps können es nicht bekommen (`APP_GRANTABLE` enthält es nicht; Test `the_launchers_file_never_gives_the_system_ui`) |
| Anfrage 59 `BridgeSetSelection { mimes }` | bietet eine Auswahl an, deren Daten die Brücke selbst liefert (Kopie von einem anderen Gerät). Nur `text/plain;charset=utf-8` und `image/png`, höchstens 2 Typen, sonst `Malformed`. Die Auswahl ist als „anderes Gerät“ (`remote`) markiert und nie vertraulich |
| Anfrage 60 `BridgeReadSelection { mime }` | liest die aktuelle Auswahl. Nur die zwei Typen; Text höchstens 16 KiB, Bild höchstens 4 MiB (größere Übertragungen werden abgebrochen). Antwort wie bei einem Einfügen: `Data`-Stücke oder `TransferCancelled` |
| Anfrage 70 `BridgeSetOrigin(ClipOrigin)` (21.12.2026, UI-6) | nennt das Gerät des eben angebotenen Eintrags: Name (höchstens 64 Byte, nicht leer), Text oder Bild, Größe (Zeichen bzw. Bytes). Nur die Brücke, nur für ihre eigene, noch aktuelle Auswahl (sonst still verworfen), nicht gesperrt; sonst `Permission` |
| Ereignis 48 `SelectionOrigin(Option<ClipOrigin>)` (21.12.2026, UI-6) | geht an das Fenster im Fokus: nach `BridgeSetOrigin` mit dem Gerät, mit jedem Angebot an ein neu fokussiertes Fenster (Alter in Sekunden seit der Anfrage), `None`, wenn eine eigene Kopie oder die Rücknahme ein Angebot der Brücke ersetzt. `ultar-surface` hält es (`UiWindow::clipboard_origin`) |
| Ereignis 42 `SelectionChange { mimes, confidential }` | geht an jede Brücke, wenn der Mensch kopiert hat (`SetSelection` mit Fokus und frischer Nutzeraktion) |
| Gesperrte Sitzung | Brücken-Anfragen: Fehler `Permission`; `SelectionChange` wird nicht gesendet (auch nicht, wenn der Sperrbildschirm selbst kopiert) |
| Vertraulich | `confidential = true`, wenn das fokussierte Textfeld ein Passwortfeld ist (`TextInput.purpose == 2`, gesetzt von `ultar-ui`). Dann gibt der Compositor die Daten nie heraus (`TransferCancelled`) |
| Ohne Recht | beide Anfragen: `Permission` |
| Eigenes Angebot lesen | wird abgebrochen (keine Schleife) |

Der Client-Helfer steht in `ultar-surface` (`Client::bridge_set_selection`, `bridge_read_selection`);
Konstanten `CLIP_TEXT_MIME`, `CLIP_IMAGE_MIME`.

### Verbund-Dienst: Dateien (alle in `system/services/ultar-mesh/`)

| Datei | Aufgabe |
| --- | --- |
| `src/clip_bridge.rs` | Thread mit der Compositor-Verbindung: liest Kopien (Text vor Bild, eine zweite Änderung wartet auf das Ende der ersten, 5 s Zeit), bietet fremde Einträge an und liefert deren Daten stückweise (`SendRequest` → ein `SendData`) |
| `src/clip_service.rs` | Bus-Seite: Brücke starten/beenden (mit `set_enabled`), Hinweis über `notify.post` |
| `src/clipboard.rs` | Knoten: Text senden/empfangen (Recht beidseitig) |
| `src/clip_share.rs` | Knoten: Bilder, Lebensdauer 2 min, Hinweis höchstens alle 10 s |
| `src/clip_image.rs` | Bildstücke: Format, Zusammensetzen, Prüfungen |
| `src/wire.rs` | eine Zeile: `Frame::ClipImage(Piece)` (Tag `clip_image`) |

Dazu in `node.rs` (Feld `clip`, drei Effekt-Varianten, zwei
Frame-Zeilen, `tick`), `service.rs` (Feld `clip`, Effekt-Verteilung, Start/Stopp der Brücke),
`trust.rs` (Standardrechte), `bin/ultar-mesh.rs` (Option `--compositor PATH`).

### Bilder auf dem Draht (Frame `clip_image`, Version 1)

Ein Frame ist höchstens 60 000 Byte; ein Bild wird deshalb in Stücke zu je 32 KiB
(`wire::CHUNK`, base64) zerlegt:

```json
{"t":"clip_image","v":1,"seq":7,"total":300000,"sha256":"<64 hex>","index":0,"data":"<base64>"}
```

Der Empfänger nimmt die Stücke streng der Reihe nach (`index` = nächster erwarteter; ein
Stück 0 beginnt neu), nie mehr als `total` ≤ 4 MiB, prüft am Ende SHA-256 und PNG-Signatur und
verwirft Unvollständiges nach 30 s. Ein Stück mit unbekannter Version `v` wird ignoriert; ein
Gerät, das `clip_image` nicht kennt, liest `Unknown` und ignoriert den Frame (siehe `wire.rs`).
Es läuft höchstens ein Bild je Gerät gleichzeitig; Stücke von Geräten ohne Recht lösen nichts aus.

### Dienstdatei und Regeln

* `rootfs/etc/ultar/services/mesh.toml`: `--compositor /run/ultar/ui/compositor.sock`.
* `rootfs/etc/ultar/compositor-rights.toml`: `833 = "ui.clipboard-bridge"`.
* `rootfs/etc/ultar/bus-policy.toml` (`system.mesh`): `notify.post`.
* Abhängigkeit des Dienstes: `ultar-surface` (ohne Feature `ui`); keine externe Bibliothek dafür.
* `tools/check-layers.toml`: Ausnahme Dienste → `platform/ultar-surface` und
  `platform/ultar-compositor` (Brücke ist Client des Compositors; der Ende-zu-Ende-Test startet
  den echten kopflosen Compositor).
* Protokoll-Nummern in `ultar-surface`: Anfragen 59 und 60, Ereignis 42 (58 ist `ConfigureLook`).

## Verhalten und Grenzen

### Regeln

* **Recht „Zwischenablage teilen“ (`Right::Clipboard`) je Gerät, Standard aus.** Es gilt in beide
  Richtungen: dieses Gerät sendet seine Kopien nur an Geräte, die es hat, und nimmt Einträge
  nur von ihnen. Ein neu gekoppeltes Gerät bekommt es nicht (`DEFAULT_RIGHTS` = Übergabe, Dateien).
  Bereits gekoppelte Geräte behalten, was in `peers` gespeichert ist. Beide Geräte müssen es
  einschalten.
* **Vertrauliche Einträge verlassen das Gerät nie** (Compositor sendet sie der Brücke nicht;
  der Knoten verwirft sie zusätzlich).
* **Kein Echo:** was von einem Gerät kam, wird nicht zurückgeschickt (Text: gleicher Text; Bild:
  gleicher SHA-256).
* **Lebensdauer 2 Minuten** (`clip_share::LIFE`): `Node::tick` meldet `ClipboardClear`; die Brücke
  nimmt das Angebot zurück, **nur wenn es noch das Angebot des Verbunds ist** (eine neuere
  Kopie des Menschen bleibt).
* **Hinweis** „Auf <Gerät> kopiert – einfügen mit Strg+V“ über den bestehenden
  Benachrichtigungsdienst (`notify.post`, App-Id `org.ultar.mesh`, Dringlichkeit niedrig,
  Kategorie System), höchstens einer je 10 s (`NOTICE_GAP`); der Eintrag selbst kommt trotzdem.
  Schlüssel `mesh.clip.title` (`{arg0}` = Gerätename, Daten) und `mesh.clip.body` in
  `platform/ultar-desktop/locales/{ar,en,de}.ftl`.
* **Grenzen:** Text 16 KiB (`MAX_CLIP`), Bild 4 MiB (`MAX_IMAGE`), nur PNG.
* **„Von anderem Gerät“ (Tafel *MeshClipboard*, UI-6, 21.12.2026):** die Brücke nennt mit jedem Angebot das
  Gerät (`clip_bridge.rs` `origin_of`, Name aus `Node::peer_name`); `UiWindow` gibt die Herkunft an den
  Widget-Baum weiter (`Ui::set_paste_from`, Alter bei jedem Ereignis nachgeführt), so hat **jedes Textfeld**
  jeder App auf `ultar-ui` ein Menü (Zweitklick, langes Drücken, Menütaste; `platform/ultar-ui/src/ui/edit_menu.rs`,
  ein eigenes Menü des Felds geht vor) und der Text des Editors (`apps/ultar-editor/src/app/menu.rs`, dieselben
  Wörter `ui.edit.*`); dort heißt es „Einfügen von KM One“ mit einer Zeile „Text · 214 Zeichen ·
  vor 20 s · von einem gekoppelten Gerät“; Ausschneiden/Kopieren sind ohne Auswahl aus. Der Hinweis hat den Knopf
  „Ignorieren“ (`mesh.clip.ignore`): solange der Eintrag lebt, fragt der Dienst alle 2 s `notify.take_invoked`
  (kein Abonnement – Testwelten ohne diese Regel bleiben lauffähig) und nimmt den Eintrag mit `Bridge::clear`
  zurück, nur wenn er noch die Zwischenablage ist. Regel: `system.mesh` darf `notify.take_invoked`.

### Einstellung

Einstellungen › Verbund › (Gerät) › „Zwischenablage teilen“ – der bestehende Schalter
(`Grant::Clipboard`, `apps/ultar-settings`), Untertitel: „Kopierter Text und Bilder folgen;
Passwörter nie“ (ar/en/de angepasst). Wirkt sofort; beide Geräte stellen ihn für das andere ein.
Schon gekoppelte Geräte behalten ihre gespeicherten Rechte; die Voreinstellung „Zwischenablage aus“ gilt für
neue Kopplungen.

### Grenzen

* **Quelle „anderes Gerät“:** seit 21.12.2026 sagt der Compositor sie dem Fenster (Ereignis 48); nur das Menü
  des Editors nennt das Gerät – andere Apps und die Textfelder von `ultar-ui` zeigen sie noch nicht.
* **Ablauf nach 2 Minuten** ist seit 24.12.2026 auch mit echter Uhr gegen den echten Compositor geprüft
  (`tests/clip_e2e`, `an_entry_of_the_other_device_goes_after_two_minutes_an_own_copy_stays`, Linux): nach 100 s
  ist der fremde Eintrag noch da, bald nach 120 s fort; was der Mensch inzwischen selbst kopiert hat, bleibt.
* **Gesperrte Sitzung auf der Verbund-Seite:** der Compositor sagt der Brücke Sperren und Entsperren
  (`Event::SessionLocked`, seit 21.12.2026; einer Brücke, die sich an eine gesperrte Sitzung verbindet, sofort).
  Ein Eintrag eines anderen Geräts, der während der Sperre ankommt, wird gehalten und nach dem Entsperren
  angeboten; eine neue Kopie der Person oder die Rücknahme verwirft ihn (`clip_bridge.rs`, `held`). Geht die
  Sperre genau zwischen Senden und Annahme los, lehnt der Compositor ab und der Eintrag geht verloren.
* **Vertraulichkeit** hängt daran, dass die App das Feld als Passwort kennzeichnet. Kopiert eine
  App ein Passwort aus einem normalen Feld, erkennt der Compositor das nicht.
* Nur `text/plain;charset=utf-8` und `image/png`; sind beide angeboten, wird der Text gelesen.
* Rechte-Datei: der Test vergibt das Recht dem Benutzer des Tests; die Zuordnung `833` mit echter
  Kernel-Anmeldung (`SO_PEERCRED` unter dem Dienstmanager) ist auf einem Gerät nicht gelaufen.
* Das Bus-Thema `mesh.clipboard` (Text eines anderen Geräts) bleibt wie vorher bestehen; nur die
  Shell und die Einstellungen dürfen `mesh.*` abonnieren.

## Prüfung

| Test | Was bewiesen wird |
| --- | --- |
| `platform/ultar-compositor/tests/clipboard_bridge.rs` (10) | ohne Recht abgelehnt; Brücke liest Text/Bild; Passwort nie; gesperrt nichts (Lesen, Anbieten, Kopie auf dem Sperrbildschirm); fremde Typen nie; kein Rücklesen des eigenen Angebots; Text > 16 KiB und Bild > 4 MiB abgebrochen (4 MiB genau geht) |
| `platform/ultar-surface` `proto::tests` | Anfragen 59/60, Ereignis 42 rund (Kodierung/Dekodierung), Recht in `ALL` |
| `ultar-mesh` `clip_image` (6) | Stücke, 4-MiB-Grenze, falscher Hash/Lücke/Wiederholung/anderer Absender, Größenlüge, Nicht-PNG, neue Version, Langsamkeit, Stück passt in einen Frame |
| `ultar-mesh` `tests/clip.rs` (9) | zwei Knoten: Text und Bild kommen an; nichts ohne Recht (Standard aus, Empfänger ohne Recht, Bild); vertraulich nie, kein Echo; Ablauf nach 2 min (Text, Bild); ein Hinweis je 10 s; beschädigtes Bild; ungekoppelt nichts |
| `ultar-mesh` `tests/clip_e2e/` (1) | Ende zu Ende mit den ausgelieferten Bus-Regeln: je Gerät ein echter Compositor (kopflos) mit dem Recht, ein echtes `ultar-mesh` mit eigenem Bus, Stellvertreter für den Benachrichtigungsdienst, ein App-Fenster. Kopieren im Fenster des Telefons → Einfügen im Fenster des Rechners: Standard aus (nichts kommt), nach Einschalten Text (Deutsch/Arabisch) + Hinweis mit Gerätename, 300-KB-Bild bytegleich, Passwort kommt nie an (auch nicht im Bus-Thema `mesh.clipboard`), Recht zurückgenommen → verworfen, Gegenrichtung |
| `platform/ultar-compositor/tests/clipboard_bridge.rs` `the_bridge_is_told_when_the_session_locks_and_unlocks` | Brücke hört Sperren/Entsperren, eine spät verbundene Brücke die Sperre sofort, eine App nichts (Gegenprobe ohne die Brücke in `notify_session`: rot); 21.12.2026 |
| `ultar-mesh` `tests/clip_e2e` Schritt 6 | echter Compositor mit Sperrbildschirm: während der Sperre kopiert, nach dem Entsperren eingefügt (Gegenprobe ohne gehaltenen Eintrag: rot); 21.12.2026 |
| `platform/ultar-compositor/tests/clipboard_origin.rs` (2, 21.12.2026) | das Fenster im Fokus und ein später fokussiertes (mit Alter) hören das Gerät, die Rücknahme meldet `None`; Gegenprobe: eine App kann kein Gerät nennen (`Permission`), die Brücke nichts für ein fremdes Angebot |
| `platform/ultar-ui/tests/edit_menu.rs` (3, 21.12.2026) | jedes Textfeld: Zweitklick und Menütaste öffnen Ausschneiden/Kopieren/Einfügen/Alles auswählen, die wie ihre Tasten wirken; mit der Herkunft „Einfügen von KM One“ und die Zeile (en, ar wie auf der Tafel); Gegenprobe: Herkunft zurückgenommen → schlichtes „Einfügen“, ein eigenes Menü des Felds geht vor, ein Passwortfeld gibt nichts heraus |
| `ultar-surface` `proto::clip_origin` (21.12.2026) | Anfrage 70 und Ereignis 48 rund; ein leerer oder mit Steuerzeichen versehener Name wird abgelehnt |
| `apps/ultar-editor/tests/paste_from.rs` (3, 21.12.2026) | Menü mit „Einfügen von KM One“ und Zeile (Englisch, Arabisch), Zweitklick öffnet es, „Einfügen“ fragt die Zwischenablage wie Strg+V, „Kopieren“ mit Auswahl; Gegenprobe: eigene Kopie → schlichtes „Einfügen“ ohne Zeile |
| `ultar-mesh` `clip_bridge` `the_origin_names_the_device_kind_and_size`, `clip_service` (Hinweis mit „Ignorieren“) | Gerät, Art, Größe; ohne Namen nichts |
| `ultar-mesh` `tests/handoff.rs` | bestehender Zwischenablage-Test angepasst: Standard aus, dann freigegeben |

Nicht gelaufen: auf einem Gerät; zwischen zwei echten Geräten.

## Offen

* siehe OFFEN-PLAN 6.2 – zwei echte Geräte.
* siehe OFFEN-PLAN 6.10 – Zwischenablage im Verbund: Reste.
