# ultar-docsign – digitale Signatur mit dem eigenen Schlüssel der Person

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 · geprüft gegen Zweig `offen/w4-medien` · Beleg: Linux (Unit- und Prozesstests mit echtem Broker und echten Programmen, 25.12.2026; erzeugte Datei am 10.12.2026 mit `pdfsig` 24 und `openssl cms -verify` geprüft); am Gerät und auf dem Ultar-Kern nicht gelaufen

## Zweck

Der PDF-Leser (`apps/ultar-pdf`) kann ein Dokument digital signieren (OFFEN-PLAN 11.3): eine
Signatur nach PAdES Baseline B-B (ETSI EN 319 142-1), die jedes Programm mit PDF-Signaturprüfung
als „gültig, ganzes Dokument signiert“ erkennt; mit einem eingetragenen Zeitstempel-Anbieter B-T. Bis dahin gab es nur die gezeichnete Unterschrift
(Tinte), die nichts über die Person beweist. Der Dienst `ultar-docsignd` hält den Schlüssel jeder
Person und signiert nur nach ihrem Ja im Systemdialog.

## Aufbau

```
 PDF-Leser (app.pdf) ── docsign.sign_pdf { SHA-256, Dokumentname } ──▶ ultar-docsignd (853)
   │  bereitet das inkrementelle Update vor (Signaturfeld,                │ ── sysdialog.doc_sign ──▶ Systemdialog
   │  /ByteRange, 16 KiB Platz in /Contents)                              │ ◀─ Ja / Nein ───────────
   ◀────────── Signed(CMS) | Declined | NoPerson | BadDigest | Busy | Failed ┤
              + Zeitstempel: None | Made | Missing                         │ /data/ultar/docsign/<konto>.sign (0600)
                                                                           │
     nur mit Anbieter: timestamp.stamp { TimeStampReq } ──▶ ultar-stampd (879) ── HTTP(S) ──▶ Anbieter
                       ◀── TimeStampResp, vom Unterschriftsdienst geprüft ─┘
```

| Teil | Ort |
|---|---|
| Vertrag | `ultar_bus::messages::docsign`: `SignPdf { digest, document }` → `SignPdfReply { outcome }`; Frage des Dialogs `AskDocSign { app_name, document, signer }` → `DocSignReply { accept }` (`sysdialog.doc_sign`) |
| Dienst | `system/services/ultar-docsign`: `der.rs` (DER), `cert.rs` (selbst ausgestelltes X.509 v3), `cms.rs` (CMS `SignedData`), `keys.rs` (ein Schlüssel je Konto), `service.rs` (Busseite, Arbeit auf einem Hilfs-Thread) |
| Zeitstempel | Vertrag `ultar_bus::messages::timestamp` (`Stamp { question }` → `StampReply { outcome }`); im selben Crate `tsp.rs` (Frage und Urteil nach RFC 3161), `provider.rs` (Datei `/etc/ultar/timestamp.toml`), `stamp.rs` und Programm `ultar-stampd` (der Weg ins Netz) |
| Vorbereitung im PDF | `ultar-office` `pdfedit/sign.rs`: `prepare`, `Prepared::digest`, `finish`, `signatures`, `covered_digest` |
| Leser | `apps/ultar-pdf/src/edit_sign.rs` (`SignPort`, `BusSigner`), Knopf „Digital signieren“ in der Bearbeiten-Leiste, nur mit Bus; vorhandene Unterschriftsfelder: `ultar-pdf.md` |
| Systemdialog | Frage `DocSign` in `ultar-dialog-core`, Desktop (`dialog/view.rs`) und Handy (`dialog/questions.rs`) |
| Verdrahtung | `rootfs/etc/ultar/ids.toml` (`docsignd = 853`, `stampd = 879`), `services/docsignd.toml`, `services/stampd.toml`, `timestamp.toml`, `services/bus.toml` und `services/logd.toml` (eigene Sockel, Gruppen 853 und 879), `bus-policy.toml` (Regeln `system.docsignd`, `system.stampd` und `app.pdf`), `tools/vm/make-vmware.sh` |

