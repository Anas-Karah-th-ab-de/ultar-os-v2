# Sicherheitsaudit SA-1 – Zusammenfassung für Entscheider

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905, Abschnitt „Nach der Behebung SA-2“ gegen Zweig `claude/project-thread-5tco68` · Art: Stand · Gilt: ja – Momentaufnahme des Audits SA-1 mit Nachtrag SA-2

Prüfgegenstand: `Anas-Karah-th-ab-de/ultar-os-v2`, `main` `aa9ca9053607244fb261577a42588513e44ecee7` (13.12.2026), Version 0.9.5,
keine Releases, kein Versions-Tag. Prüfer: KI-Sitzung SA-1 (Claude) im Auftrag des Inhabers – **das ist keine unabhängige
Prüfung im Sinne von E6**; die Ergebnisse sind reproduzierbar, aber nicht von Dritten bestätigt. Umgebung: Cloud-Container, QEMU
nur TCG, **kein Gerät**.

## Die zehn Berichte

| Datei | Inhalt |
|---|---|
| `security/SECURITY-EXECUTIVE-SUMMARY.md` | dieses Dokument: Antworten, Noten |
| `security/SECURITY-ARCHITECTURE-REVIEW.md` | Architektur je Bereich A–G, Plattformen getrennt |
| `security/SECURITY-TEST-RESULTS.md` | was lief, mit Kommando, Commit, Protokoll; was nicht lief |
| `security/SECURITY-EVIDENCE-MATRIX.md` | 32 Behauptungen mit Evidenzklasse E0–E6 |
| `security/SECURITY-COMPARISON.md` | Vergleich mit GrapheneOS, Qubes, Ubuntu, Fedora, Tails (nur offizielle Quellen) |
| `security/THREAT-MODEL.md` | zehn Angreifermodelle, was Ultar nicht schützen kann |
| `security/VULNERABILITY-REGISTER.md` | 17 Befunde V-01–V-17 mit Nachweis und Status |
| `security/SECURITY-REMEDIATION-PLAN.md` | Behebung R-01–R-21, Prüfaufträge P-01–P-08 für das Gerät |
| `security/SECURITY-CI-REQUIREMENTS.md` | Pflicht-Tore CI-S01–CI-S16 und Ist-Zustand der CI |
| `security/PRE-PRODUCTION-SECURITY-GATE.md` | Freigabebedingungen und heutiges Ergebnis |

## Kernaussagen

1. **Nachweislich funktionieren (E4, QEMU):** W^X/NX, SMEP/SMAP, KPTI, Rechte- und uid-Trennung, Zellen, Syscall-Filter, IOMMU mit
   Interrupt Remapping, Brandmauer mit Default-Deny (Portscan/Flut/RST-Angriff 12/12), signierte Startkette (21/21), Secure Boot und
   TPM-Messung unter OVMF/swtpm (52/52), Update-Prüfung (656 Host-Tests), A/B mit Rückfall, Kernstopp. Selbst auf `aa9ca905`
   ausgeführt oder in CI auf `3fb596b6` belegt.
2. **Neu gefunden und bestätigt:** **Ultar hat keine ASLR** (V-01) – Code, Daten, Heap, Stapel und mmap liegen in jedem Prozess an
   derselben Adresse; die Dokumentation erwähnt das nicht. Alle Vergleichssysteme haben ASLR laut eigener Doku.
3. **Größtes Systemrisiko:** Ein einziges GitHub-Konto ohne Vier-Augen-Prinzip (V-03) steuert Code **und** den Online-Schlüssel, der
   zugleich Wurzel der Startkette und Update-Anker ist (V-02). Wer das Konto übernimmt, kann alle Geräte dauerhaft übernehmen.
4. **Nur teilweise:** Secure Boot (am Gerät nie eingeschrieben, V-04), TPM (kein Sealing, keine Attestierung, V-05), Treiberisolation
   (Ring 0, nur DMA isoliert, V-07), Privilegientrennung (Launcher und SSH-Lauscher mit starken Rechten, V-06, V-15), CI-Schutz
   (letzter Vollauf rot, Tore nach dem ersten Fehler nicht gelaufen, V-09), Lieferkette (V-10, V-11).
5. **Plattform B (Galaxy A30)** hat keinen geprüften Start und einen nicht mehr gepflegten Kern (V-12) – nicht freigabefähig.

## Antworten auf die Fragen des Auftrags

