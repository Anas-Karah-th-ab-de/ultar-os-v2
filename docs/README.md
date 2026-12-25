# Ultar OS v2 – Dokumente: was liegt wo

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Regel · Gilt: ja

Der **einzige Einstieg**. Wer das System noch nicht kennt, liest zuerst die Einführung `docs/EINFUEHRUNG.md`
(Aufbau, Start, Bedienung mit Bildern, wichtige Pfade; auch englisch `EINFUEHRUNG.en.md` und arabisch `EINFUEHRUNG.ar.md`). Wer neu ist (Mensch oder Agent), liest in dieser Reihenfolge:

1. `docs/STAND.md` – was läuft und womit es belegt ist (Gerät / QEMU / Linux / gebaut / unbelegt).
2. `docs/OFFEN-PLAN.md` – die einzige Liste offener Punkte, nach Wichtigkeit.
3. Das Fachdokument zum eigenen Thema (Tabellen unten).
4. Verbindliche Regeln: `docs/APP-RULES.md`, `docs/BRAND.md`, `docs/ARCHITECTURE-DECISION-SECURITY.md`.

## Regeln für alle, die hier arbeiten (Mensch oder Agent)

Verbindlich für **jede neue Sitzung (Chat) – Mensch oder KI**. Der einzige Ort dieser Regeln; `AGENTS.md` und `CLAUDE.md` in der Wurzel verweisen nur hierher.

1. **Vor der Arbeit markieren.** Jede Sitzung liest beim Start die Tabelle „In Arbeit“ am Anfang von
   `docs/OFFEN-PLAN.md` und fängt nichts an, was dort schon steht (dann beim Eingetragenen oder beim Inhaber
   nachfragen). Danach trägt sie sich SELBST ein: `Nr | Was (ein Halbsatz) | Wer | Zweig | seit (Datum, UTC)` – „Wer“
   ist eine kurze Sitzungskennung (Thema + Datum oder der Sitzungs-Link). Diese eine Zeile kommt als erster kleiner
   Commit sofort auf `main` (`git pull --rebase origin main`, dann push), BEVOR die eigentliche Arbeit im eigenen Zweig
   beginnt. Hilfs-Agenten einer Sitzung tragen sich nicht ein; die Sitzung trägt ein. Eine Markierung, die älter als
   3 Tage ist und zu der es keinen Zweig mit Commits gibt, darf entfernt werden (von der Sitzung, die es bemerkt, mit
   einem Satz in der Commit-Nachricht).
2. **Nach der Arbeit austragen.** Mit dem Zusammenführen: Zeile aus „In Arbeit“ entfernen; den Punkt in
   `OFFEN-PLAN.md` berichtigen (erledigt → eine Zeile unter „Erledigt“ mit Beleg; teilweise → Zeile konkretisieren);
   `STAND.md` nachziehen, wenn sich ein Beleg geändert hat; das Fachdokument des Themas im selben Zweig berichtigen
   (Kopfzeile: Datum, geprüfter Commit, Belegstufe). Code ohne nachgezogene Dokumente gilt als nicht fertig.
3. **Bestehende Dokumente pflegen, keine neuen anlegen.** Stand steht nur in `STAND.md`, Offenes nur in
   `OFFEN-PLAN.md`, Entscheidungen des Inhabers in dessen Abschnitt B oder als ADR, das „Wie ist es gebaut“ im
   vorhandenen Fachdokument des Themas. VERBOTEN als neue Datei: Stand-, Befund-, Livetest-, Prüf-, Sitzungs-,
   Übergabe-, Plan- und „Notizen“-Dateien, datierte Berichte, Kopien oder Varianten vorhandener Dokumente. Ergebnisse
   solcher Arbeit gehören in die drei Stellen oben.
