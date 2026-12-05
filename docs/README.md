# Ultar OS v2 – Dokumente: was liegt wo

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Regel · Gilt: ja

Der **einzige Einstieg**. Wer neu ist (Mensch oder Agent), liest in dieser Reihenfolge:

1. `docs/STAND.md` – was läuft und womit es belegt ist (Gerät / QEMU / Linux / gebaut / unbelegt).
2. `docs/OFFEN-PLAN.md` – die einzige Liste offener Punkte, nach Wichtigkeit.
3. Das Fachdokument zum eigenen Thema (Tabellen unten).
4. Verbindliche Regeln: `docs/APP-RULES.md`, `docs/BRAND.md`, `docs/ARCHITECTURE-DECISION-SECURITY.md`.

## Regeln für diese Dokumente

- **Kopfzeile jedes Hauptdokuments** (alles direkt unter `docs/`, `docs/review/`, `docs/ui/`, Wurzel-`README.md`):
  `# <Titel>`, Leerzeile, dann
  `Stand: TT.MM.JJJJ · geprüft gegen `main` <Commit> · Art: <Regel|Plan|Entscheidung|Stand|Verlauf> · Gilt: <ja|teilweise – siehe …|nein, ersetzt durch …>`;
  englische Dokumente: `Status: YYYY-MM-DD · checked against `main` <commit> · Kind: <rule|plan|decision|status|history> · In force: <yes|partly – see …|no, replaced by …>`.
  „Verlauf“ heißt: beschreibt einen früheren Zeitpunkt und wird nicht fortgeschrieben.
- **Form der Fachdokumente** (`integration/`, `architecture/`): Kopfzeile
  `Stand: TT.MM.JJJJ · geprüft gegen `main` <Commit> · Beleg: <Gerät|QEMU|Linux|gebaut|unbelegt>`, danach die festen
  Abschnitte **Zweck / Aufbau / Verhalten und Grenzen / Prüfung / Offen / Verlauf** (englisch: **Purpose /
  Structure / Behaviour and limits / Verification / Open / History**). „Offen“ enthält nur Verweise auf Nummern in
  `OFFEN-PLAN.md`, keinen eigenen Text.
- Ein Dokument, eine Sprache (deutsch oder englisch); keine Mischung innerhalb eines Dokuments.
- Pläne (`*-PLAN.md`, `FREMD-APPS.md`, `ROADMAP-SECURITY.md`) führen je Schritt „gebaut / teilweise / offen“ mit der
  Nummer aus `OFFEN-PLAN.md`; die Einzelheiten des Offenen stehen dort.
- Stand steht **nur** in `STAND.md`, Offenes **nur** in `OFFEN-PLAN.md`. Fachdokumente beschreiben, wie etwas
  gebaut ist; sie führen keine eigene Arbeitsliste.
- Keine datierten Stand-, Livetest-, Befund- oder Prüfberichte als eigene Datei: das Ergebnis kommt in `STAND.md`,
  `OFFEN-PLAN.md` oder das Fachdokument. Alte Fassungen bewahrt die Git-Historie.
- Jede Aussage „läuft“ nennt ihre Belegstufe. Was nicht gelaufen ist, heißt „gebaut“ oder „unbelegt“.
- Entscheidungen (ADR) werden nicht gelöscht; eine überholte bekommt oben „ersetzt durch …“.
- Verweise der Form `claude/NAME.md` meinen die Projektablage des Inhabers **außerhalb** dieses Repositories.
- In den Fachdokumenten der ersten Wellen stehen Namen wie `CHANGES.patch`, `FIX1.patch`, `work/` oder
  `/home/claude/…`: das waren Lieferdateien der damaligen Sitzung, sie liegen nicht im Repository.

## Stand und Planung