| Frage | Antwort |
|---|---|
| Wie sicher ist Ultar nachweislich? | In QEMU sind die Grundmechanismen eines gehärteten Kerns und einer signierten Startkette reproduzierbar belegt. Am Gerät ist in SA-1 **nichts** belegt. Unabhängig geprüft ist nichts. |
| Was funktioniert tatsächlich? | Liste in Kernaussage 1, je Zeile Evidenz in der Matrix (EV-01–EV-21). |
| Was ist nur teilweise implementiert? | Secure Boot am Gerät, TPM-Sealing/Attestierung, Treiberisolation, Kill-Switch, Spekulationsschutz ohne eIBRS, Lizenzprüfung. |
| Welche Angriffspfade sind offen? | Speicherfehler in C/C++-Programmen ohne ASLR; Treiberfehler → Kern; Konto-Übernahme → Signatur; physischer Zugriff ohne eigene PK/KEK; Launcher als Ziel mit Dateirechten; A30 ohne Verified Boot. |
| Wo ist Ultar besser? | Grundeinstellung gegen Allzweck-Distributionen: kein offener Port, kein Ping, Dienste ohne root, Default-Deny am Bus (T4-01, EV-18); gemessen im Projekt-Vergleich gegen Ubuntu-Server-Standard. Das ist ein Vorteil der **Voreinstellung**, nicht der Mechanismen. |
| Wo ist Ultar schlechter? | ASLR/KASLR, Treiber-/Geräteisolation gegenüber Qubes, Hardware-Attestierung und Verified Boot gegenüber GrapheneOS, Reife und unabhängige Prüfung gegenüber allen. |
| Wo fehlen Vergleichsdaten? | Rollback, Recovery, Attestierung, Lieferkette bei Qubes/Ubuntu/Fedora; AOSP; jede Wirksamkeitsmessung fremder Systeme. |
| Was verhindert Pre-Production? | V-01, V-02, V-03, V-09 (und G-P5–G-P8 in `PRE-PRODUCTION-SECURITY-GATE.md`). |
| Was verhindert Produktion? | zusätzlich V-04, V-05, V-07, V-12 (falls B), fehlende Gerätebelege E5, fehlende unabhängige Prüfung E6. |
| Welche Tests müssen vor einer Veröffentlichung bestehen? | CI-S01–CI-S16 auf dem Veröffentlichungs-Commit und P-01–P-08 am Gerät mit dem veröffentlichten Abbild. |

## Noten (0–10)

Eine 10 setzt eine starke, **unabhängige** Evidenzbasis voraus; die hat kein Bereich. Jede Note nennt ihre Belege.

| Bereich | Note | Begründung (Evidenz) |
|---|---|---|
| Sicherheitsarchitektur | **6** | Gute Grundentscheidungen (abnehmende Rechte, Zellen, Filter, Verity, A/B, IOMMU-Pflicht – E4); Abzug: Ring-0-Treiber (V-07), keine ASLR (V-01), Rechtekonzentration (V-06), Vertrauenswurzel online (V-02) |
| Kernel Security | **5** | W^X/SMEP/SMAP/KPTI/Stapel/Kernstopp E4; `sysfuzz` E4; 548 `unsafe` begründet (E2), nicht zweitgeprüft; ASLR/KASLR fehlen; Retpoline/BHI fehlen; eigener Kern ohne externe Durchsicht |
| Prozessisolation | **6** | RECHTETEST, ZELLTEST, FILTERTEST lokal E4; 46/48 Dienste ohne root; Launcher/SSH-Lauscher stark (V-06, V-15) |
| Treiberisolation | **3** | nur DMA isoliert (E4 QEMU); alle Treiber in Ring 0; Benutzermodus nur ADR |
| Netzwerksecurity | **6** | Default-Deny und Flut-Festigkeit E4 (T4-01); kleiner IPv4-Stapel; kein Kill-Switch (V-16), kein externer Test, Gerät nicht in SA-1 |
| Boot Security | **5** | Startkette 21/21 und Secure Boot/TPM 52/52 E4 (QEMU); Wurzel online (V-02); am Gerät nicht eingeschrieben (V-04) |
| Update Security | **5** | Annahmeprüfung, Rollback-Index, A/B E3/E4; Schlüssel online, kein Gerätelauf, kein Release |
| Supply-Chain Security | **4** | Lock, deny, SBOM, SHA-Pins, reproduzierbares Abbild E3; kein Review, Admin-Umgehung nachgewiesen (V-03), Secrets als Schlüssel, ungepinnter Fremdcode (V-10), Lizenzen ungeprüft (V-11) |
| Hardware Security | **2** | TPM/IOMMU/Secure Boot nur emuliert (E4); in SA-1 kein Gerätebeleg; kein Sealing, keine Attestierung |
| Security Testing | **6** | breite QEMU-Tore, Fuzzing, Fehlerinjektion – reproduzierbar; Abzug: letzter Vollauf rot, Abbruch am ersten Fehler, kurze Fuzz-Zeiten, kein externer Pentest |
| Produktionssicherheit | **3** | Freigabe-Tor nicht bestanden (`PRE-PRODUCTION-SECURITY-GATE.md`); kein Release, keine Gerätefreigabe |

