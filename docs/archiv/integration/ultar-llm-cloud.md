# ultar-llm-cloud – das Cloud-Modell als letzter Weg

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (je Person, 1.6; Zweig `offen/w4-ayo`, Linux) / 24.12.2026 · geprüft gegen `main` 2fa720c9 (Zweig `offen/w3-modell`) · Beleg: Linux (24.12.2026: 9 Unit-Tests und 5 Tests als echter Prozess gegen einen Ersatz-Anbieter grün); gegen einen echten Anbieter und am Gerät nicht gelaufen

## Zweck

Ein Modell im Internet nur als **letzter Weg**, wenn kein lokales Modell möglich ist (Entscheidung des Inhabers).
Die Person gibt ihren eigenen API-Schlüssel ein. Der Dienst verwahrt den Schlüssel versiegelt und reicht Anfragen
des Helfers an den gewählten Anbieter weiter.

## Aufbau

Crate `system/services/ultar-llm-cloud`; Dienstdatei `rootfs/etc/ultar/services/llmcloud.toml` (Benutzer 837,
Start bei Bedarf: `wake = ["call:llmcloud", "topic:session.state", "topic:account.removed"]`, `idle_stop = 120`).

### Vertrag (`ultar_bus::messages::llm_cloud`)

| Name | Art | Wer darf |
|---|---|---|
| `llmcloud.state` | Thema, gehalten: `configured`, `verified`, `provider`, `endpoint`, `model`, Liste der Anbieter und der Modelle, `usage` (Zähler), `limits` (Grenzen) | Helfer, Einstellungen |
| `llmcloud.set_key`, `llmcloud.clear_key`, `llmcloud.configure`, `llmcloud.set_limits` | Aufruf | nur die Einstellungen-App |
| `llmcloud.complete` | Aufruf | nur der Helfer |

Kein Aufruf gibt den Schlüssel heraus. `SetKey` druckt sich nie aus (kein Schlüssel im Protokoll).
`Saved.refusal` sagt, warum nicht gespeichert wurde: `Invalid`, `KeyRefused`, `Storage`.

### Schlüssel (`src/key.rs`)

Versiegelt abgelegt: `Version ‖ Nonce ‖ AES-256-GCM`. Der Siegel-Schlüssel ist
HMAC-SHA256(Geheimnis, "ultar-llm-cloud key v1"); das Geheimnis (32 zufällige Bytes) liegt in einem
**zweiten** Ordner (`--seal`, `/data/ultar/llm-cloud-seal`), der Schlüssel in
`/data/ultar/llm-cloud/people/<konto>` (beide Benutzer 837, Modus 0600, geschrieben neben der alten Datei und dann
umbenannt). Angenommen wird nur druckbarer Text ohne Leerzeichen bis 512 Zeichen.

**Je Person** (seit 25.12.2026, OFFEN-PLAN 1.6): Schlüssel, Wahl (Anbieter, Adresse, Modell, Grenzen) und Zähler gehören
der Person, die ihn eingetragen hat – sie bezahlt ihn, und ihre Worte gehen an den Anbieter, den sie gewählt hat. Der
Dienst folgt `session.state`: für die nächste Person ist kein Schlüssel da (`configured = false`), nichts verlässt das
Gerät; was die vorige noch gefragt hatte, endet, und Antworten auf ihre Prüfung zählen nicht mehr. Der Wechsel weckt
den ruhenden Dienst, damit `llmcloud.state` stimmt. Die erste Person vorn übernimmt den bisherigen Schlüssel. Der
gekaufte Helfer-Schlüssel hängt am Konto des Geräts und gilt für alle. Wird ein Konto entfernt (`account.removed`),
löscht der Dienst dessen Schlüssel, Wahl und Zähler. Test `tests/people.rs`.

### Anbieter (`src/provider.rs`)

Merkmal `Provider` (`id`, `name`, `endpoint`, `small`, `models`, `complete`). Zwei Anbieter:

- **Claude**: `POST <Adresse>/v1/messages`, `GET <Adresse>/v1/models`; Kopfzeilen `Authorization: Bearer`,
  `anthropic-version: 2026-10-21`, `content-type`; Körper `model`, `max_tokens`, `system`, `messages`.
  Antwort: Text aller `text`-Blöcke. Stand der Dokumentation des Anbieters: 25.11.2026 (ungeprüft).
- **OpenAI-kompatibel** (`compatible`): `…/chat/completions`, `…/models`; die Person trägt die Adresse ihres
  Servers ein. Deckt auch einen eigenen Server im Netz ab.

