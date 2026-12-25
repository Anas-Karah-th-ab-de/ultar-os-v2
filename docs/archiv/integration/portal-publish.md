# Publishing through the portal (store packages, runtime components and system updates)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-21 (an app taken out of the store with a delivery, branch `offen/fn2-store`, Linux) · 2026-12-05 · checked against `main` ddef2a80 · Evidence: Linux (on the real release server: published with the real signing service 2026-12-02 and 2026-12-03; state checked on the server 2026-12-05; the package set of 2026-12-04: not published)

## Purpose

A finished build reaches the Ultar Store and the update channels through the company portal
(`https://code-craft.tech/portal` → section **Ultar OS**; code: repository `codecraft-platform`,
`crates/server/src/routes/ultar.rs`, page `apps/web/src/pages/portal/UltarOs.tsx`).
The portal checks and asks an administrator; the release server signs and publishes. Nothing is built on the
release server.

Since 2026-12-12 a delivery path without the release server is built: GitHub Actions signs with keys held as secrets of a protected environment,
the result is a release in a private repo, and the portal only streams it (`delivery.md`). This upload path stays
until the owner switches over (OFFEN-PLAN 2.21, B31) and is then switched off.

## Structure

### Who does what

| Step | Who | Where |
|---|---|---|
| Build | developer, on a build server (never on the release server) | `tools/release/build-apps.sh` · `tools/release/build-release.sh` · `tools/foreign/make-linux-runtime.sh` / `make-android-runtime.sh` |
| Check + pack | developer | `tools/release/pack-upload.sh apps\|update\|components` → `out/upload/*.zip` |
| Upload with title and description | anyone the administrator gave the right **“Ultar OS: upload builds”** (portal → Users → Rights), also the build agent | portal → Ultar OS → New build · `tools/release/portal-upload.sh` |
| Automatic check | portal (unprivileged, runs nothing) | completeness, SHA-256 of every file, app ids, roles, program paths |
| Approve or reject | administrator, with their 2FA code | portal → Ultar OS → Builds |
| Sign + publish | release server, service `ultar-portal-publish` (root) | `tools/release/vps/portal-publish.sh` → `publish-store.sh` / `publish-component.sh` / `publish-update.sh` |
| Signatures | anyone with the upload right | download at the published build |

### Agent (automatic upload)

A build agent (script or AI session on the build machine) uploads like a person, through its own portal account:

* Own portal account of the agent (display name “Ultar Build-Agent”, staff, department DEV), no password, only the right **“Ultar OS: upload
  builds”**; login only with an API token (365 days). Created or renewed on the release server with
  `codecraft-platform/tools/deploy/ultar-agent.sh [token file]` (root; the token goes only into the file, 0600),
  blocked with `ultar-agent.sh --revoke`. On the build machine the token lives in `~/.config/ultar/portal-token`
  (0600) or `$ULTAR_PORTAL_TOKEN`.
* Steps: build → `tools/release/pack-upload.sh …` → `tools/release/portal-upload.sh upload <kind> <zip> "<title>"
  "<what changed, what was tested>"` → `portal-upload.sh wait <id>` (exit 0 published, 2 invalid/rejected/failed)
  → `portal-upload.sh signatures <id> <dir>`. `status <id>` and `list` show the state.
* What the agent cannot do: approve (administrator with 2FA – the only human decision before a build reaches every
  device), open the key vault (`ultar_keys`), see users or anything outside Ultar OS. Its token in the wrong hands
  can only upload builds that still wait for that approval.
* Verified 10.12.2026 against a local portal (codecraft-platform `main`): upload with check result (exit 2 for an
  invalid ZIP), `list`, `status`, `wait`, `signatures`, wrong token, revoked token, 404; approve, vault and users
  answer 403 for the agent. Not yet run against the production portal with a real build.

### What is in a ZIP

