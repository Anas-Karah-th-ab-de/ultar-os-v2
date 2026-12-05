# Ultar-Konto über das Firmenportal (code-craft.tech/portal)

Stand 05.12.2026. Das Ultar-Konto ist das **Kundenkonto** im Firmenportal von KM Code Craft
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
signierten Bestätigung (`use=service`, `act=devices.list|devices.rename|devices.remove|entitlements.set`,
60 s) – es gibt kein gemeinsames Geheimnis zwischen den Servern. Steuern der Geräte aus dem Portal folgt (die
Geräte-Ereignisse und der Verbund sind die Grundlage).

## Käufe

| Funktion | Art | Wirkung |
|---|---|---|
| `vpn` – Ultar VPN | Laufzeit (monatlich/jährlich) | `/v1/vpn/peer` nur mit laufender Funktion; am Gerät **standardmäßig aus**, Schalter erst nach dem Kauf |
| `calls` – Anrufe über die Ultar-Nummer | Laufzeit | `/v1/turn-cred` und die Anmeldung am Signalisierungs-Socket nur mit laufender Funktion |
| `helper` – Helfer-Schlüssel | Laufzeit | steht in `account.state` (`features`, `AccountState::has_feature("helper", jetzt)`); die Werkstatt des Helfers prüft das, bevor sie Schlüssel-Funktionen anbietet |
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

Reihenfolge: Portal mit Schlüssel ausrollen → Schlüssel holen → Ultar-Server mit `ULTRAOS_PORTAL_PUBKEY`
neu starten (Schema 5 wird angelegt) → Geräte-Update mit der neuen Konto-Seite. Wer `ENFORCE=1` sofort setzt,
schaltet ältere Konten ab, bis sie verbunden sind – vorher die Geräte aktualisieren.

## Code

| Teil | Ort |
|---|---|
| Portal: Anmeldung, Geräte | `codecraft-platform/crates/server/src/routes/ultar_link.rs`, Seite `apps/web/src/pages/portal/UltarDevices.tsx` |
| Portal: Käufe | `routes/ultar_purchase.rs`, Migrationen `0043_ultar_link.sql`, `0044_ultar_purchases.sql` |
| Ultar-Server | `server/ultraos-server/src/portal.rs`, `features.rs` (Schema 5) |
| Gerät | `system/services/ultar-cloud/src/portal.rs`, `ultar-accountd/src/link.rs` (Phasen `Pairing`, `LinkRequired`), Bus `account.portal_start`/`portal_cancel`, Einstellungen `apps/ultar-settings/src/view/account.rs` |

## Ausgerollt (05.12.2026)

* Portal (`/opt/codecraft-platform`, Migrationen bis 0044) mit `ULTAR_ACCOUNT_PRIVKEY`; Webseite über die
  laufende gelegt (Zusatzdateien wie `brand/`, `radiology/`, `downloads/` bleiben).
* Ultar-Server: Bild `kmcodecraft/ultraos-server:0.9.0-portal` (= 0.8.0 + neues Programm, gebaut auf .12),
  Schema 5, `ULTRAOS_PORTAL_PUBKEY` gesetzt, **`ULTRAOS_PORTAL_ENFORCE=0`** (ältere Konten laufen weiter, bis
  die Geräte aktualisiert sind). Rückweg: `/opt/ultar/docker-compose.yml.vor-portal` **und** die Datenbank
  aus `/root/backup-1205/ultraos.sqlite` (0.8.0 liest Schema 5 nicht); Portal-Datenbank: `/root/backup-1205/codecraft.dump`.