4. **Eine neue Datei nur in zwei Fällen:** (a) ein TECHNISCHES Fachdokument unter `docs/integration/` für ein Thema
   (Crate, Dienst, Treiber, Protokoll), das noch keines hat – in der einheitlichen Form (Kopfzeile, feste Abschnitte,
   „Offen“ nur Verweise); (b) eine EINLEITUNG oder Anleitung (Einstieg, Bedienung, Bau- oder Betriebsanleitung) oder
   eine Entscheidung (ADR unter `docs/architecture/`). Jede neue Datei wird im selben Commit im Index unten
   eingetragen; vorher prüfen, ob das Thema nicht schon ein Dokument hat (`grep -rIl '<thema>' docs`).
5. **Belegt statt behauptet.** „läuft“ nur mit Belegstufe (Gerät / QEMU / Linux / gebaut / unbelegt) und Datum; nichts
   als geprüft schreiben, was nicht gelaufen ist. Widerspricht ein Dokument dem Code, gilt der Code, und das Dokument
   wird berichtigt.

Zweige heißen `offen/<nr>-<stichwort>`, `fix/<stichwort>` oder `doku/<stichwort>`. Außer der Markierungszeile aus Regel 1 pusht
niemand ohne Auftrag des Inhabers. Vor jedem Zusammenführen muss `python3 tools/doku-check.py` ohne Befund enden (Index, Form der
Fachdokumente, Berichts-Dateinamen, Nummern in `OFFEN-PLAN.md`, Zeilen in „In Arbeit“); die CI ruft es im Schritt
„Document rules“ auf.

## Regeln für diese Dokumente

- **Kopfzeile jedes Hauptdokuments** (alles direkt unter `docs/`, `docs/review/`, `docs/ui/`, Wurzel-`README.md`):
  `# <Titel>`, Leerzeile, dann
  `Stand: TT.MM.JJJJ · geprüft gegen `main` <Commit> · Art: <Regel|Plan|Entscheidung|Stand|Verlauf|Einleitung> · Gilt: <ja|teilweise – siehe …|nein, ersetzt durch …>`;
  englische Dokumente: `Status: YYYY-MM-DD · checked against `main` <commit> · Kind: <rule|plan|decision|status|history> · In force: <yes|partly – see …|no, replaced by …>`.
  „Verlauf“ heißt: beschreibt einen früheren Zeitpunkt und wird nicht fortgeschrieben.
- **Form der Fachdokumente** (`integration/`, `architecture/`): Kopfzeile
  `Stand: TT.MM.JJJJ · geprüft gegen `main` <Commit> · Beleg: <Gerät|QEMU|Linux|gebaut|unbelegt>`, danach die festen
  Abschnitte **Zweck / Aufbau / Verhalten und Grenzen / Prüfung / Offen / Verlauf** (englisch: **Purpose /
  Structure / Behaviour and limits / Verification / Open / History**). „Offen“ enthält nur Verweise auf Nummern in
  `OFFEN-PLAN.md`, keinen eigenen Text.
- Ein Dokument, eine Sprache (deutsch oder englisch; die Einführung zusätzlich arabisch, je Sprache eine eigene Datei); keine Mischung innerhalb eines Dokuments.
- Pläne (`*-PLAN.md`, `FREMD-APPS.md`, `ROADMAP-SECURITY.md`) führen je Schritt „gebaut / teilweise / offen“ mit der
  Nummer aus `OFFEN-PLAN.md`; die Einzelheiten des Offenen stehen dort.
- Stand steht **nur** in `STAND.md`, Offenes **nur** in `OFFEN-PLAN.md`. Fachdokumente beschreiben, wie etwas
  gebaut ist; sie führen keine eigene Arbeitsliste.
- Keine datierten Stand-, Livetest-, Befund- oder Prüfberichte als eigene Datei: das Ergebnis kommt in `STAND.md`,
  `OFFEN-PLAN.md` oder das Fachdokument. Alte Fassungen bewahrt die Git-Historie.