| Datei | Inhalt |
|---|---|
| `STAND.md` | geltender Stand mit Belegstufe |
| `OFFEN-PLAN.md` | offene Punkte (Nummern 1.1–9.10), Fragen an den Inhaber (B1–B14), Großes nach Release 1, Zurückgestelltes, Erledigtes je eine Zeile |
| `TREIBER-STAND.md` | Stand je Treiber, Liste für die Freigabe des Beelink (dort B1–B13; nicht die B-Nummern der Liste offener Punkte) |
| `DRIVER-TARGETS.md` | Treiberziele der beiden Testrechner |
| `review/OFFENE-BEFUNDE.md` | Befunde der unabhängigen Prüfungen: behoben / kleine Reste (S-…, L-…) |
| `review/ultar-ui-runde-1.md` | Prüfbericht Baukasten vom 23.11.2026 – bleibt, bis seine kleineren Befunde einzeln nachgeprüft sind |
| `OFFEN-WARNUNGEN.md` | unbenutzter Code, der bewusst stehen bleibt (Ziel der `#[allow(dead_code)]`-Verweise) |
| `PLAN.md` | Umbauplan vom 22.11.2026 – **Verlauf**; bleibt, weil Code auf seine Abschnitte verweist (§3.0, §3.6, §3.7, §5.x, §7) |

## Pläne (freigegeben, in Umsetzung; Stand je Schritt im Dokument, Offenes in `OFFEN-PLAN.md`)

| Datei | Inhalt |
|---|---|
| `DATEIEN-EXPLORER-PLAN.md` | Explorer, Systemauswahl, Teilen zwischen Bereichen (OFFEN-PLAN 9) |
| `HELFER-AYO-PLAN.md` | Helfer, Stufen P1–P6 (OFFEN-PLAN 5) |
| `WERKSTATT-PLAN.md` | Werkstatt: der Helfer baut Apps, Abläufe, Treiber |
| `FREMD-APPS.md` | Apps aus Linux, Windows, Android: Sicherheit, Aufbau, Stufen P0–P7 |
| `ROADMAP-SECURITY.md` | Sicherheits-Fahrplan S1–S8, „Stand 7.2“ (Dienste als root, mit Begründung) |

## Entscheidungen (ADR)

| Datei | Entscheidung |
|---|---|
| `ARCHITECTURE-DECISION-SECURITY.md` | Sicherheitsarchitektur (verbindlich) |
| `SECURITY-THREAT-MODEL.md` | Bedrohungsmodell zur Sicherheitsarchitektur |
| `architecture/adr-warten-je-objekt.md` | Warten je Objekt statt eines Zählers für das ganze System |
| `architecture/adr-wecken-und-ruhe.md` | Wecken, Ruhe, Leichtschlaf für Apps |
| `architecture/dienste-bei-bedarf.md` | Dienste starten bei Bedarf (Auslöser) |
| `architecture/kern-altlast-3.7.md` | Installer, Startseite, Konsole aus dem Kern (S0–S7) |

## Vorgaben für Oberfläche und Apps

| Datei | Inhalt |
|---|---|
| `DESKTOP-SPEC.md` | Desktop, Installation, Komponenten |
| `COMPOSITOR.md` | Compositor: Aufbau und Verträge |
| `MOBILE.md` | Handy-Oberfläche |
| `APP-RULES.md` | Regeln für Apps |
| `BRAND.md` | Namen, Logo, öffentliche Angaben |
| `DEVICE-IDENTITY.md` | Geräte-Identität (Geräteschlüssel, Nachweis gegenüber dem Server) |
| `SYSTEM-UPDATE.md` | Update-Format, A/B, Signatur |
| `ui/CLICKS.md`, `ui/ICONS.md`, `ui/mesh.md`, `ui/CATALOG-PROPOSAL.md` | Klickverzeichnis der Tafeln, Symbole, Verbund-Oberfläche, Textschlüssel |
| `homepage/ultar-os.ar.md`, `homepage/ultar-os.de.md`, `homepage/ultar-os.en.md` | Texte für die Webseite |
| `ui/audit/` | Bestandsaufnahmen und Entwurfsprüfungen vom 22./23.11.2026 (Quelle für `inventory.toml`, siehe die Desktop-Vorgabe) |

