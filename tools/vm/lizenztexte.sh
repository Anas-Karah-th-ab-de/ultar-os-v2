#!/usr/bin/env bash
# The licence texts an image carries (tools/vm/make-vmware.sh): of the parts of others (crates, fonts, models …; their licences
# want them in every copy), of the build computer's C library, which the programs link statically (LGPL), and of Ultar OS.
#   lizenztexte.sh <folder>                                 e.g. <image root>/usr/share/ultar/lizenzen
#   lizenztexte.sh <folder> <name> <package> <licence>      one more program of the build computer (busybox)
# A text that is missing stops the build. LICENCE_TEXTS=0: it is only said, for an image nobody gets. Until 25.12.2026 that was
# the rule and LICENCE_TEXTS=1 the exception: a lock file that did not fit made images without any text and one warning line.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 2
ziel=${1:?folder}; mkdir -p "$ziel"
fehlt() {
  [ "${LICENCE_TEXTS:-1}" = 0 ] || { echo "MAKE-VMWARE: FEHLER: $1 (LICENCE_TEXTS=0 builds an image that must not be given away)"; exit 1; }
  echo "MAKE-VMWARE: WARNUNG: $1"
}
vom_rechner() { # <name> <package> <common licence>: the package's copyright file and the licence it names
  local doc=${DOC:-/usr/share/doc}/$2/copyright lizenz=${COMMON:-/usr/share/common-licenses}/$3
  mkdir -p "$ziel/$1"
  { cp -L "$doc" "$ziel/$1/copyright" && cp -L "$lizenz" "$ziel/$1/$3"; } 2>/dev/null || fehlt "Lizenztext von $1 fehlt im Abbild ($doc, $lizenz)"
}
if [ $# -ge 4 ]; then vom_rechner "$2" "$3" "$4"; exit; fi
log=$(mktemp); trap 'rm -f "$log"' EXIT
${LIEFERKETTE:-python3 tools/ci/lieferkette.py} --lizenztexte "$ziel" >"$log" 2>&1 \
  || { tail -20 "$log"; fehlt "Lizenztexte der fremden Bestandteile fehlen im Abbild (tools/ci/lieferkette.py --lizenztexte)"; }
cp LICENSE "$ziel/ULTAR-OS.txt" || { echo "MAKE-VMWARE: FEHLER: LICENSE"; exit 1; }
vom_rechner glibc libc6 LGPL-2.1
echo "lizenztexte: $(find "$ziel" -type f | wc -l) files"
