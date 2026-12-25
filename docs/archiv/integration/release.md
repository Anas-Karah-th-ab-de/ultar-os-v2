# Release and distribution

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (dry run, licence duties, SBOM per package: branch `offen/w4-kette` on `main` d4c4d61d8, evidence Linux) · 2026-12-23 · stages, source package, licence check of the image, `release.yml` in a private repository: branch `offen/prod-ci` on `main` 3d00280d3, evidence Linux (steps of `release.yml` run one by one on server3 without a tag) · 2026-12-22 · "Chain of trust", ceremony step `zertifikate` and the release gate: branch `offen/inv-boot` on `main` 7801fe52d, evidence Linux (`test-wurzel.sh`, `release-tor.py --selbsttest`) · before: 2026-12-12 · checked against `main` fac2087 (delivery through GitHub and the portal: branch `claude/project-thread-jorqdj`, `delivery.md`); before: 2026-12-10 against `main` 1b79a82d ("Reproducible builds": branch `claude/project-thread-xyrk2o`, remediation plan 6.2 – double build with stand-in programs 223/223 equal on Linux 2026-12-10, the two-builder jobs pending their first CI run) (the App-Builder's tests and its second program; the rest against be7a33507, branch `offen/p2-signier-staging`) · Evidence: Linux (on the real release server: store, system update 0.9.0 and components published 2026-12-02/03, `docs/integration/portal-publish.md`; reproducible builds: `tools/ci/reproduzierbar.sh` on a Linux builder, 2026-12-07; staging run of the signing chain with throw-away keys: `tools/release/sign-chain-staging.sh` in a Linux container, 2026-12-08); installation of a release image on the device: see `docs/STAND.md`

## Purpose

How a build becomes a release: where it is built, where it is signed, what the store server and the update
server offer, and which keys a device trusts. The way a build is handed in today – through the company portal
– is described in `docs/integration/portal-publish.md`; this document describes the release server, the
store's layout, system updates and the scripts.

**Rule (owner, 2026-11-24): never build on the VPS.** Everything is built and tested only on the LAN builders
(Beelink .18, server .8, server1 .12, PC WSL). The VPS (ultar.code-craft.tech) only signs the finished files
(`ultar-signd`) and hosts them (website, downloads, store). Flow: build on a builder → hand the files in →
sign there → publish.

**Since 2026-12-12 (LF-1) a second way is built:** build and sign in GitHub Actions with the online keys as secrets of a protected environment (AWS KMS optional),
one GitHub release per delivery in a private release repo, the portal streams it to devices – nothing is signed or
stored on the VPS (`docs/integration/delivery.md`). It replaces the release server's signing and hosting once the
owner has switched over (OFFEN-PLAN 2.21, B31); until then this document describes what runs.

## Structure

### What is where

| Part | Path |
|---|---|
| Signing service + client (Rust, own workspace) | `server/ultar-signd/` – operation and key rotation: `server/ultar-signd/SIGNING.md` |
| Online catalogue source of the Store | `apps/ultar-store/src/online.rs`, `online_https.rs` (feature `online`, on with `gui`) |
| Developer app | `apps/ultar-appbuilder/` (two programs: the window and the helper's service `ultar-appbuilder-agent`, which `prepare-payload.sh` puts into the payload) |
| App packages for the store | `tools/release/build-apps.sh`, `apps.list`, `catalog/*.toml` |
| Builder gate | `tools/release/ci-release.sh` (+ `shots.sh`, `bundle.sh`, `b2-run.sh`) |
| Staging run of the signing chain (throw-away keys, CI job `sign-chain-staging`) | `tools/release/sign-chain-staging.sh` |
| Release server scripts | `tools/release/vps/` (`setup.sh`, `publish-store.sh`, `store-rollback.sh`, `publish-release.sh`, `deploy-web.sh`, `rollback-web.sh`, `install-signd.sh`, unit, nginx snippet) |
| Website sources | `tools/release/site-src/` (generator `sitegen.py`, texts ar/en/de in `pages.py`, `style.css`, `app.js`) → `python3 tools/release/site-src/sitegen.py` writes `tools/release/site/` (deployed unchanged to `/opt/ultar/web` with `deploy-web.sh`) |

`tools/release/VERSION` is the one source of the version (`0.9.5` since 2026-12-10, after #67). The workspace
version in `Cargo.toml` (read by `build-release.sh`, `make-vmware.sh`, `apps-e2e.sh`) and every own crate that is not
on its own version line carry the same number; the kernel, `ultar-init` and the updater show it at run time. Ultar
Flash (`tools/ultar-flash/Update.cs`) carries it too since 2026-12-19 (it had 0.6.0, and `release.yml` refused v0.9.8
on 2026-12-18). `tools/release/versionen.py` checks all of these in every CI run (job „Format and repository rules“)
and in `release.yml`; `versionen.py --set X.Y.Z` raises the version everywhere at once.

### Keys and device trust

* The keys were created on the release server on 2026-11-24: os `39025262…52f5ae` (key id `66a1912229841a19`),
  system `352a24a1…98c827` (`54d9f4ea441a5da2`), store `d69d4d77…3023aa` (`68b4f13ebe621352`).
* Their public halves are in the image: `rootfs/etc/ultar/trusted-keys/km-code-craft.ed25519` (store),
  `rootfs/etc/ultar/trusted-keys/system/km-code-craft.ed25519` (system apps),
  `rootfs/etc/ultar/update-keys/km-code-craft.ed25519` (system updates).
* The start images the A/B loader checks before it starts them – the kernel of an update (`publish-update.sh` →
  `sign-verity.sh kernel`) and, on an installation medium, its partition `ultar-kernel` and
  `\EFI\ULTAR\RESCUE.EFI` (`publish-release.sh` → `sign-verity.sh installer`, needs mtools) – are signed by a
  subkey whose certificate chains to a root built into the loader (`system/core/ultar-secure/keys/boot-root.ed25519`);
  format and policy in `docs/integration/boot-ab.md` ("Start-image signature", "Certificate"). The release loader
  trusts only those roots (`ULTAR-KENNUNG:LADER=PFLICHT`, `tools/release/check-loader.sh`); `make-vmware.sh` with
  `INSTALLER_IMG` refuses a laboratory loader. Since 2026-12-23 the only root is the owner's offline
  root ("Chain of trust" below); loaders built before know the update key as their root.
* In the GitHub delivery all online keys (store, system, os, update, the two start-image subkeys, Secure Boot db)
  are secrets of the protected environment `ultar-release` (AWS KMS optional); the roots stay offline
  (start chain: since the owner's ceremony of 2026-12-23, OFFEN-PLAN 7.26, B32; `delivery.md`, "Keys"; `tools/release/key-ceremony.sh`, `wurzel-tresor.sh`).
* The update key is not in `ultar-signd`: the service has no operation for update manifests (`UUM1`,
  `server/ultar-signd/SIGNING.md`); the release server signs them with its installed `uupdate-sign`
  (`/var/lib/ultar-sign/update/update.secret`, root, 0400).

### Chain of trust

Checked at the code on 2026-12-22. "Service" = the owner's signing service with the online keys (`delivery.md`).

| Link | Checks | With which key, held where | If that key is lost to somebody else |
|---|---|---|---|
| Firmware (Secure Boot) | loader, slot kernel, `RESCUE.EFI`, installation medium (Authenticode) | `db`: Ultar's (service) and, on G1, Microsoft's UEFI CAs; PK/KEK offline | boot programs start on enrolled devices until `dbx`/a new `db` signed by KEK |
| Loader | slot kernel and `RESCUE.EFI` (`UKS2`): subkey, its certificate, version range, revocation list, rollback floor | root `boot-root.ed25519`, built into the loader; subkeys `boot-kernel`, `boot-rescue` (service) | subkey: kernels within the certificate's versions; root: any kernel. A new root or revocation needs a new loader |
| Kernel | `verity.conf` of the system partition, then every block | update key, built into the kernel (`ultar-verity`) | any system partition, together with a genuine kernel |
| Updater | bundle manifest (`UUM1`), payload digests, rollback index, key rotation (`UUK1`) | update key set of the image, replaced by a rotation that a key in force signed | any system update, and the key set of a device can be replaced |
| Launcher, Store | packages, catalogue, list of revoked keys | system and store key (service) | packages of that kind until the key is on a signed revocation list |
| Data (`/data`) | LUKS2 passphrase or TPM (PCR 0/2/4/7 and PIN), then a mark per sector | the device's own | – |

**Since 2026-12-23 the root of the start chain is the owner's offline root** (`2aaf28ad…4b30`, made with
`tools/release/wurzel-tresor.sh`; its secret exists only encrypted with the owner's passphrase). Before, it was the update key
(SECURITY-AUDIT B-01): whoever had it signed kernels, system partitions and updates. The ceremony took the kernel and the loader's trust out of its reach. It does **not** make
the update key harmless: that key still signs the system partition and the bundle, and the start subkeys sit in the same
service. What bounds a takeover of the service after the ceremony is the version range of the certificates, the
Secure Boot KEK and a new loader from the offline root; devices are then set up again from a medium.

### Key ceremony of the start chain

**With the GitHub delivery** (`delivery.md`), in this order; every step is the owner's:

1. Preparation, online: clone the release commit onto the offline machine's stick together with `uverity-mk` built from
   it (below) and pick the range of release numbers `N..M` (`rollback_index`; today's certificates: 9005..9999).
2. Offline machine, no network (the scripts refuse otherwise): `tools/release/key-ceremony.sh wurzel <offline-dir>` –
   the secret `<offline-dir>/boot-root.secret` on an encrypted stick, a second copy kept elsewhere.
3. Same machine: `tools/release/key-ceremony.sh zertifikate <offline-dir> <N> <M>` – the root certifies the start subkeys
   in use (public halves from `tools/release/keys/boot-*.cert`; no online key is needed). It ends with
   `freigabe.sh wurzel`: no root is an online key, both certificates come from the root.
4. Only `boot-root.ed25519` and `boot-kernel.cert`, `boot-rescue.cert` go back online: commit, pull request, green CI.
5. Delivery `os`; **installed devices are installed again from that medium**: their loader knows only the old root and
   refuses kernels of the new one (`unknown-root`), so an update alone falls back to the old slot. Secure Boot keys stay.
   Without a second computer: `wurzel-tresor.sh neu|zertifikate|rotation-wurzel` does steps 2–3 with the secret only in a
   tmpfs of a namespace without a network and keeps it encrypted (weaker than a computer that never had a network).
6. "Key setup" is not run again (`key-ceremony.sh fresh` refuses while the root is an offline key).

Rehearsed with throw-away keys only: `tools/release/test-wurzel.sh`.

**With the release server:** done by the owner on an offline machine (no network; the root's secret never leaves it except to an offline
backup). Tools: `uverity-mk` built from the release commit (`cargo build --release -p ultar-verity --features
werkzeug --bin uverity-mk`).

1. **Root:** `uverity-mk kern-keygen --out root.secret` – prints the public key and its id. The public key replaces
   the line in `system/core/ultar-secure/keys/boot-root.ed25519` (a second root may stand there as a reserve, at
   most 8). Commit, build and release a new loader. A device keeps trusting the roots of the loader it runs, and the
   updater does not replace the loader (role `boot`): devices installed before keep the update key as a root until
   their loader is renewed (reinstallation; SECURITY-AUDIT B-05).
2. **Subkey per role:** on the release server `uverity-mk kern-keygen --out /var/lib/ultar-sign/boot/kernel.secret`
   (and `rescue.secret`; root, 0400); only the printed public key goes to the offline machine.
3. **Certificate per subkey:** offline, `uverity-mk kern-cert --root root.secret --sub <public hex> --roles kernel
   --from <N> --until <M> --out kernel.cert` (`--roles rescue` for the rescue subkey). `N..M` is the range of
   release numbers (`rollback_index`) the subkey may sign; keep it short (for example the next few releases), since
   a stolen subkey stays valid for that range on every device whose floor is not above it.
4. **Only subkey + certificate on the server:** copy `kernel.cert`/`rescue.cert` to `/var/lib/ultar-sign/boot/`;
   `sign-verity.sh` then signs with them (`BOOT_KEY`/`BOOT_CERT` override) and checks with the roots built into
   `uverity-mk kern-check`.
5. **Renewal:** before `M` is reached, a new subkey and certificate (steps 2–4). **Revocation:** the subkey's id
   into `system/core/ultar-secure/keys/boot-revoked.keyids` (acts with the next loader); without a new loader only
   the floor ends a subkey, once a device has started a release above `M`.

6. **Secure Boot keys** (separate from all of the above): offline `SB_CN=release bash tools/secureboot/sb.sh keys
   <dir>` (PK, KEK, db, each encrypted with a passphrase) and `sb.sh auth <dir> <out>` for the enrolment on devices;
   only `db.key` (encrypted) and `db.crt` go to the release server, `/var/lib/ultar-sign/sb/` (root, 0400), or db
   lives on a PKCS#11 token there. `sign-verity.sh` signs every start image with it before the trailer and stops
   without it (`secure-boot.md`, "Release chain"). The portal's agent gets the passphrase as the systemd credential
   `ultar-sb-db-pass` (`systemctl edit ultar-portal-publish.service`: `[Service]` `LoadCredentialEncrypted=ultar-sb-db-pass:/etc/credstore.encrypted/ultar-sb-db-pass`,
   made with `systemd-creds encrypt --name=ultar-sb-db-pass <file> /etc/credstore.encrypted/ultar-sb-db-pass`).

SECURITY-AUDIT B-01 is closed only when the owner has done steps 1–4 and the update key is no longer a root.

### Staging run of the signing chain

`tools/release/sign-chain-staging.sh` (CI job `sign-chain-staging`, PRE-PRODUCTION-REMEDIATION-PLAN 2.4,
SECURITY-AUDIT B-12) runs the release server's real scripts in a scratch tree against keys made for the run and
thrown away at its end; no secret of the release server is involved.

With `CHAIN=delivery` the same script runs the GitHub delivery instead (`deliver.sh update`/`os` with the delivery's signer
against stand-ins, `delivery.md`, "Verification"); the CI job runs both.

* **Keys:** the ceremony above with `uverity-mk kern-keygen`/`kern-cert` (offline root, subkey and certificate per
  role, versions `N..N+3`), the update key by `publish-update.sh keygen`, the signing service's keys by
  `ultar-signd keygen`; the real `ultar-signd` (from `ci-release.sh signd`) serves them as an unprivileged user.
* **Builder side:** `mkverity.sh` on a small ext4 image, the manifest as `build-release.sh` makes it, `pack-upload.sh
  update`, an installation medium in the layout of `make-vmware.sh INSTALLER_IMG=1` (`gptimg.py`) and its VMware zip
  (`vmware-vm.py zip`). The kernel is a small PE stand-in, not the Ultar kernel.
* **Server side:** `portal-publish.sh` with exactly the files `install-portal-publish.sh` installs →
  `publish-update.sh` → `sign-verity.sh kernel`/`image` → `.uup`; `publish-release.sh` → `sign-verity.sh installer`
  (`.img.xz` and VMware `.zip`) → SSHSIG of `ultar-signd` → `releases.json`. Stand-ins only for `docker exec
  ultar_server …` and `curl` at the end of `publish-update.sh`. Path overrides for the scratch tree:
  `ULTAR_UPDATE_KEYDIR`, `ULTAR_UPDATE_VOLUME` (`publish-update.sh`), `ULTAR_SIGN_SOCK`, `ULTAR_SIGND`,
  `ULTAR_DOWNLOADS`, `ULTAR_BACKUP_DIR` (`publish-release.sh`); none of them chooses a trusted key.
* **Why the checks pass with throw-away keys without weakening the release tools:** `uverity-mk` (`check`,
  `kern-check`) and `uverity-sign verify` trust only keys built into them (`include_str!` of
  `rootfs/etc/ultar/update-keys/km-code-craft.ed25519` and `system/core/ultar-secure/keys/boot-root.ed25519`); there
  is no switch for another key, and none was added. The run builds both tools a second time from a scratch copy of
  the source (`git ls-files`, same `Cargo.lock`, `--locked`) in which only those two public-key files hold the run's
  keys. These "staging tools" exist only in the scratch tree; the release build is unchanged, and the release tools
  are run on every result and must refuse it (`start refused`, `kern-check: unknown-root`, unknown signer). The
  laboratory features (`verity-labor`, `lab`, `--lab`) are not used: they trust the open development key, not a
  key of the run.
* **Publication lock:** the files carry no laboratory mark; `release-guard.sh` runs as on the server and lets them
  pass. A counter-check gives `sign-verity.sh` a kernel with `ULTAR-KENNUNG:VERITY=LABOR` and expects the refusal.
  The lock also refuses a kernel with the console (`ULTAR-KENNUNG:KONSOLE=AN`, a test kernel; 2026-12-23): the publishing
  machine needs the new `release-guard.sh`, the old one does not know the mark.
* **Independent checks afterwards:** `uupdate-sign verify` (the device's bundle check) on the served `.uup`; its
  payloads (cut from the bundle in the signed manifest's order, digests compared) with `uverity-mk check
  --record-root --floor` and `kern-check`; both media (raw from `.img.xz`, and from the zip's `.vmdk`): system
  partition, kernel partition and `RESCUE.EFI`; every release file with `ssh-keygen -Y verify` against the published
  `ultar-allowed-signers`, and its SHA-256 in `releases.json`.
* **Counter-checks (each must be refused):** verity signature with a foreign update key; kernel certificate from a
  foreign root; the update key certifying itself (no root once the ceremony is done); a certificate whose versions end
  below the release; a laboratory kernel; the whole portal path with a foreign-root certificate (result `ok=false`,
  nothing handed to `ultraos-server`); a changed data block; a changed bundle; a changed release file.

### Store server

Static files served by nginx, the same layout as a USB stick:

```text
https://ultar.code-craft.tech/store/v1/ultar-catalog.toml       signed catalogue (format ultar-catalog-v1)
https://ultar.code-craft.tech/store/v1/ultar-catalog.toml.sig   "<key-id>\n<base64 Ed25519>"
https://ultar.code-craft.tech/store/v1/<id>-<version>.uap       packages (ultar-pkg-v1), sha256 pinned in the catalogue
https://ultar.code-craft.tech/store/v1/keys/*.ed25519           public keys (for checking; devices use the image's)
https://ultar.code-craft.tech/downloads/ultar-allowed-signers   OS release key for ssh-keygen -Y verify
```
`/store/v1` is a symlink to `/opt/ultar/store/releases/<time>/`; publishing swaps it atomically,
`store-rollback.sh` points it back, the last five sets are kept. nginx: GET/HEAD only, the site's
security headers, `Cache-Control: no-cache`. No new dynamic endpoint; `ultar_server` unchanged.

Device side (`OnlineCatalogSource`): HTTPS only (rustls + Graviola, Mozilla roots, no redirects,
no proxy from the environment, 20 s timeouts); catalogue ≤ 4 MiB verified with the same function
as the file source before it is parsed or cached; cache written atomically and verified again when
loaded; server unreachable → cache → image catalogue. Packages: only entries of the last verified
catalogue, only with `sha256`, at most `size_download` bytes, `.part` + digest check + rename; the
launcher verifies the package signature again. Environment: `ULTAR_STORE_URL`,
`ULTAR_STORE_OFFLINE=1`, `ULTAR_STORE_CATALOG` (stick/folder wins), cache in
`ULTAR_STORE_DATA/catalog-cache`.

The Store's manifest has `network = "allowed"` (HTTPS to the store server only).

### What the catalogue offers

The image's built-in catalogue lists no app (its former sample entries are only the Store tests' fixture
`apps/ultar-store/tests/fixtures/sample-catalog.toml`):
   without a signed catalogue Discover says where apps come from. The runtime components
   („Linux programs“, „Windows programs“, „Android apps“) come only from a signed catalogue's
   `[[component]]` tables. The installer's choice names the real release ids (Office → `office-suite`,
   `pdf`, `editor`; Developer → `km-code-craft.appbuilder`, `terminal`; Media → `media`,
   `images`; Remote → `remote`); components without a package yet ask the Store for nothing.
`tools/release/apps.list` names the system apps that are packaged (among them `ultar-web`, `ultar-phone`,
`ultar-camera`, which have an `ultar-app.toml`) and `ultar-office-suite`; since 2026-12-17 no longer `ultar-doc`
and `ultar-sheet` (the phone's small office apps, built into its image). The desktop image carries Ultar Office
(`office-suite`, `make-vmware.sh OFFICE_STAGING`); `build-release.sh` builds its package from the parts of
`tools/release/office-teile.sh` and stops for the desktop without them (`ULTAR_OFFICE_BIN`).

### Pipeline by hand

The scripts below remain; since 2026-12-02 the store, components and updates are handed in through the portal
instead (`portal-publish.md`).

```text
B2:  bash tools/release/ci-release.sh      # signd tests+binary, store/appbuilder gate x3, build-apps.sh
     bash tools/release/bundle.sh          # out/release-ci/bundle.tar.gz
PC:  scp B2:…/bundle.tar.gz → VPS:/root/ultar-publish/
VPS: bundle/vps/setup.sh bundle/ultar-signd             # once (idempotent): service, nginx, allowed-signers
     bundle/vps/publish-store.sh bundle/store-staging   # sign packages + catalogue, switch /store/v1
     bundle/vps/deploy-web.sh bundle/site               # website (rollback-web.sh)
     bundle/vps/publish-release.sh <ver> beta notes.json <files>   # OS image, after the fix; an installer
                                                        # .img(.xz)/VMware .zip gets its verity signature first
                                                        # (sign-verity.sh installer, docs/integration/verity-start.md)
```

### System updates over the network

Every installed system (Ultar kernel, A/B layout) runs `ultar-updated` (`rootfs/etc/ultar/services/updated.toml`).
Its `/etc/ultar/update.conf` is written by `tools/vm/make-vmware.sh`: version, rollback index
`major·1000000 + minor·1000 + patch` (so every release has a higher one), the A/B partitions, the server
`https://ultar.code-craft.tech`, the trust keys `rootfs/etc/ultar/update-keys/`, administrators `app.settings`
and `system.admin`, health services `settings` and `devices`. Settings → System update: check → download →
install → restart (power menu); a release that does not come up is given up by the loader.

```text
B2:  bash tools/release/build-release.sh   # also out/release/update-desktop/: kernel.efi, system.ext4(.xz) with
                                           #   its unsigned verity area, manifest.txt (unsigned, verity root,
                                           #   channel stable, devices *), uupdate-sign, uverity-mk, uverity-sign
PC:  scp B2:…/update-desktop/{kernel.efi,system.ext4.xz,manifest.txt,uupdate-sign,uverity-mk,uverity-sign,SHA256SUMS} → VPS
VPS: bash publish-update.sh publish <dir> stable   # gives kernel.efi its start-image signature (sign-verity.sh
                                                   # kernel; size and digest in the manifest made anew), signs the
                                                   # verity area of system.ext4 (sign-verity.sh image),
                                                   # then the manifest with /var/lib/ultar-sign/update/update.secret (root,
                                                   # 0400), builds the .uup, verifies it with the public key,
                                                   # `ultraos-server admin publish-release` → /v1/update/latest
```

### Supply chain

The CI job `supply-chain` (`.github/workflows/ci.yml`) checks every push and pull request
(PRE-PRODUCTION-READY P7.6, P7.7, P4.10):

* `cargo deny check advisories bans sources` with `deny.toml`: known security advisories and yanked
  crates fail the job; only registries and git sources named there are allowed. Five advisories are
  ignored with a written reason each (RUSTSEC-2023-0071 `rsa` via `tor`, no fix upstream;
  RUSTSEC-2026-0620 `curve25519-dalek` 4.x, AVX-512 path only on nightly; RUSTSEC-2026-0206
  `rustybuzz` unmaintained; since 2026-12-25 RUSTSEC-2026-0543 `chrono` and RUSTSEC-2026-0555 `chrono-tz`, unmaintained,
  the types of `rrule` and `icalendar` in the calendar). Remove an entry as soon as a fixed version can be used.
* `tools/ci/lieferkette.py`: checks the SPDX licence of every third-party crate of the workspace, the kernel, the
  loader and the browser's engine host against the allowed list (our own crates are skipped, except that the kernel
  and the loader refuse a GPL crate of ours too) and writes a CycloneDX 1.5 SBOM (`out/supply-chain/ultar-os.cdx.json`).
  Since 2026-12-22 the SBOM also names what is not a crate: fonts, firmware, models, dictionaries, BusyBox, the C
  library, ibisOffice, WebKit (`tools/ci/fremdbestandteile.toml`: licence, source, where it is used, digests of the
  files in the repository) and the shipped parts of `tools/ultar-paketbau/pakete/*`. `--katalog` (CI job gate) fails
  for a font, model, firmware or data file without an entry; `--selbsttest` runs the rules on fixed cases.
* Licence texts in the image: `make-vmware.sh` calls `lieferkette.py --lizenztexte` for `/usr/share/ultar/lizenzen`
  (`rust-kisten.txt`: every crate and every distinct text; `UEBERSICHT.txt` and `teile/`: the catalogue; `glibc/`,
  `busybox/`: from the build computer's packages). The firmware scripts put Intel's texts into `/lib/firmware`, from
  the firmware tree or the distribution's package documentation, and refuse without one (`tools/vm/test-firmware.sh`).
  A text that is missing stops every image build (`tools/vm/lizenztexte.sh`, since 2026-12-25; before that only release builds,
  the others went on with one warning line). `LICENCE_TEXTS=0` goes on, for an image nobody gets.
* The SBOM of a delivery (`deliver.yml`) also names the single packages: of the build computer what goes into the image
  (glibc, BusyBox, firmware, compiler: `--baurechner`), every Ubuntu package of a runtime area with its source package and the
  licences of its copyright file (`--bereich <tree>`), the pinned sources of the Android runtime (`--android <SOURCES>`);
  `--buildroot <manifest.csv>` takes `make legal-info` of the WebKit bundle, which no delivery carries yet
  (`tools/ci/laufzeit_sbom.py`, 2026-12-23).
* `lieferkette.py --pruefe-abbild <tree>` checks the **finished** image, read back from `system.ext4`: every crate of the lock
  files in `rust-kisten.txt`, every part of the catalogue with its texts, glibc, and BusyBox, firmware and dictionaries when
  they are inside. `build-release.sh` and `reproduzierbar.sh abbild` stop when something is missing.
* Since 2026-12-23 the workspace counts with all its features: 46 crates that only a feature brings in were neither checked nor in
  the SBOM nor in the licence texts; the check of the finished image found them.
* Limits of the SBOM: it is made from lock files, the catalogue and package lists, not from the bytes of the image; crates
  include development and other platforms' dependencies.

**Source package** (`tools/release/quellen.py bauen <kind> <out.tar>`, a step of `deliver.yml`): the sources of the copyleft parts
beside every delivery – glibc and BusyBox in the build computer's exact version (Ubuntu source packages from Launchpad), the
MPL crates, the dictionaries with their script, for Ultar Office ibisOffice at its commit with our patches and the runtime's
glibc, for the Android runtime its pinned repositories. Each download is compared with a digest known before; the tar is
sorted and without times and carries `SHA256SUMS`. Two things it names as missing instead of packing them: for the Ubuntu
packages of a runtime area it holds only the list with addresses; and **the seven crates of ours that are linked into
ibisOffice (AGPL-3.0)**, which belong to that program's source: they go in only with the variable
`ULTAR_QUELLEN_EIGENE=ja` (the owner's decision; while the repository was public they were published anyway).

**Licence duties of a delivery** (OFFEN-PLAN 7.34 f, 2026-12-24). `tools/release/lizenzpflichten.py <delivery-in>` is the last step of the job `build`: it
names every duty that is still open, one line each (`OFFEN <duty> [<licence>]: <what is missing> - <who>`), as warnings and as a table in the run's
summary; the last line says `LIZENZPFLICHTEN: n OFFEN` or `KEINE OFFEN`. It signs and stops nothing by itself (`--streng` ends with 1 while one is open);
a delivery it cannot judge (no SBOM, a package without its own) ends with 2 and stops the job. No legal advice: nobody checked the list with a lawyer.

* **Read from the files:** the source of every copyleft part is in the source package (when a licence offers a choice, the free side counts); the
  licence texts travel in every store package; a part without a known licence; for a runtime area how many copyleft packages have only an address.
* **By hand** (`tools/release/lizenzpflichten.toml`, until somebody enters `erledigt` with date and proof there): the portal does not offer the source
  package to anybody; our programs contain glibc linked statically, and the recipient must be able to link them again with a changed glibc (LGPL-2.1 § 6);
  a way for a changed version of a GPL-3.0/AGPL part onto a device with a verified start; our own crates in ibisOffice (decided 2026-12-24: not
  pursued); passing on Ubuntu's packages; the texts of the browser bundle, which no delivery carries yet.

* `tools/release/check-kern-gpl.sh`: the shipped kernel carries the mark `ULTAR-KENNUNG:DISPLAYLINK=AUS`. The
  DisplayLink driver (`drivers/kernel/dl3`, GPL-2.0-only) is compiled only with the cargo feature `displaylink`,
  for a laboratory kernel that is not given to others (`KERN_FEATURES=displaylink scripts/build-kern.sh`).
* The results (JSON of cargo-deny, the SBOM, the licence list) are kept as the artifact
  `supply-chain` for 90 days, also when the job succeeds. The kernel, installer and VMware jobs keep
  their text protocols for every run (14 days); screenshots only when a job fails.

Local run: `cargo deny check advisories bans sources` (cargo-deny 0.22.3) and
`python3 tools/ci/lieferkette.py --sbom out/supply-chain/ultar-os.cdx.json`. Verified locally on
2026-12-06: advisories, bans, sources ok; 825 third-party crates, 0 with a licence not allowed. `lieferkette.py` again on
2026-12-22 (Linux): 903 third-party crates, 0 not allowed, 1117 components in the SBOM; no image built with it yet.

Release workflow (`.github/workflows/release.yml`, tag `v*`; plan 2.3, S-02, S-11):

* every step must succeed (no `continue-on-error`); `uapp`/`ultar-admin` are built with `--locked`;
* the SBOM `ultar-os-<tag>.cdx.json` is an asset of the release, listed in `SHA256SUMS`;
* the asset `ultar-provenance-<tag>.json` is the SLSA provenance of every file (`tools/release/nachweis.py release`), listed
  in `SHA256SUMS`, **not signed**: this workflow holds no key. GitHub's signed attestations
  (`actions/attest-build-provenance`) exist for a private repository only with GitHub Enterprise Cloud
  (docs.github.com, "Using artifact attestations to establish provenance for builds"); until 2026-12-23 that step would
  have failed after the build and nothing would have been published. It runs only while the repository is public; without it
  the release is a pre-release. What devices get carries signed evidence (`delivery.md`, "Evidence of a delivery");
* the workflow runs with `contents: read`; only the release job holds `contents: write`, `id-token: write`
  and `attestations: write`;
* every action in `.github/workflows/` is pinned to a commit SHA (version in a comment);
  `.github/dependabot.yml` proposes weekly updates of these pins and of the crates. Dependabot alerts and
  security updates are switched on by the owner (repository settings, Code security).

The OS images are not built by this workflow; the release server signs them (SSHSIG, `publish-release.sh`).
**Why the tag way failed and what was repaired (2026-12-23).** The only run (v0.9.8, 2026-12-18, 50344713044) stopped at "Ultar
Flash bauen": two version numbers (repaired 2026-12-19, `versionen.py`). Behind it lay four more stops, found by running each step on
server3 in an Ubuntu 24.04 tree with the packages the workflow installs: a candidate tag `v0.9.10-rc1` was refused because
only `v<version>` was accepted, although the gate and the plan expect `-rcN`; `lz4` was not installed and 23 of the 79 checks
of Ultar Flash failed (89 of 89 with it); the attestation (above); the change log without an earlier tag has 290 KB, GitHub
takes 125 000 characters as a release's text (now cut, the asset stays complete). Not run: the gate's step inside
the workflow, the attestation, `gh release create` against GitHub (only against a stand-in).

### Reproducible builds

The same commit gives the same bytes, whoever builds it, in whatever directory, when and with which umask,
time zone or language (PRE-PRODUCTION-READY P7.1). Toolchain: `rust-toolchain.toml` (1.97.0, with `rust-src`
for the UEFI programs), every release build with `--locked`. What makes the artefacts independent of the build:

| Source of difference | Where it was | Fixed by |
|---|---|---|
| PE time stamp and CodeView id of `ultar-kern.efi` / `ultar-loader.efi` (lld-link writes the build time) | `objdump -p`: `Time/Date` | `-C link-arg=/Brepro` in `kernel/ultar-*/.cargo/config.toml` (time stamp = hash of the content) |
| absolute paths in panic locations (checkout, `~/.cargo/registry`, `rust-src` of build-std) | strings of the kernel | cargo `trim-paths = "all"` (`[unstable]` + `[profile.release]` in the same files; `CARGO_UNSTABLE_TRIM_PATHS`/`CARGO_PROFILE_RELEASE_TRIM_PATHS` in `make-vmware.sh` and `build-release.sh`) |
| the absolute path of a path dependency outside the kernel's / loader's own workspace (`system/core/*`, `drivers/kernel/*`) is hashed into `-C metadata`, i.e. into every symbol and type id – 2.1 MB of the kernel differed | `scripts/build-kern.sh`, `build-loader.sh` | built through one fixed path, a link to the checkout (`scripts/baupfad.sh`: `/tmp/ultar-os-bau`, under a lock; `ULTAR_BAUPFAD` builds elsewhere, then not bit for bit) |
| paths in the C/C++ and assembler parts of `-sys` crates (`__FILE__` in the asserts of llama.cpp in `ultar-llm`, file symbols of openh264 in `ultar-web`) – the only 2 of 75 programs that differed | `make-vmware.sh` program build | `scripts/baupfad.sh` `baupfad_umgebung`: `CFLAGS`/`CXXFLAGS` `-ffile-prefix-map` (checkout → `/ultar`, `CARGO_HOME` → `/cargo`), `-C link-arg=-Wl,--strip-all` |
| tar entries of a `.uap` payload: owner, mtime, mode from the files, order of `read_dir` | `ultar-pkg` `make_payload_targz` | `HeaderMode::Deterministic`, entries sorted by name (test `ultar-pkg/tests/reproducible.rs`) |
| `image_time` in `/etc/ultar/update.conf`, `--created`/`--expires` of the update manifest | `make-vmware.sh`, `build-release.sh` | `SOURCE_DATE_EPOCH` = time of the last commit (`git log -1 --format=%ct`) |
| ext4: file system UUID, directory hash seed, superblock times, file times (ctime and nanoseconds come from the source tree) and owners | `make-vmware.sh` (`system.ext4`, `data.ext4`) | `mke2fs -U`/`-E hash_seed=` derived from `SOURCE_DATE_EPOCH`, `E2FSPROGS_FAKE_TIME`, `debugfs sif` sets uid/gid and all four times of every file; system tree modes normalised (directories and programs 0755, rest 0644, `umask 022`) |
| FAT: volume id and times; FAT stores local time, so the time zone of the build showed in 48 bytes of the installation image | `make-vmware.sh`, `build-kern.sh IMG=1` | `mkfs.vfat --invariant`; mtools take `SOURCE_DATE_EPOCH`; `TZ=UTC` |
| GPT disk and partition GUIDs (`uuid4`) | `tools/kern-test/gptimg.py` | with `SOURCE_DATE_EPOCH` set: `uuid5` of the time and the partition name |
| verity salt from `/dev/urandom` | `tools/release/mkverity.sh` | with `SOURCE_DATE_EPOCH` set: SHA-256 of the image |
| zip entry times and modes, random `CID` in the `.vmdk` descriptor (qemu-img) | `tools/vm/vmware-vm.py zip` | entries with `SOURCE_DATE_EPOCH` and mode 0644, `CID` from the file name and the time. qemu-img prints its `CID` without leading zeros, so one in sixteen is shorter than eight digits and moves the text after it; until 2026-12-11 only eight digits were replaced and such a build kept its random id (run 48810135988: `UltarOS-v2-medium.vmdk` differed between builders a and b). Now the descriptor area is written again as text and NUL (`vmware-vm.py selftest`) |
| the build computer's `/etc/mke2fs.conf` | `make-vmware.sh` (`mkfs.ext4`) | its own `mke2fs` configuration (that of e2fsprogs 1.47.0 on Ubuntu 24.04), since 2026-12-10 |
| extended attributes of the source files (a `user.*` attribute, SELinux labels or ACLs of the build computer went into the image) | `make-vmware.sh` | `-E no_copy_xattrs`, since 2026-12-10 |
| the image size from `du` (24268 KiB on ext4, 24120 KiB on tmpfs for the same tree) | `make-vmware.sh` | size computed from the content, since 2026-12-10 |
| `BUILD_ID` from `git rev-parse --short`: 7 digits in a shallow checkout, 8 in a full clone | `make-vmware.sh` (`/etc/ultar/release`) | fixed 12 digits (`--short=12`), since 2026-12-10 |
| sort order and parsed tool output (e.g. debugfs "User:") under the build computer's language | `make-vmware.sh` | `LC_ALL=C.UTF-8`, since 2026-12-10 |

Not sources of difference (checked): `build.rs` of `ultar-ui` and `ultar-infer` (sorted input, no time);
`BUILD_ID` in `os-release` is the commit; the kernel's `option_env!` switches (`ULTAR_DEADLINE_MS`, `ULTAR_WDT_S`,
`ULTAR_PROBE_S`, `ULTAR_TEST_*`) are laboratory knobs and must be unset in a release build (the check unsets them).

**The check** `tools/ci/reproduzierbar.sh [kern] [lader] [programme] [abbild]` builds the commit twice – two
`git worktree`s at different depths, umask 022/002, `TZ` UTC/`Pacific/Kiritimati`, `LANG` `C.UTF-8`/`de_DE.UTF-8`,
`CARGO_HOME` under another path, the second tree's files an hour younger – and compares the SHA-256 of every
artefact; on a difference it runs `diffoscope` when installed, otherwise it names the first differing offsets and
their PE/ELF section. No artefact may contain a build directory, `CARGO_HOME` or `RUSTUP_HOME`. `programme` builds
the packages of `PROGRAMME` as `make-vmware.sh` does (static, trim-paths) and packs a `.uap` with each build's
`upkg-sign` from its own checkout; `abbild` runs `make-vmware.sh` with `INSTALLER_IMG=1 CHECK=0` and one fixed
system key (installation image, its VMware zip, `kernel.efi` and `system.ext4` of the update).
The CI job `reproducible` runs `kern lader programme` on every push and pull request (about 6 minutes on 4 CPUs).

**Since 2026-12-23** builders a and b build in the same pinned Ubuntu 24.04 tree (`tools/ci/bau-wurzel.sh`) on two computers of the
owner, on Sundays b and c on GitHub's (`docs/integration/ci.md`, "Bauwurzel"); what follows describes the comparison, the
runner names in it are those of the public repository.

**On two builders (since 2026-12-10, remediation plan 6.2, SECURITY-AUDIT S-14).** The CI job `reproducible-image`
builds the release once on each of two separate `ubuntu-24.04` runners (builders a and b, the two variants of
`reproduzierbar.sh`: other directory, umask, time zone, language, `CARGO_HOME` path):
`EINMAL=1 OUT=<dir> VARIANTE=a|b bash tools/ci/reproduzierbar.sh kern lader abbild`. Each writes a list of SHA-256 –
every artefact, every file of the system tree as read back from `system.ext4` (`<image>.baum/<path>`), the file system
and the verity area of `system.ext4`, every GPT partition of the installation image and every entry of the VMware zip
(`<artefact>.teil/<part>`) – headed by the commit and the runner's tool and package versions, plus `dumpe2fs` and the
inode list of every directory. Builder c builds kernel and loader on `ubuntu-22.04` (pure Rust with rustup's linker:
nothing of the host goes in). `reproducible-image-compare` judges the lists (`--vergleich a b`,
`--vergleich a c --teilmenge`) and fails on any difference, on a missing or unfinished list, on different commits and
on a build directory, `CARGO_HOME`, `RUSTUP_HOME` or checkout path in any artefact or file of the tree; on a difference
it fetches the builders' files up to 64 MiB (kept 3 days) and runs diffoscope – the images themselves only as hashes.
The whole image needs the same Ubuntu release on both builders: the static programs link the host's glibc, its gcc
builds their C/C++ parts, and e2fsprogs, mtools, dosfstools, qemu-img, Python's zlib and `busybox-static` write into
the image; `/lib/firmware` and `busybox-static` come from the runner and are entries of their own in the list. Pull
requests run the jobs when the image's build can change (`betroffen.py` output `repro_image`); `main` and the nightly
run always (estimated 30–60 min per builder). The packages of these images are signed with an open test key derived
from the commit; the images are never published. Limit: a and b can land on different runner image versions while
GitHub rolls one out – the "Umgebung a/b" lines then show why; building in a container pinned by digest would remove it.

### Integrity check for recipients (OFFEN-PLAN 7.29 e)

What a recipient (an authority, an integrator) checks **before** a medium touches a device, on a computer of
their own, offline after the download:

1. **Fingerprint of the release key, out of band.** `ultar-allowed-signers` (from the download page or
   `tools/release/keys/` of the tagged commit) holds the release key; its fingerprint
   (`ssh-keygen -lf <(cut -d' ' -f3- ultar-allowed-signers)`) is compared with the one the owner gives on another
   way (letter, phone, signed contract). Only after that is the file trusted.
2. **Signature of every release file:**
   `ssh-keygen -Y verify -f ultar-allowed-signers -I release@ultar.code-craft.tech -n ultar-release -s <file>.sig < <file>`
   must print `Good "ultar-release" signature`.
3. **Digests:** `sha256sum -c SHA256SUMS` in the download directory: every line `OK`, no file missing or extra.
4. **Origin:** `python3 pruefe-lieferung.py <folder> --signierer ultar-allowed-signers --fingerabdruck SHA256:…` (one file,
   `tools/release/pruefe-lieferung.py`, no network) checks steps 1–3 and the signed SLSA provenance and SBOM in one go: every file
   is the one that was built from the named commit, nothing was added (`--teil` when only the image was downloaded). One store package alone:
   `pruefe-lieferung.py <package.uap> …` with its two `nachweise--<package>.*` files beside it. The
   assets of `release.yml` (Ultar Flash, programs) have an unsigned provenance only (above).
   A release marked as pre-release with the note "not for production" (`freigabe.sh wurzel` failed: the start
   chain's root is still an online key, 7.26 a) is not installed on a production device.
5. **Version:** the tag, `VERSION`, `Cargo.toml` and Ultar Flash name one number (`tools/release/versionen.py`, a gate
   of every CI run and of `release.yml`).
6. **Secure Boot on the device:** enrol PK/KEK/db from `sb.sh enrol` (installation guide,
   `integration/installer-boot.md`); the firmware then starts only the db-signed loader, the loader only start
   images of the built-in roots. Recovery after a failed start: the device returns to the other slot by itself,
   then to `RESCUE.EFI`; the data partition opens with the 48-digit recovery key (`installer-boot.md`, "Sealed data key").

### Dry run (OFFEN-PLAN 7.29, 2026-12-24)

`tools/release/trockenlauf.py` runs the way of a release up to just before the tag: no tag, no real key, nothing published. The steps are not copied: it
reads `release.yml`, `deliver.yml` and the CI job "Signing chain" and runs their own `run:` texts in a clean clone of the commit, `release.yml` in the
pinned Ubuntu 24.04 tree (`bau-wurzel.sh`) with exactly the packages the workflow installs. A step, action, condition or expression it does not know is a
finding (`--selbsttest` in every CI run), so a changed workflow cannot slip past it. The owner's page: `docs/RELEASE-ANLEITUNG.md`.

| Stage | Evidence |
|---|---|
| `nummer` | one version number everywhere, the next free candidate tag |
| `tor` | the release gate and its counters (needs a token that may read; else OFFEN) |
| `release` | every step of `release.yml` as for the tag; a stand-in `gh` checks the files, their size and the length of the text; candidate, version for production, version that exists |
| `signierkette` | every step of the CI job: update and media, store, approvals, both ceremonies, signing service; the publication lock |
| `lieferung` | one real app through the job `build` of `deliver.yml`, signed with throw-away keys, checked as a recipient does, as a delivery and alone |
| `pflichten` | the open licence duties of an image with Ultar Office |
| `abnahme` | the life cycle in QEMU with Secure Boot and TPM (`lebenszyklus.sh`, `TEIL=alles`) |
| `tag` | nothing runs; the owner's one command |

Each stage writes `out/trockenlauf/<stage>.txt`, all together `ergebnis.json`; the last line says `TROCKENLAUF: ALLES OK`, `OFFEN (…)` or `FEHLER (…)`.

Evidence (24/25 December 2026, Linux, build computer, throw-away keys): `nummer`, `tag`, `release` (417 s, eight files, text 98,876 of at most 125,000
characters), `lieferung` (784 s, 15 files) and `pflichten` (1,873 s with the image; eight open duties named) passed at 5f898b68b. `signierkette` failed in its
first run: the signing service runs as `nobody` and could not enter a scratch folder below `/root` (`sign-chain-staging.sh` now chooses one it can enter,
6daf7dfab); the same steps passed as the job "Signing chain" of CI run 51703965456. Not run yet: `abnahme` and `tor`.

### Release and recall (OFFEN-PLAN 7.29 f)

**Release, in this order** (each step's gate must pass, nothing is skipped):

0. **Gate on the commit** (`tools/release/release-tor.py lieferung`, asked by `release.yml` before the build and by the job
   `sign` of `deliver.yml` before anything is signed): the CI run of exactly this commit on `main` is finished and
   green; for `os` and `update` the kernel chain really ran in it; for the channels `stable` and `lts` three green `main`
   runs in a row up to this commit (cancelled runs and runs without the kernel chain count neither way). `beta` and
   `preview` need the one green run. Three is the measure of the remediation plan (0.1), enough to catch a gate that
   just happened to pass; it is no proof for production – that is the stage `produktion` below.
1. `python3 tools/release/versionen.py --set X.Y.Z`, commit, pull request; merged only with a green `CI result`.
2. On the commit: `tools/release/freigabe.sh tore` (every gate, also `wurzel-offline`) on the offline release
   computer; two people approve the file list (`freigabe.sh liste/zeichnen/pruefen`).
3. Tag `vX.Y.Z` (or `vX.Y.Z-rcN` for a candidate) pushed by the owner: `release.yml` builds, checks the versions,
   writes SBOM and provenance and publishes (as pre-release while the root is online).
4. Images signed on the release server (`sign-verity.sh`, `publish-release.sh`; both refuse laboratory parts,
   `release-guard.sh`), the update bundle published through the portal.
5. Acceptance against the published files themselves: the integrity check above, then installation and update in
   QEMU with Secure Boot and swtpm from those files (OFFEN-PLAN 7.29 d).

**Stages** (2026-12-23). The plan asks for 20 green `main` runs and 14 nights (OFFEN-PLAN 7.26–7.30), the gate for three runs: both
hold, for different things. `release-tor.py stufe <commit> <stage>` checks, each stage with everything of the one before:

| Stage | Asks for | Used by |
|---|---|---|
| `vorab` | the commit's `main` run green, kernel chain run | channels `beta`, `preview`, tags `-rcN` |
| `stable` | three such runs in a row | channels `stable`, `lts` (unchanged) |
| `produktion` | 20 in a row, each green at the **first** attempt; 14 nights of `stabilitaet.yml` in a row, all five runs of each green, the last at most 36 h old; the root of the start chain offline | `release.yml`: without it only a pre-release that lists the open points; `deliver.yml` prints it in the run's summary |

Not counted as green: a cancelled run (neither way in the series; red when a job in it had failed), a run whose kernel chain
was skipped, a night that is missing, cancelled, skipped, repeated or incomplete (ends the nights), nights that are too
old. `release-tor.py stand` prints the counters: on 2026-12-23, 07:36 UTC, for 3d00280d3: 1 of 20 runs, 0 of 14 nights, root
online – no stage reached (the newest commit changed documents only and has no kernel chain).

**Recall of a release** (a fault in a published version), from the mildest to the strongest step:

| Case | Step | Effect on installed devices |
|---|---|---|
| fault in the update only | withdraw the bundle from the portal and `releases.json`; publish X.Y.Z+1 with a higher rollback index | devices take the fix; the floor keeps them from going back to the faulty version once the fix is confirmed |
| unsafe version already installed | publish X.Y.Z+1 with the rollback index above the faulty one; the device's floor (TPM NV + UEFI variable, `boot-ab.md`) refuses the faulty version after the confirmed start of the fix | the faulty version can no longer start, not even from the other slot |
| start subkey leaked | subkey id into `system/core/ultar-secure/keys/boot-revoked.keyids`, new subkey certified by the offline root (`uverity-mk kern-cert`), new loader | only with the new loader (the list is built into it; the updater does not replace the loader, `boot-ab.md`) |
| loader faulty or Secure Boot db key leaked | dbx update signed by KEK with the loader's hash (`hash-to-efi-sig-list`, `sign-efi-sig-list -k KEK`), new db key: first re-sign loader **and every start image** with the new db key, ship them, then remove the old db certificate – a kernel still signed by the old key is refused afterwards (`secureboot.sh` part `sb_lebenszyklus`, 19.12.2026) | the firmware refuses the old loader; devices need the owner's KEK-signed updates |
| release key (SSHSIG) leaked | new key in `ultar-allowed-signers` through a signed rotation document (`key-ceremony.sh rotation`), old files re-signed | recipients compare the new fingerprint out of band (step 1 above) |

Each recall is an entry under History here and a line in `STAND.md` with the version, the step and the date.

## Behaviour and limits

* The public download is the USB installer image built by `tools/release/build-release.sh`
  (`tools/vm/make-vmware.sh` with `INSTALLER_IMG=1`: the system tree with `ultar-installer-ui` and
  `ultar-firstboot`, no preset account or password). The installation is done by the installer with its
  surface (`docs/integration/installer-boot.md`); the kernel has no installer of its own any more
  (`docs/architecture/kern-altlast-3.7.md`, step S4), and `qinstall.py` and `make-install-medium.sh` do not
  exist.
* The VMware zip is not public (preset account with a random per-build password).
* Installations of 0.8.0 have no updater: they need one reinstall from a later release.
* The automatic run (window 02:00–05:00 UTC) works since 2026-12-25: the updater hears `net.state` itself
  (`docs/SYSTEM-UPDATE.md` §8). Before, nobody told it whether the network is metered, and it waited for ever;
  devices with an older release are updated once by hand (Settings → System update).
* Reproducible builds: bit for bit only with the same tool versions (the reference is rustup 1.97.0 with
  `rust-src` as in the CI job; the Ubuntu packages `rustc-1.97` of the kernel jobs are another build of the
  compiler) and, for the images, the same `e2fsprogs`, `dosfstools`, `mtools`, `qemu-img` and the host files that
  go into the image (`busybox-static`, `/lib/firmware` for the Bluetooth firmware). The kernel and the loader are
  built through `/tmp/ultar-os-bau`; a build with another `ULTAR_BAUPFAD` is not bit for bit the release.
* The published installation image is reproducible only with the same system key: `build-release.sh` gives
  `make-vmware.sh` no `SYSTEM_KEY`, so every build makes its own key for the system apps' packages
  (`/etc/ultar/trusted-keys/system`). The verity area is signed and the kernel signature written later on the
  release server; a comparison with a published file covers the unsigned parts. `.xz` files (`xz -T0`) and the
  host tools copied into the update directory (`uupdate-sign`, `uverity-mk`, `uverity-sign`) are not compared.
* App-Builder: "install for testing" works only where the developer key is trusted
   (`/etc/ultar/trusted-keys/<publisher>.ed25519`) and the app's identity may call
   `launcher.install` (needs a `bus-policy.toml` line + `launcher.admin`); on a stock image the
   launcher refuses and App-Builder says so. It does not compile code (apps start no programs,
   APP-RULES §4): the developer's toolchain fills `payload/`.

## Verification

| Crate | Tests |
|---|---|
| ultar-signd | 23 unit + 1 socket end-to-end (fixed-seed fuzz of the request parser, permissions, rate limit, audit fail-closed, uap/catalogue/release signatures verified independently). SSHSIG verified with the real `ssh-keygen` on the release server (the unit test only checks the format where `ssh-keygen` is missing). |
| ultar-store | 38 lib (7 new: online load/verify/cache, offline fallback, tampered/unsigned server, pinned digest and size, unpinned refused, https only, fuzzed answers; revocation) + 65 integration – 3× on B2, clippy `--features gui` clean |
| ultar-appbuilder | 4 unit + 4 flow (check → build → verify with `ultar-pkg` → install double; every issue listed; nothing built on errors) + 2 texts/screens + 4 agent (`--features bus`: the helper's service `appbuilder` on a real bus – check, build, install; links, places outside the documents and strangers get nothing) |

* Reproducible builds, Linux builder (4 CPUs, rustup 1.97.0, e2fsprogs 1.47.0, mtools 4.0.43), 2026-12-07:
  `tools/ci/reproduzierbar.sh` (kern lader programme, 6 min 49 s) – 16 of 16 artefacts equal, among them
  `ultar-kern.efi` `67cb3a96…5bfb`, `ultar-loader.efi` `e8e5890e…e08a`, `ultar-init` `4bbb91fe…46a0`, a signed
  `.uap`; `PROGRAMME="ultar-web ultar-llm ultar-compositor ultar-pkg"` (the C/C++ programs, 12 min) – 9 of 9
  equal; `abbild` (38 min) – `system.ext4` with verity area `f6a4fe20…8094` and `kernel.efi` equal, the
  installation image differed in 48 FAT time bytes (time zone, fixed with `TZ=UTC`); after the fix both images
  rebuilt from the same programs: installation image `48733311…49c5` and its VMware zip `67cc8376…c917` equal.
  Before the changes: all 75 programs of the image but `ultar-llm` and `ultar-web` were already equal; the kernel
  differed in 2.1 MB, every ext4/FAT/GPT/zip in its ids and times. The CI job `reproducible` has not run yet.
* `tools/release/live-check.sh` checks the live store with the device's code path (catalogue signature and
  package digests over HTTPS); last recorded run 2026-12-25 (18 packages, all good; `portal-publish.md`).
* After the kernel's installer was removed (S4) these did not run: the whole `ci.sh`, `build-release.sh`,
  the start of the VMware image in VMware Workstation (OFFEN-PLAN 3.7d).
* Staging run of the signing chain, Linux container (Ubuntu 24.04, as root, 4 CPUs), 2026-12-08:
  `tools/release/sign-chain-staging.sh` – `SIGN-CHAIN-STAGING: ALLES OK` in 19 s with warm cargo caches (cold: about
  1 min 15 s for the release tools, 25 s for `ci-release.sh signd`); `test-portal-publish.sh` 10 s, `component-e2e.sh`
  15 s. Counter-runs by hand, each ended red at the step named: staging tools built with a foreign boot root
  (`kern-check: unknown-root`, portal `FAILED`); with a foreign update key (`uverity-sign`: unknown signer,
  `PUBLISH-UPDATE: FEHLER (verity signature of system.ext4)`); with the old `install-portal-publish.sh` (without
  `release-guard.sh`: `release-guard refused system.ext4`). The CI job `sign-chain-staging` (runner user with
  `sudo`) has not run yet; the run as a non-root user was not tried locally.
* Website: generated by `tools/release/site-src/sitegen.py`, deployed with `deploy-web.sh`; rolled out again on
  2026-12-05 according to the owner (not checked from the repository).

* Release gate against the real history of `main` (GitHub API, 2026-12-22): refuses 080c5b53f (red), dc3df2843 (cancelled),
  fcbb7918e (green, a red run before it). `test-wurzel.sh`: `WURZEL-TEST: ALLES OK`; with the former `freigabe.sh` six of
  its checks are red. The gate has not run inside the workflows yet.

## Open

* see OFFEN-PLAN P7.1 – reproducible builds: system key of the release image, comparison with a published release.
* see OFFEN-PLAN 2.1a – the package set of 2026-12-04 is not published.
* see OFFEN-PLAN 3.7d – `build-release.sh` and the image checks after S4.
* see OFFEN-PLAN 7.3a–7.3d – verified start (verity) of a release.
* see OFFEN-PLAN 8.2a – metered/unmetered from the network service.
* see OFFEN-PLAN 2.15.
* see OFFEN-PLAN P3.4 – start chain: key ceremony by the owner; the loader's roots and revocation list change only with a new loader.

## History

* 2026-11-24: release server set up (signing service, store, website v0.8); 0.8.0-beta.
* 2026-11-25: the USB installer of 0.8.0 published after the fix of the bus in launcher cells (`1017f8e`).
* 2026-11-26: graphical installation verified end to end in QEMU (installer-e2e).
* 2026-12-03: system update 0.9.0 published through the portal.
* 2026-12-05: the kernel's own installer removed (S4).
* 2026-12-06: supply-chain job (cargo-deny, licences, SBOM) and protocols kept for every CI run.
* 2026-12-06: start-image signature of the kernel and `RESCUE.EFI` signed on the release server
  (`sign-verity.sh kernel|installer`); not yet run on the release server.
* 2026-12-23: stages of a release and their counter, source package, licence texts checked in the finished image, `release.yml`
  made to run in a private repository.
* 2026-12-22: SBOM with the parts that are no crates, licence texts in the image and with the firmware.
* 2026-12-07: reproducible builds (P7.1): kernel, loader, programs and system image bit for bit from any
  directory; check `tools/ci/reproduzierbar.sh` and CI job `reproducible`.
* 2026-12-08: start chain root → subkey for start images, key ceremony described (not yet done by the owner).
* 2026-12-08: publication lock `release-guard.sh` (plan 2.2, B-08): `publish-release.sh` and `sign-verity.sh`
  refuse `*PRIVATE*`, a laboratory loader and a laboratory kernel, also inside `.xz`/`.gz`/`.zip`; test
  `tools/release/test-release-guard.sh` in the CI job gate.
* 2026-12-08: release workflow with SBOM asset and provenance attestation, actions pinned by SHA, Dependabot
  configuration (plan 2.3).
* 2026-12-08: staging run of the signing chain with throw-away keys (`sign-chain-staging.sh`, CI job
  `sign-chain-staging`, plan 2.4 / B-12); `install-portal-publish.sh` installs `release-guard.sh` as well.
* 2026-12-10: version raised to 0.9.5 on `main` (workspace, own crates, lock files, `VERSION`) without waiting
  for CI, so the hardware test has one fixed state; not published; the tag `v0.9.5` could not be set from the cloud and is left to the owner.
