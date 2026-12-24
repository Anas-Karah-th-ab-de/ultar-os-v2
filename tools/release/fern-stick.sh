#!/usr/bin/env bash
# Prepares an installation medium (stick or image) for the remote installation, or takes the spec off again
# (docs/archiv/integration/installer-boot.md, "Remote installation"):
#   fern-stick.sh put    MEDIUM SPEC   copies SPEC as \ultar-fern.conf onto the medium's ULTAR-INSTALL partition
#                                      and an empty ultar-fern.log beside it, which the installer fills in
#   fern-stick.sh log    MEDIUM        prints that log: how the remote installation went, or why it did not
#   fern-stick.sh remove MEDIUM        deletes both (the spec holds a password in clear text: remove it afterwards)
#   fern-stick.sh show   MEDIUM        prints the spec without the password line
# Started from such a medium, ultar-installer-ui (installer.toml --auto ultar-fern.conf) installs from the spec without
# a screen and restarts. The spec must name `require` (a partition the target holds now, e.g. ultar-data) – the
# installer refuses it otherwise; `disk = *` with `erase = *` picks the one disk that holds it.
# Example spec (keys: platform/ultar-installer-ui/src/headless.rs):
#   disk = *
#   erase = *
#   require = ultar-data
#   user = anas
#   password = …
#   lang = ar
#   ssh_key = ssh-ed25519 AAAA… pc
#   ssh = on                 (developer access on at the first start: SSH port 2222)
# Needs mtools and python3. Writes only to the medium's ULTAR-INSTALL (the signed partitions stay as they are).
set -euo pipefail
cd "$(dirname "$0")/../.."
what=${1:-}; medium=${2:-}
[ -n "$what" ] && [ -n "$medium" ] || { sed -n 2,21p "$0" | sed 's/^# \{0,1\}//'; exit 2; }
off=$(python3 - "$medium" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    f.seek(512); h = f.read(92)
    if h[:8] != b"EFI PART":
        sys.exit("no GPT")
    lba, n, size = struct.unpack_from("<QII", h, 72)
    f.seek(lba * 512)
    for _ in range(n):
        e = f.read(size)
        if e[56:128].decode("utf-16le").rstrip("\0") == "ULTAR-INSTALL":
            print(struct.unpack_from("<Q", e, 32)[0] * 512); sys.exit(0)
sys.exit("no partition ULTAR-INSTALL: not an installation medium")
PY
)
case "$what" in
  put)
    spec=${3:?spec file}
    grep -q '^ *require *= *[^ ]' "$spec" || { echo "fern-stick: the spec has no require = <partition> – refused"; exit 1; }
    mcopy -o -i "$medium@@$off" "$spec" ::/ultar-fern.conf
    # the kernel writes a file of ULTAR-INSTALL only at its own length: the log needs its room beforehand
    printf '%4096s' '' | mcopy -o -i "$medium@@$off" - ::/ultar-fern.log
    sync
    echo "FERN-STICK: spec on $medium (ULTAR-INSTALL)" ;;
  remove)
    mdel -i "$medium@@$off" ::/ultar-fern.conf 2>/dev/null || true
    mdel -i "$medium@@$off" ::/ultar-fern.log 2>/dev/null || true
    sync
    echo "FERN-STICK: no spec on $medium" ;;
  show)
    mtype -i "$medium@@$off" ::/ultar-fern.conf | grep -v '^ *password' ;;
  log)
    mtype -i "$medium@@$off" ::/ultar-fern.log | sed 's/ *$//' | grep . || echo "FERN-STICK: log empty (the installer has not run)" ;;
  *) echo "fern-stick: put|log|remove|show"; exit 2 ;;
esac
