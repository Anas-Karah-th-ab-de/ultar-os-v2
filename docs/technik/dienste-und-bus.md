# Dienste und Systembus

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler von Diensten

## Zweck

Alles, was Hardware, Netz, Konten oder Systemzustand betrifft, erledigt ein Dienst. Apps und Oberflächen fragen ihn über den Bus.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| `ultar-init` | `system/core/ultar-init` | erster Prozess; startet Dienste mit Kennung, Rechten, Filter und Grenzen |
| `ultar-busd` | `system/core/ultar-busd` | vermittelt Aufrufe und Themen nach Regeln |
| `ultar-bus` | `system/core/ultar-bus` | Bibliothek und Verträge (`src/messages/`) |
| `ultar-settingsd` | `system/core/ultar-settingsd` | Einstellungen je Gerät und je Person |
| `ultar-logd` | `system/services/ultar-logd` | Protokoll mit Hash-Kette |
| Dienste | `system/services/` | Liste mit Rechten: [referenz/DIENSTE.md](../referenz/DIENSTE.md) |

## Regeln

1. Jeder Dienst hat eine eigene Kennung und nur die Rechte, die seine Datei nennt und begründet.
2. Jede Datei nennt `netz = "an"` oder `"aus"`. Der Kern setzt es durch.
3. Unbekannte Schlüssel in einer Dienstdatei führen zur Ablehnung der ganzen Datei.
4. Am Bus ist verboten, was `bus-policy.toml` nicht erlaubt.
5. Was selten gebraucht wird, startet durch einen Auslöser (`wake`) und endet nach Ruhe (`idle_stop`).
6. Ein Dienst mit Netzkontakt läuft nie als root.
7. Was ein Dienst für eine Person ablegt, liegt je Person getrennt, und er löscht es, wenn ihr Konto entfernt wird.
8. Ein Dienst startet auch, wenn `/data` nichts annimmt (`EROFS`), und arbeitet mit dem weiter, was da ist.

## Schlafen und wecken

Zwanzig Dienste schlafen, solange sie niemand braucht, darunter Updates, Laufwerke, Bluetooth, Verbund und Systemdialog.

| Auslöser | Weckt | Beispiel |
|---|---|---|
| `call:<name>` | ein Aufruf am Bus | `call:print` |
| `topic:<name>` | eine Änderung an einem Thema | `topic:account.removed` |
| `path:<muster>` | eine Datei oder ein Gerät erscheint | `path:/media/*` |
| `timer:<zeit>` | die Uhr | `timer:1h` |

Wer ruhen will, sichert vorher, was der nächste Lauf wissen muss, und hält sich mit `in_use` wach, solange er gebraucht wird. Eine Meldung,
die nur mit ihrem Sender gilt (`Topic::WITH_SENDER`), nimmt der Bus mit dessen Verbindung zurück.
Nach einem Absturz startet ein Dienst neu, nach Pausen, die von 200 ms auf 30 s wachsen. Endet er zehnmal hintereinander binnen zehn
Sekunden nach dem Start mit einem Fehler, gibt `ultar-init` ihn auf. Was ein Auslöser weckt, weckt der nächste Auslöser nach fünf Minuten
wieder (`CRASH_REST`), für einen Versuch; ein guter Lauf beendet die Reihe. Bis dahin erfährt ein Aufrufer sofort, dass der Dienst ruht
(`ErrorCode::ServiceDown`, nicht „unbekannt“), und die App kann es sagen, wie bei der Texterkennung. Ein Treiberprozess
(`restart = "driver"`) startet nach derselben Pause von selbst, jeder andere Dienst erst, wenn ihn jemand startet.
Beleg dafür: Linux, 26.12.2026 (`supervisor_wake_tests.rs`, `wake_tests.rs`); auf dem Kern und am Gerät offen.

Beleg fürs Schlafen: Linux mit echtem `ultar-init` (`tools/wake-e2e`); auf dem Ultar-Kern ruhen Bluetooth, Medien, Aufgaben und Laufwerke und
antworten nach dem Wecken (QEMU/KVM, Tor DIENSTE), am Gerät acht Dienste (`geraet-dienste.sh`); alles 25.12.2026.