Die Noten liegen unter denen in `PRE-PRODUCTION-READINESS.md` (11.12.: Sicherheitsarchitektur 9, nachgewiesene Sicherheitsreife 7,5),
weil SA-1 die fehlende ASLR, die Admin-Umgehung und den roten Vollauf als Nachweislücken wertet und Herstellerdokumentation des
Projekts nicht als Beleg zählt.

## Bewertung ohne GitHub (Vorgabe des Inhabers, 13.12.2026)

Der Inhaber hat am 13.12.2026 festgelegt: **GitHub (Repository-Einstellungen, Actions-Pipeline, Secrets) gehört nicht zur echten
Produktion.** Diese Bewertung lässt GitHub deshalb weg und bewertet nur das System selbst: Kern, Lader, Dienste, Update, Schlüsselmodell,
Geräte. Die Tests bleiben gültig, weil sie Skripte im Repository sind und unabhängig von GitHub laufen (SA-1 hat sie lokal ausgeführt).

**Entfällt** für die Produktionsbewertung: V-03 (Branch-Schutz), V-09 (Zustand der GitHub-CI), V-17 (Umgebung `ultar-release`), aus V-10
der Workflow `llama-arm64.yml` und die abgeschalteten GitHub-Warnungen. Diese Punkte bleiben Risiken der **Entwicklung**, nicht des Produkts.

**Bleibt**, weil es im Produkt steckt:

| Befund | Warum es ohne GitHub bleibt |
|---|---|
| V-01 keine ASLR (HIGH) | Kern-Code, betrifft jedes Gerät |
| V-02 Wurzel = Update-Schlüssel (HIGH) | Schlüsselmodell im Abbild (`boot-root.ed25519` = Update-Anker); gleich, wo der private Schlüssel liegt. Der andere Weg im Repo (`tools/release/vps/`) hält Schlüssel ebenfalls online auf einem Server |
| V-04 Secure Boot am Gerät nicht eingeschrieben (HIGH) | Gerätezustand |
| V-07 Treiber in Ring 0 (HIGH) | Kernarchitektur |
| V-05, V-06, V-15 (MEDIUM) | Sealing/Attestierung, Rechte von Launcher und SSH-Lauscher |
| V-10 Rest, V-11 (MEDIUM/LOW) | vorgebautes `wpa_supplicant` im Abbild; Abhängigkeiten mit Meldungen und ungeprüften Lizenzen |
| V-13, V-16 (LOW) | Spekulation, kein VPN-Kill-Switch |

**Neu sichtbar:** Ohne GitHub gibt es im Repository **keinen festgelegten Produktions-Weg für Bau und Signatur**. Für die Produktion muss
er erst entstehen: Bau auf einem eigenen, abgeschotteten Rechner, reproduzierbar (die Skripte gibt es), Wurzel offline, Online-Unterschlüssel
in einem HSM oder Hardware-Token, Freigabe durch zwei Personen, alle Sicherheitstore (`SECURITY-CI-REQUIREMENTS.md`, unabhängig von
GitHub ausführbar) vor jeder Signatur.

### Noten ohne GitHub (0–10)

| Bereich | Note | Änderung zur Note oben, Grund |
|---|---|---|
| Sicherheitsarchitektur | **6** | gleich; GitHub war nicht Teil der Architektur |
| Kernel Security | **5** | gleich (V-01, V-13, ungeprüfte `unsafe`) |
| Prozessisolation | **6** | gleich |
| Treiberisolation | **3** | gleich |
| Netzwerksecurity | **6** | gleich |
| Boot Security | **5** | gleich: Mechanik E4 in QEMU, Wurzel = Update-Schlüssel, Gerät nicht eingeschrieben |
| Update Security | **5** | gleich: Prüfung im Gerät E3/E4, Schlüsselmodell schwach |
| Supply-Chain Security | **3** | −1: Die GitHub-Kontrollen (SHA-Pins, SBOM-Job, Mehrfach-Builder) zählen nicht mehr, ein Produktions-Ersatz existiert nicht; was bleibt: `Cargo.lock`, `deny.toml`, reproduzierbare Bau-Skripte |
| Hardware Security | **2** | gleich |
| Security Testing | **6** | gleich: Tests sind Skripte im Repo, lokal reproduziert; kein externer Test |
| Produktionssicherheit | **3** | gleich: kein Produktions-Bau- und Signierweg, kein Gerätebeleg, keine unabhängige Prüfung |

