# ultraos-server — Deployment (ultar.code-craft.tech)

Rust/Axum-Dienst für den **öffentlichen Store-Katalog und System-Updates (ohne Konto)**, Konten,
Rufnummern, Anruf-Signalisierung, Zugänge für Premium-Apps und geschützte Update-Kanäle,
WireGuard-Provisionierung und das **Ultar-Verbund-Relais**.

Alle Endpunkte mit Parametern, Antworten und Fehlercodes: **[API.md](API.md)**.

## 0. Ausrollen mit einem Befehl (als root auf dem Server)
```bash
deploy/ausrollen.sh ultraos-server-<sha>.tar.gz   # Container ultar_server: fertiges Bild vom Baurechner
deploy/ausrollen.sh                               # Dienst unter systemd: baut aus diesem Stand (oder BIN=<Programm>)
```
Der Befehl sichert die Datenbank, tauscht den Server und fragt ihn ab. Wird er nicht gesund, steht am Ende der alte
wieder da, mit der Datenbank von vorher. Danach laufen die nächtliche Sicherung und die Überwachung (§9a) als Zeitgeber,
und jede läuft einmal zur Probe. Letzte Zeile: `AUSROLLEN: ALLES OK` oder `AUSROLLEN: FEHLER (…)`. Ein zweiter
Aufruf ist ein Update. Im Container-Fall spielt `tools/release/vps/konto-portal.sh einspielen` das Bild ein.

Bild bauen (auf dem Baurechner, nicht auf dem Server): `cd server/ultraos-server && docker build -f deploy/Dockerfile -t
kmcodecraft/ultraos-server:<sha> . && docker save kmcodecraft/ultraos-server:<sha> | gzip > ultraos-server-<sha>.tar.gz`.

Einzeln: `deploy/install.sh` (nur Programm, Dienst, Token-Schlüssel, Caddy) · `cd deploy && docker compose up -d` (neu).

> Stand der Prüfung (24.12.2026, Linux): `deploy/test-betrieb.sh` fährt Einrichtung, Update, Rückweg nach einem kaputten
> Server, Sicherungen und Überwachung mit dem echten Server, der echten Datenbank und echten Zertifikaten; systemd,
> docker und `konto-portal.sh` sind dabei Attrappen („BETRIEB: ALLES OK“). `deploy/lasttest.sh` lädt echte
> Abbildgrößen von einem eigenen Server. Auf einem echten Server ist davon noch **nichts** gelaufen.

## 1. Bauen
```bash
cd server/ultraos-server
cargo build --release          # Binary: target/release/ultraos-server
cargo test                     # startet den echten Server auf einem freien Port
```