* **Store apps** (`pack-upload.sh apps`): `apps.tsv`, `ultar-catalog.in.toml`, per app `<id>-<version>.manifest.toml`
  and `<id>-<version>.payload.tar.gz`, `BUILD-INFO.txt`, `SHA256SUMS`. A ZIP needs only the apps that change: the release server keeps every app of the live store
  that the ZIP does not name (its catalogue table and signed `.uap`, hard-linked) and replaces those it names.
  One app: `bash tools/release/build-apps.sh out/store-staging media` (crate, binary or short name; several
  allowed), then `pack-upload.sh apps out/store-staging`. Without names every app of `apps.list` is built.
* **Runtime component** (`pack-upload.sh components OUT/component`): one component per ZIP, see the next section.
* **System update** (`pack-upload.sh update`): `manifest.txt`, `kernel.efi`, `system.ext4.xz`, `BUILD-INFO.txt`,
  `SHA256SUMS`. No program: the release server signs with its own installed `uupdate-sign`.

Files lie flat in the ZIP (one enclosing folder is tolerated), at most 400 entries, 2 GiB packed, 6 GiB unpacked.

### Kind "components" (runtime components of the Store)

„Linux programs“, „Windows programs“ and „Android apps“ are `[[component]]` entries of the signed catalogue
(`docs/integration/ultar-foreign.md`, „The components in the Ultar Store“): a small signed `.uap` that pins an
area archive of hundreds of MB. **The contract** (the portal checks exactly this):

* kind `components`, one component per ZIP, named `ultar-component-<catalogue id>-<area version>-<arch>.zip`
  (`<arch>` as in the catalogue: `x86_64`/`aarch64`), e.g. `ultar-component-foreign.windows-programs-26.04.20261203-x86_64.zip`;
* files at the top level, nothing else:

