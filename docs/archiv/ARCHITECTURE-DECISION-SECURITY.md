# Architekturentscheidung Sicherheit

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Entscheidung · Gilt: ja

KM Code Craft · Ultar OS v2 · Entscheidung vom 30.11.2026 (main fb320e9) · **verbindlich**

Fahrplan: [`ROADMAP-SECURITY.md`](ROADMAP-SECURITY.md) · Bedrohungsmodell: [`SECURITY-THREAT-MODEL.md`](SECURITY-THREAT-MODEL.md)

## 1. Entscheidung

> Ultar OS v2 hat einen **Hybrid-Kern mit Rechte- und Capability-basierter Zugriffskontrolle**. Die privilegierte
> Basis wird Schritt für Schritt kleiner. Die Linux-kompatible Schnittstelle (Ubuntu-Programme) bleibt.
> Anwendungen, Helfer, Fernsteuerung, Dienste und Treiber erhalten nur ausdrücklich erteilte Rechte.
> Vorrang haben die Kontrolle durch den Betreiber und die Unabhängigkeit von Herstellern. Sicherheit wird an
> prüfbaren Eigenschaften und Tests gemessen, nicht an absoluten Versprechen.

* **Kein Neuschreiben als Mikrokernel.** Der Ultar-Kern ist heute monolithisch (Treiber, Netz, Dateisysteme,
  Brandmauer im Kern). Treiber wandern hinter die IOMMU nach außen, sobald V2 (Domäne je Gerät) steht.
* **Grundsatz „nichts ohne Freigabe“:** Standard ist kein Recht, kein Port, kein Gerät. Jede Ausnahme steht mit
  Begründung in der Datei, die sie verlangt, und in einer geprüften Liste (Test).
* **Produktregel:** Das erste Produkt ist die **Secure AI Workstation** (PC, Beelink). Handy, Browser, Büro-Apps,
  Fremd-Apps und Verbund bleiben, gelten aber erst als Produktfunktion, wenn sie innerhalb dieses Modells laufen.
* **Versprechen nach außen:** Der Betreiber kontrolliert Richtlinien, Rechte, Softwareherkunft, Datenzugriffe und
  Updates; die Mechanismen sind technisch durchgesetzt und nachprüfbar; Restrisiken stehen offen im
  Bedrohungsmodell. Kein „100 % sicher“.

## 2. Ist-Stand (aus dem Code)

[`legacy/SICHERHEIT-KERN.md`](legacy/SICHERHEIT-KERN.md) („Benutzertrennung fehlt, alles läuft als root“) ist
**überholt**.

| Bereich | Stand | Beleg |
|---|---|---|
| Benutzer/Gruppen | echte uid/gid (real/effektiv/gespeichert, 32 Zusatzgruppen); Modi und Besitzer auf ext4/tmpfs, geprüft in `open`/`execve`/`unlink`/`rename`/`chdir`; `SO_PEERCRED`; Set-ID-Bits werden nicht beachtet | [`integration/kernel-identities.md`](integration/kernel-identities.md), `rechtetest` (102) |
| Kern-Rechte | 17 Rechte je Prozess als Bitmenge (`isolation/rights.rs`), vererbt, nur verkleinerbar; „root für Dateien“ ist `FILE_ADMIN`, nicht uid 0 | `rights.rs` |
| Zellen | Mount-, PID-, Netz-Namensräume, Speichergruppen, Ausbruchstests | [`kernel-isolation.md`](integration/kernel-isolation.md) (129), [`zell-netz.md`](integration/zell-netz.md), [`kernel-memory-groups.md`](integration/kernel-memory-groups.md) |
| Dienste | `ultar-init` startet jeden Dienst mit eigener uid und legt nicht erklärte Rechte ab; `rights = ["all"]` wird ohne Eintrag in `init.toml` abgewiesen | `ultar-init/src/start.rs`, `launch.rs` |
| Root-Dienste | 3 Dienstdateien sind noch als uid 0 beschrieben (`updated`, `firstboot`, `verbund`; im Release-Abbild läuft davon nur `updated`; `seat` hat seit 04.12.2026 den Benutzer 848 mit dem einen Recht `device_nodes`). Was der Kern selbst startet (`ultar-init`, Entwickler-Zugang `ultar-sshd` nur mit Schalter), steht in einer zweiten geprüften Liste (`ultar-init/tests/kernel_started.rs`), jede mit Vorrecht, Grund und Ausweg (`# root:`, `# root-why:`, `# root-until:`) in der Datei und wortgleich in einer Liste, die ein Test erzwingt; kein Dienst hält alle Rechte | `ultar-init/tests/shipped_services.rs` |
| Apps | eigene uid je App, **keine** Kern-Rechte, nur die Berechtigungen aus dem signierten Manifest und der Freigabe der Person | `ultar-launcher` (`plan.rs`, `rightsfile.rs`) |
| Helfer | `ultar-agentd` als uid 834 ohne Kern-Rechte, handelt über den Bus | `services/agentd.toml` |
| CPU | SMEP, SMAP, UMIP, NX | `/proc/ultar/sicherheit` |
| Netz | Brandmauer im Kern, alle Ports zu | Angriffstest 11/11 |
| Updates | A/B-Slots mit Zähler, Rückfall und Stromausfall-Tests | [`boot-ab.md`](integration/boot-ab.md) |
| DMA | IOMMU V1: **ganzer RAM 1:1 für alle Geräte** | [`iommu.md`](integration/iommu.md) |

