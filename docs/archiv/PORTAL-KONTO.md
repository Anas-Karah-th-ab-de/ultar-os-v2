# Ultar-Konto über das Firmenportal (code-craft.tech/portal)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand 10.12.2026. Das Ultar-Konto ist das **Kundenkonto** im Firmenportal von KM Code Craft
(Repo `codecraft-platform`). Die E-Mail ist damit Pflicht. Mitarbeiterkonten des Portals werden **nie** mit
Ultar-Geräten verbunden – Kunden und Mitarbeiter bleiben getrennt (der Build-Bereich „Ultar OS“ im Portal
ist ein Mitarbeiterbereich und hat damit nichts zu tun).

## Anmelden am Gerät (Code statt Passwort)

```
Gerät (ultar-accountd)            Portal (code-craft.tech)              Ultar-Server (ultraos-server)
  ── link/start ─────────────────▶  Code XXXX-XXXX + Adresse
  zeigt Code + QR-Code               Kunde meldet sich an (ggf. 2FA),
  ── link/poll (alle 5 s) ───────▶   bestätigt das Gerät
  ◀──── signierte Bestätigung (Ed25519, 5 min, einmal)
  ── /v1/account/portal ──────────────────────────────────────────────▶  prüft Signatur, Kunde, Zeit, Einmaligkeit
  ◀────────────────────────────────────────────────────── Konto-Token (wie bisher), Gerät registriert sich
```

* Das Passwort wird nie am Gerät eingetippt. Der geheime Gerätecode bleibt auf dem Gerät, im Portal liegt nur
  sein SHA-256. Eine Bestätigung gilt 5 Minuten und wird vom Ultar-Server genau einmal angenommen.
* Signiert wird `ultar-portal-assertion-v1\n || base64url(json)`; den öffentlichen Schlüssel gibt das Portal
  unter `GET /api/v1/public/ultar/account-key` aus.
* Einstellungen → Konten → Ultar-Konto: „Mit KM-Konto anmelden“ zeigt Code, QR-Code, Adresse und Restzeit,
  „Abbrechen“ beendet das Warten. CLI: `ucloud portal [<portal>]`.

## Ältere Konten (Benutzername und Passwort)

Mit gesetztem Portal-Schlüssel ist die alte Anmeldung zu: `register`/`login` antworten `portal_required`.
Ein älteres Konto wird **einmal** in das Kundenkonto übernommen – mit Nummer und Geräten:

* Gerät ist noch mit dem älteren Konto angemeldet → Phase `LinkRequired` („Konto mit dem KM-Konto verbinden“);
  die Anmeldung mit dem KM-Konto nimmt das Konto über das vorhandene Token mit.
* Auf einem anderen Gerät: Benutzername und Passwort des älteren Kontos im Formular angeben (freiwillig).
* Zwei Konten werden nie zusammengelegt (`portal_already_linked`).
* `ULTRAOS_PORTAL_ENFORCE=1` (Standard): ein nicht verbundenes Konto ist abgeschaltet – jede kontogebundene
  Anfrage antwortet `portal_required`, bis es verbunden ist. `0` lässt ältere Konten weiterlaufen.
* Lost-Device-Wiederherstellung: ein Portal-Konto bestätigt statt mit dem Passwort mit einer frischen
  Bestätigung aus dem Portal. Das Passwort wird im Portal geändert (`/v1/account/password` →
  `portal_required`).

## Meine Ultar-Geräte (Portal)

Kunden sehen unter `/portal/ultar-geraete` alle Geräte ihres Kontos (Name, Ultar-Nummer, hinzugefügt, zuletzt
gesehen) und können sie umbenennen oder entfernen. Das Portal fragt den Ultar-Server mit einer je Aktion
signierten Bestätigung (`use=service`,
`act=devices.list|devices.rename|devices.remove|devices.command|entitlements.set`, 60 s) – es gibt kein
gemeinsames Geheimnis zwischen den Servern.

### Geräte steuern (seit 10.12.2026)