| File | What |
|---|---|
| `component.manifest.toml` | the unsigned upkg manifest: `id = "foreign.linux-runtime"`, `kind = "data"`, `name`, `version`, `arch`, `publisher`, `size`, and `[component]` with `archive`, `size`, `sha256`, `unpacked`, `components`, optional `android` |
| `component.payload.tar.gz` | the payload directory as tar.gz: `runtime.txt` (the area's `etc/ultar-runtime`), `SOURCES` for „Android apps“ |
| `<archive>` | the area archive, its name = `[component].archive` (`foreign.linux-runtime-<version>[-windows\|-android]-<amd64\|arm64>.tar.gz`), stored uncompressed in the ZIP (already gzip) |
| `component.catalog.toml` | exactly one `[[component]]` table, `id` one of `foreign.linux-programs`, `foreign.windows-programs`, `foreign.android-apps`; archive `size_archive`/`sha256_archive` filled in, `package = "<stem>.uap"` (stem = archive name without `.tar.gz`), and the small file's `size_download = @SIZE:package@`, `sha256 = "@SHA256:package@"` as placeholders |
| `BUILD-INFO.txt` | `kind=components`, `commit`, `branch`, `uncommitted_changes`, `built_at`, `builder`, `checked` |
| `SHA256SUMS` | over exactly the other files |

At most 2 GiB (the portal's limit); `pack-upload.sh` refuses a larger ZIP.

**Built** by `tools/foreign/write-component.sh`, which `make-linux-runtime.sh` and `make-android-runtime.sh` call
after every area build, with or without `ULTAR_PKG_KEY` (with it they also sign locally, as before):
`OUT/component/` holds `manifest.toml`, `payload/`, the archive and `catalog.toml` (the table from
`tools/release/catalog/foreign.<linux|windows|android>-runtime.toml`, filled in). Which entry it is follows from
the area's `etc/ultar-runtime`: `android=` → „Android apps“, `components=windows` → „Windows programs“, else
„Linux programs“. **Test areas never become components:** with `TEST_EXTRA` or `TEST_PACKAGE` the area gets
`etc/ultar-test-build`, no component is written (with `ULTAR_PKG_KEY` the build fails), `write-component.sh`
refuses such an area and `pack-upload.sh` refuses an archive that contains the file. „Android apps“ is only
written from the area with Wine (its catalogue text describes Wine; `provides = ["windows"]`).

**`pack-upload.sh components`** checks: only `manifest.toml`, `catalog.toml`, `payload/` (`runtime.txt`, optional
`SOURCES`, plain files) and one archive; manifest id/kind/fields; archive size and SHA-256 equal to the manifest;
the archive's `etc/ultar-runtime` equals `payload/runtime.txt`; the catalogue table parses with every field the
Store's parser (`system/core/ultar-catalog/src/component.rs`) requires and agrees with the manifest (version,
arch, file names, sizes, digests, `size_installed = unpacked`, `provides`); no test area.

**On the release server** `portal-publish.sh` runs `publish-component.sh` on its own unpacked copy:

1. `SHA256SUMS` lists exactly the other files and matches; `component-catalog.py check` repeats the checks above
   (text only; nothing from the ZIP is executed);
2. the `.uap` is signed by `ultar-signd` with the **store** key from `component.manifest.toml` +
   `component.payload.tar.gz`. That is the key devices trust for components: the Store and `ultar-foreign` check
   the small file with `ultar-pkg` against `/etc/ultar/trusted-keys`, which reads only the top-level files
   (`km-code-craft.ed25519` = store key), not `system/`;
3. a **new set** = the current set hard-linked (`cp -al`; an apps publish carries the files over the same way),
   plus the `.uap` and the archive (hard-linked from the work directory when on the same file system); the
   `[[component]]` table replaces one of the same `id` and `arch`, gets the `.uap`'s size and SHA-256, and the
   files of a replaced component leave the new set;
4. the catalogue is signed again, `/store/v1` switches atomically, the last 5 sets stay, the set `v1` points to
   is never deleted (`store-rollback.sh` works as before).

A component needs a published store (the apps first). `publish-store.sh` (kind apps) **carries the component
tables and their files of the current set over** into every new set, so publishing apps never drops a component
and publishing a component never drops the apps. The `news` of a components request is not used (the catalogue
keeps its current `[news]`).

### Steps per component

On the build server (as root, never on the release server):

```bash
# „Linux programs“
sudo tools/foreign/make-linux-runtime.sh out/foreign-linux
bash tools/release/pack-upload.sh components out/foreign-linux/component
# „Windows programs“ (the area with Wine)
sudo COMPONENTS=windows tools/foreign/make-linux-runtime.sh out/foreign-windows
bash tools/release/pack-upload.sh components out/foreign-windows/component
# „Android apps“ – on the Wine area (both together: Android apps and Windows programs)
sudo tools/foreign/make-android-runtime.sh out/foreign-windows/linux out/foreign-android
bash tools/release/pack-upload.sh components out/foreign-android/component
```

No `TEST_EXTRA`/`TEST_PACKAGE` for these builds. Then in the portal → Ultar OS → New build: upload each
`out/upload/ultar-component-….zip`, choosing the kind **Runtime component**; an administrator approves with the
2FA code; the agent signs and publishes. Publish the apps (kind Store apps) at least once before the first
component.

### Trust boundaries

* The portal never sees a key and is not in the group of the signing socket. It only writes
  `/var/lib/codecraft/ultar/builds/<id>/upload.zip` and, after an approval, `/var/lib/codecraft/ultar/queue/<id>.json`
  (id, kind, SHA-256 of the approved ZIP).
* The agent treats both as untrusted: the ZIP must have the approved SHA-256, it is unpacked again in root's own
  work directory with the same rules, `SHA256SUMS` is checked again, and nothing from the ZIP is executed.
  Results go to `/var/lib/ultar-portal/results/<id>/` (root-owned; the portal reads `result.json` and
  `signatures/`).
* An approval needs the administrator's current 2FA code; five wrong codes lock approvals for ten minutes.
* Every step is in the portal's audit log (`ultar_upload`, `ultar_approve`, `ultar_reject`, `ultar_withdraw`,
  `set_grants`) and every signature in the signing service's audit log.
