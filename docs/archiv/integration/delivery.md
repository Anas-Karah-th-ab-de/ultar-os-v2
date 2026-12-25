# Delivery through GitHub and the portal

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (evidence per store package and runtime area, licence duties: branch `offen/w4-kette` on `main` d4c4d61d8, Linux with throw-away keys; not run in the workflow) · 2026-12-23 (evidence of a delivery, private repository: branch `offen/prod-ci` on `main` 3d00280d3, Linux with throw-away keys; not run in the workflow) · 2026-12-22 (release gate in the job `sign`: branch `offen/inv-boot`, Linux; not run in the workflow) · 2026-12-22 (real deliveries: `deliver.yml` runs 50626293452, 50640540844, 50669708563 of 2026-12-20 passed, checked through the GitHub API; the online keys are the environment's secrets) · 2026-12-21 (input `remove` – an app taken out of the store: branch `offen/fn2-store`, evidence Linux with the stand-in signer; the runs 50640540844 and 50669708563 of 20.12. checked in the Actions log) · 2026-12-17 (Ultar Office: job `office`, branch `claude/project-thread-fg4me2`, evidence: built/Linux, the job itself not run) · 2026-12-15 (model packs: branch `offen/5.1g-modelle-liefern`) · 2026-12-13 (production path: branch `claude/project-thread-5tco68`) · 2026-12-12 checked against `main` ce40e11 (keys as GitHub secrets: branch `fix/kms-ohne-tag`; before: `main` fac2087, branch `claude/project-thread-jorqdj`; portal: `codecraft-platform` branch of the same name) · Evidence: Linux (every step with stand-ins for GitHub and AWS KMS), GitHub Actions (real secrets and release repo, 2026-12-20); the AWS KMS way never run

## Purpose

How a delivery – store apps, a runtime component, a system update, installation media – is built, signed and
handed to devices since 2026-12-12 (owner, LF-1):

* **Built and signed in GitHub Actions** of this repository (`.github/workflows/deliver.yml`). The online signing
  keys are **secrets of the protected environment `ultar-release`** (owner, 2026-12-12: no AWS, no server of his
  own); a job gets them only on `main` and only after the owner's approval. AWS KMS (HSM) stays possible as an
  option: with the variable `ULTAR_AWS_ROLE` set, the job signs through KMS with OIDC instead.
* **Each result is a GitHub release in a private release repo** (variable `ULTAR_RELEASE_REPO`), described by
  `ultar-delivery.json`.
* **The portal is the only stop between devices and GitHub** (`codecraft-platform`,
  `crates/server/src/routes/ultar_delivery.rs`, `docs/ultar-os.md`): devices and the website ask only
  `ultar.code-craft.tech`; nginx hands the delivery paths to the portal, which reads the release repo with its own
  read-only token and streams the files through (with `Range`, no redirect, nothing stored on the VPS). The token
  never leaves the portal and is never part of delivered software.
* **Devices trust only the signature.** Neither GitHub nor the portal nor nginx is a trust anchor; the device
  checks every package, catalogue, bundle and start image against the keys built into its image.

The release server's signing service and the portal's upload queue (`portal-publish.md`) stay until the owner has
switched over (OFFEN-PLAN 2.21, B31); the store, update client and website need no change of protocol.

## Structure

| Part | Path |
|---|---|
| Workflow (jobs `office`, `build` on `main`, `sign` in environment `ultar-release`) | `.github/workflows/deliver.yml` |
| Ultar Office's parts (ibisOffice, its runtime from `tools/ultar-paketbau`, licence texts) | `tools/release/office-teile.sh` (`laufzeit`, `office`, `env`) |
| Building, signing and checking one delivery | `tools/release/deliver.sh` (`tools`, `apps`, `components`, `update`, `os`, `models`) |
| Model packs: manifests to deliver, stick | `tools/release/models/<id>.modelpack.toml` (made with `tools/llm-modelpack.sh`), `tools/release/model-stick.sh` |
| Release index, publishing to the release repo | `tools/release/gh-deliver.py` (`unpack`, `index`, `current`, `publish`) |
| Signer for `ext:<name>` keys | `tools/release/secret-signer.sh` (the environment's secrets as files of the step; only the seven online keys), `kms-signer.sh` (option: AWS KMS), `test-signer.sh` (throw-away keys) |
| Key ceremony of the owner | `tools/release/key-ceremony.sh` (`keys`, `github`, `files`, `anchors`, `rotation`, `all`, `fresh`); for KMS `kms-ceremony.sh` |
| Key setup in GitHub | `.github/workflows/key-setup.yml` (`key-ceremony.sh all` with the environment's secrets, pushes `lieferung/schluessel-<run>`) |
| Public halves used by `deliver.sh` | `tools/release/keys/` (written by `key-ceremony.sh files`) |
| Authenticode signing without OpenSSL engines | `tools/ultar-sb-sign/` (PE/COFF digest, PKCS#7, X.509, Rust) |
| Signer protocol shared by all tools | `system/core/ultar-signer/` |
| nginx on the VPS | `tools/release/vps/nginx-delivery.conf`, `ultar-delivery-proxy.conf`, `install-delivery.sh` |
| Tests | `tools/release/test-models.sh`, `tools/release/test-deliver.sh`, `sign-chain-staging.sh` with `CHAIN=delivery`, `fake-github.py`, `fake-aws.sh` |

### Keys

| Key | Where | Signs |
|---|---|---|
| `store`, `system` (Ed25519) | secrets `ULTAR_KEY_STORE`, `ULTAR_KEY_SYSTEM` | store catalogue and packages, system apps (`ultar-signd` protocol, locally with `ext:`) |
| `update` (Ed25519) | `ULTAR_KEY_UPDATE` | update manifests (`UUM1`) and verity records |
| `boot-kernel`, `boot-rescue` (Ed25519) | `ULTAR_KEY_BOOT_KERNEL`, `ULTAR_KEY_BOOT_RESCUE` | start images (`UKS2` trailer); each certified by the **offline root** (`kern-cert`) |
| `sb-db` (RSA 2048) | `ULTAR_KEY_SB_DB`, digest signing | Authenticode of every start image (`ultar-sb-sign`); certificate self-signed by this key |
| `os` (Ed25519) | `ULTAR_KEY_OS` | SSHSIG of installation media (`ultar-allowed-signers`) |
| start-chain root, Secure Boot PK and KEK | **offline**, owner only | certificates of the subkeys; enrolment (`sb.sh auth`) |

The signer protocol (`system/core/ultar-signer`): a key named `ext:<name>` is served by the program in
`ULTAR_SIGNER` with `public <name>`, `sign <name>` (message on stdin, at most 4096 bytes) and `sign-digest <name>`
(RSA). Every tool checks each returned signature against the public key before it uses it, so a wrong or swapped
signer answer stops the run. `uupdate-sign`, `uverity-mk`, `uverity-sign`, `ultar-signd` (socket argument `ext:` =
answer locally) and `ultar-sb-sign` accept `ext:` names; `secret-signer.sh` and `kms-signer.sh` refuse every name
that is not one of the seven online keys.

**Secrets (default):** `key-ceremony.sh keys <dir>` makes the seven keys on the owner's computer (PKCS#8 PEM, 0700);
`key-ceremony.sh github <dir> <owner/repo>` stores them as environment secrets with `gh`. The only other copy is that
directory, kept offline (encrypted stick). In the job, the one step that signs writes them into a directory of its
own (0700), signs through `secret-signer.sh` and removes it; GitHub masks secret values in the log. Weaker than an
HSM: during that step the key bytes are in the runner's memory, so a workflow change on `main` that the owner
approves could copy them – the required review of `main` and the approval are the guard (OFFEN-PLAN P7.3, S-01).

**Option AWS KMS:**

The OIDC role `ultar-release-signer` (`kms-ceremony.sh github`): trust only for
`repo:<owner/repo>:environment:ultar-release` with audience `sts.amazonaws.com`; permissions only
`kms:GetPublicKey` and `kms:Sign` on the seven keys, with `kms:SigningAlgorithm` and `kms:MessageType` fixed per key.
The workflow takes the credentials itself (`aws sts assume-role-with-web-identity` with the job's OIDC token, no
third-party action), in the one step that signs, and masks them.

### Release repo and index

Tags: `store-<UTC yyyymmdd-HHMMSS>`, `update-<version>-<edition>-<arch>-<channel>`, `os-v<version>`,
`models-<id>-<version>`. Each release
carries `ultar-delivery.json` (format `ultar-delivery-v1`): `kind`, `tag`, `created`, `commit`, and `files` – served
path → `{asset, size, sha256}`, or `{release: <older store tag>, asset, size, sha256}` for a file that stays in an
earlier store release (a store delivery uploads only what changed). An update index adds `update` (channel,
version, arch, edition, roothash, sig, file); an OS index adds `os` (version, date, channel, notes, files with their
`.sig`). Asset names replace `/` by `--`; GitHub allows at most 2 GiB per asset.

**Model packs** (`kind = models`, architecture/adr-modellpakete.md), two ways:

* **With parts** (since 2026-12-24, OFFEN-PLAN 5.14d): `tools/release/models/<id>.quelle.toml` names per file the Hugging Face
  repository, the commit, size, SHA-256, licence and role. The job `build` fetches exactly that (`modell-holen.py holen`: resumes,
  checks size and SHA-256, compares the licence with the provider's statement and with `general.license` inside a GGUF, only
  Apache-2.0 and MIT), cuts it (`ultar-modelpack make`) and hands manifest and parts over; the job `sign` signs the manifest
  with the store key and `gh-deliver.py index models --parts` puts every part the manifest names into the release (all of them with their
  own hash, or it stops). The index says `complete: true` and `size`. `modell-holen.py festlegen <file>` fills commit, size and
  SHA-256 in once, by hand, before the pull request. At most 12 GB (`ULTAR_MODELL_MAX_GB`): files and parts lie side by side on
  the hosted runner. No source file is committed yet – the hashes have to come from the provider (`modelle.py quellen`, below).
* **Manifest only** (below), for packs too large for the runner.

What the portal has to serve for `ultar-modelpack fetch` and `ultar-modeld --server`: every path of the index below the store address
(`…/ultar-models/<id>.modelpack.toml`, `.sig`, `<sha256>`, with `Range`, without a redirect) and `ultar-models/packs.txt`, the names of the manifests of
all complete `models-*` releases, one a line (unsigned: only a hint).

**One command a step** (`tools/release/modelle.py`, 2026-12-25): `quellen` writes the source files of the tiers `klein` and `standard`
(ADR adr-modellpakete.md) and fixes commit, size and SHA-256 with the provider – then look at them and commit; `probe <address>` checks
whether a server serves the above as a device needs it (it loads the last bytes of every part), for whoever builds the portal;
`an <address>` runs the same probe and gives `ultar-modeld` the address and the network, `aus` takes both back.

Manifest only: the release holds only
`ultar-models/<id>.modelpack.toml` and its `.sig` – the manifest committed in `tools/release/models/`, signed in the
job `sign` with the **store key** (`ultar-modelpack sign-ext` over the signer protocol, refused unless the key is
`tools/release/keys/store.ed25519`); the index adds `models` (id, version, tier). The files themselves (Qwen4:
36 GB in 34 parts) are not uploaded: `tools/release/model-stick.sh <manifest> <files> <stick>` cuts them again where
they are and puts only parts whose hashes are the signed ones onto the stick (`ultar-models/`), next to the manifest
and signature from the release; the device finds the pack there and checks every part and file again. Deliver:
Actions → "Delivery" → kind `models`, model = the manifest id.

The current store is the newest published (not pre-release) `store-*` release. **Taking a delivery back** = marking
its release as pre-release on GitHub; the portal then serves the one before (within 60 s).

`gh-deliver.py publish` refuses a public target repo, an existing tag, a changed file and – against
`api.github.com` – any signer other than `kms-signer.sh`. It creates a draft, uploads the files and the index last,
then publishes; on any error it deletes the draft. It follows GitHub's redirects by hand and never sends the token
to the storage host.

### Evidence of a delivery (OFFEN-PLAN 7.34 e, 2026-12-23; per package 2026-12-24)

Independent of GitHub (its attestations need Enterprise Cloud for a private repository). Every delivery carries, as assets
and under `nachweise/…` in `ultar-delivery.json`:

| Asset | What | Made by |
|---|---|---|
| `nachweise--ultar-sbom.cdx.json` + `.sig` | CycloneDX SBOM of this delivery (`release.md`, "Supply chain"); not for `models` | job `build` |
| `nachweise--ultar-quellen.tar` | sources of the copyleft parts (`release.md`, "Source package"); not for `models` | job `build` |
| `nachweise--ultar-provenance.json` + `.sig` | in-toto statement with SLSA provenance v1: SHA-256 of **every** file of the delivery (SBOM and sources too), commit, inputs of the run, digests of what the job `build` handed over, the run | job `sign` |
| `nachweise--<stem>.cdx.json` + `.sig`, for every `.uap` | CycloneDX SBOM of this one package or runtime area: the digest of its payload or archive, every file inside it, the crates linked into its programs with the features of this build (`cargo tree`), fonts, C library, ready-made parts (ibisOffice and its runtime, the Rust toolchain); an area: every Debian package, the pinned Android sources | job `build` (`tools/ci/paket_sbom.py`) |
| `nachweise--<stem>.provenance.json` + `.sig`, for every `.uap` | the provenance of the package, its archive and its SBOM alone | job `sign` |

`deliver.sh` makes the provenance after everything else (`nachweis.py herkunft`), signs it and the SBOM through the same signer
as the installation media (SSHSIG of the release key `os`, namespace `ultar-release`; no new key), enters them in the
index and checks the result with the recipient's tool `pruefe-lieferung.py` before anything is published. Without `ULTAR_BEILAGEN`
(what `build` handed over), without an SBOM or with a build of another commit it stops. SBOM and sources lie in `delivery-in` and are
thereby covered by the owner's approval. The index itself stays unsigned; the tool compares it with the signed provenance. Files
carried over from an earlier store release have their evidence there; the tool names those releases.

**A store package travels alone** and stays in the store over many deliveries, so its evidence stays with it: `gh-deliver.py index store` carries
`nachweise/<stem>.*` along with the package (with the release they lie in) and drops them when the package leaves the store. One package is checked with
`pruefe-lieferung.py <package.uap> --signierer …`: signature, digests, and that the SBOM was made from the very payload inside. `deliver.sh` stops when a
package has no SBOM of its own in the build, when the SBOM was made from other files, or when an SBOM has no package. `build-apps.sh` stops when a
file of a payload belongs to nothing the SBOM names. Since 2026-12-24 every app package also carries the licence texts of what is linked
into it (`lizenzen/`: crates, fonts, the C library); until then only the system image did.

### Private repository (2026-12-23)

`ultar-os-v2` has been private since 2026-12-23. By GitHub's documentation a private repository on the plan GitHub Free has **no
environments**: protection rules and environment secrets are ignored after the change ("Managing environments for
deployment"), nor protected branches. The job `sign` takes `ULTAR_RELEASE_TOKEN` and `ULTAR_RELEASE_REPO` from the environment
`ultar-release`; there it would stop with "ULTAR_RELEASE_TOKEN is not set" before signing anything. GitHub Pro has
environments and protected branches for private repositories, but no required reviewer. Which plan the account has is for the owner to see
(`main`'s protection was still readable through the API on 2026-12-23). The keys do not depend on it: they are in the signing service.
With no enforced review of `main` and `SIGN_MIN=0`, whoever can push to `main` can have a delivery signed; `SIGN_MIN=1` closes that.

The artifacts between the jobs (`office-teile`, `delivery-in`) count towards 500 MB of storage on GitHub Free.

### Device anchors and moving to the delivery's keys

`deliver.sh` checks every result against the anchors in `rootfs/etc/ultar` (`trusted-keys/`, `update-keys/`; one
key per line allowed) and against those built into `uverity-mk`/`uverity-sign`. `key-ceremony.sh anchors` replaces
the store and system keys and **adds** the new update key as a second line; `key-ceremony.sh rotation` writes
`update-rotation-<n>.uuk` (the old update key signs {old, new}), and `deliver.sh update` puts every such document into
the bundle (`ULTAR_UPDATE_ROTATIONS`), so devices in the field take the new key with their next update. Order as in
`server/ultar-signd/SIGNING.md` §4.

**Without tools on the owner's computer:** the workflow "Key setup" (`key-setup.yml`, `main` only, environment
`ultar-release`) writes the public files from the secrets and pushes them to a branch for a pull request. Default
(owner's decision 2026-12-12, the old update key is not carried over): `key-ceremony.sh fresh` – the new update key
becomes the root of the start chain (`boot-root.ed25519`) and the only update anchor and certifies the start
subkeys; no rotation, so devices installed before take nothing of the delivery and are installed again with its
medium. With the secret `ULTAR_OLD_UPDATE_KEY` it runs `key-ceremony.sh all` instead (old key certifies and signs a
rotation). The root is an online key as before (in GitHub instead of on the release server); an offline root
(SECURITY-AUDIT B-01) stays a later step. The release server's `update.secret` is no longer needed (2.21).

### Signing service (owner's runner `ultar-signer`)

The owner's decision of 2026-12-15: deliveries stay on GitHub, but GitHub no longer holds a key. The seven online keys
live on one of the owner's machines in an encrypted volume (`/opt/ultar/schluessel`, `tools/release/sign-schluessel.sh`,
LUKS, opened by the owner after every restart) and are readable only by the user `ultar-signer`. The service `tools/release/sign-dienst.py`
(systemd socket `/run/ultar-sign/sock`, no network, read-only system; `sign-dienst-einrichten.sh`) answers the signer
protocol for the job `sign`, which runs on the runner with the label `ultar-signer` (only that label, without `self-hosted`, so no other job lands there; user `ultar-run`, group
`ultar-sign`) and calls it through `tools/release/dienst-signer.sh`. The service signs only when

1. the job sends the owner's approval list (`freigabe.sh liste`) with his SSH signature, checked by the service's own
   copies of `freigabe.sh` and the allowed signers in `/etc/ultar-sign/freigabe-signers` (root's file on that machine;
   `SIGN_MIN` people, today 1), and the release files are exactly the approved ones;
2. the approval is used within `SIGN_WINDOW` (7200 s) of its first use – it is spent afterwards, a copied or an old
   approval signs nothing;
3. the key is one of the seven (the roots never come here). Every signature and refusal goes to
   `/var/log/ultar-sign/audit.log`.

**Test phase (owner's decision 2026-12-15): `SIGN_MIN=0`** – the service signs without an approval and a delivery is
one run (build, then `sign` on `ultar-signer`). The keys still never reach GitHub. For production: `SIGN_MIN=1`
(`sign-dienst-einrichten.sh <signers> 1`); then a delivery is two runs of `deliver.yml`: without `freigabe` the job `build` builds and keeps `delivery-in`
(with `ultar-build.json`: kind, channel, edition, commit); the owner runs `tools/release/freigabe-geben.sh <run id>`
on his computer (downloads and checks the artifact, shows it, asks, signs the list with `~/.ssh/id_ed25519`) and that
starts the second run with `build_run` and `freigabe`; `sign` checks out the build's commit, takes kind, channel and
edition from the approved `ultar-build.json`, signs through the service and publishes as before.

Limits: whoever is root on the signing machine while the volume is open can read the keys (a hardware token would
not let them out); whoever controls GitHub and catches an approval before its run can use that one approval's window.
Test: `tools/release/test-sign-dienst.sh` (CI, job "Signing chain").

### Production path (without GitHub)

The owner's decision of 2026-12-13: GitHub is for development only, production does not stay there (SECURITY-AUDIT
R-22). The same signing scripts run on an **offline signing computer**; what GitHub's protected environment did is
done by `tools/release/freigabe.sh` and the signer wrapper `tools/release/freigabe-signer.sh`:

1. `freigabe.sh tore` on the release commit, clean tree: the start chain's root is no online key (refused today: root =
   update key, SECURITY-AUDIT V-02, until the offline-root ceremony), documents, fmt, clippy, workspace tests, licences
   (`lieferkette.py`), advisories, the kernel gates (`ci.sh`), start chain, Secure Boot/TPM, reproducibility of kernel,
   loader and programs – verdict `FREIGABE-TORE: ALLES OK <commit>`.
2. Build (`build-release.sh`, `pack-upload.sh`) and `freigabe.sh liste <dir> freigabe.txt`: commit and the SHA-256 of
   every file that will be signed.
3. Two different people approve: `freigabe.sh zeichnen freigabe.txt <key> <name>` (`ssh-keygen -Y sign`, namespace
   `ultar-freigabe`, key on a hardware token possible); who may approve: `tools/release/keys/freigabe-signers`.
4. On the signing computer without network: `ULTAR_SIGNER=tools/release/freigabe-signer.sh FREIGABE_LISTE=…
   FREIGABE_DIR=… deliver.sh …`. Every `sign`/`sign-digest` first checks "no interface but `lo`, no route" and that the
   files are exactly the approved ones with two valid approvals of different people, then hands the call to the real
   signer (`secret-signer.sh` with the keys on the encrypted medium, or a token's signer).

Limits: the two-person rule is enforced by the signing computer's software – whoever controls that computer and the
key medium can bypass it; a key store with its own quorum (HSM, M of N) would enforce it in hardware. The roots
(start chain, Secure Boot PK/KEK) stay offline and never come to this computer. Not run with real keys or a real
release (only `test-freigabe.sh`).

## Behaviour and limits

* **Run:** Actions → "Delivery" → "Run workflow" on `main` (kind, apps or runtime, edition, channel, notes ar/en/de).
  `build` builds and packs as `pack-upload.sh` does (artifact `delivery-in` with `SHA256SUMS`); `sign` waits for
  approval, checks the sums, asks the release gate (`release-tor.py lieferung`: the commit's CI run on `main` finished
  and green, for `stable`/`lts` images and updates three in a row, `release.md`), builds the release tools, signs, checks
  everything as a device would and publishes. While that CI run is still going the job fails; "Re-run failed jobs" afterwards. One delivery at a time (concurrency group `ultar-delivery`).
* **Ultar Office (job `office`):** runs before `build` for `apps` (all, or a list naming `office`) and for `os`/`update`
  of the desktop. It restores two caches – the runtime (`office-laufzeit-<hash of tools/ultar-paketbau and
  office-teile.sh>`) and ibisOffice (`office-ibis-<hash of external/ibis-office, the Ultar crates linked into it and
  Cargo.toml>`) – builds what is missing (`office-teile.sh laufzeit` with `ULTAR_PAKETBAU_NO_DEVICE=1`: the two GPU
  checks of `grafik-laufzeit` are skipped and say so, the software Vulkan check of `buero-laufzeit` runs; LLVM makes
  the first run take hours, limit 350 min) and hands everything to `build` as the artifact `office-teile`. `build`
  sets `ULTAR_OFFICE_BIN`, `ULTAR_OFFICE_RUNTIME`, `ULTAR_OFFICE_RUNTIME_LICENSES`: `build-apps.sh` packs
  `office-suite`, `build-release.sh` puts it into the desktop image and stops without it. A failed `office` stops
  `build`; for `components`, `models` and the phone it is skipped.
* **Taking an app out of the store** (OFFEN-PLAN 2.16): input `remove` (ids of apps, since 2026-12-24 also of
  runtime components `foreign.…`) of an `apps` delivery → environment
  `ULTAR_STORE_REMOVE` of the build → `remove.list` in the staging and the upload, covered by its checksums and so by
  the owner's approval → `publish-store.sh` does not carry those apps over (`portal-publish.md`). Not run on GitHub yet.
* **Paths the portal serves:** `/store/v1/<file>`, `/v1/update/latest?channel&arch&edition`,
  `/v1/update/file/<id>` (only update bundles), `/downloads/releases.json`, `/downloads/<version>/<file>`,
  `/downloads/ultar-allowed-signers`. Only what a valid index names, with exactly its size (else 502); `ETag` =
  SHA-256, `If-None-Match` and `HEAD` without asking GitHub. Channels `stable`, `beta` open; `preview`, `lts` need the
  device's account token with that channel (portal asks ultraos-server `GET /v1/account/entitlements`).
* **Limits:** 64 parallel downloads in the portal; when GitHub does not answer, the last list stays valid for one
  hour; the GitHub API rate limit of the portal's token (5000 requests/hour) is spent mostly on asset redirects, one
  per download.
* **What a compromise gives:** GitHub or the portal can withhold or roll back to an older signed delivery (the update
  floor and the store's version check limit that), not forge one. A job outside `ultar-release` gets no key.
  With the environment's approval, a workflow change merged on `main` could sign anything — the required review of
  `main` is the guard (OFFEN-PLAN P7.3, S-01).
* The release repo must be private (`publish` checks it).
* The portal (codecraft-platform) has not been checked with the new entries `nachweise/…` in `files`: before the first delivery with
  them, its reader must accept an `update` index whose `files` names more than the bundle.

## Verification

Linux, 2026-12-12 (local container, Rust 1.97/1.98):

* `bash tools/release/test-deliver.sh` – four store releases (two apps with a list of revoked keys; one app newer,
  the other carried; a runtime component; the apps again with the component carried) through `deliver.sh` +
  `kms-signer.sh` + `fake-aws.sh` + `fake-github.py`; every file of the newest index fetched through its release and
  checked with the device code (refused with a foreign store key); refusals (public repo, existing tag, non-KMS signer
  towards github.com, a file changed after the index, a catalogue naming a file no release holds); KMS asked only for
  online keys with their own algorithm: `ALLES OK`.
* `CHAIN=delivery bash tools/release/sign-chain-staging.sh` – update and installation medium through `deliver.sh`
  with throw-away KMS stand-ins and the offline-root certificate; bundle parsed, payloads checked with `uverity-mk
  check`/`kern-check`, Authenticode by `ultar-sb-sign` checked with `sbverify` against the db certificate, SSHSIG, foreign-root counter-check:
  `ALLES OK`. The server mode of the same script: `ALLES OK`.
* Keys as secrets (2026-12-12, branch `fix/kms-ohne-tag`): `CHAIN=delivery sign-chain-staging.sh` with
  `secret-signer.sh` (the default now): `ALLES OK`; `test-deliver.sh` checks `secret-signer.sh` against the same keys
  (same public key, signature verifies with openssl, root key, wrong key type, 33-byte digest and missing key
  refused): `ALLES OK`; `key-ceremony.sh keys` (refuses a second run) and `files` with a throw-away root.
  `key-ceremony.sh all` with throw-away keys and the built programs (as `key-setup.yml` calls it): files, anchors,
  `update-rotation-1.uuk` written, and `fresh` (root and update anchor = new update key, comments of
  `boot-root.ed25519` kept) (2026-12-12, **Linux**); actionlint on `key-setup.yml`.
* `tools/release/test-authenticode.sh`: `ALLES OK (29 checks)` – `ultar-sb-sign` with an `ext:` key gives the same Authenticode digest as `sbsign` (`osslsigncode` reads both) and verifies with `sbverify`.
* `cargo test` of `ultar-signer`, `ultar-sb-sign`, `ultar-update`, `ultar-secure`, `ultar-verity` (`werkzeug`),
  `server/ultar-signd`; clippy `-D warnings`; `ultar-check all`; actionlint on `deliver.yml` and `ci.yml`.
* Portal: `cargo test -p codecraft-server --test ultar_delivery` (7 tests against a GitHub and an ultraos-server
  stand-in: store with carried files and pre-release rollback, Range/ETag/HEAD, size mismatch 502, channels 401/403/
  200, bundle ids only, install media, foreign index ignored, not configured 503) and clippy `-D warnings`.
* nginx: `nginx-delivery.conf` with `nginx -t` and a stand-in portal on 127.0.0.1:8090: the five delivery paths go to
  the portal with `Range` and `Authorization`, the old static `/store/` and other `/downloads/` files stay, `POST` 403.
  `install-delivery.sh` takes out older exact `location =` blocks of the site for the same paths (the live VPS had
  `= /downloads/releases.json`, nginx: "duplicate location"); they stay in the backup (`removed-locations.conf`),
  checked 2026-12-12 with `nginx -t` on a copy (**Linux**).
* In CI (`ci.yml`, job `sign-chain-staging`): the `deliver.sh tools` build, `CHAIN=delivery` and `test-deliver.sh`
  – first run with this branch's pull request.

* `tools/release/test-freigabe.sh` (**Linux**, 2026-12-13, `FREIGABE-TEST: ALLES OK`, 9 checks): one approval, a
  key not listed under an approver's name, a changed or added file after approval and a network are refused; two
  people approve → the real signer gets the call unchanged.

* Model packs with parts (**Linux**, WSL, 2026-12-24, throw-away key, a 70 MB stand-in model, stand-in Hugging Face that breaks off every
  9 MB): `test-models.sh` `TEST-MODELS: OK` – fixed, fetched, cut into three parts, signed, indexed, fetched again by `ultar-modelpack fetch` with
  the same bytes; refused: no fixed version, another licence at the provider or in the model, a licence that is not allowed, a pack too large, plain
  HTTP, a file replaced at the provider, a missing or changed part, an unknown key. `test-deliver.sh` takes a pack through `deliver.sh models` and
  `publish`. Not run: the workflow, the real Hugging Face, a real model.
* Model packs (**Linux**, server1, 2026-12-15): `bash tools/release/test-models.sh`: `TEST-MODELS: OK` – a
  throw-away store key through `secret-signer.sh` (`sign-ext` refuses a key other than the expected one), index
  `models-mini-1` with only manifest and signature, `model-stick.sh` + `find` + `install` give the same bytes, a
  changed file never reaches the stick. Qwen4 cut with `tools/llm-modelpack.sh` (manifest
  `tools/release/models/qwen4-35b-a3b-ud-q4_k_xl.modelpack.toml`).

* Evidence per package (**Linux**, server1, 2026-12-24, throw-away keys): `test-deliver.sh` `ALLES OK`; the store index keeps a
  package's own SBOM and provenance over releases that only carry it and drops them with it, an app and an area are checked alone.
  Refused: a changed area or package, an SBOM without signature, the provenance of another package, a package without SBOM, an SBOM
  made from other files. Counter-checks, each red: evidence of carried packages lost, files not compared with the SBOM, signature not
  asked.
* Evidence (**Linux**, server3, 2026-12-23, throw-away keys): `test-deliver.sh` `ALLES OK` with 12 new refusals (changed package, SBOM or
  provenance, missing signature, added or missing file, provenance of another delivery, foreign key, fingerprint or commit, delivery
  without SBOM, build of another commit: all refused); `CHAIN=delivery sign-chain-staging.sh` `ALLES OK` (update and media);
  `test-models.sh` `OK`; `quellen.py bauen os --office` against the real sources: 112 files, 140 MB, one open point (our crates).

Not run: the workflow itself (also not kind `models`), real GitHub secrets, AWS, a real release repo, the portal on the VPS, a device
taking a delivery through it, the OVMF boot of a start image signed this way (CI kernel job).

## Open

OFFEN-PLAN 2.21, B31; P3.1, P3.4, P7.2, 2.15, 2.16 (state there).

## History

* 2026-12-24: SBOM, provenance and licence texts for every store package and runtime area; open licence duties named before a delivery
  (`release.md`, "Licence duties of a delivery"). Found on the way: evidence of packages carried over in the store index was lost.
* 2026-12-23: evidence of a delivery (SBOM, sources, signed provenance) and `pruefe-lieferung.py`.
* 2026-12-17: job `office` – Ultar Office (ibisOffice) in the desktop image and the store; before, no delivery
  built it (`build-apps.sh` left the package out without `ULTAR_OFFICE_BIN`) and the image had only the small apps
  doc and sheet.

* 2026-12-15: kind `models` – model pack manifests signed with the store key and published; parts on sticks
  (`model-stick.sh`). The portal does not serve `models` releases yet (codecraft-platform).

* 2026-12-12: first real `deliver.yml` run (update): build and signing OK (version 9005, start chain from the new root),
  upload refused – `ULTAR_RELEASE_REPO` ended in a dot; the sign job now checks repo name and token access first.
* 2026-12-12: workflow "Key setup" – the owner's local steps (`files`, `anchors`, `rotation`) run in GitHub.
* 2026-12-12: `install-delivery.sh` replaces older exact locations of the same paths (first run on the VPS refused).
* 2026-12-12: keys as secrets of the environment `ultar-release` by default (`secret-signer.sh`,
  `key-ceremony.sh`); AWS KMS only as an option – the owner's AWS account (free plan) may not create KMS keys.
* 2026-12-12: built (LF-1): KMS signer protocol in all signing tools, `ultar-sb-sign`, `deliver.sh`,
  `gh-deliver.py`, `kms-ceremony.sh`, `deliver.yml`, portal pass-through, nginx snippet.