Ablauf einer Signatur: Der Leser schreibt das Update mit einem unsichtbaren Signaturfeld auf der
gezeigten Seite, berechnet den SHA-256 aller Bytes außer dem Platz für die Signatur und schickt nur
diese 32 Byte und den Dokumentnamen. Der Dienst prüft, wer vorn ist (`session.state`, gehalten), lädt
den Schlüssel dieser Person, fragt sie im Systemdialog (welche App, welches Dokument, in welchem
Namen), prüft danach, dass noch dieselbe Person vorn ist, legt beim ersten Ja den Schlüssel an und
antwortet mit der CMS-Signatur (signierte Attribute `contentType`, `messageDigest`,
`signingCertificateV2`; ECDSA P-256 mit SHA-256). Der Leser setzt sie in den freien Platz.

## Verhalten und Grenzen

Entscheidungen (selbst getroffen nach Sicherheit und Leistung, Auftrag des Inhabers vom 10.12.2026):

- **Der Schlüssel bleibt im Dienst.** Der Leser liest fremde, nicht vertrauenswürdige PDF-Dateien;
  er hält kein Geheimnis und bekommt nie mehr als eine fertige Signatur. Der Dienst sieht nie das
  Dokument, nur den Hash und den Namen zum Zeigen.
- **Ohne Ja keine Signatur.** Jede Signatur fragt die Person im Systemdialog; „Abbrechen“ hat den
  Fokus, keine Antwort in 58 s gilt als Nein (`sysdialog::CALL_TIMEOUT_MS`). Wechselt die Person vorn
  während der Frage, wird nicht signiert. Eine zweite Anfrage, während eine wartet, bekommt `Busy`.
- **Ein Schlüssel je Person, beim ersten Ja.** ECDSA P-256 aus der Zufallsquelle des Systems, Datei
  `<konto>.sign` (0600, Verzeichnis 0700, atomar mit Prüfsumme über `ultar_svckit::store`); ein
  bestehender Schlüssel wird nie ersetzt, eine beschädigte Datei bleibt liegen und Signieren
  antwortet `Failed`. Kontonamen außerhalb `[a-z0-9_-]{1,32}` gelten als niemand. Schlüssel im
  Speicher werden nach Gebrauch genullt.
- **Zertifikat selbst ausgestellt.** X.509 v3 im angezeigten Namen der Person (`session.users`,
  höchstens 64 Byte), Seriennummer 16 Zufallsbytes, gültig ab Anlage bis 9999-12-31,
  `keyUsage` = `digitalSignature` und `nonRepudiation` (kritisch). Ein Prüfprogramm meldet die
  Signatur als gültig und das Dokument als unverändert, den Aussteller aber als unbekannt: Es gibt
  keine Zertifizierungsstelle, die die Person bestätigt.
- **Keine Signaturzeit im CMS.** `signingTime` fehlt bewusst (B-B verlangt sie nicht); die Zeit steht
  im Signaturwörterbuch (`/M`) und ist nur eine Angabe des Geräts; beweisen kann sie allein ein Zeitstempel.
- **Dokumentname geprüft.** Steuerzeichen und Richtungs-Überschreibungen (Bidi) werden vor dem Zeigen
  entfernt, damit der Dialog nicht einen anderen Namen vortäuscht.
- **Dienst ohne Rechte.** Eigener Nutzer 853, keine Kern-Rechte, kein Netz, nur `register docsign`,
  `subscribe session.state`, `call sysdialog.doc_sign`, `session.users` und `timestamp.stamp`. Nur `app.pdf` darf
  `docsign.sign_pdf` rufen. Startet beim ersten Aufruf (`wake = ["call:docsign", "topic:account.removed"]`),
  endet nach einer Minute Ruhe; 16 MiB, 16 Tasks.
