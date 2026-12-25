#!/usr/bin/env bash
# A small package archive for the checks sources-* of foreigntest (foreign-e2e.sh):
#   foreign-quelle.sh <out>
# <out>/eins   probe-eins 1.0 (needs probe-teil; its script writes whether it had a network), probe-mehr 1.0
# <out>/zwei   the same with probe-eins 2.0
# <out>/probe-datei.deb   needs probe-mehr: a file whose dependency only the archive has
set -euo pipefail
out=$1; mkdir -p "$out/eins" "$out/zwei"
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
deb() { # <file> <package> <version> <depends>
  local d="$T/$2"; rm -rf "$d"; mkdir -p "$d/DEBIAN" "$d/usr/share/$2"; echo "$3" >"$d/usr/share/$2/version"
  { printf 'Package: %s\nVersion: %s\nArchitecture: all\nMaintainer: Probe <probe@example.org>\n' "$2" "$3"
    [ -z "$4" ] || echo "Depends: $4"; echo "Description: a package of the test"; } >"$d/DEBIAN/control"
  if [ "$2" = probe-eins ]; then
    cat >"$d/DEBIAN/postinst" <<'POST'
#!/bin/bash
if (exec 3<>/dev/tcp/11.7.7.2/80 || exec 3<>/dev/udp/11.7.7.99/53) 2>/dev/null; then echo netz; else echo "kein netz"; fi \
  >/var/lib/probe-eins.netz
POST
    chmod 0755 "$d/DEBIAN/postinst"
  fi
  dpkg-deb --root-owner-group --build "$d" "$1" >/dev/null
}
index() { # Packages and Release of a flat archive
  ( cd "$1"
    for f in *.deb; do
      dpkg-deb --field "$f"
      printf 'Filename: ./%s\nSize: %s\nSHA256: %s\n\n' "$f" "$(stat -c %s "$f")" "$(sha256sum "$f" | cut -d' ' -f1)"
    done >Packages
    printf 'Suite: probe\nCodename: probe\nDate: %s\nSHA256:\n %s %s Packages\n' "$(date -Ru)" \
      "$(sha256sum Packages | cut -d' ' -f1)" "$(stat -c %s Packages)" >Release )
}
for a in eins zwei; do
  deb "$out/$a/probe-teil.deb" probe-teil 1.0 ""
  deb "$out/$a/probe-mehr.deb" probe-mehr 1.0 ""
done
deb "$out/eins/probe-eins.deb" probe-eins 1.0 probe-teil
deb "$out/zwei/probe-eins.deb" probe-eins 2.0 probe-teil
deb "$out/probe-datei.deb" probe-datei 1.0 probe-mehr
index "$out/eins"; index "$out/zwei"