Adressen nur `https`; `http` nur an das eigene Gerät (Schleife). Wechselt Anbieter oder Adresse, wird der
Schlüssel gelöscht – er geht nie an einen anderen Empfänger als den, für den er eingegeben wurde.

Das Modell ist nicht fest: Die Liste kommt vom Anbieter, die Person wählt in den Einstellungen;
ohne Wahl nimmt der Dienst das kleine Modell des Anbieters, wenn die Liste es nennt, sonst das erste.
Optionen: `--state`, `--seal`, `--claude-endpoint`, `--claude-api-version`. Die Wahl steht in `config.json` im Zustandsordner (`src/config.rs`).

### Oberfläche

Einstellungen › Assistent, Tafeln `AssistantCloud`, `AssistantCloudLight`, `AssistantCloudKey`
(`design/boards/b10.py`): Karte „Womit der Assistent denkt“ (die vier Stufen, Marke „wird gerade benutzt“),
darunter „Cloud-Modell, als letzter Weg“: Anbieter, Adresse (nur wo nötig), Schlüssel (an / nicht geprüft /
keiner), Modell, was das Gerät verlässt, Kosten-Hinweis („der Anbieter rechnet jede Anfrage über dein Konto
ab; das System fügt nichts hinzu und sieht die Rechnung nicht“), „Schlüssel vergessen“ (mit Rückfrage).
Fehler im Dialog: ungültig, vom Anbieter abgelehnt. Der Abschnitt fehlt auf Geräten ohne diesen Dienst.

## Verhalten und Grenzen

### Reihenfolge im Helfer (`ultar-agentd/src/brain.rs`)

1. Modell dieses Geräts (wenn der Assistent eingeschaltet ist und ein Modell da ist),
2. Modell eines gekoppelten Geräts, das es verleiht (auch ein besseres als das eigene),
3. Cloud-Modell – nur wenn 1 und 2 nicht gehen **und** der gekaufte Helfer-Schlüssel läuft (angezeigt „Ultar“)
   oder ein eigener Schlüssel gespeichert ist; der gekaufte geht vor (schon bezahlt),
4. kleinste Hilfe (feste Befehle, Hilfe-Themen).

Ein noch so kleines Modell auf den eigenen Geräten geht vor. Antwortet die Cloud nicht (kein Netz, Schlüssel
abgelehnt), bleibt die kleinste Hilfe.

### Was das Gerät verlässt

Die Anfrage in den Worten der Person und die Liste der Werkzeuge des Helfers (mit Zwischenergebnissen der
Schritte). Keine Dateien, kein Bildschirm. Ohne Schlüssel wird nichts gesendet. Die Meldung der Hülle sagt im
Titel, wenn mit dem Cloud-Modell gedacht wurde.

### Gekaufter Helfer-Schlüssel (seit 10.12.2026, `docs/PORTAL-KONTO.md`)

Läuft die Funktion `helper` des Kontos, fragt der Dienst **nicht** den Anbieter, sondern den Ultar-Server
(`POST <server>/v1/helper/complete`, `Authorization: Bearer <Ticket>`). Das Ticket holt er beim Konto-Dienst
(`account.helper_ticket`, nur er darf), hält es bis kurz vor seinem Ende und ersetzt ein abgelehntes einmal. Vom
Konto sieht er nur `account.features` (gekaufte Funktionen mit Ende), nicht Name, Nummer oder Geräte; das Ende
steht in `llmcloud.state` als `helper_until` – daraus wählt der Helfer. Der Anbieter-Schlüssel liegt nur auf
dem Server; endet die Funktion, wird das Ticket verworfen und es geht nichts mehr hinaus (ohne eigenen
Schlüssel). Ziel-Adresse wie bei Anbietern: `https://`, nur auf dem eigenen Gerät (`127.0.0.1`) auch `http`.

### Zähler und Grenzen (seit 24.12.2026, `src/usage.rs`)

Jede Anfrage mit dem eigenen Schlüssel wird gezählt, **bevor** sie das Gerät verlässt (`usage.json` im
Zustandsordner, mit `fsync`): Tag, Monat (UTC) und die Token, die der Anbieter in `usage` nennt (Claude mit den
Cache-Token). Nennt er keine, bleiben die Token 0 – dann hält nur die Grenze der Anfragen. Eine Anfrage, die ihn nie
erreichte (kein Netz, Schlüssel abgelehnt), wird zurückgenommen; eine nach Zeitüberschreitung nicht, der Anbieter kann
sie berechnen. Grenzen (`llmcloud.set_limits`, nur die Einstellungen-App; 0 = keine): Vorgabe 500 Anfragen am Tag und
5 000 000 Token im Monat. Ist eine erreicht, geht nichts hinaus, und der Helfer sagt den Grund (`Trouble::Limit`,
`agent.model.limit` in ar/en/de). Die Monatsgrenze wird vor der Anfrage geprüft, die letzte Antwort kann sie also
überschreiten. Anfragen mit dem gekauften Helfer-Schlüssel zählen getrennt und ohne Grenze (dort zählt der Server).