## Fachdokumente je Baustein: `integration/`

Eine Datei je Baustein, Name = Baustein. Gruppen:

| Gruppe | Dateien |
|---|---|
| Kern | `kernel-device-interfaces.md`, `kernel-identities.md`, `kernel-isolation.md`, `kernel-memory-groups.md`, `kernel-process-wakeups.md`, `kernel-xsave-unix-sockets.md`, `kern-wine.md`, `zell-chown.md`, `zell-netz.md`, `boot-ab.md`, `verity-start.md`, `iommu.md` |
| Treiber | `intel-display.md`, `intel-gt.md`, `intel-npu.md`, `wlan.md`, `bt-intel.md`, `usb4.md`, `usb-net.md`, `virtio-gpu.md`, `vmware.md`, `netz-ton-mehrfach.md` |
| Start, Bus, Dienste | `ultar-init.md`, `ultar-bus.md`, `system-services.md`, `ultar-devd-daemon.md`, `ultar-driverpkg-devd.md`, `ultar-hal-profile.md`, `ultar-service-logd.md`, `ultar-settingsd.md`, `ultar-audiod.md`, `ultar-contactsd.md`, `ultar-voiced.md`, `ssh.md` |
| Oberfläche | `ultar-compositor.md`, `kernel-compositor-gaps.md`, `ultar-wayland.md`, `ultar-ui.md`, `desktop-shell.md`, `desktop-shell-matrix.md` (erzeugt von `tools/design-conformance/matrix.py`), `settings-wiring.md`, `settings-installer.md`, `themen.md`, `ultar-i18n.md` |
| Starter, Store, Apps | `ultar-launcher.md`, `ultar-store.md`, `file-picker.md`, `ultar-files.md`, `ultar-doc.md`, `ultar-sheet.md`, `ultar-pdf.md`, `ultar-images.md`, `ultar-media.md`, `ultar-disks.md`, `volumes-format.md`, `kamera-app.md`, `ultar-phone.md`, `remote-view.md` |
| Browser | `ultar-web.md`, `servo-bundle.md`, `servo-cell.md`, `servo-engine.md` |
| Fremd-Apps | `ultar-foreign.md` |
| Helfer | `ultar-agentd.md`, `ultar-llm-bus.md`, `ultar-llm-cloud.md`, `texterkennung.md` |
| Verbund | `ultar-mesh.md`, `mesh-calls.md`, `mesh-clipboard.md`, `mesh-handoff.md` |
| Installation, Release | `installer-boot.md`, `release.md`, `portal-publish.md`, `server-store-updates.md`, `ultar-check.md` |

## Außerhalb von `docs/`

| Ort | Inhalt |
|---|---|
| `README.md` (Wurzel) | Kurzvorstellung, Aufbau in sieben Bereiche, Bauen und Prüfen |
| `server/ultraos-server/API.md`, `DEPLOY.md`, `server/ultar-signd/SIGNING.md` | Konto-/Store-Server und Signierdienst |
| `devices/beelink-gti15/hardware.md`, `devices/thinkpad-p1-gen3/hardware.md` | Hardware der Testrechner |
| `tools/*/README.md`, `tools/*/LIESMICH.md` | je Werkzeug |

## Nicht der Stand von v2

- `docs/legacy/` – Dokumente des Vorgängers (v1, Linux-basiert, 22.11.2026). Code der alten Hülle `ultar-shell` und
  einzelner Dienste verweist noch darauf. **Nicht** als Beschreibung von v2 lesen.
- `devices/a30/docs/` – Samsung Galaxy A30 mit Samsung-Kernel; eingefroren, Updates alter A30-Installationen
  entfallen.
- `platform/ultar-shell/src/*_INTEGRATION.md`, `system/services/ultar-audio/src/*_INTEGRATION.md`,
  `system/services/ultar-ril/src/*_INTEGRATION.md` – Notizen zur alten Hülle (22.11.2026).