Knopf „Steuern“ bei jedem aktiven Gerät: **Klingeln**, **Sperren**, **Nachricht** (1–200 Zeichen). Mehr gibt es
mit Absicht nicht – kein Löschen, Orten, Programmstart: wer das Portal-Konto übernimmt, soll damit keine Daten
zerstören oder lesen können.

```
Portal ── devices.command ──▶ Ultar-Server (Tabelle device_commands, Schema 6)
                                  │ Sicherheitshinweis device_command an die verwaltenden Geräte
Gerät (ultar-accountd) ── GET /v1/device/commands (jede Minute, mit Geräte-Token) ──▶
   führt aus: lock → lock.lock · ring → notify.post (dringend) · message → notify.post (Text wörtlich)
   ── POST /v1/device/commands/done {id, ok} ──▶  Portal zeigt: wartet · abgeholt · ausgeführt · fehlgeschlagen · verfallen
```

* Kein Push: das Gerät fragt jede Minute (der Signalisierungs-Socket gehört den Anrufen). Ein Befehl verfällt
  nach 24 h, höchstens 5 warten je Gerät, nach 7 Tagen werden sie gelöscht; die letzten 5 stehen in der Liste.
* Unbekannte Befehle meldet das Gerät als fehlgeschlagen; ein Text wird gekürzt und nie als Schlüssel
  übersetzt.

## Käufe

| Funktion | Art | Wirkung |
|---|---|---|
| `vpn` – Ultar VPN | Laufzeit (monatlich/jährlich) | `/v1/vpn/peer` nur mit laufender Funktion; am Gerät **standardmäßig aus**, Schalter erst nach dem Kauf |
| `calls` – Anrufe über die Ultar-Nummer | Laufzeit | `/v1/turn-cred` und die Anmeldung am Signalisierungs-Socket nur mit laufender Funktion |
| `helper` – Helfer-Schlüssel | Laufzeit | der Helfer denkt mit dem großen Modell über den Ultar-Server, ohne eigenen Schlüssel der Person (Abschnitt „Helfer-Schlüssel“) |
| `app:<Kennung>` | einmalig | Premium-App des Store für immer (Berechtigung `app`) |

* Im Portal legt der Admin Preise mit **Ultar-Freischaltung** an (Katalog → Produkte; Produkte „Ultar VPN“,
  „Ultar Anrufe“, „Ultar Helfer-Schlüssel“ sind angelegt, noch ohne Preis und nicht öffentlich). Funktionen nur
  monatlich/jährlich, Apps nur einmalig.
* Der Kunde bestellt unter „Meine Ultar-Geräte → Funktionen & Käufe“ (normale Bestellung, Bezahlung per
  Rechnung). **Freigeschaltet wird, sobald die Rechnung bezahlt ist** – für das Kundenkonto, das bestellt hat;
  eine Laufzeit verlängert ab dem bisherigen Ende.
* Der Ultar-Server bekommt den ganzen Stand nach jeder Zahlung (`/v1/portal/entitlements`), mit jeder
  Anmeldung eines Geräts (`ent` in der Bestätigung) und beim Öffnen von „Meine Ultar-Geräte“.
* Das Gerät liest die Funktionen über `/v1/account/entitlements` (`features`) und zeigt sie in den
  Einstellungen („aktiv bis …“, „abgelaufen am …“, „nicht gekauft“).
* **Admin** (Portal → Ultar OS → „Ultar-Freischaltungen“): Funktionen bis zu einem Datum freischalten,
  verlängern oder entziehen, Apps einmalig freischalten – ohne Bestellung, protokolliert, sofort auf den Geräten.
  Eine entzogene App bleibt auf dem Ultar-Server (gekauft ist gekauft).
* Ohne Portal-Schlüssel (Testserver) verhält sich der Ultar-Server wie bisher (VPN und Anrufe ohne Kauf).

## Helfer-Schlüssel (seit 10.12.2026)

Gekauft heißt: der Helfer bekommt das große Modell, ohne dass die Person einen eigenen Schlüssel eingibt. Der
Schlüssel des Anbieters bleibt **auf dem Ultar-Server**; kein Gerät sieht ihn.