Ohne GitHub blockieren **Pre-Production**: V-01, V-02 und das Fehlen eines Produktions-Bau- und Signierwegs. **Produktion** blockieren
zusätzlich V-04, V-05, V-07, Gerätebelege (E5) und eine unabhängige Prüfung (E6).

Vorgabe des Inhabers 13.12.2026: Der A30-Code ist Altbestand und wird später komplett überholt; er zählt nicht in der Bewertung (Plattform D). Für die Neufassung gilt G-H8 (Verified Boot, gepflegter Kern).

## Nach der Behebung SA-2 (13.12.2026)

Freigabe des Inhabers 13.12.2026 13:39 UTC: die Befunde im Code beheben, Ziel mindestens 9 je Bereich. Umgesetzt im Zweig
`claude/project-thread-5tco68` (seit 13.12.2026 auf `main`), belegt in QEMU/TCG (`SECURITY-TEST-RESULTS.md` Abschnitt 6):

* **V-01 behoben**: ASLR für Programm, Lader, Stapel, mmap und Heap; KASLR – der Kern verlegt sich beim Start
  (`docs/integration/kernel-aslr.md`). Tor in `ci.sh`.
* **V-06 auf LOW**: Kennungsfenster im Kern; der Launcher erreicht mit `set_id`, `kill_any` und `chown` nur noch App- und
  Job-Kennungen, nie root.
* **Produktions-Weg ohne GitHub** als Werkzeug: Tore auf dem Freigabe-Commit, zwei Personen geben die Dateien frei,
  signiert wird nur ohne Netz (`tools/release/freigabe.sh`); das Tor lehnt heute die Online-Wurzel ab (V-02).
* **Berichtigt**: V-11 (Lizenzen werden geprüft), V-13 (BHI_DIS_S ist gesetzt), V-16 (kein VPN auf dem Ultar-Kern).

### Noten nach SA-2, ohne GitHub (0–10)

Regel des Auftrags: keine 10 aus eigenen Tests, keine künstlich hohen Noten. Ein Bereich erreicht 9 erst mit Gerätebeleg
(E5) und unabhängiger Prüfung (E6) – beides gibt es noch nicht.

| Bereich | SA-1 | SA-2 | Was sich änderte | Was für 9 fehlt |
|---|---|---|---|---|
| Sicherheitsarchitektur | 6 | **7** | ASLR/KASLR, Kennungsfenster | Treiber außerhalb Ring 0 (V-07), Offline-Wurzel (V-02), externe Prüfung |
| Kernel Security | 5 | **7** | ASLR + KASLR E4 (QEMU), Tor | Gerätelauf, Zweitdurchsicht der `unsafe` (R-07), externe Prüfung |
| Prozessisolation | 6 | **7** | Launcher ohne Weg zu root; SSH-Lauscher im Kennungsfenster 850–851 | SSH-Lauscher noch uid 0 mit `file_admin` (V-15), `file_admin` im Launcher teilen, Gerät |
| Treiberisolation | 3 | **3** | – | Benutzermodus-Treiber (R-13, Wochen) |
| Netzwerksecurity | 6 | **6** | V-16 berichtigt | externer Netztest, Gerät, IPv6/VPN mit Leckschutz |
| Boot Security | 5 | **5** | – | Offline-Wurzel (Inhaber), Secure Boot am Gerät eingeschrieben (Inhaber), Sealing (R-12) |
| Update Security | 5 | **5** | – | Offline-Wurzel, Gerätelauf eines echten Updates |
| Supply-Chain Security | 3 | **5** | Lizenzbefund berichtigt, Produktions-Weg mit Zwei-Personen-Freigabe und Offline-Signatur | Probelauf mit echten Schlüsseln, Schlüssel im HSM/Token, zweite Person benannt |
| Hardware Security | 2 | **2** | – | Gerätebelege P-01–P-08, Sealing, Attestierung |
| Security Testing | 6 | **7** | neue Tore (ASLR, KASLR, Kennungsfenster, Freigabe) | Vollauf aller Tore auf dem Freigabe-Commit, externer Pentest |
| Produktionssicherheit | 3 | **4** | Produktions-Weg vorhanden | erster echter Produktionslauf, Gerätefreigabe, externe Prüfung |

Ehrlich gesagt: Mit Code allein sind in dieser Runde 7 das Höchste. Die Schritte zur 9 liegen beim Inhaber (Offline-Wurzel,
Secure Boot am Gerät, zweite Person für die Freigabe, Gerätelauf) und bei einer unabhängigen Prüfung.

## Nächster Schritt

Ohne GitHub: zuerst R-03 (Offline-Wurzel, getrennt vom Update-Schlüssel) und ein eigener Produktions-Weg für Bau und Signatur (R-22).
Danach R-04 (ASLR) als erste Codeänderung – **erst nach Freigabe**.
