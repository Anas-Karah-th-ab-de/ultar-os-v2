# Verbund

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler, Sicherheitsprüfer

## Zweck

Geräte derselben Person arbeiten zusammen: Dateien senden, Zwischenablage teilen, Arbeit fortsetzen, Anrufe annehmen, Modelle leihen.

## Grundregeln

1. Nichts kommt ungefragt an. Das empfangende Gerät fragt immer seine Person.
2. Können mehrere Geräte etwas annehmen, wählt die sendende Person.
3. Rechte gelten je gekoppeltem Gerät und sind einzeln entziehbar.
4. Vertrauliche Einträge der Zwischenablage verlassen das Gerät nie.
5. Wer zusieht, steht immer sichtbar oben im Bild, mit „Beenden“.

## Aufbau

| Teil | Lösung |
|---|---|
| Dienst | `system/services/ultar-mesh`, Vertrag `mesh.*` am Systembus |
| Kanal | Noise XX mit X25519, ChaCha20-Poly1305 und BLAKE2s; beide Seiten beweisen ihren Schlüssel |
| Kopplung | Code über SPAKE2, auch als QR-Code; fünf Versuche, fünf Minuten |
| Netz | Port 47810 (UDP zum Finden, TCP für den Kanal), nur offen, solange der Verbund an ist. Der Rundruf geht in jedes Netz, in dem das Gerät ist, nicht nur in das mit dem Weg ins Internet |
| Name | der Gerätename aus den Einstellungen (`sharing.device_name`); wird er geändert, erfahren es die verbundenen Geräte sofort |
| Andere Netze | Relais des Konto-Servers leitet nur verschlüsselte Daten weiter. Ob es erreicht wird und warum ein gekoppeltes Gerät abgewiesen ist, sagt der Verbund am Bus (`mesh.relay`) und zeigt Einstellungen › Verbund; dort lässt sich das Gerät neu koppeln oder entfernen |
| Identität | Verbundschlüssel an den Geräteschlüssel gebunden; die Beglaubigung gilt 90 Tage und erneuert sich von selbst, eine Kopie auf einem fremden Rechner wird abgewiesen |
| Wechsel der Beglaubigung | vorgezeigt wird, was jetzt in ihrer Datei steht: beim Koppeln und bei jedem neuen Kanal, sonst alle 2 s nachgesehen; wechselt sie, enden die übrigen Kanäle |
| Rechenaufgaben | nur Programme aus einem festen Ordner, in einer Zelle; ab Werk aus |
| Kopplung aufheben | jedes Gerät sagt bei der Begrüßung, ob es mit dem anderen gekoppelt ist (`paired`). Hebt die Person sie auf, zeigt das andere Gerät „Abgewiesen“ mit dem Grund und „Erneut koppeln“, auch wenn es erst später wieder da ist; bis dahin geht nichts mehr hin und her |
| Freigaben an ein Gerät | enden mit der Kopplung, gleich auf welcher Seite sie aufgehoben oder ob neu gekoppelt wurde, und für jede Person dieses Rechners. Der Verbund sagt es dem Starter, der die Freigaben führt (`launcher.peer_gone`, Bus-Regel nur für den Verbund). Bis der sie ausgetragen hat, bleibt das Gerät in `peers.ended` stehen, auch über einen Neustart. Neu gekoppelt zeigt es sich erst danach als gekoppelt und beginnt ohne Freigaben |

## Fremde und verschwundene Geräte

Jeder im selben Netz darf sich verbinden, sonst ließe sich nichts koppeln. Damit er den Verbund nicht lahmlegt, gelten seit dem 25.12.2026 Grenzen
(`net.rs`, `ways.rs`, `room.rs`; Befunde N-93, N-95, N-96):

| Was | Grenze |
|---|---|
| Verbindungen im Aufbau | 16, davon 4 je Adresse; nach 10 s ist der Aufbau zu Ende |
| Kanäle zu nicht gekoppelten Geräten | 32; mehr als 64 Nachrichten in 10 s beenden den Kanal |
| Angekommenes, das auf den Dienst wartet | 16 MiB für alle Kanäle zusammen, danach wartet der Absender |
| Ein Gerät nimmt nichts mehr ab | nach 5 s endet sein Kanal; so lange warten die anderen höchstens |
| Ein Gerät verschwindet ohne Abschied | nach 15 s Stille fragt der Kern nach, nach 30 s ohne Antwort endet der Kanal |

Beleg: Linux, 25.12.2026 (`ultar-mesh/tests/strangers.rs`, `process.rs`).

## Was zwischen den Geräten geht

| Funktion | Verhalten |
|---|---|
| Datei senden | „Senden an“ in „Dateien“ und auf dem Schreibtisch; ein Gerät, das gerade weg ist, steht ausgegraut da |
| Dateisystem des anderen | was die Person dort „Freigeben für“ dieses Gerät gestellt hat, nur lesend, unter dem Namen des Geräts in der Seitenleiste. Ein Doppelklick holt die Datei in die Downloads und öffnet sie in ihrer App |
| Dort weitermachen | Datei, Stelle und Ungespeichertes gehen mit. Ungespeichertes reist nur im Speicher und heißt im Dialog „Entwurf“; auf keiner Platte liegt etwas, bevor drüben jemand Ja sagt. Es geht mit, sobald 0,4 s nichts mehr getippt wurde (große Dokumente: bis 1,5 s) |
| Zwischenablage | erscheint auf dem anderen Gerät mit Herkunft und verschwindet nach zwei Minuten |
| Fernansicht | erlaubt der Schalter „Dieses Gerät steuern“, gefragt wird trotzdem jedes Mal; ganzer Bildschirm oder ein einzelnes Fenster; Getipptes kommt in jeder Schrift an. Höchstens acht Rechtecke sind unbestätigt unterwegs; solange die Leitung etwas annimmt, folgt der Rest im vollen Takt (30 Blicke je Sekunde), erst wenn sie nichts nimmt, wartet die Quelle länger. Endet der Betrachter ohne ein Wort (Absturz), endet die Sitzung auch drüben: Er hält auf dem Bus das Thema `mesh.viewing`, und das geht mit seiner Verbindung |
| Anrufe | Sprache als Opus (rund 32 kbit/s). Ein Videoanruf am anderen Gerät schaltet die Kamera des Telefons nicht ein |

