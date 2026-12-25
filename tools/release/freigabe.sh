#!/usr/bin/env bash
# Production path without GitHub (SECURITY-AUDIT R-22, docs/archiv/integration/delivery.md "Production path"): a release is
# signed only on an offline signing computer, only for exactly the files two different people approved, and only
# after every gate passed on that commit.
#
#   freigabe.sh tore                          every gate of the commit, locally (verdict line FREIGABE-TORE: ALLES OK)
#   freigabe.sh liste <dir> <freigabe.txt>    the approval list: commit, then "sha256  path" of every file below <dir>
#   freigabe.sh zeichnen <freigabe.txt> <ssh-key> <name>
#                                             one person's approval: <freigabe.txt>.<name>.sig (ssh-keygen -Y sign,
#                                             namespace ultar-freigabe; the key may live on a hardware token, -sk)
#   freigabe.sh pruefen <freigabe.txt> <dir>  exit 0 only if <dir> holds exactly the listed files with the listed
#                                             digests and at least two approvals of different people in
#                                             FREIGABE_SIGNERS verify
#   freigabe.sh offline                       exit 0 only without a network: no interface but lo up, no route
#   freigabe.sh wurzel                        exit 0 only if no root of the start chain is an online key and the start
#                                             subkeys are certified by such a root (OFFEN-PLAN 7.26 a; the Release
#                                             workflow marks a release "not for production" otherwise)
#
# FREIGABE_SIGNERS (default tools/release/keys/freigabe-signers): who may approve, OpenSSH allowed-signers format
# ("<name> namespaces=\"ultar-freigabe\" <key>"); the owner keeps it, each line one person.
# FREIGABE_MIN (default 2): how many different people must approve; the signing service of the GitHub delivery
# (sign-dienst.py) sets it from its own configuration. FREIGABE_COMMIT: the commit written into a new list (default
# the checkout's HEAD; freigabe-geben.sh writes the commit the delivery was built from).
# tools/release/freigabe-signer.sh wraps the signer program of deliver.sh / publish-*.sh with `pruefen` and `offline`.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd -P)
SIGNERS="${FREIGABE_SIGNERS:-$ROOT/tools/release/keys/freigabe-signers}"
NS=ultar-freigabe
MIN=${FREIGABE_MIN:-2}
[[ "$MIN" =~ ^[1-9][0-9]*$ ]] || { echo "FREIGABE: FREIGABE_MIN muss eine Zahl ab 1 sein" >&2; exit 1; }

fail() { echo "FREIGABE: $*" >&2; exit 1; }

liste() {
  local dir=$1 out=$2
  [ -d "$dir" ] || fail "kein Ordner: $dir"
  {
    echo "ultar-freigabe 1"
    echo "commit ${FREIGABE_COMMIT:-$(git -C "$ROOT" rev-parse HEAD)}"
    (cd "$dir" && find . -type f ! -name '*.sig' -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum)
  } > "$out"
  echo "FREIGABE: $(($(wc -l < "$out") - 2)) Dateien in $out – jetzt zwei Personen: freigabe.sh zeichnen $out <schlüssel> <name>"
}

zeichnen() {
  local list=$1 key=$2 name=$3
  [[ "$name" =~ ^[A-Za-z0-9._-]+$ ]] || fail "Name nur aus Buchstaben, Ziffern, . _ -"
  ssh-keygen -q -Y sign -n "$NS" -f "$key" "$list" >/dev/null
  mv "$list.sig" "$list.$name.sig"
  echo "FREIGABE: $list.$name.sig"
}

pruefen() {
  local list=$1 dir=$2
  [ -s "$SIGNERS" ] || fail "keine Freigabe-Berechtigten ($SIGNERS)"
  [ "$(head -1 "$list")" = "ultar-freigabe 1" ] || fail "keine Freigabeliste: $list"
  # the files: exactly those listed, with their digests (nothing added, nothing changed)
  local want have
  want=$(tail -n +3 "$list")
  have=$(cd "$dir" && find . -type f ! -name '*.sig' -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum)
  [ "$want" = "$have" ] || fail "Dateien in $dir passen nicht zur Freigabe $list"
  # the approvals: one per person, each verified against the allowed signers under its own name
  local ok=0 seen=" " sig name
  for sig in "$list".*.sig; do
    [ -e "$sig" ] || continue
    name=${sig#"$list".}; name=${name%.sig}
    case "$seen" in *" $name "*) continue ;; esac
    if ssh-keygen -Y verify -f "$SIGNERS" -I "$name" -n "$NS" -s "$sig" < "$list" >/dev/null 2>&1; then
      ok=$((ok + 1)); seen="$seen$name "
    else
      echo "FREIGABE: Unterschrift $sig gilt nicht" >&2
    fi
  done
  [ "$ok" -ge "$MIN" ] || fail "$ok gültige Freigabe(n), verlangt $MIN verschiedene Person(en)"
  echo "FREIGABE: $ok Personen ($seen) – $(($(wc -l < "$list") - 2)) Dateien unverändert"
}

offline() {
  local up="" n flags
  # from the kernel's own list, not from a tool that may be missing (without `ip` this said "offline")
  [ -d /sys/class/net ] || fail "/sys/class/net fehlt: Netzzustand unbekannt"
  for n in /sys/class/net/*; do
    [ "${n##*/}" = lo ] && continue
    flags=$(cat "$n/flags" 2>/dev/null || echo 0x1)
    (( flags & 1 )) && up="$up ${n##*/}"
  done
  [ -z "$up" ] || fail "Netz ist an ($up ): Signieren nur ohne Netz"
  command -v ip >/dev/null || fail "ip fehlt: Routen nicht pruefbar"
  [ -z "$(ip route show 2>/dev/null)" ] || fail "es gibt Routen: Signieren nur ohne Netz"
  echo "FREIGABE: ohne Netz"
}