- Jede Aussage „läuft“ nennt ihre Belegstufe. Was nicht gelaufen ist, heißt „gebaut“ oder „unbelegt“.
- Entscheidungen (ADR) werden nicht gelöscht; eine überholte bekommt oben „ersetzt durch …“.
- Verweise der Form `claude/NAME.md` meinen die Projektablage des Inhabers **außerhalb** dieses Repositories.
- Namen wie `CHANGES.patch`, `FIX1.patch`, `work/` oder `/home/claude/…` (Lieferdateien früherer Sitzungen, nie Teil des
  Repositories) kommen in den Fachdokumenten seit dem 05.12.2026 nicht mehr vor und dürfen nicht wieder hinein.

## Einleitung

| Datei | Inhalt |
|---|---|
| `EINFUEHRUNG.md`, `EINFUEHRUNG.en.md`, `EINFUEHRUNG.ar.md` | Einführung in das ganze System, je eine vollständige Fassung auf Deutsch, Englisch und Arabisch: Aufbau, Startkette, Installation, Bedienung mit beschrifteten Bildern in der Sprache der Fassung (`einfuehrung/<de|en|ar>/`, erzeugt von `tools/doku-bilder/einfuehrung.py`), Apps, Sicherheit, Update, wichtige Pfade, Einstieg für Entwickler |
| `RELEASE-ANLEITUNG.md` | Eine Version herausbringen, auf einer Seite für den Inhaber: Trockenlauf, Nummer, Marke, Lieferung, Prüfen, Zurückziehen |

## Stand und Planung

| Datei | Inhalt |
|---|---|
| `STAND.md` | geltender Stand mit Belegstufe |
| `OFFEN-PLAN.md` | offene Punkte (Nummern 1.1–9.10), Tabelle „In Arbeit“, Fragen an den Inhaber (B1–B27), Großes nach Release 1, Zurückgestelltes, Erledigtes je eine Zeile |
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
| `ARABIC-INFERENCE-PERFORMANCE.md` | Tempo der arabischen Erzeugung mit `ultar-infer` am GTi15 Ultra (OFFEN-PLAN 5.1g) |
| `HELFER-AYO-PLAN.md` | Helfer, Stufen P1–P6 (OFFEN-PLAN 5) |
| `HELPER-AGENT-ARCHITECTURE.md` | Helfer als Agent: Planer, Ursachen der Ablehnungen, Prüfung der Fremdprojekte (Auftrag 23.12.2026) |
| `WERKSTATT-PLAN.md` | Werkstatt: der Helfer baut Apps, Abläufe, Treiber; W5 App-Nachbau mit Dauerlauf (Abschnitt 12) |
| `FREMD-APPS.md` | Apps aus Linux, Windows, Android: Sicherheit, Aufbau, Stufen P0–P7 |
| `ROADMAP-SECURITY.md` | Sicherheits-Fahrplan S1–S8, „Stand 7.2“ (Dienste als root, mit Begründung) |

## Prüfung und Freigabe (Pre-Production)