## 2. Umgebungsvariablen
| Variable | Zweck | Beispiel / Standard |
|---|---|---|
| `ULTRAOS_BIND` | Lauschadresse (hinter Caddy) | `127.0.0.1:8080` |
| `ULTRAOS_LOG` | Protokoll-Stufe `error`/`warn`/`info`/`debug`/`off`. Release-Server: `warn` (keine Zeile je Anfrage, keine Konto-/Geräte-Ereignisse; Anrufe werden nie protokolliert) | `info` |
| `ULTRAOS_DB` | SQLite-Datei | `/var/lib/ultraos/ultraos.sqlite` |
| `ULTRAOS_FILES` | Dateiablage für Pakete und System-Abbilder (Dateiname = SHA-256 des Inhalts) | `/var/lib/ultraos/files` |
| `ULTRAOS_SECRET` | 32-Byte Token-Schlüssel (hex, **fest setzen!**). Gesetzt, aber fehlerhaft → Server startet nicht. | `openssl rand -hex 32` |
| `ULTRAOS_WG_PUBKEY` | öffentlicher WireGuard-Serverschlüssel | `…=` |
| `ULTRAOS_WG_ENDPOINT` | WG-Endpunkt | `ultar.code-craft.tech:51820` |
| `ULTRAOS_TURN_SECRET` | coturn `static-auth-secret` (eigenes Geheimnis, **nicht** der Token-Schlüssel) | leer = TURN aus |
| `ULTRAOS_TURN_HOST` | öffentlicher TURN/STUN-Host (nicht über den CDN-Proxy) | `ultar.code-craft.tech` |
| `ULTRAOS_TRUSTED_PROXIES` | Adressen/Netze der vorgeschalteten Proxys, deren `X-Forwarded-For` geglaubt wird (Komma-getrennt, auch `a.b.c.d/nn`) | `127.0.0.1,::1` |
| `ULTRAOS_LIMIT_GENERAL` | Anfragen je Client: `Stoß,je_Minute` | `120,120` |
| `ULTRAOS_LIMIT_DOWNLOAD` | Downloads je Client | `30,20` |
| `ULTRAOS_LIMIT_AUTH` | Registrierung/Anmeldung je Client | `10,6` |
| `ULTRAOS_SERVER_NAME` | Name des Servers, wie ihn die Geräte aus ihrer Server-Adresse ableiten (Rechnername, bei abweichendem Port `name:port`, klein geschrieben). Steht in jeder Geräte-Signatur; stimmt er nicht, lehnen die Geräte jede Signatur ab (kein Gerät kann sich registrieren). | `ultar.code-craft.tech` |
| `ULTRAOS_MAX_DEVICES` | Geräte je Konto (1–100) | `10` |
| `ULTRAOS_DEVICE_COOLDOWN_SECS` | Wartezeit beim Ersatz eines verlorenen Geräts **und** Zeit, nach der ein nachträglich hinzugefügtes Gerät ohne Bestätigung andere Geräte verwalten darf (mindestens 3600) | `259200` (72 h) |
| `ULTRAOS_PASSWORD_FAILURES` | Fehlversuche des Kennworts je Konto **und Client-Adresse** (IPv6: /64) in 15 Minuten (Anmeldung, Kennwort ändern, Geräte-Ersatz zusammen; 1–1000). Danach wird diese Adresse für dieses Konto bis zum Ende des Zeitfensters abgewiesen. Je Konto insgesamt (alle Adressen): 10 Fehlversuche frei, danach wartet jede Prüfung 1–8 s, ab 200 wird abgewiesen – nicht für Anfragen mit dem Token eines verwaltenden Geräts. | `20` |
| `ULTRAOS_MAX_CONNECTIONS` | gleichzeitig offene Verbindungen des Prozesses (16–1000000). Ist die Grenze erreicht, wird für eine neue Verbindung die älteste **untätige** geschlossen (keine laufende Anfrage, keine laufende Antwort); sind alle tätig, wird die neue geschlossen. | `4096` |
| `ULTRAOS_PORTAL_PUBKEY` | öffentlicher Schlüssel des Firmenportals (base64, `GET https://code-craft.tech/api/v1/public/ultar/account-key`). Gesetzt: Konten nur noch über das Portal, VPN und Anrufe nur mit gekaufter Funktion (`docs/archiv/PORTAL-KONTO.md`) | leer = wie bisher |
| `ULTRAOS_PORTAL_ENFORCE` | `1`: Konten ohne Portal-Verbindung sind abgeschaltet, bis sie verbunden sind · `0`: laufen weiter | `1` |
| `ULTRAOS_HELPER_KEY_FILE` | Datei mit dem Schlüssel des Anbieters für den gekauften Helfer-Schlüssel (nie als Umgebungsvariable; Container: schreibgeschützt eingehängt). Fehlt sie: Funktion aus (`helper_not_configured`) | leer = aus |
| `ULTRAOS_HELPER_API` / `ULTRAOS_HELPER_URL` / `ULTRAOS_HELPER_MODEL` | Schnittstelle `anthropic` oder `openai`, Adresse (nur `https://`), Modell | `anthropic` / `https://api.anthropic.com` / `claude-opus-5-5` |
| `ULTRAOS_HELPER_PER_HOUR` / `ULTRAOS_HELPER_PARALLEL` | Antworten je Konto und Stunde / gleichzeitig auf dem Server | `120` / `8` |
| `ULTRAOS_TRANSFERS_PER_CLIENT` | Downloads, die eine Client-Adresse (IPv6: /64) gleichzeitig laufen lässt – auch hinter dem Proxy. Einer zu viel: `429`, `Retry-After: 10` | `16` |
| `ULTRAOS_SOCKETS_PER_CLIENT` | WebSockets (Anrufe, Verbund-Relais) je Client-Adresse | `256` |
| `ULTRAOS_RATE_PER_CLIENT` | MiB je Sekunde für alle Downloads einer Client-Adresse zusammen (`512K`: KiB, `0`: ohne Grenze); schneller geht es nicht, abgewiesen wird nichts | `50` |
| `ULTRAOS_RATE_TOTAL` | MiB je Sekunde für alle Downloads aller Clients zusammen | `0` (ohne) |
| `ULTRAOS_STATUS_BIND` | Adresse des Zustands für `admin status` (nur Loopback, `off`: aus); nie durch den Proxy reichen | `127.0.0.1:8081` |
| `ULTRAOS_MAX_CONNECTIONS_PER_PEER` | Verbindungen je Client-Adresse (IPv6: /64), gleiche Regel; Adressen aus `ULTRAOS_TRUSTED_PROXIES` sind ausgenommen (hinter Caddy kommt jede Verbindung von Caddy) | `64` |

