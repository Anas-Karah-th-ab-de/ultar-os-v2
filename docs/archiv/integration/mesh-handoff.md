# „Auf anderem Gerät weitermachen“ (Verbund-Übergabe, A5/A6)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Entwürfe, Stelle, Fenster vorn, Ultar Office; Zweig `offen/w4-verbund`, Linux) · 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Linux (zwei echte `ultar-mesh`-Dienste mit je einem Bus, echter Compositor; auf einem Gerät nicht gelaufen)

## Zweck

Die Oberflächen der Übergabe auf Desktop und Telefon, ihre Bus-Aufrufe, die Fehlerzustände und die
Tests. Dienst und Kopplung im Allgemeinen: `docs/integration/ultar-mesh.md`; Bilder und Texte:
`docs/ui/mesh.md`; Tafeln: `design/boards/project/{MeshSend,MeshIncoming,MeshStates,CompactMeshSend,
CompactMeshIncoming}.dc.html`.

## Aufbau

### Ablauf

```
App (Telefon)  --mesh.set_activity-->  ultar-mesh A  ~~ Noise ~~  ultar-mesh B  --sysdialog.handoff--> Dialog (Rechner)
Shell (Telefon) --mesh.handoff_send-->        |                         |        <-- Annehmen / Ablehnen
Shell  <-- mesh.handoff_progress (Asked, Accepted, Opened | Declined | Expired | Failed)
                                              ultar-mesh B --launcher.start--> App öffnet an derselben Stelle
                                              ultar-mesh B --mesh.received--> Shell (Rechner): Hinweis „Öffnen“
```

* Vor der Antwort der Person wird nichts geschrieben und nichts geöffnet. Keine Antwort in 60 s = abgelehnt.
* Mit einem Ziel (`HandoffSend { target: Some(..) }`) geht das Angebot sofort ab; ohne Ziel antwortet der
  Dienst mit `Offered`, `Choose(Liste)`, `NoTarget` oder `NoActivity`.
* Die empfangende Seite fragt über den Systemdialog (`sysdialog.handoff`, `AskHandoff`); der Dialog
  antwortet mit `HandoffDecision { accept, activation_token }` – mit dem Token des Druckes auf „Annehmen“ bekommt
  das Fenster, das sich öffnet, die Tastatur.
* **Ungespeichertes reist als Entwurf.** Dann steht in der Frage eine Zeile mehr (`dialog.handoff.draft`: „Entwurf: Die
  Änderungen sind auf … noch nicht gespeichert.“). Gespeichert wird er beim Empfänger erst nach „Annehmen“, unter
  freiem Namen im Ordner für empfangene Dateien; das eigene Gerät behält Datei und offene Änderungen, wie sie sind.
* **Das Fenster vorn entscheidet**, nicht die App, die zuletzt etwas gemeldet hat: Die Hülle nennt App und
  Fenstertitel, der Verbund nimmt die Meldung, deren Titel darin steht.
* Hat das andere Gerät die App nicht, öffnet dort die App, die solche Dateien öffnet (ein Brief des Telefons in Ultar
  Office und umgekehrt). Einzelheiten zu allem: `docs/integration/ultar-mesh.md`, „The open file travels with the
  activity“.

### Oberflächen

| Oberfläche | Tafel | Wo | Eintritt |
|---|---|---|---|
| Auswahl am Rechner | `MeshSend` | `platform/ultar-desktop/src/view/mesh_send.rs`, `shell/handoff.rs` | Eintrag „Auf anderem Gerät weitermachen“ im Menü der aktiven App, **Super+K** (Super+Umschalt+M stellt minimierte Fenster wieder her); der Pfeil der Kachel öffnet die Geräteliste (`qs.mesh.list`) |
| Frage am Rechner | `MeshIncoming` | `platform/ultar-desktop/src/dialog/handoff.rs` | Systemdialog |
| Hinweise am Rechner | `MeshStates` | `view/mesh_toasts.rs`, `app/desktop/mesh_toasts.rs`, `model/mesh.rs` | Toolkit-Toasts mit Abbrechen / Erneut versuchen / Öffnen |
| Geräteliste (Kachel-Pfeil) | – | `view/mesh_list.rs` | Seite `QuickPage::Mesh` im Schnellmenü |
| Auswahl am Telefon „Weitergeben“ | `CompactMeshSend` | `platform/ultar-mobile/src/view/mesh.rs`, `model/mesh.rs` | Karte der App in den letzten Apps **halten und nach oben wischen** (`drag_click`), Knopf „Auf anderem Gerät weitermachen“ der Karte, Pfeil der Kachel (App im Vordergrund) |
| Frage am Telefon „Annehmen?“ | `CompactMeshIncoming` | `platform/ultar-mobile/src/dialog/handoff.rs` | Systemdialog des Telefons |
| Hinweise am Telefon | – | `view/mesh.rs` (`notice`) | Karte über der Navigationsleiste mit Knopf und Schließen |