- **Entferntes Konto.** Wird ein Konto entfernt (`account.removed`), wacht der Dienst auf und löscht dessen
  Schlüssel (seit 25.12.2026, OFFEN-PLAN 1.6). Schon erstellte Unterschriften bleiben prüfbar: das Zertifikat
  steckt im Dokument.

### Zeitstempel (B-T, seit 25.12.2026)

Ausgeliefert ist **kein Anbieter** eingetragen (`/etc/ultar/timestamp.toml`: `url` und `authority` leer).
Dann wird nirgends angefragt, die Signatur ist B-B wie bisher, und der Leser sagt nichts über einen
Zeitstempel. Nennt der Inhaber einen Anbieter, kommen dessen Adresse und das Zertifikat der Stelle (DER),
zu der die Zertifikate des Anbieters führen, in diese Datei des Systemabbilds; am Programm ändert sich nichts.

- **Der Dienst mit den Schlüsseln bleibt ohne Netz.** Den Weg zum Anbieter hat ein eigenes Programm,
  `ultar-stampd` (Nutzer 879, `netz = "an"`, kein Schlüssel, kein Ordner, kein Aufruf am Bus). Fragen darf es nur
  `system.docsignd`; hinaus geht nur, was eine Zeitstempel-Anfrage ist (höchstens 256 Byte), herein höchstens 32 KiB.
- **Es zählt nur die Antwort selbst** (`tsp::judge`), nicht der Weg: gewährt, zu genau dieser Frage (Prüfwert der
  Signatur und 16 Byte Zufallszahl), eine Unterschrift, gültig über Inhalt und signierte Attribute, von einem
  Zertifikat, das nur für Zeitstempel bestimmt ist, jetzt gilt und zur eingetragenen Stelle führt. Prüfung mit
  `webpki` und Graviola (RSA, ECDSA P-256/P-384, Ed25519). Deshalb ist auch ein Anbieter mit `http://` brauchbar.
- **Ohne gültige Antwort bleibt die Signatur B-B, und die Person erfährt es** („Digital signiert, aber ohne
  Zeitstempel …“). Der Grund steht im Protokoll (`docsignd.sign_pdf`, Feld `time_stamp`: `unreachable`, `refused`,
  `unreadable`, `other_question`, `not_signed`, `not_trusted`, `authority`, `processor`, `too_long`).
- **Was der Anbieter erfährt:** die Internetadresse des Geräts und den SHA-256 der Signatur – weder Dokument noch
  Name. Wartezeit höchstens 12 s nach dem Ja der Person.
- Der Prozessor muss Graviola ausführen können (AES, AVX2 …; `ultar_svckit::cpu`), sonst gibt es keinen Zeitstempel.

Grenzen: der Schlüssel liegt unverschlüsselt im Verzeichnis des Dienstes (nur Nutzer 853 liest es;
die Datenpartition ist verschlüsselt); keine Zertifizierungsstelle für die Person; keine
langfristige Prüfbarkeit (B-LT/B-LTA); der Zeitstempel wird beim Signieren nicht auf Widerruf des
Anbieter-Zertifikats geprüft; der Schlüssel ist an das Gerät gebunden (kein Umzug, keine Sicherung).

## Prüfung

- `ultar-bus`: Vertrag (Hin- und Rückweg, Längen).
- `ultar-docsign`, Unit (9): kürzeste DER-Längen und Ganzzahlen, sortierte `SET OF`, UTC-/
  Generalized-Zeit, das Zertifikat trägt den Schlüssel und ist mit ihm signiert, die CMS-Signatur
  deckt den Hash und nennt ihr Zertifikat (mit `p256` geprüft), Dokumentnamen werden als kurzer
  Klartext gezeigt, Kontonamen sind sichere Dateinamen, ein Schlüssel wird einmal angelegt, bleibt
  0600 und wird wieder gelesen, eine beschädigte Datei wird gemeldet und bleibt liegen.
