# Lieferung und Betrieb

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 · Für: Verantwortliche für Releases, Betrieb und Schlüssel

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

1. Version setzen: `python3 tools/release/versionen.py --set X.Y.Z`, Pull Request, grün zusammenführen.
2. In GitHub Actions den Workflow „Delivery“ auf `main` mit Art und Kanal starten.
3. Freigeben. Verlangt der Signierdienst eine Freigabe (`SIGN_MIN=1`), prüft und unterschreibt der Inhaber mit
   `tools/release/freigabe-geben.sh <lauf>`. In der Testphase war `SIGN_MIN=0` eingestellt; für den Betrieb muss es 1 sein.
4. Ergebnis herunterladen und prüfen: `python3 tools/release/pruefe-lieferung.py <ordner> --signierer ultar-allowed-signers --fingerabdruck SHA256:…`
5. Am Referenzgerät installieren und aktualisieren, Ergebnis in [STAND.md](STAND.md) eintragen.

Eine Version mit vollständigen Artefakten (Tag `vX.Y.Z`) baut `release.yml`. Dieser Weg ist bisher nur trocken durchlaufen.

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

Sicherung, Überwachung und Lasttest sind noch nicht eingerichtet oder belegt (OFFEN-PLAN 7.9).
