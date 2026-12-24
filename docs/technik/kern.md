# Ultar-Kern

Stand: 24.12.2026 · Grundlage: `main` 2fa720c9 · Für: Kernentwickler, Sicherheitsprüfer

## Zweck

Der Ultar-Kern ist ein eigener Kern in Rust für x86-64. Er verwaltet Speicher, Prozesse, Dateisysteme, Netz und Geräte und bietet
eine Linux-kompatible Schnittstelle, damit vorhandene Programme laufen. Er stammt nicht von Linux ab.

## Aufbau

| Thema | Ort in `kernel/ultar-kern/src` | Kernaussage |
|---|---|---|
| Systemaufrufe | `syscall.rs`, `sockopt.rs`, `fdcalls.rs` | Nummern wie Linux; Unbekanntes wird abgelehnt, nicht stillschweigend bestätigt |
| Speicher | `mem.rs`, `buddy.rs`, `paging/`, `oom.rs` | Speichermangel beendet den Verursacher, nicht das System |
| Prozesse | `proc.rs`, `signal.rs`, `waitkey.rs` | Warten je Objekt statt eines Zählers für alles |
| Rechte und Zellen | `isolation/` | 18 Rechte-Bits, Namensräume, Systemaufruf-Filter |
| Dateisysteme | `ext4.rs`, `ext4/`, `fs_exfat.rs`, `fs_ntfs.rs` | ext4 mit Journal; NTFS nur lesend |
| Verschlüsselung | `crypt.rs`, `verity.rs` | `/data` verschlüsselt mit Prüfsumme je Block, System nur geprüft |
| Netz | `socket.rs`, `net.rs`, `firewall.rs`; Logik in `drivers/kernel/tcp`, `firewall` | IPv4; IPv6 fehlt |
| Geräte | `pci.rs`, `iommu/`, `svcdev/`, `drivers/` | [treiber.md](treiber.md) |
| Fehlerfall | `panik.rs`, `wachhund.rs` | anhalten, protokollieren, neu starten |

## Rechte

Ein Prozess hat nur Rechte, die ihm gelassen wurden. Sie werden vererbt und können nur weniger werden. Benutzer 0 allein öffnet
nichts: Der Vorrang beim Dateizugriff ist ein eigenes Recht (`file_admin`).

| Recht | Erlaubt |
|---|---|
| `mount`, `set_id`, `manage_groups`, `cell_chown` | Zellen bauen |
| `file_admin`, `raw_device` | fremde Dateien, ganze Datenträger |
| `net_admin`, `set_time`, `reboot`, `kill_any` | Netz einstellen, Uhr, Neustart, fremde Prozesse beenden |
| `sound`, `camera`, `bluetooth`, `compute`, `input_inject`, `device_nodes` | je eine Geräteklasse |
| `device_handle` | ein zugewiesenes Gerät als Treiberprozess |
| `load_driver` | Kerncode laden; bekommt auch der erste Prozess nicht |

Ein Kennungsfenster begrenzt `set_id`, `kill_any` und `file_admin` zusätzlich auf einen Nummernbereich.

## Schutz des Kerns

- Kein Speicher ist zugleich schreibbar und ausführbar; die CI verlangt null solche Seiten.
- Programme und Kern liegen bei jedem Start an anderen Adressen.
- SMEP, SMAP, UMIP und NX sind Pflicht, KPTI läuft nur auf betroffenen Prozessoren.
- Zufall kommt aus einem ChaCha20-Generator, der erst nach ausreichender Entropie ausgibt.

## Verhalten bei einem Kernstopp

Andere Kerne halten an, der Grund kommt in die UEFI-Variable `UltarAbsturz`, nach 10 Sekunden folgt der Neustart. Nach drei Stopps in
Folge bleibt das Gerät stehen. Der Grund steht danach in `/proc/ultar/absturz`.

## Grenzen

Kein IPv6, keine ladbaren Module, kein ARM64, kein Schlafzustand, keine Dateien mit Lücken ab 64 MiB. Der ausgelieferte Kern enthält
keine Konsole.

## Prüfen

```bash
tools/kern-test/ci.sh                 # alle Kernprüfungen
tools/kern-test/angriff-test.sh       # Netzangriffe
tools/kern-test/dauerlast.sh          # Dauerlast
bash tools/fuzz/run.sh                # Parser mit Zufallseingaben
```

Diagnose im laufenden System: `/proc/ultar/sicherheit`, `/proc/ultar/cpu-schutz`, `/proc/ultar/geraet`, `/proc/ultar/rechenzeit`.

## Vertiefung im Archiv

[Isolation](../archiv/integration/kernel-isolation.md) · [Kennungen](../archiv/integration/kernel-identities.md) ·
[Speichergruppen](../archiv/integration/kernel-memory-groups.md) · [ASLR](../archiv/integration/kernel-aslr.md) ·
[CPU-Schutz](../archiv/integration/kernel-cpu-schutz.md) · [ext4](../archiv/integration/kernel-ext4.md) ·
[TCP](../archiv/integration/kernel-tcp.md) · [Kernstopp](../archiv/integration/kernel-stopp.md) ·
[Netz der Zellen](../archiv/integration/zell-netz.md) · [Wine auf dem Kern](../archiv/integration/kern-wine.md)
