# Bericht ober (Welle 4) – Zweig `offen/w4-ober` (IN ARBEIT, Zwischenstand 25.12.2026 02:25 UTC)

Geholte Stände (git merge, vom Koordinator am 24.12. erlaubt): w3-zug 52975466c · ayo 76bd32263 · netz 23a38446e · w4-zug e4ddf584e, faa995093, 753a8f245, 46cddf876, e4026edb4, 82ba852ee, 13be36e93, e0e3a087f. Im Zug: ober bis 8345da6bf.
Prüfort, wenn nicht anders genannt: Linux im WSL (`cargo test`), Wegwerfdaten. Neue Tafeln: „Entwurf Welle 4, Freigabe des Inhabers steht aus“.

## 1. Alle Punkte
| Nr | Stand | Satz |
|---|---|---|
| 7 klein: camerad-Test, Systemdialog-Richtung, Sperrbildschirm folgt Themenpaket | fertig | – |
| 1.5/1.9 Bildschirmleser | fertig, Rest: Inhaber | Dienst, Tasten, Schalter gebaut; ohne `espeak-ng` (GPL) im Abbild bleibt er stumm |
| 1.6 (c) | fertig | „Einstellung nicht gesichert“ sichtbar; (b) ist durch „eine Person zur Zeit“ (personen) ersetzt, `launcher.owners` entfernt |
| 7.6a Schlüsselseite · 5.8 Zähler/Grenzen · 8.2c T2 · 3.18 Schalter IPv6 | fertig | Rest: Gerät; 3.18 LAN je App wartet auf `net.app_rules` (netz) |
| 11.8 Browser: Verwaltung, Kennwörter, Engine-Wahl | fertig (L, echtes WebKit) | Bibliothek, Anmeldung sichern/ändern/erzeugen, neuer Tresor; Engine-Wahl war fertig (1f251e408) |
| 2.10b Zeilen beim Einfügen · 11.18 Download | fertig (L, echtes WebKit 8149fa729: `WPE-PAGE: OK`) | `insert_text` bis WebKits `InsertText`; Anhang in `page_questions` |
| Gerätebefunde G1: Symbolnamen, Leistensymbole, Handbuch, Store-Karten | fertig | Referenzbilder neu |
| Gerätebefunde G1 (9018): Seitenleiste bei Adresse · Dialogabstand · neuer Benutzer „kann sich nicht anmelden“ | fertig | Ursachen siehe 2 |
| Einstellungen ohne Wirkung | in Arbeit | angeschlossen: Ruhezeiten, Sperre, Fensterregeln, Arbeitsflächen, Verweilklick, Benachrichtigungen (je App), Monatsnamen, Hidschra, Zahlenzeichen, 12/24 h in Apps; es folgen Papierkorb/Temporäres, Dateiverlauf, Untertitel, Hardware-Uhr, Sparmodus, Netz-Hauptschalter, Drucken, Hintergrundbild, Dock/Leiste |
| 11.14 Kalender, 11.23a `.ics` | App gebaut, Prüfung läuft | Dienst (Serien, Erinnerungen, Import), App mit Monat/Liste/Formular; Fachdokument und Tafeln folgen |
| 11.14 Zwischenablage-Verlauf, Fenstermenü | offen | nach den Einstellungen |
| 3.2c Anzeige · 8.2b/3.18 je App · 802.1X-Anmeldung | offen | Verträge liegen vor |
| 4.15 Oberfläche | wartet | auf den Anzeigedienst von treiber |
| Personenwechsel (Auftrag) | fertig bis auf Rest | Benachrichtigungen der vorigen Person waren für die nächste sichtbar: behoben; Kalender wechselt; Browser/Verlauf durch Tausch der App-Daten |
| 5.10 `power.suspend_after_*` (mit ayo) | fertig | ausgeblendet: der Ultar-Kern bietet kein Schlafen an |

## 2. Bearbeitet
- **Falsche Leserichtung** (a5b436e1b): Richtung aus der Sprache des Fensters statt aus dem Configure. `ultar-desktop --test look_live` (3); Gegenprobe rot.
- **Sperrbildschirm folgt `appearance.theme_pack`** (a5b436e1b): `look_live`; Gegenprobe rot (g3).
- **camerad**: Prüfprozesse enden mit dem Test, `a_failed_test_leaves_no_service_behind`.
- **1.6 (b)** `launcher.owners`: `ultar-launcher --test owners`, `ultar-settingsd --test person`; **(c)** `settings.write_state`: `ultar-settings --test changes`, `model::notes`; Gegenproben rot (g3).
- **7.6a, 5.8** (8f405c028), **8.2c T2** (e0aeab2d2 …), **3.18** (562be567e): `--test developer`, `cloud_limits`, `sound_routes`, `network_ipv6`, `ultar-audiod --lib` und `--test routes_process`; Gegenprobe g4 rot (7 Ziele).
- **1.5/1.9** (d73ff9699 … c407ae6a6): `ultar-reader --lib` (22), `--test process` (echter Compositor und Prozess), `ultar-settings --test reader`; Gegenprobe g4 rot.
- **G1, 1–4** (d24dcb2d6, 0d33d7d5d, 39484aa77): `Overflow::Lines`, `model/faces.rs`, `ultar-foreign` Bilder als Rohpixel, Handbuch ohne Fassung, Karten zweizeilig.
- **G1 Seitenleiste** (fd2c0d484): `open_area` meldet jedem Aufrufer die Änderung; Suche wird geleert, Markierung kommt ins Bild. `ultar-settings --test pages_open`.
- **G1 Dialoge** (816d26a87): `Dialog::flex` verlor den Innenabstand des Bausteins; jetzt bleibt er. `ultar-ui --test dialog`, `ultar-settings --test dialogs` (21 Dialoge × 3 Sprachen × 2 Breiten), `ultar-phone --test contacts`.
- **G1 Benutzer** (cc2635c8a): Kontodienst antwortete aus der Liste des Schlüsselspeichers von vor dem Anlegen; Seite folgt `account.users`. `ultar-accountd --lib` `a_user_just_added_…`, `ultar-settings --test users_page`.
- **Unberührtes Gerät, Fensterregeln** (02beb2eac, 548b988ac): `ConfigureIdle`, `ConfigureWindows`, `KeepAwake`, `ConfigureDwell`; `ultar-compositor --test behaviour`.
- **Benachrichtigungen** (b80dce007, 40f75838a): `ultar-notifyd` `rules.rs`, `chime.rs`; `--test settings`, `ultar-settings --test notify_app` (8).
- **Benachrichtigungen je Person** (0a74e24e9, 8345da6bf): gehen mit der Person und kommen mit ihr wieder, Meldungen des Geräts sehen alle; `ultar-notifyd` 16 + `--test process`.
- **Nummern im Fensterprotokoll** (8345da6bf): 80/81 waren doppelt (Fernansicht und Wachhalten) – der Compositor hätte das eine für das andere gehalten; jetzt 90/91, Prüfung `each_number_stands_for_one_request`.
- **Kalender** (8178aa90e … 6901f4d2a): `ultar-ical`, `ultar-calendard`, Hüllenanzeige; App noch nicht gepusht.
