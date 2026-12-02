# Publishing through the portal (store packages and system updates)

Since 2026-12-02 a finished build reaches the Ultar Store and the update channels through the company portal
(`https://code-craft.tech/portal` → section **Ultar OS**; code: repository `codecraft-platform`,
`crates/server/src/routes/ultar.rs`, page `apps/web/src/pages/portal/UltarOs.tsx`).

## Who does what

| Step | Who | Where |
|---|---|---|
| Build | developer, on a build server (never on the release server) | `tools/release/build-apps.sh` · `tools/release/build-release.sh` |
| Check + pack | developer | `tools/release/pack-upload.sh apps\|update` → `out/upload/*.zip` |
| Upload with title and description | anyone the administrator gave the right **“Ultar OS: upload builds”** (portal → Users → Rights) | portal → Ultar OS → New build |
| Automatic check | portal (unprivileged, runs nothing) | completeness, SHA-256 of every file, app ids, roles, program paths |
| Approve or reject | administrator, with their 2FA code | portal → Ultar OS → Builds |
| Sign + publish | release server, service `ultar-portal-publish` (root) | `tools/release/vps/portal-publish.sh` → `publish-store.sh` / `publish-update.sh` |
| Signatures | anyone with the upload right | download at the published build |

## What is in a ZIP

* **Store apps** (`pack-upload.sh apps`): `apps.tsv`, `ultar-catalog.in.toml`, per app `<id>-<version>.manifest.toml`
  and `<id>-<version>.payload.tar.gz`, `BUILD-INFO.txt`, `SHA256SUMS`. A set replaces the whole store catalogue.
* **System update** (`pack-upload.sh update`): `manifest.txt`, `kernel.efi`, `system.ext4.xz`, `BUILD-INFO.txt`,
  `SHA256SUMS`. No program: the release server signs with its own installed `uupdate-sign`.

Files lie flat in the ZIP (one enclosing folder is tolerated), at most 400 entries, 2 GiB packed, 6 GiB unpacked.

## Trust boundaries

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

## Signatures offered for download

| Kind | Files |
|---|---|
| Store apps | `ultar-catalog.toml`, `ultar-catalog.toml.sig`, `<package>.uap.sig` for every package, `packages.sha256`, `store-key.ed25519`, `system-key.ed25519` |
| System update | `manifest.txt`, `manifest.sig`, `<bundle>.uup.sha256`, `update-key.ed25519` |

## Release server: installation

```bash
# from the unpacked tools/release/vps directory, as root
bash install-portal-publish.sh [path/to/uupdate-sign]
bash test-portal-publish.sh          # self-test with stand-ins, changes nothing on the server
```

It installs the scripts to `/usr/local/lib/ultar-sign/portal/`, the units `ultar-portal-publish.path` (watches the
queue) and `.service`, creates both directory trees and adds `ULTAR_PUBLISH_DIR` / `ULTAR_RESULT_DIR` to
`/etc/codecraft/server.env`. The portal's nginx needs a larger body limit for `POST /api/v1/ultar/builds`
(`deploy/nginx-codecraft.conf` in `codecraft-platform`).

## Not done

* The portal does not run `check-staging.sh` itself (it has no Ultar code); `pack-upload.sh` does and states it in
  `BUILD-INFO.txt` – a ZIP made by hand shows “no BUILD-INFO.txt” to the approver.
* No partial publishing of a single app; a set is always the whole catalogue.
* No withdrawal of a published build: publish a newer one (`store-rollback.sh` remains for emergencies on the server).

## What is new (`[news]`)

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
the request carries no `news` and the catalogue stays as built. The request may now be up to 64 KiB.