| Datei | Inhalt |
|---|---|
| `SECURITY-AUDIT.md` | Read-only-Sicherheitsprüfung von `main` mit Befunden und Schweregrad (ersetzt `SECURITY-REVIEW.md`) |
| `PRE-PRODUCTION-READINESS.md` | Reifegrade getrennt (Sicherheit, Technik, Produkt) und alle Kriterien mit PASS/PARTIAL/FAIL/NOT VERIFIED |
| `PRODUCTION-READINESS.md` | Produktionsreife x86-64-Desktop (PROD-1, vom Inhaber verlangt): Sperren mit Abnahmekriterium, jede offene Nummer mit Status und Umfang |
| `PRODUCTION-ACCEPTANCE.md` | Produktionsabnahme (PROD-1, vom Inhaber verlangt): Status, Erledigtes, Offenes, Gerätebelege, Noten |
| `PRE-PRODUCTION-REMEDIATION-PLAN.md` | Behebungsplan in Phasen 0–7 mit Nachweis je Aufgabe |
| `HARDWARE-TESTANLEITUNG.md` | Prüfliste A bis Z der Hardware-Prüfung am Beelink (Prüfweg, Befehl, Erwartung je Punkt) mit fester Berichtsvorlage und Vollständigkeitsprüfung, für `main` ab 5f25456e; Ergebnisse gehen in `STAND.md`, `OFFEN-PLAN.md`, `TREIBER-STAND.md` |
| `security/SECURITY-EXECUTIVE-SUMMARY.md` | Sicherheitsaudit SA-1 (13.12.2026, gegen `main` aa9ca905): Antworten, Noten 0–10, Index der zehn Berichte |
| `security/SECURITY-ARCHITECTURE-REVIEW.md` | SA-1: Architektur je Bereich (Start, Kern, Dienste, Treiber, Netz, Dateien, Lieferkette), Plattformen getrennt |
| `security/SECURITY-TEST-RESULTS.md` | SA-1: ausgeführte Tests mit Kommando, Commit, Protokoll; nicht Ausgeführtes mit Grund |
| `security/SECURITY-EVIDENCE-MATRIX.md` | SA-1: Sicherheitsbehauptungen mit Evidenzklasse E0–E6 |
| `security/SECURITY-COMPARISON.md` | SA-1: Vergleich mit GrapheneOS, Qubes OS, Ubuntu, Fedora, Tails nach offiziellen Quellen |
| `security/THREAT-MODEL.md` | SA-1: zehn Angreifermodelle, Grenzen, Restrisiken (ergänzt `SECURITY-THREAT-MODEL.md`) |
| `security/VULNERABILITY-REGISTER.md` | SA-1: Befunde V-01–V-17 mit Stufe, Nachweis, Status |
| `security/SECURITY-REMEDIATION-PLAN.md` | SA-1: Behebung R-01–R-21, Prüfaufträge P-01–P-08 für das Gerät |
| `security/SECURITY-CI-REQUIREMENTS.md` | SA-1: Pflicht-Tore der CI (CI-S01–CI-S16) und Ist-Zustand |
| `security/PRE-PRODUCTION-SECURITY-GATE.md` | SA-1: Freigabebedingungen mit Mindest-Evidenz und Ergebnis vom 13.12.2026 |

## Entscheidungen (ADR)

| Datei | Entscheidung |
|---|---|
| `ARCHITECTURE-DECISION-SECURITY.md` | Sicherheitsarchitektur (verbindlich) |
| `SECURITY-THREAT-MODEL.md` | Bedrohungsmodell zur Sicherheitsarchitektur |
| `architecture/adr-warten-je-objekt.md` | Warten je Objekt statt eines Zählers für das ganze System |
| `architecture/adr-treiber-benutzermodus.md` | Treiber im Benutzermodus: Weg, Reihenfolge; bis dahin Ring-Prüfung (`ultar-ringe`) |
| `architecture/adr-wecken-und-ruhe.md` | Wecken, Ruhe, Leichtschlaf für Apps |
| `architecture/adr-personen.md` | Mehrere Konten auf einem Gerät: eine Person zur Zeit, Trennung der Dateien und App-Daten durch Tausch im Starter |
| `architecture/adr-modellpakete.md` | Modellpakete bei der Ersteinrichtung: Gerät erkennen, Stufe vorschlagen, signiert laden (Netz oder USB-Stick), Baustein `ultar-modelpack` |
| `architecture/adr-x11-fremdprogramme.md` | X11-Programme der Fremd-Apps: ein X-Server je Zelle, Fensterverwaltung in der Brücke, Kiste `x11rb` |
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
| `PORTAL-KONTO.md` | Ultar-Konto ueber das Firmenportal: Anmeldung mit KM-Kundenkonto, Kaeufe (OFFEN-PLAN 10) |
| `ui/CLICKS.md`, `ui/ICONS.md`, `ui/mesh.md`, `ui/CATALOG-PROPOSAL.md`, `ui/STIL-ULTAR-KLAR.md` | Klickverzeichnis der Tafeln, Symbole, Verbund-Oberfläche, Textschlüssel, Stil „Ultar Klar“ (Grundsätze der Gestaltung) |
| `homepage/ultar-os.ar.md`, `homepage/ultar-os.de.md`, `homepage/ultar-os.en.md` | Texte für die Webseite |
| `ui/audit/` | Bestandsaufnahmen und Entwurfsprüfungen vom 22./23.11.2026 (Quelle für `inventory.toml`, siehe die Desktop-Vorgabe) |

