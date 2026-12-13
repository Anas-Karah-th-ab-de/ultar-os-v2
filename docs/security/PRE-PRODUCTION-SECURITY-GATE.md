# Sicherheitsaudit SA-1 – Sicherheits-Tor für Pre-Production und Produktion

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Regel · Gilt: ja – Vorschlag des Audits SA-1; verbindlich, sobald der Inhaber zustimmt

Ergänzt `docs/PRE-PRODUCTION-READINESS.md` (Freigabekriterien des Inhabers). Dieses Tor ist strenger: Es verlangt für jede Stufe
eine **Evidenzklasse** (Matrix in `SECURITY-EVIDENCE-MATRIX.md`) und nennt die Befunde, die eine Freigabe heute verhindern.

## 1. Ergebnis am 13.12.2026

| Stufe | Ergebnis | Grund |
|---|---|---|
| PRE-PRODUCTION (Software, ohne Hardware) | **NICHT BESTANDEN** | V-01, V-02, V-03, V-09 offen; letzter Vollauf rot |
| HARDWARE-VALIDATION | **NICHT BEGONNEN** für SA-1 (kein Gerätelauf auf aa9ca905) | V-04, Prüfaufträge P-01–P-08 offen |
| PRODUCTION | **NICHT BESTANDEN** | zusätzlich V-05, V-07, V-12 (falls B ausgeliefert), keine unabhängige Prüfung |

## 2. Bedingungen PRE-PRODUCTION (alle Pflicht)

| Nr | Bedingung | Mindest-Evidenz | Heute |
|---|---|---|---|
| G-P1 | Kein offener Befund CRITICAL; jeder HIGH behoben oder mit Datum und Begründung vom Inhaber akzeptiert | Register | 0 CRITICAL; 6 HIGH offen (V-01, V-02, V-03, V-04, V-07, V-12) |
| G-P2 | ASLR im Benutzerraum | E4 (Tor CI-S02) | fehlt |
| G-P3 | Wurzel der Startkette offline | E2 + CI-S15 | online |
| G-P4 | Pflicht-Review, `enforce_admins`, kein Merge ohne grüne CI | API + CI-S16 | nein |
| G-P5 | Vollständiger grüner Lauf aller Tore CI-S01–CI-S15 auf dem Freigabe-Commit | E4 je Tor, ein Lauf | letzter Vollauf rot (`80f4e64c`) |
| G-P6 | Lizenz- und Schwachstellenprüfung ohne unbegründeten Eintrag | E3 | Lizenzen rot, 1 Meldung unbegründet |
| G-P7 | Liste aller `unsafe` in Kern/Lader mit zweiter Durchsicht | E2 + Prüfer | Begründungen vorhanden, Zweitprüfung fehlt |
| G-P8 | Sicherheitsdokumente ohne Widerspruch zum Code | Durchsicht | V-14 offen |

## 3. Zusätzlich für PRODUCTION

| Nr | Bedingung | Mindest-Evidenz |
|---|---|---|
| G-H1 | Secure Boot mit eigenen PK/KEK am Zielgerät erzwungen (P-01, P-02) | **E5** |
| G-H2 | TPM 2.0 in Hardware: Messung und Untergrenze (P-03); Sealing der Datenpartition | E5 / E4 |
| G-H3 | VT-d + Interrupt Remapping am Gerät, DMA-Prüfung (P-04) | E5 |
| G-H4 | Netzangriff am Gerät aus zweitem Rechner (P-06) | E5 |
| G-H5 | Update und Downgrade-Abwehr am Gerät (P-07), Rückfall nach Fehlstart | E5 |
| G-H6 | Treiber-Isolation: mindestens USB und Netz im Benutzermodus **oder** schriftlich akzeptiertes Restrisiko mit USB-Sperre im gesperrten Zustand | E4 + Entscheidung |
| G-H7 | Unabhängige externe Prüfung (Pentest + Code-Review Kern, Lader, Update, Lieferkette) ohne offene CRITICAL/HIGH | **E6** |
| G-H8 | Plattform B nur mit Verified Boot und gepflegtem Kern – sonst nicht ausliefern | E5 |
| G-H9 | Signier-Umgebung mit Pflicht-Prüfer, belegt (V-17) | Nachweis |
| G-H10 | Melde- und Behebungsweg für Schwachstellen (security.txt, privates Melden aktiv – OFFEN-PLAN B30) | Nachweis |

## 4. Tests, die vor jeder Veröffentlichung bestanden sein müssen

CI-S01 bis CI-S16 (`SECURITY-CI-REQUIREMENTS.md`) auf dem Veröffentlichungs-Commit, Prüfaufträge P-01 bis P-08 auf einem Gerät mit
dem veröffentlichten Abbild (SHA im Bericht), dazu der Lieferlauf mit Freigabe durch einen Prüfer. Ein Test, der nicht lief, ist
nicht bestanden.
