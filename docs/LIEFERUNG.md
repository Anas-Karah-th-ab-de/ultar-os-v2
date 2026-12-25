# Lieferung und Betrieb

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Verantwortliche für Releases, Betrieb und Schlüssel

## Der Weg einer Lieferung

```mermaid
flowchart LR
  M["main, CI grün"] --> B["deliver.yml: Bau auf GitHub"]
  B --> S["Signieren auf dem eigenen Signierrechner"]
  S --> R["privates Repository ultar-lieferung"]
  R --> P["Portal reicht durch"] --> G["Gerät prüft Signatur"]
```

Geräte vertrauen nur der Signatur. GitHub, Portal und Webserver können eine Lieferung zurückhalten, aber keine fälschen.

| Art (`kind`) | Inhalt |
|---|---|
| `apps` | Store-Apps |
| `components` | Laufzeiten für Linux, Windows, Android |
| `update` | Systemupdate |
| `os` | Installationsmedium |
| `models` | Modellpakete für den Helfer |

Kanäle: `preview`, `beta`, `stable`, `lts`.

## Stufen der Freigabe

`python3 tools/release/release-tor.py stand` zeigt die Zähler und was je Stufe fehlt.

| Stufe | Verlangt |
|---|---|
| vorab (`beta`, `preview`) | CI auf genau diesem Commit grün, Kernprüfungen gelaufen |
| stabil (`stable`, `lts`) | drei solche Läufe in Folge |
| Produktion | 20 Läufe in Folge im ersten Anlauf, 14 fehlerfreie Nächte, Wurzel offline |

## Ablauf: eine Version ausliefern

1. Proben: `python3 tools/release/trockenlauf.py` fährt alle Schritte mit Wegwerfschlüsseln und veröffentlicht nichts. Letzte Zeile:
   `TROCKENLAUF: ALLES OK`.
2. Version setzen: `python3 tools/release/versionen.py --set X.Y.Z`, Pull Request, grün zusammenführen.
3. Prüfen, ob dieser Stand hinausdarf: `python3 tools/release/release-tor.py stand`.
4. Version markieren: Tag `vX.Y.Z-rcN` für einen Versuch, `vX.Y.Z` für die fertige Version. Den genauen Befehl druckt der Trockenlauf.
   Der Workflow „Release“ baut daraus die Version mit allen Artefakten.
5. In GitHub Actions den Workflow „Delivery“ auf `main` mit Art und Kanal starten. Er nennt vor dem Signieren jede offene Lizenzpflicht
   (`tools/release/lizenzpflichten.py`).
6. Freigeben. Verlangt der Signierdienst eine Freigabe (`SIGN_MIN=1`), prüft und unterschreibt der Inhaber mit
   `tools/release/freigabe-geben.sh <lauf>`. In der Testphase war `SIGN_MIN=0` eingestellt; für den Betrieb muss es 1 sein.
7. Ergebnis herunterladen und prüfen: `python3 tools/release/pruefe-lieferung.py <ordner> --signierer ultar-allowed-signers --fingerabdruck SHA256:…`
8. Am Referenzgerät installieren und aktualisieren, Ergebnis in [STAND.md](STAND.md) eintragen.

Bleibt ein Schritt rot, ist nichts veröffentlicht. Die Schritte 4 bis 6 und 8 kann nur der Inhaber. Bis zum Tag ist der Weg geprobt (Linux,
24. und 25.12.2026); ein echter Tag steht aus (OFFEN-PLAN 7.29), ebenso die Entscheidung zu acht Lizenzpflichten (OFFEN-PLAN 7.34).

## Browser-Bündel

Die Engine des Browsers (WPE WebKit) kommt als fertiges Bündel ins Abbild (`WEB_BUNDLE` von `tools/vm/make-vmware.sh`). Es trägt die Listen des
Tracking-Schutzes, und die altern: für jede Lieferung neu bauen, mit frisch geladenen Listen.

```bash
for l in easylist easyprivacy; do curl -fsSLO "https://easylist.to/easylist/$l.txt"; done
FILTER_LISTS="easylist.txt easyprivacy.txt" tools/release/web-pc.sh <Buildroot-Ausgabe> <Ziel>
```

- Ohne Listen bricht das Skript ab. Bis zum 25.12.2026 baute es dann still ein Bündel ohne Schutz, und eines davon kam ins Gerätepaket.
  `OHNE_FILTER=1` baut so eines mit Absicht.
- `<Ziel>/CHECK.txt` nennt Fassung und Datum der Listen, die Zahl der Regeln und wie lange ihre Übersetzung brauchte. Die macht die Engine des
  Bündels gleich hier (`web-filter-store.py`, braucht `bwrap`), damit es kein Gerät beim ersten Start tun muss.