### Prüfung des Schlüssels

`set_key` fragt zuerst die Modell-Liste des Anbieters ab. Lehnt der Anbieter ab (401/403), wird **nichts**
gespeichert (`KeyRefused`). Ist der Anbieter nicht erreichbar, wird gespeichert und als „nicht geprüft“
gezeigt; beim Start und nach der ersten Antwort des Anbieters wird neu geprüft (die Modell-Liste kommt dann;
nach der Antwort erst seit 10.12.2026, vorher blieb der Schlüssel bis zum nächsten Start „nicht geprüft“). Ein 401
beim Denken setzt „nicht geprüft“. Ohne Netz antwortet `llmcloud.complete` mit `ok = false`; der Helfer
antwortet dann mit der kleinsten Hilfe.

### Grenzen

Die Versiegelung schützt gegen die Kopie eines Ordners, einer Sicherung des Dienst-Ordners und gegen
zufälliges Mitlesen. Es schützt **nicht** gegen jemanden, der beide Ordner lesen kann (root, ausgebaute
Platte ohne Plattenverschlüsselung). Mehr geht erst mit einem Schlüsselspeicher in der Hardware (TPM/TEE);
den gibt es im System noch nicht. Dann wird nur die Herkunft des Geheimnisses getauscht (Version im Kopf der
Datei).

- Zähler und Grenzen stehen seit 24.12.2026 in der Karte „Cloud-Modell“ der Einstellungen (OFFEN-PLAN 5.8,
  `apps/ultar-settings/src/view/cloud_limits.rs`, `llmcloud.set_limits`): Anfragen heute und Token in diesem Monat je mit
  Höchstwert zur Auswahl (100/500/1000/5000/ohne; 1/5/20/100 Mio./ohne; ein anderer gesetzter Wert steht mit in der Liste),
  darüber ein Hinweis, wenn eine Grenze erreicht ist; der gekaufte Helfer-Schlüssel wird getrennt gezählt, ohne Grenze. Auch
  auf dem Handy. Test `ultar-settings --test cloud_limits` (3).
- Die Tafeln sind gebaut; ob der Inhaber sie freigegeben hat, ist ungeprüft. Auf dem Handy gibt es die Seite nicht.

## Prüfung

Dienst: 5 Unit-Tests (`src/provider.rs` 3, `src/key.rs` 2) und 4 Tests als echter Prozess gegen einen
Ersatz-Anbieter (`tests/process.rs`; der vierte, `the_bought_helper_key_answers_through_the_account_server_with_a_ticket_only`,
seit 10.12.2026: ohne Kauf keine Anfrage, mit Kauf Antwort über den Ersatz-Server mit Ticket, abgelehntes Ticket
einmal ersetzt, kein `x-api-key`, `helper_until` in `llmcloud.state`, nach dem Ende nichts mehr; der dritte, `without_a_network_the_key_is_kept_unchecked_and_nothing_is_answered`,
seit 10.12.2026: Schlüssel ohne Netz gespeichert und „nicht geprüft“, keine Antwort; danach ist der Anbieter an
derselben Adresse erreichbar, die erste Antwort lässt neu prüfen – Gegenprobe ohne die Neuprüfung: rot). Inhalt: Versiegelung (falsches Geheimnis und veränderte Datei öffnen nicht),
Antwortform beider Anbieter, Adress-Regel; ohne Schlüssel keine Anfrage, abgelehnter Schlüssel wird nicht
gespeichert, der Helfer kann keinen Schlüssel setzen, die Einstellungen können nicht denken lassen. Helfer:
Reihenfolge und echter Prozess. Einstellungen: Schlüssel-Dialog, Anbieter- und Modellwahl, mit Klicks.
Am 10.12.2026 mit `cargo test -p ultar-llm-cloud` alle 9 grün (Linux); Einstellungen `tests/helper.rs` 4
und `tests/mesh.rs` 11 grün. Gegen den echten Anbieter nicht geprüft (kein Schlüssel).

## Offen

- siehe OFFEN-PLAN 7.3d – TPM; ein Schlüsselspeicher in der Hardware fehlt dem System.
- siehe OFFEN-PLAN 5.8 – Cloud-Modell.
