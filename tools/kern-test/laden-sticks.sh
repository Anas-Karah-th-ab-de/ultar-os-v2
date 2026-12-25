#!/usr/bin/env bash
# The USB sticks of the Store's part of apps-funktion.sh: signed catalogues (ultar-catalog.toml + .sig) with one
# app of a test publisher, signed with keys made here and thrown away.
#   laden-sticks.sh <tools> <program> <out>    tools: directory with upkg-keygen, upkg-sign, examples/catalog-sign;
#                                              program: a static window program, the app's payload
# <out>/{fat,ext}.img (empty), <out>/probe.ed25519 (the publisher's public key) and <out>/{gut,neu,fremd,falsch}.img:
#   gut     probe.tool 1.0.0            neu     probe.tool 1.1.0, the same rights
#   fremd   signed by another key       falsch  1.2.0, one byte of the package changed after signing
set -euo pipefail
tools=$1 program=$2 out=$3
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
mkdir -p "$out" "$T/payload"
"$tools/upkg-keygen" >"$T/probe.key" 2>"$T/probe.pub"; tail -1 "$T/probe.pub" >"$out/probe.ed25519"
"$tools/upkg-keygen" >"$T/other.key" 2>/dev/null
install -m 0755 "$program" "$T/payload/tool"
make() { # <stick> <version> <key>
  local dir="$T/$1"; mkdir -p "$dir"
  cat >"$T/app.toml" <<APP
id = "probe.tool"
version = "$2"
publisher = "probe"
kind = "native"
name = "app.probe.name"
exec = "/app/tool"
args = ["--compositor", "/run/ultar/ui/compositor.sock", "--lang", "en"]

[permissions]

[limits]
memory_mb = 128
APP
  "$tools/upkg-sign" "$T/app.toml" "$T/payload" "$dir/probe.tool-$2.uap" "$3" >/dev/null
  cat >"$dir/ultar-catalog.toml" <<CATALOGUE
format_version = 1
generated = "2026-12-23"

[[app]]
id = "probe.tool"
category = "system"
icon = "book"
publisher = "Probe"
source = "ultar"
version = "$2"
size_download = $(stat -c %s "$dir/probe.tool-$2.uap")
package = "probe.tool-$2.uap"
sha256 = "$(sha256sum "$dir/probe.tool-$2.uap" | cut -d' ' -f1)"
file_types = []
requires = []
[app.name]
ar = "Sample Book"
en = "Sample Book"
[app.summary]
ar = "Shows one page of text"
en = "Shows one page of text"
[app.description]
ar = "Shows one page of text"
en = "Shows one page of text"
CATALOGUE
  "$tools/examples/catalog-sign" "$dir/ultar-catalog.toml" "$3"
}
image() {
  truncate -s 128M "$out/$1.img"; mkfs.vfat -F 32 -n "${1^^}" "$out/$1.img" >/dev/null
  mcopy -i "$out/$1.img" "$T/$1"/* ::/
}
make gut 1.0.0 "$T/probe.key"; image gut
make neu 1.1.0 "$T/probe.key"; image neu
make fremd 1.3.0 "$T/other.key"; image fremd
make falsch 1.2.0 "$T/probe.key"
python3 - "$T/falsch/probe.tool-1.2.0.uap" <<'PY'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(-4096, 2)
    byte = f.read(1)
    f.seek(-4096, 2)
    f.write(bytes([byte[0] ^ 1]))
PY
image falsch
# three empty sticks that the part "dienste" writes, ejects, formats and reads from outside
truncate -s 128M "$out/fat.img" "$out/ext.img" "$out/leer.img"
mkfs.vfat -F 32 -n FATSTICK "$out/fat.img" >/dev/null
mkfs.vfat -F 32 -n LEERSTICK "$out/leer.img" >/dev/null
mkfs.ext4 -q -F -L EXTSTICK "$out/ext.img"