### Bus-Aufrufe

| Aufruf / Thema | Wer | Wofür |
|---|---|---|
| `mesh.set_activity` | Apps, Shell ersatzweise | was gerade offen ist (App, Titel, Ort, Datei) |
| `mesh.handoff_send { target }` | Shell Rechner und Telefon | Angebot abschicken |
| `mesh.offer_cancel { offer }` | beide Shells | wartendes Angebot zurücknehmen (Knopf „Abbrechen“ des Hinweises) |
| `mesh.handoff_progress` (Thema) | beide Shells | Ende eines eigenen Angebots → Hinweis |
| `mesh.state` (Thema, gehalten) | beide Shells | Mesh an, gekoppelte und erreichbare Geräte |
| `mesh.received` (Thema) | `ultar-mesh` → Shells | eine Datei ist im Eingang angekommen: `FileReceived { offer, from_name, title, uri }`; die Shell zeigt „Öffnen“ |
| `sysdialog.handoff` | `ultar-mesh` → Dialogdienst | die Frage beim Empfänger |

`mesh.received`: Vertrag in
`system/core/ultar-bus/src/messages/mesh_received.rs`, Auslöser in
`system/services/ultar-mesh/src/arrived.rs`,
Veröffentlichungsrecht in `rootfs/etc/ultar/bus-policy.toml` (`system.mesh`). Es wird nur für eine Datei ohne
App gesendet (Stufe „nur Datei“); eine fortgesetzte Aktivität öffnet sich selbst.

## Verhalten und Grenzen

### Fehlerzustände (Tafel `MeshStates`)

| Zustand | Hinweis | Knopf | Aufruf |
|---|---|---|---|
| wartet auf Antwort | „Warte auf die Antwort von …“ | **Abbrechen** | `mesh.offer_cancel` |
| geöffnet | „… hat es geöffnet“ | – | – |
| abgelehnt | „… hat abgelehnt“ | – | – |
| niemand hat geantwortet (60 s) | „Keine Antwort von …“ | **Erneut versuchen** | `mesh.handoff_send` an dasselbe Gerät |
| Verbindung verloren / Fehler | „Nicht gesendet …“ | **Erneut versuchen** | `mesh.handoff_send` |
| Datei angekommen | „… hat … geschickt“ | **Öffnen** | `launcher.start` (Dateien, `uri`) |
| kein Gerät erreichbar | „Kein Gerät kann das jetzt annehmen“ | – | – |
| nichts im Vordergrund | „Nichts zum Weitermachen“ | – | – |

Das Wartehinweis-Fenster am Telefon dauert 65 s (die Frage dort endet nach 60 s), die übrigen 6 s; am Rechner
10 s (ein wartender Hinweis bleibt, bis das Ende kommt).

### Benannte Abweichungen von den Tafeln

1. **Gerätekarten und Touch-Ziele: keine Abweichung mehr** (24.12.2026). Die Tafeln `MeshSend`, `CompactMeshSend`
   und `CompactMeshIncoming` zeigen die Karten des Werkzeugkastens, wie sie gebaut sind (69/67/67 px, ohne
   Gerätesymbol), und die 44-px-Knöpfe des Telefons; die Konformanztests vergleichen jeden Kasten und kennen keine
   Ausnahme. Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar: Die gebauten Maße gelten, die Tafel folgt.
2. **Einstellungsseite** der Tafel `MeshStates` (`mesh.toggle`, `mesh.pair`, „Port nicht zu öffnen“ → Erneut):
   gehört `apps/ultar-settings`, nicht diesem Paket.
3. Das Telefon hat noch kein App-Menü auf dem Startbildschirm (langes Drücken, `mobile.app`); die Geste und der
   Knopf der Karte in den letzten Apps decken den Eintritt ab.

