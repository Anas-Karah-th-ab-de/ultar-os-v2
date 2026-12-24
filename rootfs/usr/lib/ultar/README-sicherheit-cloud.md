# Statische Werkzeuge für Sicherheit, VPN & Cloud (ins Image legen)

Diese geprüften Standard-Binaries müssen beim Image-Bau nach `/usr/lib/ultar/` (statisch für
aarch64). Die Rust-Crates rufen sie nur auf — keine eigene Kryptografie.

| Datei | Herkunft | Zweck |
|---|---|---|
| `cryptsetup` | cryptsetup (statisch) | /data-Verschlüsselung (LUKS2, AES-XTS, Argon2id) |
| `veritysetup` | cryptsetup-Paket | verifizierter Start (dm-verity) |
| `mke2fs` | e2fsprogs | ext4 im verschlüsselten Mapper anlegen |
| `wg` | wireguard-tools | WireGuard-Schlüssel/Config |
| `boringtun` | cloudflare/boringtun | WG-Userspace, falls Kernelmodul fehlt (über /dev/net/tun) |
| `curl` | curl (statisch, mit TLS) | HTTPS-Aufrufe der Ultar-Cloud |

Zusätzlich im System vorhanden sein müssen: `ip` (iproute2), `nft` (nftables) für Routen/Killswitch
— stehen i. d. R. über den Compat-/Busybox-Pfad bereit.

## Startkette (verified boot)
- `ultar-stage0` als `/init` ins Image (statisch).
- echter Init als `/sbin/ultar-init`.
- `/ultar/verity.conf` (data_dev, hash_dev, roothash, rollback_index, state_dev) + `/ultar/verity.sig`
  (Werkzeug `uverity-sign`) + leerer Ordner `/ultar/state`. Der öffentliche Schlüssel ist in
  `ultar-stage0` eingebaut; eine Datei `/ultar/pub.ed25519` wird nicht mehr gelesen.
  Einzelheiten: `docs/archiv/integration/verity-start.md`.

Ausgelieferter Bau: ohne gültig signierte verity.conf, mit kleinerer Fassung als der zuletzt
gestarteten oder mit falschem Hash hält stage0 den Start an. Nur der Laborbau
(`cargo build -p ultar-secure --features lab`) startet ohne verity.conf ungesichert weiter und
nimmt den offenen Entwicklungsschlüssel an.
