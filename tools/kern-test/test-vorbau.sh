#!/usr/bin/env bash
# Test of vorbau.sh with stand-in pieces in a repository of its own (job `gate`): a build that breaks in the middle is red
# and never kept, the store gives back only whole pieces of the same tree, two jobs of one computer build once.
set -euo pipefail
Q=$(cd "$(dirname "$0")/../.." && pwd)
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
mkdir -p "$W/r/tools/kern-test" "$W/r/tools/ci"; cp "$Q/tools/kern-test/vorbau.sh" "$W/r/tools/kern-test/"; cp "$Q/tools/ci/umgebung.sh" "$W/r/tools/ci/"
cat > "$W/stuecke" <<STUECKE
STUECKE="gut bricht netz langsam"
bau_gut() { echo x >> $W/gebaut; mkdir "\$1/d"; echo inhalt > "\$1/d/datei"; }
bau_bricht() { echo a > "\$1/eins"; false; echo b > "\$1/zwei"; }
bau_netz() { echo "UMGEBUNG: Spiegel antwortet nicht"; return 75; }
bau_langsam() { echo x >> $W/gebaut; sleep 1; echo l > "\$1/l"; }
STUECKE
cd "$W/r"; git init -q .; printf 'out/\n' > .gitignore
commit() { git add -A; git -c user.name=t -c user.email=t@example.invalid commit -q -m "$1"; }
commit a
export VORBAU_STUECKE=$W/stuecke ULTAR_VORBAU_LAGER=$W/lager
v() { : > "$W/gebaut"; rc=0; aus=$(bash tools/kern-test/vorbau.sh "$@" 2>&1) || rc=$?; bauten=$(wc -l < "$W/gebaut"); }
soll() { # <what> <code> <builds> <text>
  [ "$rc" = "$2" ] && [ "$bauten" = "$3" ] && grep -qF -- "$4" <<<"$aus" && echo "ok    $1" || { echo "FAIL  $1: code $rc, $bauten builds: $aus"; exit 1; }
}
v gut; soll "built" 0 1 "ok    VORBAU gut: gebaut"
v gut; soll "the second time from the store" 0 0 "ok    VORBAU gut: aus dem Lager"
[ "$(cat out/vorbau/gut/d/datei)" = inhalt ] || { echo "FAIL  the piece from the store is not the one built"; exit 1; }
echo kaputt > "$(find "$W/lager" -name datei)"; v gut; soll "a damaged piece is built again" 0 1 "beschädigt"
v gut; soll "and then it is there again" 0 0 "aus dem Lager"
v bricht; soll "a build that breaks in the middle" 1 0 "FAIL  VORBAU bricht: rc 1"
[ ! -e out/vorbau/bricht/zwei ] && ! find "$W/lager" -name eins | grep -q . || { echo "FAIL  a broken build went on or was kept"; exit 1; }
v netz; soll "a download that failed" 75 0 "FAIL  VORBAU netz: UMGEBUNG"
v gut bricht; soll "one of two breaks" 1 0 "FAIL  VORBAU bricht"
(VORBAU=out/zwei bash tools/kern-test/vorbau.sh langsam > "$W/zwei") & : > "$W/gebaut"; aus=$(bash tools/kern-test/vorbau.sh langsam); wait
[ "$(wc -l < "$W/gebaut")" = 1 ] && cmp -s out/vorbau/langsam/l out/zwei/langsam/l || { echo "FAIL  two jobs at once: $(wc -l < "$W/gebaut") builds"; exit 1; }
echo "ok    two jobs at once build once"
echo neu >> .gitignore; v gut; soll "a changed checkout takes nothing from the store" 0 1 "gebaut"
commit b; v gut; soll "another tree" 0 1 "gebaut"
ULTAR_BAUPFAD=/anders v gut; soll "another build path" 0 1 "gebaut"
echo "VORBAU-TEST: ALLES OK"