Fehlerhafte Werte bei den Proxys und Grenzen werden im Protokoll gemeldet (`ignored_trusted_proxy`,
`ignored_limit`) und nicht übernommen.

## 3. systemd — `/etc/systemd/system/ultraos.service` (vollständig gehärtet in `deploy/ultraos.service`)
```ini
[Service]
Environment=ULTRAOS_BIND=127.0.0.1:8080
Environment=ULTRAOS_DB=/var/lib/ultraos/ultraos.sqlite
Environment=ULTRAOS_FILES=/var/lib/ultraos/files
EnvironmentFile=/etc/ultraos/secret.env
ExecStart=/usr/local/bin/ultraos-server
Restart=always
DynamicUser=yes
StateDirectory=ultraos
```
Protokoll: strukturierte Zeilen (`event=… key=value`) auf stderr → journald. Es werden **keine
Client-Adressen, Benutzernamen oder Suchbegriffe** protokolliert (nur Methode, Pfad ohne
Query, Klasse, Status).

## 4. TLS-Terminierung — Caddy (`deploy/Caddyfile`)
Caddy holt das Zertifikat automatisch (ACME) und begrenzt Kopfzeilen, Body-Größe und langsame
Verbindungen, bevor sie den Dienst erreichen. WebSockets (`/v1/signal`, `/v1/verbund/relais`)
werden durchgereicht.

**Wer schützt wovor – hinter Caddy:** Alle Verbindungen zum Dienst kommen von Caddy (vertrauter
Proxy, daher ohne Grenze je Adresse). Langsame und stumme Clients enden an Caddy: `read_header 10s`,
`read_body 30s`, `idle 2m`, Kopf ≤ 16 KB, Rumpf ≤ 64 KB. `max_conns_per_host 2048` + `1024` im
`reverse_proxy` halten Caddys Verbindungen zum Dienst unter `ULTRAOS_MAX_CONNECTIONS` (4096). Die
Anzahl gleichzeitiger Verbindungen **eines** Clients zu Caddy begrenzt Caddy selbst nicht (dafür
bräuchte es ein Zusatzmodul oder die Firewall, z. B. `nft … ct count over 64`); die Anfragegrenzen, die Zahl der
Downloads und WebSockets und die Bandbreite je Client-Adresse wirken im Dienst über `X-Forwarded-For`. Die Beispiel-Dateien
`deploy/Caddyfile` und `deploy/Caddyfile.docker` werden vom Test `tests/deploy_config.rs` auf diese
Werte geprüft (Datei-Prüfung; ein echter Caddy läuft im Test nicht). Ohne Proxy gelten die
Grenzen des Dienstes selbst (§ „Feste Grenzen“ und die Tabelle oben).

**Client-Adresse für die Anfragegrenzen** – wichtig, sonst teilen sich alle Nutzer ein Kontingent:
- Caddy direkt am Internet: Standard passt (Caddy setzt `X-Forwarded-For`, der Dienst vertraut
  nur `127.0.0.1`/`::1`).
- Docker: Caddy hat eine Adresse aus dem Docker-Netz → in `docker-compose.yml` ist
  `ULTRAOS_TRUSTED_PROXIES` auf die privaten Netze gesetzt (der Dienst hat keinen veröffentlichten Port).
- **Cloudflare (oder ein anderes CDN) vor Caddy:** dann sieht Caddy nur die CDN-Adresse. In Caddy
  `header_up X-Forwarded-For {http.request.header.CF-Connecting-IP}` im `reverse_proxy` setzen
  **und** den Ursprung per Firewall nur für die CDN-Netze öffnen (sonst kann jeder den Kopf fälschen).
  Der Dienst wertet immer nur den **letzten** Eintrag von `X-Forwarded-For` aus.