* **Remaining risk:** whoever takes over the portal server itself (not just an account) can forge a request, and
  whoever gets root on the release server can sign – as before (`server/ultar-signd/SIGNING.md` §2). The approval
  step protects against a stolen or careless uploader account, not against a compromised server. The answer to that
  is the offline main key of `docs/ROADMAP-SECURITY.md`.

### Signatures offered for download

| Kind | Files |
|---|---|
| Store apps | `ultar-catalog.toml`, `ultar-catalog.toml.sig`, `<package>.uap.sig` for every package, `packages.sha256`, `store-key.ed25519`, `system-key.ed25519` |
| Runtime component | `ultar-catalog.toml`, `ultar-catalog.toml.sig`, `<stem>.uap.sig`, `component.sha256` (`.uap` and archive), `store-key.ed25519`, `system-key.ed25519` |
| System update | `manifest.txt`, `manifest.sig`, `<bundle>.uup.sha256`, `update-key.ed25519` |

### What is new (`[news]`)

The description of a build is written once, in any of the three languages; the portal translates it
(DeepL, Claude as replacement) and stores Arabic, English and German. On approval the request carries
them as `news`. For store packages the agent appends them to the catalogue as

```toml
[news]
ar = "…"
en = "…"
de = "…"
```

before `publish-store.sh` signs it – only when Arabic and English are there and the build brought no
`[news]` itself; control characters are dropped, each text is cut at 2000 characters. The Store shows it
on the Updates page ("What is new"); Stores before 0.8.1 ignore the table. Without a translation service
the request carries no `news` and the catalogue stays as built. The request may be up to 64 KiB. The uploader's
`news` changes `ultar-catalog.in.toml` after its checksum was checked; the agent updates that one line of
`SHA256SUMS`.

### Release server: installation

```bash
# from the unpacked tools/release/vps directory, as root
bash install-portal-publish.sh [path/to/uupdate-sign [path/to/uverity-sign path/to/uverity-mk]]
bash test-portal-publish.sh          # self-test: the real publish scripts in a scratch tree with a stand-in
                                     # for ultar-signd (test-signd.py), changes nothing on the server
```

It installs the scripts (`portal-publish.sh`, `publish-store.sh`, `publish-component.sh`, `component-catalog.py`,
`publish-update.sh`, `sign-verity.sh` and the publication lock `release-guard.sh` that `sign-verity.sh` calls – it was
missing from the list until 2026-12-08, an agent installed before that refuses every system update with
"release-guard refused" and must be installed again) to `/usr/local/lib/ultar-sign/portal/` (the signing programs to
`/usr/local/lib/ultar-sign/`; a system update is refused while `uupdate-sign`, `uverity-sign` or `uverity-mk` is
missing – the verity area of `system.ext4` is signed before the manifest, `docs/integration/verity-start.md`), the units `ultar-portal-publish.path` (watches the
queue) and `.service`, creates both directory trees and adds `ULTAR_PUBLISH_DIR` / `ULTAR_RESULT_DIR` to
`/etc/codecraft/server.env`. The portal's nginx needs a larger body limit for `POST /api/v1/ultar/builds`
(`deploy/nginx-codecraft.conf` in `codecraft-platform`).
`publish-component.sh` and `component-catalog.py` need `python3` ≥ 3.11; `bash test-portal-publish.sh` needs
`python3-cryptography` for its stand-in signer and changes nothing.

## Behaviour and limits

* After a published build (`result.json` with `ok=true`) `tools/release/vps/portal-publish.sh` removes its
  `<builds>/<id>/upload.zip` (`drop_upload`: only a regular file, never through a link; the build directory
  itself belongs to the portal and stays). A failed build keeps its ZIP for a look and a new try; the agent
  removes its work directory and the request in either case. ZIPs of builds published before this change
  (agent on the server at b9056da5) are still on the server until removed by hand; the agent on the server is
  only replaced through `install-portal-publish.sh`.
* The portal does not run `check-staging.sh` itself (it has no Ultar code); `pack-upload.sh` does and states it in
  `BUILD-INFO.txt` – a ZIP made by hand shows “no BUILD-INFO.txt” to the approver.