## Fachdokumente je Baustein: `integration/`

Eine Datei je Baustein, Name = Baustein. Gruppen:

| Gruppe | Dateien |
|---|---|
| Kern | `kernel-device-interfaces.md`, `kernel-stopp.md`, `kernel-ext4.md`, `kernel-fat-schreiben.md`, `kernel-identities.md`, `kernel-isolation.md`, `kernel-memory-groups.md`, `kernel-process-wakeups.md`, `kernel-xsave-unix-sockets.md`, `kernel-cpu-schutz.md`, `kernel-aslr.md`, `kern-wine.md`, `zell-chown.md`, `zell-netz.md`, `kernel-tcp.md`, `ipv6.md`, `vpn-sperre.md`, `netz-anmeldung.md` (802.1X), `boot-ab.md`, `verity-start.md`, `secure-boot.md`, `bios-fernbedienung.md` (Firmware-Menü über Kamera + ESP32), `iommu.md`, `kern-zufall.md`, `pci-griff.md`, `usb-treiber.md`, `block-bruecke.md`, `ton-treiber.md`, `anzeige-treiber.md` |
| Treiber | `treiber-sicherheit.md`, `treiber-herstellerkern.md` (Vorgehen für Treiber über einem fremden Herstellerkern, aus der TV-Box), `intel-display.md`, `intel-gt.md`, `intel-npu.md`, `wlan.md`, `bt-intel.md`, `usb4.md`, `usb-net.md`, `virtio-gpu.md`, `vmware.md`, `netz-ton-mehrfach.md` |
| Start, Bus, Dienste | `ultar-init.md`, `ultar-bus.md`, `system-services.md`, `ultar-devd-daemon.md`, `ultar-driverpkg-devd.md`, `ultar-hal-profile.md`, `ultar-service-logd.md`, `ultar-settingsd.md`, `ultar-audiod.md`, `ultar-contactsd.md`, `ultar-docsign.md`, `ultar-print.md`, `ultar-voiced.md`, `ultar-reader.md`, `ultar-folderwatch.md`, `ssh.md` |
| Oberfläche | `ultar-compositor.md`, `sprachpakete.md`, `kernel-compositor-gaps.md`, `ultar-wayland.md`, `ultar-ui.md`, `desktop-shell.md`, `desktop-shell-matrix.md` (erzeugt von `tools/design-conformance/matrix.py`), `settings-wiring.md`, `settings-installer.md`, `themen.md`, `ultar-i18n.md` |
| Starter, Store, Apps | `ultar-launcher.md`, `ultar-store.md`, `file-picker.md`, `ultar-files.md`, `ultar-editor.md`, `ultar-doc.md`, `ultar-sheet.md`, `ultar-pdf.md`, `ultar-images.md`, `ultar-media.md`, `ultar-disks.md`, `ultar-tasks.md`, `volumes-format.md`, `kamera-app.md`, `ultar-codes.md`, `ultar-phone.md`, `ultar-terminal.md`, `remote-view.md` |
| Browser | `ultar-web.md`, `wpe-engine.md` (Servo am 21.12.2026 entfernt: `legacy/servo-engine.md`, `servo-cell.md`, `servo-bundle.md`) |
| Fremd-Apps | `ultar-foreign.md` |
| Helfer | `ultar-agentd.md`, `ultar-llm-bus.md`, `ultar-modeld.md` (Modellpakete einrichten), `ultar-llm-cloud.md`, `ultar-prueffreigabe.md` (Prüfmodus für eigene Anwendungen: Tor, Dienst, Zelle), `ultar-infer.md`, `texterkennung.md`, `ultar-codewerk.md` (Code-Werkstatt: programmierte Apps W3, Windows-Nachbau W5) |
| Verbund | `ultar-mesh.md`, `mesh-calls.md`, `mesh-clipboard.md`, `mesh-handoff.md` |
| Installation, Release | `installer-boot.md`, `release.md`, `delivery.md` (Lieferung über GitHub Actions, AWS KMS und das Portal), `portal-publish.md`, `server-store-updates.md`, `ultar-check.md`, `ci.md` (Jobauswahl der CI) |
| Sicherheit belegen | `angriffstest.md` (gleicher Angriff gegen Ultar und Ubuntu, Prompt für erlaubte Angriffstests, `security.txt`), `pruefpaket.md` (Prüfpaket für eine Prüfung von außen: Umfang, Bau- und Prüfweg, Restrisiken) |