## 3. Lücken, die diese Entscheidung schließt

1. **Root-Dienste mit Netzkontakt.** `net` (DHCP auf Port 68) und `verbund` (Ports 47800/47801, sobald
   eingeschaltet) laufen als uid 0; `entwickler` (SSH) hält fast alle Rechte. Ein Fehler in diesen Diensten ist ein
   Fehler mit root-Rechten, erreichbar von außen. Stand 04.12.2026: `net` ist mit dem alten Linux-Abbild gestrichen;
   in den Release-Abbildern macht `netd` (uid 826) DHCP und WLAN (`ROADMAP-SECURITY.md`, „Stand 7.2“). Die
   Dienstdatei `entwickler` ist ebenfalls gestrichen (den Zugang startet der Kern selbst – noch einzuordnen);
   `verbund` lief zuletzt nur auf der Kern-Testplatte und ist seit dem 24.12.2026 entfernt.
2. **Die Oberfläche `ui` (`ultar-shell`) ist root mit 10 Rechten** (u. a. `file_admin`, `set_id`, `load_driver`),
   weil sie Verwaltung selbst erledigt. Jede dieser Aufgaben muss hinter einen Bus-Aufruf zum zuständigen Dienst.
   Stand 04.12.2026: die Dienstdatei `ui` ist gestrichen, das Release-Abbild hat kein `ultar-shell`.
3. **Rechte sind global, keine Objekt-Capabilities.** Ein Prozess hat ein Recht für alle Objekte seiner Art; einzelne
   Datei-/Geräte-Handles lassen sich nicht weitergeben (`SCM_RIGHTS` fehlt) und nicht von außen entziehen.
4. **DMA V1 schützt den Kernspeicher nicht.** Jedes Gerät erreicht den ganzen RAM; geschützt sind nur Firmware,
   SMRAM, MMIO und Speicherlöcher. *Stand 06.12.2026: V2 gebaut – jede Gerätedomäne nur mit ihren Puffern,
   Übergangsliste leer, IOTLB-Leerung fail-closed; QEMU belegt, am Gerät offen (OFFEN-PLAN 7.12, `integration/iommu.md`).*
5. KPTI fehlt; kein Systemaufruf-Filter; `prlimit` wirkt nicht; keine CPU-Grenzen. *Stand 05.12.2026: der
   Systemaufruf-Filter ist gebaut (S4, `integration/kernel-isolation.md`, OFFEN-PLAN 7.13).*
6. Boot: Verity-Wurzel aus dem Slot-Datensatz wird noch nicht geprüft (boot-ab K5); kein Rollback-Index (nur die
   Linux-Kette `stage0` prüft seit 04.12. Signatur und Fassung, Zähler auf der Platte – `docs/integration/verity-start.md`); kein
   Hardware-Watchdog; Loader nicht mit eigenen UEFI-Schlüsseln signiert.
7. Der Signierschlüssel für Releases und Store liegt auf dem VPS (Entscheidung 24.11.2026). Ein kompromittierter VPS
   kompromittiert damit die ganze Kette. **Diese Entscheidung ersetzt das:** Hauptschlüssel offline, auf dem VPS nur
   delegierte, ablaufende, widerrufbare Unterschlüssel (S6).

## 4. Regeln für neue Arbeit

* Neuer Dienst: eigene uid in `ids.toml`, Rechte einzeln mit Begründung. Root nur mit `# root:`, `# root-why:`, `# root-until:` und
  wortgleichem Eintrag in `ROOT_ALLOWED` – und nur, wenn kein Bus-Weg möglich ist. Die Liste darf nur schrumpfen.
* Neue Gerätenoden: eigenes Recht oder eigene Gruppe, nie über `raw_device`/`file_admin` für alle.
* Der Helfer und die Fernsteuerung bekommen nie Rechte, die die Person nicht für genau diese Aktion bestätigt hat.
* Was über das Netz erreichbar ist, läuft nie als uid 0.
