# ADR: Treiber im Benutzermodus – Weg und Reihenfolge

Stand: 10.12.2026 · geprüft gegen Zweig `offen/phase4-amd` (auf `offen/phase4-qi`) · Beleg: keiner für den Umzug selbst (Plan);
die Ring-Prüfung davor ist gebaut: Host-Tests mit Zufalls-Fuzzing `drivers/kernel/ringe` (10.12.2026), QEMU/TCG `netz-e2e.sh`
und `vmware-like.sh` (10.12.2026)

Status: **angenommen, Umzug nicht gebaut** · Befund: SECURITY-AUDIT K-03 · Plan: PRE-PRODUCTION-REMEDIATION-PLAN 4.4 ·
Rahmen: `ARCHITECTURE-DECISION-SECURITY.md` („kein Neuschreiben als Mikrokernel; Treiber wandern hinter die IOMMU nach außen“)

## Befund

Alle PCI-Treiber laufen in Ring 0: rund 22 000 Zeilen unter `kernel/ultar-kern/src/drivers` (Stand 10.12.2026; die größten:
Intel-Anzeige ≈ 11 300, xHCI mit USB-Klassentreibern ≈ 7 800, WLAN `iwl_*` ≈ 2 500, NPU ≈ 1 800, NVIDIA-Anzeige ≈ 1 500).
Isoliert ist heute nur, **wohin** ein Gerät schreibt (VT-d-Domäne je Gerät, Interrupt Remapping; `integration/iommu.md`).
Was ein Gerät **meldet** (Indizes, Längen, Kennungen in DMA-Ringen), liest der Treiber im Kern; ein Fehler dort hält den
Kern an, und es gibt keinen Neustart eines einzelnen Treibers. Der Kern hat keine Schnittstelle, über die ein Prozess
BAR-Seiten, DMA-Puffer oder Unterbrechungen eines Geräts bekäme (kein UIO/VFIO-Gegenstück).

## Entscheidung

1. **Jetzt (gebaut 10.12.2026): Prüfen statt glauben.** Jeder Wert, den ein Gerät über einen Ring meldet und der als
   Index, Länge oder Zuordnung dient, läuft durch eine reine, auf dem Host gefuzzte Prüfung (`ultar-ringe`):
   virtio *used ring* (nur angebotene, offene Köpfe; Länge ≤ beschreibbare Puffer; `used.idx` höchstens eine Ringlänge
   voraus), NVMe-Abschluss (CID, SQ-Kennung, SQ-Kopf; späte Abschlüsse werden übergangen), xHCI-Ereignis (Slot, Endpunkt;
   höchstens ein Ring je Durchlauf, höchstens 256 zurückgelegte Ereignisse), e1000/e1000e/ixgbe-Empfang (DD, EOP,
   Fehlerbits, Länge; geteilte Rahmen ganz verworfen). Neue Treiber nutzen dieselben Prüfungen oder ergänzen das Crate.
2. **Treiber ziehen als eigene Prozesse aus, der Kern behält die Grundlage.** Im Kern bleiben: PCI-Aufzählung,
   IOMMU (Domäne je Gerät), Unterbrechungs-Zuteilung (MSI/MSI-X über Interrupt Remapping), Abschalten eines Geräts
   (Bus-Master aus) und die Treiber, ohne die das System nicht startet. Ein Treiberprozess bekommt über ein
   **Geräte-Handle** genau eines Geräts: dessen BAR-Seiten (ohne Konfigurationsraum-Schreibrecht außer erlaubten
   Feldern), DMA-Puffer aus dessen Domäne (der Kern trägt sie ein und nimmt sie beim Ende zurück) und je Vektor ein
   Warte-Objekt (`architecture/adr-warten-je-objekt.md`).
3. **Rechte statt root.** Das Handle setzt das Recht `LOAD_DRIVER` **und** eine Zuweisung je Gerät (Klasse/ID) voraus;
   der Prozess hat sonst keine Rechte (Rahmen S1–S8 in `ROADMAP-SECURITY.md`).
4. **Neustart statt Stillstand.** Stirbt ein Treiberprozess, schaltet der Kern das Gerät ab (Bus-Master aus, Domäne
   leer, Vektoren frei, Quarantäne wie heute `inval.rs`), `ultar-init` startet den Treiber neu (begrenzt wie andere
   Dienste); Benutzer des Geräts sehen einen Fehler, keinen Kernstillstand.
5. **Reihenfolge des Umzugs** nach Angriffsfläche und Startbedarf:
   1. Treiber ohne Startbedarf mit großer, von außen beeinflussbarer Eingabe: WLAN (`iwl_*`, Funk-Rahmen und Firmware),
      USB-Klassentreiber hinter xHCI (RNDIS, CDC-ECM, UVC, UAC, Bluetooth; Gerätedeskriptoren von fremden Steckern);
   2. große Treiber ohne Startbedarf: NPU, NVIDIA-Anzeige;
   3. zuletzt Netz per Kabel, xHCI-Kern, Intel-Anzeige; Massenspeicher (NVMe, AHCI, virtio-blk) bleibt im Kern, solange
      das Wurzel-Dateisystem davon gelesen wird.

## Folgen

* Bis zum Umzug gilt: ein Fehler in einem Treiber kann den Kern anhalten; die Ring-Prüfung nimmt Geräten die
  einfachsten Wege dahin (falscher Index, falsche Länge, endlose Ereignisse), ersetzt aber keine Isolation.
* Das Fuzzing in `ultar-ringe` ist zufallsbasiert (eigener Generator, `FUZZ_ITERS`, `FUZZ_SEED`), nicht
  abdeckungsgeführt; abdeckungsgeführtes Fuzzing mit cargo-fuzz ist PRE-PRODUCTION-REMEDIATION-PLAN 6.1.
* Nicht geprüft bleiben Deskriptoren, die Klassentreiber aus Steuerübertragungen lesen (USB-Konfigurations-,
  HID-Berichts-, UVC-Formatdeskriptoren), und die Ringe von AHCI, vmxnet3, WLAN und virtio-gpu; sie sind Kandidaten
  für dieselbe Prüfung, bevor ihr Treiber auszieht.
* Leistung: ein Treiberprozess kostet je Unterbrechung einen Wechsel; für Netz und Speicher ist das der Grund, sie
  zuletzt oder nicht umzuziehen.

## Offen

* Geräte-Handle im Kern (Systemaufrufe, Rechte, Abschalten beim Prozessende) – nicht begonnen.
* Erster Treiber im Benutzermodus (Vorschlag: ein USB-Klassentreiber) – nicht begonnen.