## Mehrere Personen

Angemeldet ist immer nur eine Person. `ultar-sessiond` nennt sie über `session.state`, aber erst, wenn der Starter ihre Dateien
bereitgestellt hat. Ein Dienst mit eigenen Daten je Person hält sie in `people/<Kontoname>/` unter seinem Ordner (`ultar_svckit::person`),
folgt `session.state` und hört `account.removed`. Ein Test in `ultar-busd` (`policy_people_tests`) hält das fest.
Begründung: [A-25](../ENTSCHEIDUNGEN.md#bedienung-und-umfang). Beleg: Gerät, 25.12.2026
(anlegen, wechseln, getrennte Dateien, Konto entfernen mit „Dateien behalten“; ohne Anmeldung startet keine App). Lief vorher Ultar Office, scheiterte
der Wechsel dort (N-158); behoben, am Gerät zu wiederholen (OFFEN-PLAN 1.6).

## Wenn `/data` nichts annimmt

Lässt sich das Dateisystem von `/data` nicht schreiben, ist es nur lesbar ([kern.md](kern.md)). Das System startet trotzdem bis zum
Schreibtisch, damit die Person ihre Dateien retten kann. Seit 26.12.2026 (davor lag dort ein Ordner im Speicher, und was sie
speicherte, war nach dem Neustart weg).

`ultar-volumed` sagt es der Person (Meldung „Auf diesem Gerät lässt sich nichts mehr speichern“), beim Start und wenn es im Betrieb passiert,
spätestens nach 15 Minuten. Der Schreibtisch holt beim Anmelden nach, was das System vorher gemeldet hat (`notify.list`).

Zwingend schreiben wollten beim Start fünf Stellen; sie lassen es jetzt:

| Stelle | Was sie beim Start schreibt | Was ohne das fehlt |
|---|---|---|
| `ultar-init` | Ordner und Rechte der Dienste | nichts, solange die Ordner da sind |
| `ultar-settingsd` | Sperrdatei | nichts; sperrt die vorhandene Datei |
| `ultar-updated` | Sperrdatei, Angaben zum laufenden System | nichts; ein neues System wird trotzdem bestätigt (die Marken liegen auf `ULTAR-BOOTCTL`) |
| Starter | Einbau der System-Apps, Rechte ihrer Ordner | Eine neuere Fassung einer System-App kommt nicht hinein, die installierte bleibt |
| `ultar-logd` | seinen Schlüssel, nur wenn keiner da ist | die Prüfkette; das Protokoll steht bis zum Neustart im Speicher |

| Geht | Geht nicht |
|---|---|
| anmelden, wer zuletzt angemeldet war | die Person wechseln, Konten anlegen oder ändern |
| Dateien öffnen und auf ein Laufwerk kopieren | Dateien auf dem Gerät ändern oder anlegen |
| Apps benutzen, die installiert sind | Apps installieren, aktualisieren, entfernen |
| Einstellungen ändern, bis zum Neustart | Einstellungen behalten |
| | Updates laden, das Protokoll und Meldungen über den Neustart hinaus behalten |

Ist auf der Datenpartition gar kein Dateisystem zu erkennen, oder wurde sie beim Start nicht entsperrt, legt `ultar-init` die Ordner der Dienste
leer im Speicher an. Der Anmeldebildschirm kommt und sagt, dass sich die Konten nicht lesen lassen. Der Geräteverbund fehlt, weil sein
Schlüssel fehlt, und Apps lassen sich nicht einbauen. Das Konto, das der Installer hinterlegt hat, bleibt auf `ULTAR-BOOTCTL` liegen, bis
`/data` es annimmt.

„Kein Konto“ und „Konten nicht lesbar“ sind zwei Antworten: Ist die Kontendatei beschädigt oder fehlt sie auf einer Platte, die nichts annimmt,
antwortet `auth.users` mit dem Fehler `ERROR_UNREADABLE`, nie mit einer leeren Liste (seit 26.12.2026). Davor stand am Rechner „Auf diesem Gerät
gibt es keinen Benutzer“, und ein Telefon öffnete seine Sperre, wie eines ohne Konto.

Beleg: Tor DATEN-NUR-LESEN (QEMU/KVM: unbekanntes Merkmal, beschädigtes Journal, kein Dateisystem), 26.12.2026.

## Namen auflösen

`ultar-netd` schreibt die Server nach `/run/ultar/net/resolv.conf`, höchstens drei, bei jeder Änderung neu:

1. die Server des VPN,
2. die Server des Netzes, das gerade das Internet trägt, auch wenn es ein öffentliches ist,
3. die der übrigen Netze als Rückfall: vertraute vor getakteten, öffentliche zuletzt, darin nach der Metrik.

Die IPv6-Server eines Netzes stehen bei seinen IPv4-Servern. Ein Netz „nur für eigene Geräte“ nennt keine. Dieselbe Reihenfolge gilt für den
eigenen Namensdienst des Geräts und für die Geräte an seinem Hotspot. Eine App, die nur bestimmte Netze benutzen darf, fragt das erste davon.

Eine App mit Netz fragt selbst. Ihre Zelle sieht den Ordner `/run/ultar/net` nur zum Lesen, und `/etc/resolv.conf` führt hinein
(`name_servers` in `launcher.toml`): So fragt sie auch dann die Server des neuen Netzes, wenn sie beim Wechsel schon lief. Eine App ohne Netz
und eine App aus einem anderen System sehen den Ordner nicht.
Beleg: Prüfprogramme des Dienstes (`service_names_tests.rs`) und des Starters (`tests/cell.rs`: eine laufende App fragt nach dem Wechsel den
neuen Server), Linux, 25.12.2026; Gerät offen.

## Einen Dienst anlegen

1. Crate unter `system/services/ultar-<name>` mit dem Gerüst `ultar-svckit`.
2. Vertrag in `system/core/ultar-bus/src/messages/<name>.rs`: typisiert und mit Versionsnummer.
3. Kennung in `rootfs/etc/ultar/ids.toml`, Dienstdatei in `rootfs/etc/ultar/services/`, Regel in `bus-policy.toml`.
4. Tests: Logik, Dienst gegen den echten Vermittler, ausgelieferte Datei (`ultar-init/tests/shipped_services.rs`).
5. `python3 tools/doku-generieren.py` aktualisiert die Dienstliste.

Beispiel einer Dienstdatei (gekürzt aus `printd.toml`):

```toml
exec = "/usr/bin/ultar-printd"
user = 854
syscalls = "app"
netz = "an"
dirs = ["/data/ultar/print"]
manual = true
wake = ["call:print"]
idle_stop = 120
restart = "on-failure"
```

## Grenzen

- Rechenzeit teilen die Dienste nach Gewicht (`cpu.weight`). Eine Höchstzeit (`cpu.max`) oder eine Bremse (`memory.high`) ist möglich,
  aber in keiner ausgelieferten Dienstdatei gesetzt (OFFEN-PLAN 7.7).
- Wie viel Speicher das Ruhen am Gerät spart, ist nicht gemessen.
- Zwei Personen zugleich angemeldet und eine eigene Verschlüsselung je Person gibt es nicht.

## Prüfen

```bash
cargo test -p ultar-init -p ultar-bus -p ultar-busd
tools/kern-test/init-e2e.sh           # Dienstverwalter auf dem Kern
tools/kern-test/dienste-e2e.sh        # alle Dienste zusammen
cargo test -p wake-e2e -p personen-e2e   # schlafen und wecken, Personenwechsel mit echten Diensten
tools/kern-test/personen.sh           # Stromausfall mitten im Personenwechsel
```

## Vertiefung im Archiv

[Systembus](../archiv/integration/ultar-bus.md) · [Dienstverwalter](../archiv/integration/ultar-init.md) ·
[Dienste bei Bedarf](../archiv/architecture/dienste-bei-bedarf.md) · [Personen](../archiv/architecture/adr-personen.md) ·
[Systemdienste](../archiv/integration/system-services.md) · [Einstellungen](../archiv/integration/ultar-settingsd.md) ·
[Protokoll](../archiv/integration/ultar-service-logd.md) · [Tonserver](../archiv/integration/ultar-audiod.md) ·
[SSH](../archiv/integration/ssh.md) · [Drucken](../archiv/integration/ultar-print.md)
