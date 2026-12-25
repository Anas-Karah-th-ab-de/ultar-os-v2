# Signing of Ultar OS releases and store packages (`ultar-signd`)

Owner's decision: the signing keys live on the release server (`ultar.code-craft.tech`).
This document describes how they are protected there, how they are used, how a key is
replaced, and how devices learn about it.

## 1. Keys

| Key | File (server) | Signs | Device trusts it in |
|---|---|---|---|
| `os` | `/var/lib/ultar-sign/keys/os.key` | release files (`.img`, `.zip`) – SSHSIG, namespace `ultar-release` | people downloading: `/downloads/ultar-allowed-signers` (`ssh-keygen -Y verify`) |
| `system` | `/var/lib/ultar-sign/keys/system.key` | system apps (`.uap`, profile `app.system`) and the signed list of revoked keys (§5) | `/etc/ultar/trusted-keys/system/km-code-craft.ed25519` |
| `store` | `/var/lib/ultar-sign/keys/store.key` | store apps (`.uap`, profile `app.standard`, ids `km-code-craft.*`) and the store catalogue | `/etc/ultar/trusted-keys/km-code-craft.ed25519` |

A stolen store key cannot sign a system app or an update; a stolen system-app key cannot sign
an update. Every signature is domain-separated (`ultar-pkg-v1`, `ultar-catalog-v1`, `ultar-revoked-v1`,
`SSHSIG` with namespace `ultar-release`), so a signature of one kind never passes as another.

## 2. Protection on the server

* Own system user `ultar-sign` (no login shell, no home). The service refuses to start as root.
* Key files `0400`, owner `ultar-sign`, in `/var/lib/ultar-sign/keys` (`0700`). A key file or
  directory with any group/other bit, a symlink or a foreign owner stops the start.
* systemd sandbox (`ultar-signd.service`): no network at all (`PrivateNetwork`,
  `RestrictAddressFamilies=AF_UNIX`), read-only system, no capabilities, `NoNewPrivileges`,
  system-call filter, 64 MiB memory, no core dumps. The web container (`ultar_server`), nginx and
  coturn have no access to `/var/lib/ultar-sign`.
* Only interface: the Unix socket `/run/ultar-sign/sign.sock` (`0660`, group `ultar-publish`,
  directory `0750`). Only root and members of `ultar-publish` can connect; nothing else on the
  server is in that group.
* It signs **digests only**, in fixed layouts it builds itself – never caller-chosen bytes.
* Rate limit per key: `os` 10 at once / 20 per hour, `system` 60 / 120, `store` 200 / 600.
* Audit log `/var/lib/ultar-sign/audit.log` (`0600`, rotated at 16 MiB, one old file kept): time,
  caller uid, operation, key id, digest, result – written and synced **before** the signature is
  returned; if it cannot be written, nothing is signed.

Remaining risk (honest): root on this server can read the keys and use the socket. Whoever gets
root here can sign. The mitigations above limit what *other* compromised services can do and
make every use visible; they do not replace an offline key.

## 3. Using it (publish scripts)

```text
ultar-signd sign-uap     /run/ultar-sign/sign.sock <system|store> <manifest> <payload.tar.gz> <out.uap>
ultar-signd sign-catalog /run/ultar-sign/sign.sock <ultar-catalog.toml>        # writes .sig
ultar-signd sign-revoked /run/ultar-sign/sign.sock <ultar-revoked.list>        # writes .sig (system key)
ultar-signd sign-release /run/ultar-sign/sign.sock <file>                      # writes <file>.sig (SSHSIG)
ultar-signd pubkey       /run/ultar-sign/sign.sock <os|system|store>           # hex public key
ultar-signd ssh-signers  /run/ultar-sign/sign.sock                             # allowed_signers line
```
`tools/release/vps/publish-store.sh` and (with the OS image) `publish-release.sh` call these.