```
ultar-agentd ── llmcloud.complete ──▶ ultar-llm-cloud ── account.helper_ticket ──▶ ultar-accountd
                                          │                                      ── POST /v1/helper/ticket (Konto-Token)
                                          │◀──────────── Ticket h1.… (höchstens 1 h, nie über das Ende der Funktion)
                                          └── POST /v1/helper/complete (Bearer Ticket) ──▶ Ultar-Server ──▶ Anbieter
```

* Reihenfolge des Helfers bleibt: Modell auf dem Gerät → Modell eines eigenen Geräts im Verbund → großes
  Modell im Netz; dort zuerst der gekaufte Schlüssel (schon bezahlt), sonst der eigene Schlüssel der Person.
  Angezeigt wird dann „Ultar“.
* Nur `ultar-llm-cloud` darf ein Ticket holen (Bus-Regel `account.helper_ticket`). Er sieht vom Konto nur das
  enge Thema `account.features` (gekaufte Funktionen, nicht Name, Nummer, Geräte); der Helfer selbst sieht vom
  Konto nichts, sondern liest `helper_until` aus `llmcloud.state`.
* Ticket = HMAC-SHA-256 mit einem aus `ULTRAOS_SECRET` abgeleiteten Schlüssel; der Server prüft bei jeder
  Antwort die Funktion erneut. Grenzen: 120 Antworten je Konto und Stunde, 8 gleichzeitig, System ≤ 32 KiB,
  Frage ≤ 64 KiB, höchstens 8192 Token. Anthropic-Anfragen mit `fallbacks:"default"`; eine Ablehnung des
  Modells (`stop_reason: refusal`) gilt als „keine Antwort“.
* Ein abgelehntes Ticket ersetzt das Gerät einmal; endet die Funktion, wird das Ticket verworfen und nichts
  verlässt mehr das Gerät (ohne eigenen Schlüssel).

## Einrichtung

Portal (`/etc/codecraft/server.env`):

| Variable | Wert |
|---|---|
| `ULTAR_ACCOUNT_PRIVKEY` | Ed25519-Schlüssel (32 Byte, base64), nur auf dem Portal-Server: `openssl rand -base64 32` |
| `ULTAR_API_URL` | Ultar-Server, Standard `https://ultar.code-craft.tech` |
| `PORTAL_URL` | Adresse im QR-Code, Standard `https://code-craft.tech` |

Ultar-Server (`ultraos-server`):

| Variable | Wert |
|---|---|
| `ULTRAOS_PORTAL_PUBKEY` | öffentlicher Schlüssel aus `GET https://code-craft.tech/api/v1/public/ultar/account-key` |
| `ULTRAOS_PORTAL_ENFORCE` | `1` (Standard): ältere Konten bis zur Verbindung abgeschaltet · `0`: laufen weiter |
| `ULTRAOS_HELPER_KEY_FILE` | Datei mit dem Anbieter-Schlüssel des Helfer-Schlüssels (fehlt: Funktion aus); dazu `ULTRAOS_HELPER_API`, `_URL`, `_MODEL`, `_PER_HOUR`, `_PARALLEL` (`server/ultraos-server/DEPLOY.md`) |

Reihenfolge: Portal mit Schlüssel ausrollen → Schlüssel holen → Ultar-Server mit `ULTRAOS_PORTAL_PUBKEY`
neu starten (Schema 5 wird angelegt) → Geräte-Update mit der neuen Konto-Seite. Wer `ENFORCE=1` sofort setzt,
schaltet ältere Konten ab, bis sie verbunden sind – vorher die Geräte aktualisieren.

## Code

| Teil | Ort |
|---|---|
| Portal: Anmeldung, Geräte | `codecraft-platform/crates/server/src/routes/ultar_link.rs`, Seite `apps/web/src/pages/portal/UltarDevices.tsx` |
| Portal: Käufe | `routes/ultar_purchase.rs`, Migrationen `0043_ultar_link.sql`, `0044_ultar_purchases.sql` |
| Ultar-Server | `server/ultraos-server/src/portal.rs`, `features.rs` (Schema 5), `remote.rs` (Geräte steuern, Schema 6), `helper.rs` (Helfer-Schlüssel), `admin portal-status` |
| Gerät | `system/services/ultar-cloud/src/portal.rs`, `ultar-accountd/src/link.rs` (Phasen `Pairing`, `LinkRequired`), `link/remote.rs` + `link_daemon.rs` (Befehle, Ticket), Bus `account.portal_start`/`portal_cancel`/`helper_ticket`, Thema `account.features`, `ultar-llm-cloud/src/service.rs` (Helfer-Weg), Einstellungen `apps/ultar-settings/src/view/account.rs` |
| Ausrollen | `tools/release/vps/konto-portal.sh` (VPS, als root) |

