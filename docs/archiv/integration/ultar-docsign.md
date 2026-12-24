# ultar-docsign – digitale Signatur mit dem eigenen Schlüssel der Person

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 10.12.2026 · geprüft gegen `main` e65fb01f mit Zweig `claude/project-thread-6cyy4s` · Beleg: Linux (Unit- und Prozesstests mit echtem Broker und echtem Programm, 10.12.2026; erzeugte Datei mit `pdfsig` 24 und `openssl cms -verify` geprüft); am Gerät und auf dem Ultar-Kern nicht gelaufen

## Zweck

Der PDF-Leser (`apps/ultar-pdf`) kann ein Dokument digital signieren (OFFEN-PLAN 11.3): eine
Signatur nach PAdES Baseline B-B (ETSI EN 319 142-1), die jedes Programm mit PDF-Signaturprüfung
als „gültig, ganzes Dokument signiert“ erkennt. Bis dahin gab es nur die gezeichnete Unterschrift
(Tinte), die nichts über die Person beweist. Der Dienst `ultar-docsignd` hält den Schlüssel jeder
Person und signiert nur nach ihrem Ja im Systemdialog.

## Aufbau

```
 PDF-Leser (app.pdf) ── docsign.sign_pdf { SHA-256, Dokumentname } ──▶ ultar-docsignd (853)
   │  bereitet das inkrementelle Update vor (Signaturfeld,                │ ── sysdialog.doc_sign ──▶ Systemdialog
   │  /ByteRange, 4096 Byte Platz in /Contents)                           │ ◀─ Ja / Nein ───────────
   ◀────────── Signed(CMS) | Declined | NoPerson | BadDigest | Busy | Failed ┘
                                       /data/ultar/docsign/<konto>.sign (0600)
```

| Teil | Ort |
|---|---|
| Vertrag | `ultar_bus::messages::docsign`: `SignPdf { digest, document }` → `SignPdfReply { outcome }`; Frage des Dialogs `AskDocSign { app_name, document, signer }` → `DocSignReply { accept }` (`sysdialog.doc_sign`) |
| Dienst | `system/services/ultar-docsign`: `der.rs` (DER), `cert.rs` (selbst ausgestelltes X.509 v3), `cms.rs` (CMS `SignedData`), `keys.rs` (ein Schlüssel je Konto), `service.rs` (Busseite, Arbeit auf einem Hilfs-Thread) |
| Vorbereitung im PDF | `ultar-office` `pdfedit/sign.rs`: `prepare`, `Prepared::digest`, `finish`, `signatures`, `covered_digest` |
| Leser | `apps/ultar-pdf/src/edit_sign.rs` (`SignPort`, `BusSigner`), Knopf „Digital signieren“ in der Bearbeiten-Leiste, nur mit Bus |
| Systemdialog | Frage `DocSign` in `ultar-dialog-core`, Desktop (`dialog/view.rs`) und Handy (`dialog/questions.rs`) |
| Verdrahtung | `rootfs/etc/ultar/ids.toml` (`docsignd = 853`), `services/docsignd.toml`, `services/bus.toml` und `services/logd.toml` (eigene Sockel, Gruppe 853), `bus-policy.toml` (Regeln `system.docsignd` und `app.pdf`), `tools/vm/make-vmware.sh` |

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
  im Signaturwörterbuch (`/M`). Ein Zeitstempel einer Stelle (B-T) fehlt.
- **Dokumentname geprüft.** Steuerzeichen und Richtungs-Überschreibungen (Bidi) werden vor dem Zeigen
  entfernt, damit der Dialog nicht einen anderen Namen vortäuscht.
- **Dienst ohne Rechte.** Eigener Nutzer 853, keine Kern-Rechte, kein Netz, nur `register docsign`,
  `subscribe session.state`, `call sysdialog.doc_sign` und `session.users`. Nur `app.pdf` darf
  `docsign.sign_pdf` rufen. Startet beim ersten Aufruf (`wake = ["call:docsign"]`), endet nach einer
  Minute Ruhe; 16 MiB, 16 Tasks.

Grenzen: der Schlüssel liegt unverschlüsselt im Verzeichnis des Dienstes (nur Nutzer 853 liest es;
die Datenpartition ist verschlüsselt); keine Zertifizierungsstelle, kein Zeitstempel (B-T), keine
langfristige Prüfbarkeit (B-LT/B-LTA); sichtbare Signaturfelder und vorhandene leere Signaturfelder
werden nicht befüllt; der Schlüssel ist an das Gerät gebunden (kein Umzug, keine Sicherung).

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

Nicht geprüft: am Gerät und auf dem Ultar-Kern (Dienststart als Nutzer 853, Dialog auf dem echten
Bildschirm); Prüfung in Adobe Acrobat.

## Offen

- siehe OFFEN-PLAN 11.3 – PDF: Reste (Zeitstempel B-T, Zertifizierungsstelle, sichtbare Signaturfelder).
- siehe OFFEN-PLAN 1.2b – Dienste wecken und schlafen am Gerät.

## Verlauf

- 10.12.2026: angelegt (App-Welle 4, Zweig `claude/project-thread-6cyy4s`).