## Außerhalb von `docs/`

| Ort | Inhalt |
|---|---|
| `AGENTS.md`, `CLAUDE.md` (Wurzel) | Einstieg für jede neue Sitzung: Pflichtschritte beim Start, Verweis auf die Regeln hier |
| `tools/doku-check.py` | prüft die Regeln für Dokumente (Pflicht vor dem Zusammenführen) |
| `design/entwuerfe/` | **Tafeln für blockierte Zeilen in `OFFEN-PLAN.md`, alle freigegeben vom Inhaber am 21.12.2026, Umsetzung offen** (TAF-1). Getrennt von `design/boards/`, bis eine Sitzung die Tafel mit dem Code umsetzt: dann im selben Zweig nach `design/boards/`, Klicks nach `actions.py`, `docs/ui/CLICKS.md`, `coverage.toml` (Ablauf in `KLICKS.md`). Erzeugt von `entwuerfe.py` aus denselben Bausteinen und Werten; Ansicht `index.html` mit Bildern aus `vorschau.py` |
| `README.md` (Wurzel) | Kurzvorstellung, Produkt und Grenzen (Zielplattform, Referenzgerät, Unterstütztes mit Belegstufe), Aufbau in sieben Bereiche, Bauen und Prüfen |
| `server/ultraos-server/API.md`, `DEPLOY.md`, `server/ultar-signd/SIGNING.md` | Konto-/Store-Server und Signierdienst |
| `devices/beelink-gti15/hardware.md`, `devices/thinkpad-p1-gen3/hardware.md` | Hardware der Testrechner |
| `devices/km-one/hardware.md` | KM One (eigenes Handy, in Entwicklung): Bauteile, Basis-Simulation im HAL, Daten vom Hersteller |
| `tools/*/README.md`, `tools/*/LIESMICH.md` | je Werkzeug |
| `rootfs/usr/share/ultar/handbuch/{de,en,ar}.md` | Handbuch für Nutzer (je Sprache eine Datei, im Abbild unter `/usr/share/ultar/handbuch/`); der Helfer sucht darin und antwortet daraus (`integration/ultar-agentd.md`, „Handbuch“) |

## Nicht der Stand von v2

- `docs/legacy/` – Dokumente des Vorgängers (v1, Linux-basiert, 22.11.2026). Code der alten Hülle `ultar-shell` und
  einzelner Dienste verweist noch darauf. **Nicht** als Beschreibung von v2 lesen.
- Samsung Galaxy A30: Gerätebaum, Kernbau und Unterlagen (`devices/a30/`, `kernel/linux/samsung-a30`, `tools/a30-cam`,
  `tools/a30-mic`, `tools/release/build-a30.sh`) sind seit 14.12.2026 nicht mehr im Repository (Entscheidung des Inhabers, A30 wird nicht weiter bearbeitet; Git-Verlauf bis `main` 42009dba).
- `platform/ultar-shell/src/*_INTEGRATION.md`, `system/services/ultar-audio/src/*_INTEGRATION.md`,
  `system/services/ultar-ril/src/*_INTEGRATION.md` – Notizen zur alten Hülle (22.11.2026).