# No root of the start chain is a key a server or a job signs with (update, store, system, os, start subkeys), and the
# certificates of the start subkeys come from one of the roots: after the ceremony's first half alone the delivery would
# still carry certificates of the old root.
wurzel_getrennt() {
  python3 -I - <<'PY'
import base64, hashlib, pathlib, re, sys

HEX = re.compile(r"[0-9a-fA-F]{64}")


def keys(path):
    lines = [l.strip() for l in path.read_text(encoding="utf-8", errors="replace").splitlines()]
    return [l.lower() for l in lines if HEX.fullmatch(l)]


def key_id(key):
    return hashlib.sha256(bytes.fromhex(key)).digest()[:8]


root_file = pathlib.Path("system/core/ultar-secure/keys/boot-root.ed25519")
entries = [l.strip() for l in root_file.read_text(encoding="utf-8").splitlines() if l.strip() and l.strip()[0] != "#"]
roots = keys(root_file)
if not roots or len(roots) != len(entries):
    sys.exit("keine Wurzel oder unlesbare Zeile in boot-root.ed25519")
online = {}
for d in ("rootfs/etc/ultar/update-keys", "rootfs/etc/ultar/trusted-keys", "tools/release/keys"):
    for f in sorted(pathlib.Path(d).rglob("*")):
        # update-keys/wurzel names the offline root for the updater (checked below), not an online key
        if f.is_file() and f.parent != pathlib.Path("rootfs/etc/ultar/update-keys/wurzel"):
            online.update((k, f) for k in keys(f))
release = pathlib.Path("tools/release/keys")
signers = release / "ultar-allowed-signers"
for m in re.finditer(r"ssh-ed25519 ([A-Za-z0-9+/=]+)", signers.read_text(encoding="utf-8")):
    online[base64.b64decode(m[1])[-32:].hex()] = signers
certs = [release / "boot-kernel.cert", release / "boot-rescue.cert"]
# the subkey of the system partition's signature, once there is one (OFFEN-PLAN 7.34 b)
certs += [c for c in [release / "verity.cert"] if c.exists()]
for c in certs:
    data = c.read_bytes()
    if len(data) != 128 or data[:4] != b"UKC1":
        sys.exit(f"kein Zertifikat: {c}")
    online[data[24:56].hex()] = c
for r in roots:
    if r in online:
        sys.exit(f"Wurzel = Online-Schlüssel {online[r]}")
for c in certs:
    if c.read_bytes()[56:64] not in [key_id(r) for r in roots]:
        sys.exit(f"{c} stammt nicht von der Wurzel (key-ceremony.sh zertifikate)")
for f in sorted(pathlib.Path("rootfs/etc/ultar/update-keys/wurzel").glob("*.ed25519")):
    for k in keys(f) or [""]:
        if k not in roots:
            sys.exit(f"{f} nennt eine andere Wurzel als boot-root.ed25519")
print("Wurzel", " ".join(roots), "ist kein Online-Schlüssel, Unterschlüssel von ihr zertifiziert")
PY
}

# Every gate a release commit must pass (docs/archiv/security/SECURITY-CI-REQUIREMENTS.md), run here instead of in GitHub.
tore() {
  local fail=0
  cd "$ROOT"
  run() { local name=$1; shift; if "$@" >"/tmp/freigabe-$name.log" 2>&1; then echo "ok    $name"; else echo "FAIL  $name (/tmp/freigabe-$name.log)"; fail=1; fi; }
  [ -z "$(git status --porcelain)" ] || fail "Arbeitsbaum nicht sauber"
  # the start chain's root is an offline key: it must not be one a server or a job signs with (SECURITY-AUDIT V-02, R-15)
  run wurzel-offline wurzel_getrennt
  run doku python3 tools/doku-check.py
  run fmt cargo fmt --all --check
  run clippy cargo clippy --locked --workspace --all-targets -- -D warnings
  run kern-clippy bash tools/ci/kern-clippy.sh
  run tests cargo test --locked --workspace
  run lizenzen python3 tools/ci/lieferkette.py
  run advisories cargo deny --locked check advisories bans sources
  run kern bash tools/kern-test/ci.sh
  run startbild bash tools/kern-test/startbild-signatur.sh
  run secureboot bash tools/kern-test/secureboot.sh
  run reproduzierbar bash tools/ci/reproduzierbar.sh kern lader programme
  [ "$fail" = 0 ] || { echo "FREIGABE-TORE: FEHLER"; exit 1; }
  echo "FREIGABE-TORE: ALLES OK ($(git rev-parse HEAD))"
}

case "${1:-}" in
  tore) tore ;;
  liste) [ $# = 3 ] || fail "liste <dir> <freigabe.txt>"; liste "$2" "$3" ;;
  zeichnen) [ $# = 4 ] || fail "zeichnen <freigabe.txt> <ssh-key> <name>"; zeichnen "$2" "$3" "$4" ;;
  pruefen) [ $# = 3 ] || fail "pruefen <freigabe.txt> <dir>"; pruefen "$2" "$3" ;;
  offline) offline ;;
  wurzel) cd "$ROOT" && wurzel_getrennt ;;
  *) sed -n '2,21p' "$0"; exit 2 ;;
esac