* No removal of a published app through the portal: an app the ZIP does not name stays. Removing one: on the
  server `ULTAR_STORE_REPLACE=1 bash publish-store.sh <full staging>` (the staging alone, components kept) – or,
  since 2026-12-21, with an apps delivery whose build names it (OFFEN-PLAN 2.16): `ULTAR_STORE_REMOVE="<id> …"` makes
  `build-apps.sh` write `remove.list` into the staging (inside its `SHA256SUMS`, so the approval covers it; an id the
  same delivery builds is refused), `pack-upload.sh` packs it, and `publish-store.sh` carries those apps no longer
  (`component-catalog.py carry-apps <old> <new> <id> …`: each must be an app of the current set; a `remove.list` that
  `SHA256SUMS` does not cover is refused).
* A runtime component goes the same way (2026-12-24): its id (`foreign.windows-programs`) in the same list, for every
  architecture at once (`component-catalog.py carry <old> <new> <id> …`). `foreign.linux-programs` is refused while a
  part that lies in it stays. Devices keep what they installed. There is no button in the portal for either.
* No withdrawal of a published build: publish a newer one (`store-rollback.sh` remains for emergencies on the server).

## Verification

* `tools/release/component-e2e.sh` runs the whole components path with a fake area and the stand-in signer and
  reads the result with the real `ultar-catalog` parser and `upkg verify`.
* `tools/release/vps/test-portal-publish.sh`: the real publish scripts in a scratch tree with a stand-in for
  `ultar-signd`; also checks that the ZIP of a published build is gone, failed builds keep theirs and nothing
  is removed through a linked build directory (Linux 05.12.2026: `ALLES OK`, three runs). Case 14 (2026-12-21, Linux
  `ALLES OK`): an app removed by `remove.list` leaves the live set with its package, the other app and both
  components stay; a list naming an unknown app and a list outside `SHA256SUMS` are refused and change nothing; the
  same for a component (2026-12-24, Linux `ALLES OK`; with the scripts of before: red).
* On the release server (checked there, 2026-12-05):
* `uupdate-sign` is installed since 2026-12-03 (`/usr/local/lib/ultar-sign/uupdate-sign`); the five scripts under
  `/usr/local/lib/ultar-sign/portal` are byte-identical to `tools/release/vps/` at `main` b9056da5; `ultar-signd`
  and `ultar-portal-publish.path` are active; the administrator's 2FA is set up.
* Published through the portal with the real signing service (`result.json` `ok=true`): Store apps on 2026-12-02
  (store-0.8.0) and 2026-12-03 (store-0.8.2 and one more), system update 0.9.0 (rollback index 9000) on 2026-12-03,
  components `foreign.linux-programs`, `foreign.windows-programs`, `foreign.android-apps` on 2026-12-03.
* The public store read like a device reads it (`tools/release/live-check.sh`, 2026-12-25, from Linux, reading only): catalogue
  signature good, all 18 packages loaded and equal to their digests – `office-suite` 0.8.10, `km-code-craft.appbuilder` 0.9.0, `browser`,
  `doc`, `sheet`, `files`, `editor`, `phone` 0.8.0, `store` 0.8.2, `settings` 0.7.1, `terminal` 0.9.0, `camera` 0.2.0, `tasks`, `pdf`,
  `remote`, `images`, `media`, `disks` 0.1.0 (OFFEN-PLAN 2.1a).

## Open

* see OFFEN-PLAN 2.1b – the agent that removes the ZIPs is not installed on the server yet.
* see OFFEN-PLAN 2.5c – the WPE bundle of the PC (the Servo bundle of 2.5a was removed on 2026-12-21).
* see OFFEN-PLAN 2.16.
* see OFFEN-PLAN 2.18.

## History

* 2026-12-02: publishing through the portal in use (store-0.8.0).
* 2026-12-03: `uupdate-sign` installed on the release server; system update 0.9.0 and three components published.