## 5. TURN/STUN — coturn `/etc/turnserver.conf`
```
listening-port=3478
tls-listening-port=5349
use-auth-secret
static-auth-secret=<derselbe Wert wie ULTRAOS_TURN_SECRET>
realm=ultar.code-craft.tech
# nichts protokollieren: keine Adressen, keine Benutzer, keine Sitzungen
log-file=/dev/null
no-stdout-log
```
(Server gibt kurzlebige Zugangsdaten über `/v1/turn-cred` aus; der Benutzer ist `<Ablauf>:<Zufall>`,
nie das Konto. Im Container zusätzlich `logging: driver: none`.)

**Relais zu Relais (beide Seiten „nur Relais“):** private und Sondernetze als Gegenstelle sperren
(`denied-peer-ip=…` für 0/8, 10/8, 100.64/10, 127/8, 169.254/16, 172.16/12, 192.0.0/24, 192.168/16,
198.18/15, 224/3, ::1, fc00::/7, fe80::/10), die **eigene** Adresse aber erlauben, damit sich zwei
Relais-Zuteilungen desselben Servers erreichen:
```
allowed-peer-ip=<eigene IP>
min-port=42000
max-port=42999
```
Das öffnet nur zusammen mit einer Firewall-Regel: coturn (Benutzer `nobody`, uid 65534, Host-Netz)
darf an die eigene Adresse ausschließlich die Relais-Ports senden – sonst erreichte jeder mit
TURN-Zugang SSH, nginx, Signierdienst usw. an der Firewall vorbei. In `/etc/ufw/before.rules` direkt
nach `# End required lines` (vor `-o lo -j ACCEPT`):
```
-A ufw-before-output -m owner --uid-owner 65534 -d <eigene IP> -p udp --dport 42000:42999 -j ACCEPT
-A ufw-before-output -m owner --uid-owner 65534 -d <eigene IP> -j DROP
-A ufw-before-output -m owner --uid-owner 65534 -o lo -j DROP
```
Prüfen: `setpriv --reuid=65534 --regid=65534 --clear-groups bash -c 'exec 3<>/dev/tcp/<eigene IP>/22'`
muss scheitern; `server/cloud-e2e/tests/live_call.rs` (`both_sides_relay_only_meet_relay_to_relay`).

## 6. WireGuard-Server `/etc/wireguard/wg0.conf`
```
[Interface]
Address = 10.80.0.1/16
ListenPort = 51820
PrivateKey = <server-privkey>
PostUp   = nft add table ip ultraos; nft 'add chain ip ultraos nat { type nat hook postrouting priority 100 ; }'; nft add rule ip ultraos nat oifname "eth0" masquerade
PostDown = nft delete table ip ultraos
```
`ULTRAOS_WG_PUBKEY` = `wg pubkey < server-privkey`. Peers legt der Server bei `/v1/vpn/peer` in die DB;
zusätzlich produktiv dort `wg set wg0 peer <pubkey> allowed-ips <ip>` ausführen (oder periodischer
Sync-Dienst, der die DB nach `wg0` schreibt).

## 7. Store und Updates ohne Konto (Entscheidung vom 22.11.2026)
| Was | Zugang |
|---|---|
| Katalog, Suche, Kategorien, App-Seite | offen |
| Download **kostenloser** Pakete | offen |
| `update/latest` + Abbild der **offenen** Kanäle (`stable`, `beta`) | offen |
| **Premium**-Pakete | Token **und** Zugang `app:<Kennung>` |
| **Geschützte** Kanäle (`preview`, `lts`) | Token **und** Zugang `channel:<Name>` |
| Rufnummer, Signalisierung, TURN, VPN, Verbund | Konto (wie bisher) |

Der Server ist **nie** der Vertrauensanker: Pakete und Abbilder sind vom Herausgeber signiert und
werden am Gerät geprüft (`ultar_pkg`, dm-verity-Root-Hash + Signatur). Ein kompromittierter Server
kann nichts Unsigniertes einschleusen; er kann höchstens Dateien vorenthalten oder ältere, echt
signierte Versionen anbieten (siehe INTEGRATION.md, Bedrohungsbetrachtung).