Since 2026-12-02 the usual way to start them is an approval in the portal: `tools/release/vps/portal-publish.sh`
(root, started by `ultar-portal-publish.path`) runs the publish scripts for the build an administrator approved
with their second factor. The portal's own user is **not** in `ultar-publish` and never reaches the socket
(docs/archiv/integration/portal-publish.md).

## 4. Rotating a key

1. `systemctl stop ultar-signd`; move the old key to `/var/lib/ultar-sign/retired/<role>-<date>.key`
   (`0400`, keep it offline afterwards, then delete it from the server).
2. `runuser -u ultar-sign -- /usr/local/lib/ultar-sign/ultar-signd keygen /var/lib/ultar-sign/keys <role>`,
   `systemctl start ultar-signd`, note the new public key (`pubkey`).
3. Devices:
   * **store / system:** put the new public key into `rootfs/etc/ultar/trusted-keys/…` (same file
     name, so app ids stay bound to the publisher), add `revoke <old hex key>` to
     `rootfs/etc/ultar/trusted-keys/revoked.list`, and ship it with the next system update. Until a
     device has that update it only trusts the old key – so publish the update signed with the
     **update key** first, then re-sign the store with the new key. The launcher binds an installed
     app to its signer key: before the old **store** key is deleted, let it hand over to the new one
     (`upkg-handover km-code-craft <old key file> <new public key file>`) and ship the output in the same
     update as `rootfs/etc/ultar/trusted-keys/km-code-craft.handover` – without it the installed store
     apps cannot be updated any more (docs/archiv/integration/ultar-launcher.md, "A publisher's new key"). The
     **system** key needs none: its apps change with the image. Faster than an update: the signed list
     of §5.
   * **os:** publish the new `ultar-allowed-signers` (both keys for a transition period, with
     `valid-before`/`valid-after` options), and announce it on the website.
4. Re-sign and republish (`publish-store.sh`), check the audit log.

## 5. Revocation (key stolen)

Stop the service, rotate as above **immediately**, and revoke the old key. A revoked key counts for
nothing: the store refuses catalogues it signed (`apps/ultar-store/src/signature.rs`), `ultar-pkg`
(`upkg install`, `install_at`) and the launcher refuse to install packages it signed, and the launcher
refuses to start an installed app whose recorded signer it is (error `launcher.error.revoked`, bus code
"package refused"). Code: `system/core/ultar-pkg/src/revoke.rs`, `system/core/ultar-launcher/src/revoked.rs`.

Two lists, both read on every installation and start:

1. **Image list** `/etc/ultar/trusted-keys/revoked.list`: lines `revoke <hex public key>` (comments `#`).
   Comes with the next system update (verified image), trusted as it is. A file that cannot be read or
   holds another line refuses everything (fail closed). No file: nothing revoked by it.
2. **Signed list** – reaches devices without an update. On the server the operator keeps
   `/opt/ultar/store/ultar-revoked.list`:

   ```text
   ultar-revoked 1
   serial=<1, 2, 3 … – raise it with every change>
   revoke <hex public key>          (sorted, each once, at most 1024)
   ```

   `publish-store.sh` signs it with the **system** key (`sign-revoked`, message
   `"ultar-revoked-v1\n" + hex(sha256(body)) + "\n"`) and serves it with every store set as
   `ultar-revoked.list` + `.sig`. The Store app copies both into its publish directory
   (`/data/ultar/publish/store/`) whenever it loads the catalogue; the launcher takes the list over into
   `/data/ultar/launcher/revoked.list` (signature and body in one file, written atomically) **only if**
   it verifies against a system key that is not itself revoked, its serial is **larger** than the list
   in force (an older list – a replay – is ignored), and it still revokes every key the list in force
   revokes. Anything else is ignored; the list in force stays.