Eine Aktivität mit Datei geht nur über das Angebot der App und die Geste der Person
(`launcher.file_offer`, `launcher.file_offer_arm`; `docs/integration/ultar-mesh.md`, „The open file travels with the
activity“). Das gilt am Telefon wie am Rechner: Beide Hüllen nennen vor der Übergabe nur App und Titel, und was die
App selbst gemeldet hat, zählt.

### Was welche App mitgibt

| App | Datei | Ungespeichertes | Stelle |
|---|---|---|---|
| Texteditor | ja | Entwurf | Zeile `#line=N` |
| Dokument | ja | Entwurf (`.docx`) | Block `#bN` |
| Tabelle | ja | Entwurf (`.xlsx`) | Blatt und Zelle `#sheet=…&cell=…` |
| PDF | ja | Entwurf (Markierungen, Notizen, Formularwerte) | Seite `#page=N` |
| Medien | ja, auch der nächste Titel des Ordners | – | Sekunde `#t=N`, beim Abspielen läuft sie mit |
| Browser | – (Adresse der Seite; private Tabs nie) | – | – |
| Dateien | – (der gezeigte Ordner) | – | – |
| Ultar Office | ja, wie zuletzt gespeichert (Starter und Dateifenster melden es) | nein | nein |
| andere Apps | nein: die App öffnet sich dort | nein | nein |

## Prüfung

| Test | Was er beweist |
|---|---|
| `platform/ultar-desktop/tests/mesh.rs` | Kachel, Super+K, Auswahl, Geräteliste |
| `platform/ultar-desktop/tests/mesh_conformance.rs` | Tafeln `MeshSend`, `MeshIncoming`, `MeshStates` (Name, Kasten ±2 px, Farbe ±6, Zustand), Arabisch/Englisch, dunkel/hell |
| `platform/ultar-desktop/src/model/mesh.rs` (Unit) | Hinweise, Knöpfe, Ablauf |
| `platform/ultar-mobile/tests/clicks.rs` | Kachel, Karte, Halten + Wischen, Auswahl, Zurück, jeder Hinweis-Knopf |
| `platform/ultar-mobile/tests/mesh_conformance.rs` | Tafeln `CompactMeshSend`, `CompactMeshIncoming` |
| `platform/ultar-mobile/tests/mesh_e2e.rs` | echter Compositor + Bus mit Stellvertreter-Mesh |
| `system/services/ultar-mesh/tests/handoff.rs` | `mesh.received` für eine angekommene Datei; das Fenster vorn entscheidet |
| `system/services/ultar-mesh/tests/files_gate.rs` | die offene Datei und der Entwurf reisen über den echten Starter-Code |
| `system/services/ultar-mesh/tests/process.rs` | zwei Dienste als Prozesse: annehmen, ablehnen, Token, die hier passende App |
| `system/core/ultar-launcher/tests/drafts.rs`, `handover_apps.rs`, `from_window.rs` | Entwurf nur versiegelt und nach der Geste; eigene Bereiche; gewählter Speicherort |
| `platform/ultar-pick/tests/continued.rs` | was ein Fenster meldet: Datei, Stelle, Entwurf, nichts, Ende |
| `tests/continue_at.rs` in `ultar-editor`, `ultar-doc`, `ultar-media`; `tests/pick.rs` in `ultar-sheet`, `ultar-pdf` | jede App: öffnen an der Stelle, Entwurf |
| `external/ibis-office/pick/tests/shown.rs`, `host/tests/refusal.rs` | Ultar Office: Dateifenster und Starter melden das Dokument |
| `platform/ultar-mobile/tests/handoff_flow.rs` | zwei echte `ultar-mesh`-Dienste, je ein Bus: Geste am Telefon → Angebot → echte Dialog-Ansicht des Rechners, Annehmen gedrückt → Start derselben App an derselben Stelle (`#line=3`) → Hinweis „geöffnet“ am Telefon |

Die Konformanz-Tests sind in `tools/design-conformance/run.sh` eingetragen; die Tafel-Listen kommen aus
`tools/design-conformance/make_board_manifest.py` (`design/conformance/boards/*.tsv`).

Nicht gelaufen: auf einem Gerät; zwischen zwei echten Geräten.

## Offen

* siehe OFFEN-PLAN 6.4, 6.2 – zwei echte Geräte.
* siehe OFFEN-PLAN 6.12 – Übergabe: benannte Abweichungen von den Tafeln.