## 8. Datenbank-Migration (vorhandene Installation)
Beim Start wird die Datei **an Ort und Stelle** auf das aktuelle Schema gebracht (`PRAGMA user_version`,
eine Transaktion; bricht sie ab, bleibt das alte Schema unverändert). Vorhandene Konten, Geräte,
Nummern, VPN-Peers, Store-Einträge und Releases bleiben erhalten:
- alte Store-Einträge sind kostenlos, Kategorie `other`, ihre Datei bleibt am bisherigen Ort (`url`) –
  der Download-Endpunkt leitet dorthin um (307);
- alte Releases gelten für `arch=any`, `edition=any`; Kanäle, die schon Releases hatten, bleiben offen;
- neue Kanäle `preview` und `lts` werden geschützt angelegt.

**Vor dem Update sichern** (ein Zurück auf das alte Binary ist nach der Migration nicht vorgesehen):
```bash
systemctl stop ultraos
ultraos-admin backup /var/lib/ultraos/vor-update   # migriert nichts, auch mit dem neuen Binary
./install.sh
```
Eine Datenbank eines **neueren** Servers wird nicht angefasst (Start bricht mit Meldung ab).

## 9. Verwaltung: Veröffentlichen und Zugänge (`ultraos-server admin …`)
Es gibt **keine** Verwaltungs-Schnittstelle über HTTP. Befehle laufen auf dem Server und arbeiten
direkt auf Datenbank und Dateiablage (auch während der Dienst läuft). Mit systemd über den Wrapper
`ultraos-admin` (führt den Befehl als Benutzer des Dienstes aus), im Container mit
`docker compose exec ultraos ultraos-server admin …`. Ausgaben auf Arabisch/Englisch/Deutsch (`LANG`).

```bash
# App veröffentlichen (Paket vorher mit upkg-sign signieren)
cat > /srv/ultraos-incoming/sheets.json <<'EOF'
{"id":"com.kmcc.sheets","name":"KM Sheets","version":"1.1.0",
 "description":"Tabellen","category":"office","publisher":"KM Code Craft",
 "premium":false,"permissions":["files"],"file_types":["xlsx","csv"],
 "installed_size":600000,"changelog":"schneller"}
EOF
ultraos-admin publish-app /srv/ultraos-incoming/sheets.json /srv/ultraos-incoming/sheets.uap

ultraos-admin publisher "KM Code Craft" verified      # „geprüfter Herausgeber“
ultraos-admin premium com.kmcc.pro on|off             # nur für Pakete in der Dateiablage

# System-Abbild veröffentlichen
echo '{"channel":"stable","version":"0.7.0","arch":"aarch64","edition":"phone","roothash":"<hex>","sig":"<base64>"}' > rel.json
ultraos-admin publish-release rel.json ultar-0.7.0.img
ultraos-admin channel preview gated|open              # Kanal anlegen / schützen / öffnen

# Zugänge (keine Bezahllogik – ein Zugang existiert, weil er hier eingetragen wurde)
ultraos-admin grant  <benutzer> app com.kmcc.pro
ultraos-admin grant  <benutzer> channel preview
ultraos-admin revoke <benutzer> app com.kmcc.pro
ultraos-admin entitlements <benutzer>

# Konto über das Portal: was ULTRAOS_PORTAL_ENFORCE=1 abschalten würde (nur Zahlen, keine Namen)
ultraos-admin portal-status

# alle Sitzungen eines Kontos beenden (gestohlenes Gerät, verlorener Rechner); Geräte melden sich mit ihrem Schlüssel neu an
# (eine einzelne: das Gerät beim Abmelden selbst; ein entferntes Gerät nimmt die Marke mit, mit der es sich eingetragen hat)
ultraos-admin sessions-end <benutzer>

# Zustand des laufenden Servers: Antworten, 5xx, 429, Verbindungen, Platz; Ende 1, wenn etwas Aufmerksamkeit braucht
ultraos-admin status

# Sicherung bei laufendem Dienst, Prüfung, Rückspielen (nur wo noch keine Datenbank liegt); mit der Sicherung davor als
# zweitem Ordner teilen sich beide die gleichen Dateien
ultraos-admin backup       /var/lib/ultraos/sicherung-2026-12-24
ultraos-admin backup-check /var/lib/ultraos/sicherung-2026-12-24
ultraos-admin restore      /var/lib/ultraos/sicherung-2026-12-24
```
Regeln: veröffentlichte Versionen sind unveränderlich (gleiche Version erneut → Fehler); unbekannte
Felder in der JSON-Beschreibung werden abgelehnt; jede Änderung steht in der Tabelle `audit`.
Der Server öffnet oder prüft das Paket nicht – Signaturprüfung ist Sache des Geräts.