- `ultar-docsign`, Prozess (`tests/process.rs`, 2): echter Broker, echtes Programm, nachgebauter
  Systemdialog – ohne Ja wird nichts signiert, das Ja signiert im Namen der Person (niemand vorn,
  falsche Hash-Länge, andere Apps abgewiesen); eine Signatur zur Zeit, und ein Ja nach einem
  Personenwechsel signiert nichts.
- `ultar-docsign`, Zeitstempel (`tests/tsp.rs`, `tests/stamp.rs`, Prüfpartner `tests/partner` mit Wegwerfschlüsseln): die
  richtige Antwort gilt, jede mit genau einem Fehler nicht (andere Zufallszahl, anderer Prüfwert, fremde Stelle,
  anderer oder kein Zweck, abgelaufen, fremder Schlüssel, nach dem Signieren geändert, anderes Zertifikat genannt,
  abgelehnt, etwas dahinter); abgeschnittene und veränderte Antworten; eine Antwort von OpenSSL 3.0.13 (RSA, mit
  Zwischenstelle). Mit den echten Programmen: Zeitstempel in der Signatur, der Anbieter sieht nur ihren Prüfwert;
  falsche Antwort, Webseite, Serverfehler → Signatur ohne Zeitstempel und `Missing`; ausgelieferte Datei → niemand
  wird gefragt; 40 Signaturen hintereinander ohne `Busy`; Spitzenspeicher beider Dienste unter 15 MiB.
- `ultar-office` `pdfedit` und `ultar-pdf` `tests/edit.rs`
  (`a_digital_signature_needs_the_persons_yes_and_covers_the_whole_file`): Nein ändert nichts; Ja
  deckt jedes Byte außer der Signatur ab, die Datei öffnet wieder und wird gespeichert.
- Systemdialog: `ultar-mobile` `dialog_clicks`/`dialog_render`, `ultar-desktop` `test_langs`/`screens`
  (alle drei Sprachen, Abbrechen hat den Fokus).
- `ultar-busd`: Sockel, Gruppe, Policy (`policy_documents_tests.rs`: nur `app.pdf`, der Dienst nur seinen
  Teil); `ultar-init`: Dienstdatei.
- Beleg mit fremden Werkzeugen am 10.12.2026: eine im Test signierte Datei meldet `pdfsig`
  „Signature is Valid“, „Total document signed“, `ETSI.CAdES.detached`; `openssl cms -verify -binary
  -noverify` meldet „CMS Verification successful“.

25.12.2026 (Zweig `offen/w4-medien`, Linux, Container): `cargo test -p ultar-docsign` 22 grün (13 Unit, 2 Prozess, 4 mit
Anbieter, 3 Urteil), `ultar-busd` 80 grün, Spitzenspeicher im Debug-Bau `ultar-docsignd` 6,8 MiB, `ultar-stampd` 8,4 MiB. Behoben
dabei: der Dienst antwortete, bevor er wieder frei war, und wies eine gleich folgende Signatur als `Busy` ab.

Nicht geprüft: am Gerät und auf dem Ultar-Kern (Dienststart als Nutzer 853, Dialog auf dem echten
Bildschirm); Prüfung in Adobe Acrobat.

## Offen

- siehe OFFEN-PLAN 11.3 – PDF: Reste (Anbieter für den Zeitstempel, Zertifizierungsstelle für die Person).
- siehe OFFEN-PLAN 1.2b – Dienste wecken und schlafen am Gerät.

## Verlauf

- 25.12.2026: Schlüssel eines entfernten Kontos wird gelöscht (Welle 4, Zweig `offen/w4-personen`).
- 25.12.2026: Zeitstempel als Baustein (Welle 4, Zweig `offen/w4-medien`); vorhandene Unterschriftsfelder befüllt der Leser.
- 10.12.2026: angelegt (App-Welle 4, Zweig `claude/project-thread-6cyy4s`).
