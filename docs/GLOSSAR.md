# Glossar

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: alle

| Begriff | Bedeutung |
|---|---|
| ASLR, KASLR | zufällige Speicheradressen für Programme und Kern bei jedem Start; erschwert Angriffe |
| Befundnummer | feste Nummer eines Sicherheitsbefunds: `V-` aus dem Audit vom 13.12.2026, `N-` aus späteren Durchsichten ([Sicherheit](SICHERHEIT.md#offene-befunde)) |
| Belegstufe | wie gut eine Aussage nachgewiesen ist: Gerät, QEMU, Linux, gebaut, unbelegt |
| Compositor | Programm, das alle Fenster auf den Bildschirm bringt und Eingaben verteilt |
| DMA | direkter Speicherzugriff eines Geräts ohne den Prozessor |
| G1 | interner Name des Referenzgeräts Beelink GTi15 Ultra |
| Gegenprobe | die Behebung wird probeweise zurückgenommen; erst wenn die Prüfung dann rot ist, zählt sie als Beleg |
| Gerätepaket | das fertige Abbild für das Referenzgerät. „Mit dem Gerätepaket in QEMU/KVM“ heißt: dieselben Dateien, aber kein Gerätelauf |
| Helfer | eingebauter Assistent (`ultar-agentd`), auch „Ayo“ |
| IOMMU | Baustein im Prozessor, der festlegt, welchen Speicher ein Gerät erreicht (Intel VT-d, AMD-Vi) |
| Kennung | Benutzernummer (uid), unter der ein Programm läuft |
| Komponente | nachladbarer Baustein, zum Beispiel die Laufzeit für Windows-Programme |
| Laborabbild | Prüfversion mit Entwicklungsschlüssel; wird nie ausgeliefert |
| Lader | `ultar-loader`, erstes eigenes Programm nach der Firmware |
| Offline-Wurzel | oberster Schlüssel der Startkette, nie auf einem verbundenen Rechner im Betrieb |
| Portal | Kundenbereich der Firma; reicht Store und Updates durch |
| Prüfgerät | selbst gebautes Zusatzgerät (ESP32-S3), das am Rechner Tastatur, Maus, Kamera, Headset, Bluetooth-Tastatur oder WLAN spielt; kein Gerät von der Stange |
| QEMU | Emulator, in dem das System automatisch geprüft wird |
| Rückfallgrenze | niedrigste Version, die ein Gerät noch startet |
| Secure Boot | Die Firmware startet nur signierte Programme |
| Slot A/B | zwei Systembereiche; ein Update geht immer in den ungenutzten |
| Starter | `ultar-launcher`, installiert und startet Apps in Zellen |
| Systembus | einziger Weg, auf dem Programme des Systems miteinander sprechen |
| Tafel | freigegebener Entwurf einer Oberfläche in `design/boards`; neue liegen bis zur Freigabe in `design/entwuerfe` |
| Tor | Prüflauf des Kerns oder des ganzen Systems in QEMU, der die CI rot macht (`tools/kern-test/ci.sh`) |
| TPM | Sicherheitschip, der Schlüssel nur bei unverändertem Start herausgibt |
| Treiberprozess | Treiber außerhalb des Kerns mit Zugriff auf genau ein Gerät |
| `.uap`, `.utr` | signiertes App-Paket, signiertes Treiberpaket |
| Verbund | gekoppelte Geräte einer Person |
| Verity | Prüfung jedes gelesenen Blocks der Systempartition gegen eine Signatur |
| Werkstatt | Funktion, mit der der Helfer Apps aus geprüften Bausteinen baut |
| Zelle | abgeschotteter Bereich eines Programms: eigene Kennung, eigener Dateibaum, eigene Grenzen |