## 9a. Überwachung und nächtliche Sicherung (richtet `ausrollen.sh` ein)
Einstellungen: `/etc/ultraos/betrieb.env` (bleibt bei jedem Ausrollen, wie der Betreiber sie gesetzt hat).

| Zeitgeber | Was |
|---|---|
| `ultraos-wache.timer`, alle 5 min | `deploy/ultraos-wache`: `admin status` (Datenbank antwortet; Platz unter 5 GiB oder 10 %; in 5 min mindestens 5 und 1 % Antworten mit 5xx; mindestens 200 und 20 % mit 429; 80 % der Verbindungen offen), öffentliche Adresse antwortet, Zertifikat gilt noch 14 Tage (`ZERT_TAGE`), letzte Sicherung jünger als 30 h (`SICHERUNG_STUNDEN`). Je Prüfung eine Zeile `WACHE … OK/FEHLER` im Journal; mit Befund ist der Dienst „failed“ (`systemctl --failed`) |
| `ultraos-sicherung.timer`, 3:10 Uhr | `deploy/ultraos-sicherung`: `backup`, `backup-check`, 14 behalten (`BEHALTEN`); gleiche Dateien teilen sich die Sicherungen, die Abbilder liegen also einmal zusätzlich auf der Platte |

Zwei Befehle bestimmt der Betreiber, ohne sie geht nichts hinaus: `MELDEN=<Befehl>` bekommt einen Befund auf der Eingabe
(Mail, Nachrichtendienst), sobald er zweimal hintereinander da ist, und noch einmal, wenn er weg ist.
`BRINGEN=<Befehl>` bekommt den Ordner jeder neuen Sicherung und bringt ihn **verschlüsselt** auf einen zweiten Rechner
(z. B. `restic`, `age` + `rsync`); scheitert er, ist die Sicherung ein Fehler. Die Schwellen sind eine Entscheidung der
Sitzung vom 24.12.2026, vom Inhaber änderbar.

## 10. Ultar-Verbund-Relais
Der Server sieht nur Chiffretext (Noise_XX zwischen den Geräten, Ende-zu-Ende). Er leitet nur innerhalb eines
Kontos weiter, begrenzt Puffer (512 Rahmen je Verbindung, 70 KB je Rahmen, 64 Verbindungen je Konto) und meldet
„unerreichbar“, statt zu stauen. Ein Neustart des Servers trennt nur – die Geräte verbinden sich selbst neu.

**Beglaubigung Pflicht (seit Schema 4).** Ein Verbund-Schlüssel wird nur mit der Beglaubigung durch den
Geräteschlüssel eines aktiven Geräts desselben Kontos eingetragen und am Relais angenommen (`API.md` §4,
`docs/archiv/DEVICE-IDENTITY.md` §4.1) – eine erbeutete Relais-Marke allein trägt nichts mehr ein. Beim Ausrollen:
- **Erst die Geräte, dann der Server.** Ein neuer Verbund läuft auch am alten Server; ein alter Verbund
  wird vom neuen Server mit `binding_required` abgewiesen, bis er
  aktualisiert ist – er fragt dann höchstens alle 30 s erneut.
- Die Migration auf Schema 4 ergänzt nur die Spalte `verbund_geraete.geraet`. Einträge von vorher bleiben
  zunächst in der Liste und verschwinden, sobald sich ein Gerät ihres Kontos mit Beglaubigung anmeldet.
- Zurück auf das alte Binary geht danach nicht (§8: vorher sichern).

## 11. Schutz der öffentlichen Endpunkte (eingebaut)
- Anfragegrenzen je Client (Token-Bucket im Speicher, höchstens 50 000 Einträge; IPv6 je /64). Adressen stehen
  nur im Arbeitsspeicher und werden gelöscht, sobald das Kontingent wieder voll ist (spätestens Fenster + 10 s).