Without any signed list the device uses the built-in empty list with serial 0. A stored list that no
longer verifies (damaged) refuses every installation and start (`launcher.error.revocation_list`) until a
valid list replaces it – then any valid list is accepted (only whoever can write the launcher's state
can cause that). Remaining risk: whoever holds the system key can sign a list with a very large serial
and so block later signed lists; the image list still works, and that key can sign system apps anyway.
Apps of a revoked key that are already running keep running until they end. Update keys rotate through
the updater's own signed key-set document (`UUK1`, docs/archiv/SYSTEM-UPDATE.md §2.3); a key revoked there
cannot come back.

## 6. Backup: key vault in the portal

So that no key is lost with the server, every key is also kept **sealed** in the portal
(code-craft.tech/portal → Ultar OS → Keys; codecraft-platform `routes/ultar_vault.rs`).

* The portal holds a P-256 vault key. Its public half is `/var/lib/codecraft/ultar/vault.pub`; the private
  half exists only wrapped twice in the portal database: with the **vault passphrase** and with a **recovery
  code** (each Argon2id + AES-256-GCM). The recovery code is shown once at setup – printed, kept in a safe.
* `tools/release/vps/vault-export.sh` (root; timer `ultar-vault-export.timer`, path unit on `vault.pub`, and
  at the end of `install-signd.sh`) seals each key: ECDH P-256 → HKDF-SHA256 → AES-256-GCM, bound to role and
  public key. Sealing runs as user `codecraft` (`codecraft-server vault-seal`), gets the key only on stdin and
  cannot decrypt. Output: `/var/lib/ultar-portal/vault/<role>-<fingerprint>.json` (root:codecraft 0640).
* Sealed, when present: `os`, `system`, `store` (active), `retired/<role>-<date>.key` with a `.pub` beside it
  (retired), the update key (`update/update.secret`), the boot subkeys (`boot/<role>.secret` + `.cert`), the
  Secure Boot db key (`sb/db.key`, itself passphrase-encrypted: keep that passphrase in the safe with the
  recovery code), the portal's `ULTAR_ACCOUNT_PRIVKEY`, and every line of `/etc/ultar-vault/extra.list`
  (`role|label|key|public[|retired]`; key = file or `env:<file>:<VAR>`, public = file or `auto`) – e.g. bot keys.
* Decrypting needs the portal user's **2FA code and** the vault passphrase (or the recovery code); admin or
  grant `ultar_keys`. Every decryption is in the audit log and goes to all admins as an important notice. Five
  wrong attempts lock the user for 15 minutes. Rows are never deleted.
* Restore: decrypt in the portal (file), put it at `/var/lib/ultar-sign/keys/<role>.key` (`ultar-sign`,
  `0400`), then `install-signd.sh` – it does not generate a key whose file exists.
* Limit: portal and signing service share one server for now (own server for Ultar planned). A database copy
  alone does not open the vault; whoever controls the portal process while someone decrypts sees the passphrase.
  Install: `tools/release/vps/install-vault-export.sh`, then set up the vault in the portal.

## 7. Not done

* Signing system **update manifests** (`UUM1`, domain `ultar-update-v1`) is not part of this
  service yet; on the release server the update key stays with `uupdate-sign` until it is added.
* On the release server: no hardware security module; no second person needed to sign.

## 8. Keys in a key service (GitHub delivery, built 2026-12-12)

`ultar-signd` and every signing tool also accept a key named `ext:<name>`: the program in `ULTAR_SIGNER` signs
(`public`, `sign`, `sign-digest`; crate `system/core/ultar-signer`), and each signature is checked against the
public key before use. With the socket argument `ext:` `ultar-signd` answers its operations locally through that
program instead of a socket. The GitHub delivery uses this with the keys as secrets of the protected environment `ultar-release`
(`tools/release/secret-signer.sh`; AWS KMS as an option, `kms-signer.sh`): only a job of that environment on `main`
gets them, and the owner approves every run – the update key gets the same protection as the others. Details and the ceremony: `docs/archiv/integration/delivery.md`.
