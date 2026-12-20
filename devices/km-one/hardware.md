# KM One (eigenes Handy) – Gerätedatenblatt und Basis-Simulation

Stand: 20.12.2026 · geprüft gegen `main` f27261d · Art: Stand · Gilt: ja (Gerät in Entwicklung, keine Platine)

Das KM One ist das eigene Handy von KM Code Craft (Produktseite `code-craft.tech/km-one`). Es gibt **noch kein
Gerät und keine ODM-Platine**: die Außenform liegt nur als 3D-Konzeptmodell vor (KM-One-Engineering-Paket vom
20.12.2026, alle 132 Teile mit Status `CONCEPT_PLACEHOLDER`, Hülle vorläufig 78 × 160 × 14 mm), die Elektronik ist
geplant, nicht gewählt. Damit Dienste und die Handy-Hülle trotzdem schon für das Gerät vorbereitet werden können, gibt
es eine **Basis-Simulation** im HAL (OFFEN-PLAN KM-1).

## Basis-Simulation

| Teil | Ort |
|---|---|
| Mock-Backend mit allen geplanten Bauteilen | `system/hal/ultar-hal/src/mock/km_one/mod.rs` – `MockBackend::km_one()` (Feature `mock`) |
| Bauteil- und Funktionsliste mit HAL-Zuordnung und Herkunft | `system/hal/ultar-hal/src/mock/km_one/parts.rs` – `KM_ONE_PARTS`, `KM_ONE_ASSUMED` |
| Tests | `system/hal/ultar-hal/tests/km_one.rs` (4 Tests) |

Beleg: **Linux** 20.12.2026 – `cargo test -p ultar-hal` (alle Tests grün, davon 4 für das KM One), `cargo clippy
-p ultar-hal --all-targets --features mock -D warnings` ohne Befund, `ultar-check all` in Ordnung. Kein Lauf in QEMU,
kein Gerät.

Was die Tests festhalten: aus `MockBackend::km_one()` wird über `capabilities_of` und `ultar_profile::detect` ein
**Handy** (Ausgabe `phone`, Modus `Mobile`) mit allen Fähigkeiten außer Tastatur, Zeiger, externer Anzeige und TPM;
Einstellungsseiten Mobilfunk, Akku, WLAN und Fingerabdruck sind sichtbar; zwei Tastengeräte (`km-one-keys`:
Ein/Aus mit Fingerabdruck, Lautstärke; `km-one-sos-km`: SOS und KM-Taste), zwei Rückkameras (eine mit Blitz), 105
farbige Lichter `dot-r<Zeile>-c<Spalte>` für die Punktanzeige 15 × 7 (`km_one_dot_id`), zwei SIM-Plätze (5G),
Schnittstellen `wlan0`, `halow0`, `rmnet0`, `rmnet1`. Jede Zeile der Bauteilliste mit HAL-Klasse wird vom Backend
auch angeboten.

## Bauteile und ihre Abbildung

| Bauteil / Funktion | In der Simulation | Herkunft der Angabe |
|---|---|---|
| AMOLED-Anzeige mit Touch | `Display` DSI-1, `Input` Touchscreen | Konzeptmodell (Panel-Zeichnung fehlt) |
| Qualcomm QCM6490 (CPU, GPU) | `SystemSummary` 4 + 4 Kerne, Neon, `Renderer` mit GPU | Produktseite (geplant) |
| NPU ca. 12 TOPS | Fähigkeit `Npu` (Zusatz) | Produktseite |
| Hauptkamera 50 MP mit Stabilisator, Ultraweit, Blitz | `Camera` 2 × hinten, eine mit Licht | Produktseite / Konzeptmodell |
| Punktanzeige 15 × 7 | `Leds`, 105 farbige Lichter | Produktseite |
| Ein/Aus mit Fingerabdruck, Lautstärke | `Input` Tasten `km-one-keys`, Fähigkeit `Fingerprint` | Produktseite |
| SOS-Taste, KM-Taste | `Input` Tasten `km-one-sos-km` | Produktseite |
| Tauschbarer Akku, USB-C, Ladekontakte | `Power` (Akku 80 %, Temperaturzonen `battery`, `soc`) | Produktseite (Kapazität offen) |
| 2 SIM + microSD | `Radio` 2 Plätze, `Storage` `mmcblk1` | Produktseite |
| 5G/LTE inkl. LTE-450 (wird geprüft), HPUE | `Radio` (5G), `Network` `rmnet0/1` | Produktseite |
| WLAN, Bluetooth, Satellitenortung | `Wifi`, `Bluetooth`, `Gnss` | geplanter Chip |
| Wi-Fi HaLow | `Network` `halow0` (Art WLAN) | Produktseite |
| Lautsprecher, Hörer, 2 Mikrofone | `Audio` | Produktseite |
| Sensoren, Vibration | `Sensors` (6), `Haptics` | Annahme |
| **LoRa** | **keine HAL-Klasse** | Produktseite |
| **Satelliten-SOS / Kurznachrichten (NTN)** | **keine HAL-Klasse** | Produktseite |
| **Stabantenne, Buchse für Außenantenne** | **keine HAL-Klasse** (Antennenwahl am Modem) | Produktseite |
| Gehäuse, Glas, Eckpuffer, Rückdeckel, Logo | nur Mechanik | Konzeptmodell |

Annahmen der Simulation (`KM_ONE_ASSUMED`, durch ODM-Daten zu ersetzen): Anzeige 1080 × 2400 px auf 70 × 155 mm bei
60 Hz; 8192 MB Speicher; Speicher als kleine Platzhalter; keine Frontkamera (im Konzeptmodell keine); sechs Sensoren;
Akkukapazität unbekannt.

## Was der Hersteller (ODM) liefern muss

Bevor aus der Simulation ein Gerätebackend wird: BSP mit Kernel-Version, Gerätebaum und Bootkette (Secure Boot mit
eigenen Schlüsseln möglich?); SoM-/Platinen-Schaltplan und PCB-Daten; Anzeige- und Touch-Datenblatt (Auflösung,
Controller, Schnittstelle); Kameramodule (Sensor, ISP-Anbindung, OIS); Modem- und RF-Frontend mit Bändern (LTE-450,
HPUE), Steuerschnittstelle (QMI) und Antennenumschaltung; LoRa- und NTN-Modul (Typ, Bus, Protokoll); HaLow-Modul;
Treiber-IC und Anbindung der Punktanzeige; PMIC, Lade-IC, Akku-Pack und Fuel Gauge; Fingerabdruck-Sensor;
Tastenbelegung (GPIO/Keycodes); Audio-Codec und Verstärker; Sensoren; mechanische Toleranzen, Dichtungen,
Zertifizierungen. Die vollständige Liste bis zur Fertigungsfreigabe steht im Engineering-Paket
(`docs/PRODUCTION-ROADMAP-DE.md` dort).

## Offen

OFFEN-PLAN KM-1.