## Belegt und offen

| Aussage | Beleg |
|---|---|
| Zwei gekoppelte Maschinen: Dateien, Neustart | QEMU, 24.12.2026 |
| Eine der beiden verliert den Strom: Die andere meldet sie nach 84 s als weg | QEMU/KVM, 25.12.2026 (Tor VERBUND-ZWEI), gemessen, bevor der Kern die Frist von 30 s selbst beachtete (N-92) |
| Übergabe, Fernansicht, Anrufe, Zwischenablage | Linux mit echten Prozessen, 24. und 25.12.2026 |
| Freigaben enden mit der Kopplung: hier entkoppelt, dort entkoppelt, wieder gekoppelt, Starter aus und Verbund neu gestartet | Linux mit echten Prozessen (`ultar-mesh/tests/real_launcher/parting.rs`) und QEMU/KVM mit der Oberfläche (`ablaeufe/dateien.txt`, 9.21), 26.12.2026; am Gerät offen |
| Fernansicht zwischen zwei Maschinen auf dem Ultar-Kern: koppeln, ablehnen, sehen, bedienen, beenden | QEMU/KVM, 25.12.2026 (Tor APPS-FUNKTION, Teil „fern“) |
| Fünf Geräte mit Abstürzen, gezogenen Kabeln, gestörten Leitungen, einem Netzwechsel und zwei Minuten Stille | Linux, 25.12.2026 (20 von 20 Schritten, `tools/verbund-chaos/ERGEBNIS.md`) |
| Dateien, Rechenaufgaben, Zwischenablage, Kopplung und Abweisung auf dem Ultar-Kern | QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND) |
| Abbild ohne Verbund (`OHNE_VERBUND=1`) | QEMU, 25.12.2026; Teil der nächtlichen CI |
| Zwei Installationen mit dem Gerätepaket, jede mit eigenem Schreibtisch: finden, über die Zahl koppeln, Dateien hin und zurück (byte-gleich) und ablehnen, Ordner des anderen, Zwischenablage, Dort weitermachen mit Ungespeichertem, Fernansicht mit Tippen und mit nur einem Fenster, Anruf und Videoanruf mit Ton in beide Richtungen (das Telefonnetz ist nachgestellt), Neustart eines Geräts (danach von selbst wieder verbunden), Kopplung aufheben und neu koppeln | QEMU/KVM, 25.12.2026, Pakete 9018 aus f4ae4f40f und 0515f0fa4 (Ablauf `tools/geraet-oberflaeche/ablaeufe/zweigeraete.txt`) |
| Am Gerät mit einem Programm als Gegenstelle: koppeln, auch über den Code vor der Kamera, Grund einer Abweisung, Zwischenablage, Datei annehmen, Rechenaufgabe in einer Zelle, einen Ordner freigeben und beenden. Die Freigabe überlebte dort noch „Kopplung aufheben“; seitdem behoben, am Gerät nicht nachgeprüft (Plan 9.21) | Gerät, 25. und 26.12.2026 (`ablaeufe/verbund.txt`, `kamera.txt`, `dateien.txt`, Phase `geraet`) |
| Zwei echte Geräte | **nie gelaufen** (OFFEN-PLAN 6.2). Offen ist, was QEMU nicht zeigt: WLAN, ein Anruf im echten Raum (Echo, Verzögerung) |
| Beglaubigung durch den Konto-Server | gebaut und unter Linux geprüft; wirkt erst, wenn der Server ausgerollt ist (OFFEN-PLAN 6.3a) |

Bis zum 25.12.2026 galten 14 von 15 Unterschriften unter einem Kanal nicht; das ist behoben
([Register](../archiv/security/VULNERABILITY-REGISTER.md), N-45). Der erste Verbund (`ultar-verbund`) ist seit dem 24.12.2026 entfernt.

## Prüfen

```bash
cargo test -p ultar-mesh
cargo test -p view-e2e                # Fernansicht mit zwei Geräten
tools/kern-test/verbund-zwei.sh       # zwei Maschinen in QEMU
tools/verbund-chaos/chaos.sh          # fünf Geräte und der Server unter Störungen, 20 Prüfungen
tools/kern-test/geraet-verbund.sh     # auf einem Gerät: Verbund, Starter, Zwischenablage ohne Handgriff
tools/kern-test/geraet-gegenstelle.sh # auf einem Gerät: ein zweites Gerät zum Koppeln, Senden, Abweisen
tools/geraet-oberflaeche/bedienen.py ablaeufe/zweigeraete.txt  # zwei Geräte mit Schreibtisch, am Bildschirm bedient
```

## Vertiefung im Archiv

[Verbund](../archiv/integration/ultar-mesh.md) · [Übergabe](../archiv/integration/mesh-handoff.md) ·
[Zwischenablage](../archiv/integration/mesh-clipboard.md) · [Anrufe](../archiv/integration/mesh-calls.md) ·
[Fernansicht](../archiv/integration/remote-view.md) · [Geräteidentität](../archiv/DEVICE-IDENTITY.md)