- Urheber und Lizenz der Listen (GPL-3.0-or-later OR CC-BY-SA-3.0-or-later) stehen im Bündel in `share/licenses/EasyList.txt`, der Text der GPL
  daneben. Fehlen sie, lehnt `lieferkette.py --pruefe-abbild` das Abbild ab.
- `tools/release/web-check.sh <Bündel>` prüft das fertige Bündel mit seiner eigenen Engine: Karte statt leerer Seite, Zertifikate, Fragen und
  Formulare einer Seite, Tracking-Schutz, Heimnetz. Es läuft in einem eigenen Netz ohne Verbindung nach außen (als root oder mit
  Benutzer-Namensräumen) und endet mit `WEB-CHECK: OK`.
- Das Bündel darf älter sein als der Browser im Abbild, aber nicht neuer. Der Browser nimmt jeden Wirt ab Protokoll 3 (`ipc/messages.rs`) und
  verlangt von einem älteren nichts, was der nicht kann; ein neueres Protokoll als sein eigenes lehnt er ab und zeigt dann keine Seite. Mit einem
  alten Bündel fehlt nur das Neue: Karten für Zertifikate und Meldungen zu Formularen brauchen Protokoll 7.

## Ablauf: etwas zurückrufen

| Fall | Maßnahme | Wirkung |
|---|---|---|
| Fehler in einem Update | Release zurückziehen, höhere Version mit höherer Rückfallnummer liefern | Geräte nehmen die Korrektur und kehren nicht zurück |
| Unsichere Version installiert | wie oben | nach bestätigtem Start startet die alte nirgends mehr |
| Schlüssel `boot-kernel` oder `boot-rescue` verloren | Kennung in `system/core/ultar-secure/keys/boot-revoked.keyids`, neuer Schlüssel von der Offline-Wurzel | erst mit neuem Lader |
| Schlüssel `sb-db` verloren | neuen Schlüssel eintragen, alles neu signieren, dann alten sperren | Firmware lehnt alte Lader ab |
| Schlüssel `update` verloren | signiertes Rotationsdokument ausliefern (`key-ceremony.sh rotation`) | Geräte wechseln den Schlüssel |
| Schlüssel `store` verloren | per signierter Liste sperren, Pakete neu signieren | alte Pakete werden abgelehnt |

**Reihenfolge bei einem Vorfall:** Lieferungen anhalten, Umfang feststellen, Schlüssel sperren, korrigierte Version liefern, Kunden
informieren, Ursache in [SICHERHEIT.md](SICHERHEIT.md) und [OFFEN-PLAN.md](OFFEN-PLAN.md) festhalten.

## Signierrechner

- Sieben Online-Schlüssel liegen in einem verschlüsselten Container (`/opt/ultar`). Er öffnet sich nach einem Neustart über das TPM;
  Ersatz ist die Passphrase des Inhabers (`tools/release/sign-schluessel.sh`).
- Der Dienst `sign-dienst.py` hat kein Netz und protokolliert jede Signatur in `/var/log/ultar-sign/audit.log`.
- Es werden nur Lieferungen signiert, nie beliebige Daten. Private Schlüssel werden weder kopiert noch ausgegeben.
- Auf diesem Rechner sollen keine Prüfläufe der CI laufen. Zurzeit laufen sie dort; der Inhaber hat das Risiko am 24.12.2026 angenommen (PR-23).
- Offline-Wurzel, PK und KEK kommen nie auf diesen Rechner.

Einrichten: `tools/release/sign-dienst-einrichten.sh <freigabe-signers> 1`. Prüfen: `tools/release/test-sign-dienst.sh`.

## Server

Konto, Store und Updates bedient `server/ultraos-server` hinter einem Webserver. Einrichtung und Variablen:
[`DEPLOY.md`](../server/ultraos-server/DEPLOY.md), Schnittstellen: [`API.md`](../server/ultraos-server/API.md).

| Regelmäßig | Was |
|---|---|
| täglich | Zustand des Dienstes, freier Platz, Fehlerquote |
| wöchentlich | Dependabot-Vorschläge, Protokoll des Signierdienstes |
| monatlich | Sicherung zurückspielen und prüfen, Zertifikate |
| vor dem 30.06.2027 | `security.txt` erneuern (`SECURITY_TXT_EXPIRES` in `tools/release/site-src/pages.py`) |

Sicherung, Überwachung, Lasttest und das Ausrollen mit einem Befehl sind gebaut und unter Linux geprüft (24.12.2026), auf dem Server aber noch
nicht eingerichtet (OFFEN-PLAN 7.9).