- Größen: Body ≤ 16 KiB, Anfrageziel ≤ 2048 Byte, Suchtext ≤ 100 Zeichen, Seite ≤ 100 Einträge.
- Downloads: nur über App-Kennung/Release-Nummer; Dateinamen stammen aus der Datenbank (SHA-256), nie vom Client.
- `ETag`/`If-None-Match` und `Range`/`If-Range` für Katalog und Dateien (Fortsetzen abgebrochener Downloads).

## 12. Vor Produktion noch zu tun (nicht erledigt, nicht behauptet)
- `ULTRAOS_SECRET` fest und geheim (sonst sind alle Token nach Neustart ungültig).
- TLS-Terminierung mit der neuen Caddy-Konfiguration auf dem Testserver prüfen (Zeitlimits, Body-Grenze,
  `Range`/`ETag` durch den Proxy, WebSockets).
- **Sicherungen:** Befehle vorhanden seit 24.12.2026 (`backup`, `backup-check`, `restore`, §9; `src/backup.rs`,
  Test `tests/backup.rs`): eine in sich stimmige Kopie der Datenbank bei laufendem Dienst samt aller Dateien, auf die
  sie verweist, mit Prüfsummen; `backup.json` wird zuletzt geschrieben, ohne sie gilt ein Ordner nicht. Der Befehl
  ändert die Datenbank nicht (auch keine Migration) und endet mit 1, wenn Dateien der Ablage fehlen. **Nicht** darin:
  die Einstellungen des Dienstes (`ULTRAOS_SECRET`, Portal- und Helfer-Schlüssel) – getrennt aufbewahren. Der nächtliche
  Lauf ist gebaut (§9a). Noch zu tun: `BRINGEN` setzen (außer Haus), einmal auf einem zweiten Rechner zurückspielen.
- **Überwachung:** gebaut (§9a), auf dem Server noch nicht eingerichtet; `MELDEN` setzen.
- **Externer Penetrationstest** (Auth, Signalisierung, Relais, öffentliche Endpunkte). Der Code ist getestet,
  aber **nicht** extern geprüft oder auditiert.
- Signaturschlüssel (ed25519) für Store/OTA offline halten; nur öffentliche Schlüssel aufs Gerät.
- Bandbreiten- und Verbindungsgrenzen je Client: im Dienst gebaut (§2, `ULTRAOS_TRANSFERS_PER_CLIENT` …); am Proxy selbst
  weiterhin nur über die Firewall.
- Lasttest auf dem echten Server: `deploy/lasttest.sh 3000 8` (startet dort einen eigenen Server neben dem laufenden).

## 13. App-Store: signierte Pakete (.uap)
Alle Apps sind signiert (Ed25519); das Gerät lehnt Unsigniertes ab. Ablauf:
1. Einmalig Herausgeber-Schlüssel erzeugen: `upkg-keygen` → privaten Teil geheim auf dem Signier-
   rechner halten, öffentlichen Teil ins Gerät-Image (`/etc/ultar/trusted-keys/kmcodecraft.ed25519`).
2. App paketieren + signieren: `upkg-sign <manifest.toml> <ordner> <app.uap> <privkey-datei>`.
3. Mit `ultraos-admin publish-app` veröffentlichen (§9). Format-Details: devices/a30/docs/A30-APP-PAKET.md (removed 2026-12-14, git history).

## Feste Grenzen des Prozesses (ohne Einstellung)

- Der Kopf einer Anfrage muss binnen 10 s vollständig sein, sonst wird die Verbindung geschlossen.
- Eine Anfrage (Rumpf und Bearbeitung) muss binnen 30 s beantwortet sein, sonst `408 request_timeout`
  und die Verbindung wird geschlossen. WebSockets und Downloads sind davon nicht betroffen.
- Diese Grenzen gelten unabhängig vom vorgeschalteten Proxy; dessen Zeitgrenzen sollten nicht
  größer sein (Beispiel-Caddyfile: `read_header 10s`, `read_body 30s`).
- Eine Antwort, von der der Client 120 s lang nichts abnimmt, wird abgebrochen (Verbindung, Datei und Platz werden frei).
- `ULTRAOS_LIMIT_AUTH` gilt jetzt auch für `/v1/account/password` und `/v1/device/recover/start`.