## Ausgerollt (05.12.2026)

* Portal (`/opt/codecraft-platform`, Migrationen bis 0044) mit `ULTAR_ACCOUNT_PRIVKEY`; Webseite über die
  laufende gelegt (Zusatzdateien wie `brand/`, `radiology/`, `downloads/` bleiben).
* Ultar-Server: Bild `kmcodecraft/ultraos-server:0.9.0-portal` (= 0.8.0 + neues Programm, gebaut auf .12),
  Schema 5, `ULTRAOS_PORTAL_PUBKEY` gesetzt, **`ULTRAOS_PORTAL_ENFORCE=0`** (ältere Konten laufen weiter, bis
  die Geräte aktualisiert sind). Rückweg: `/opt/ultar/docker-compose.yml.vor-portal` **und** die Datenbank
  aus `/root/backup-1205/ultraos.sqlite` (0.8.0 liest Schema 5 nicht); Portal-Datenbank: `/root/backup-1205/codecraft.dump`.

## Ausrollen des Stands vom 10.12.2026 (Inhaber, Schritt für Schritt)

Nicht ausgerollt (aus der Cloud ist der VPS nicht erreichbar). Gebaut wird nur auf .12, der VPS signiert und
hostet. Alles auf dem VPS als root mit `tools/release/vps/konto-portal.sh` (ändert am Ultar-Server nur
`docker-compose.override.yml` neben der Compose-Datei; jede Änderung mit Sicherung, `zurueck` nimmt die letzte
zurück).

1. **Ultar-Server-Bild auf .12 bauen** (Stand von `main` nach dem Merge):
   `cd server/ultraos-server && docker build -f deploy/Dockerfile -t kmcodecraft/ultraos-server:konto-$(git rev-parse --short HEAD) .`
   dann `docker save … | gzip > ultraos-server-konto.tar.gz`, über den PC auf den VPS, dort `docker load < …`.
2. **VPS: `konto-portal.sh pruefen`** – Schlüssel Portal = `ULTRAOS_PORTAL_PUBKEY`, Gesundheit, Preise.
3. **VPS: `konto-portal.sh einspielen kmcodecraft/ultraos-server:konto-<sha>`** – sichert die Datenbank, startet
   das neue Bild (Schema 6), zeigt `admin portal-status`.
4. **Portal** wie gewohnt bauen und einspielen (`codecraft-platform`: auf .12 bauen, `tools/deploy/update.sh`);
   keine neue Migration.
5. **VPS: `konto-portal.sh helfer`** – fragt den Anthropic-Schlüssel verdeckt ab (am besten ein eigener mit
   Ausgabengrenze; `--portal-schluessel` nimmt den des Portals), legt ihn als Datei ab (0440, nur der Container
   liest), startet neu.
6. **Preise** (Inhaber legt die Beträge fest): `konto-portal.sh preis vpn monat 4,99` (je Produkt `vpn`, `anrufe`,
   `helfer` und Zeitraum `monat`/`jahr`), dann `konto-portal.sh oeffentlich` – nur Produkte mit Preis werden
   öffentlich. Premium-Apps (`app:<Kennung>`) weiter im Portal unter Katalog → Produkte.
7. **Geräte-Update** mit diesem Stand veröffentlichen (neue Konto-Seite, Befehle, Helfer-Weg).
8. **Erst danach `konto-portal.sh erzwingen`** – lehnt ab, solange `admin portal-status` nicht verbundene Konten
   zeigt, die in den letzten 30 Tagen benutzt wurden (sie wären abgeschaltet, bis sie verbunden sind).
