#!/usr/bin/env bash
# Test of umgebung.sh (job `gate`): what failed because of the network says so, waits and tries again; what failed for
# itself comes back at once. A web server on 127.0.0.1 stands in for the mirror, small programs for apt, sudo and rustup.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
W=$(mktemp -d); SERVER=""
trap '[ -z "$SERVER" ] || kill "$SERVER" 2>/dev/null; rm -rf "$W"' EXIT
export UMGEBUNG_PAUSE=0 UMGEBUNG_VERSUCHE=3 W
mkdir "$W/netz" "$W/path"; echo da > "$W/netz/Release"
python3 -I -c 'import functools, http.server, sys
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[1]))
print(s.server_address[1], flush=True); s.serve_forever()' "$W/netz" > "$W/port" 2>/dev/null & SERVER=$!
for _ in $(seq 100); do [ -s "$W/port" ] && break; sleep 0.05; done
AN=http://127.0.0.1:$(cat "$W/port")/Release AUS=http://127.0.0.1:9/Release
source tools/ci/umgebung.sh
schlecht=0
soll() { # <what> <expected code> <expected calls> <text that must be there or -> <command…>
  local was=$1 rc=$2 mal=$3 text=$4 aus ist; shift 4
  : > "$W/rufe"; ist=0; aus=$("$@" 2>&1) || ist=$?
  if [ "$ist" != "$rc" ] || [ "$(wc -l < "$W/rufe")" != "$mal" ] || { [ "$text" != - ] && ! grep -qF -- "$text" <<<"$aus"; }; then
    echo "FAIL  $was: code $ist (expected $rc), $(wc -l < "$W/rufe") calls (expected $mal): $aus"; schlecht=1
  else echo "ok    $was"; fi
}
befehl() { echo x >> "$W/rufe"; [ "$(wc -l < "$W/rufe")" -ge "${GUT_AB:-99}" ] || return "${CODE:-7}"; }
GUT_AB=1 soll "works at once" 0 1 - mit_wiederholung Probe "$AUS" befehl
CODE=7 soll "the command's own failure comes back at once" 7 1 "kein Netzausfall" mit_wiederholung Probe "$AN" befehl
CODE=7 soll "a dead address: tried again, then 75" 75 3 "UMGEBUNG: Probe nicht zu laden (3 Versuche, zuletzt 7)" mit_wiederholung Probe "$AUS" befehl
GUT_AB=2 soll "a short outage" 0 2 "neuer Versuch" mit_wiederholung Probe "$AUS" befehl
CODE=5 soll "no address to ask" 75 3 "UMGEBUNG: " mit_wiederholung Probe - befehl
CODE=75 soll "a command that knows it was the network" 75 3 "UMGEBUNG: " mit_wiederholung Probe "$AN" befehl

# a measurement: quiet, busy and quiet again, busy without end ("beschaeftigt" is asked after each red and while waiting)
export UMGEBUNG_RUHE=0
beschaeftigt() { echo x >> "$W/fragen"; [ "$(wc -l < "$W/fragen")" -le "$BIS" ]; }
: > "$W/fragen"; BIS=0 CODE=101 soll "too slow on a quiet computer: the code, at once" 101 1 "auf einem ruhigen Rechner" messen befehl
: > "$W/fragen"; BIS=4 GUT_AB=2 soll "too slow beside other work, in time afterwards" 0 2 "rot neben anderer Arbeit" messen befehl
: > "$W/fragen"; BIS=4 CODE=101 soll "too slow afterwards as well" 101 2 "auf einem ruhigen Rechner" messen befehl
: > "$W/fragen"; BIS=999 soll "never quiet" 75 3 "UMGEBUNG: dreimal neben anderer Arbeit gemessen" messen befehl
: > "$W/fragen"; BIS=999 GUT_AB=1 soll "in time beside other work: in time" 0 1 - messen befehl
source tools/ci/umgebung.sh

# a folder that the build of a cancelled job still fills goes when that gives up; one that stays is not called gone
sleep() { :; }
mkdir "$W/out"; rm() { echo x >> "$W/rufe"; [ "$(wc -l < "$W/rufe")" -lt 3 ] || command rm "$@"; }
soll "a folder filled again and again until the build gives up" 0 3 - ordner_weg "$W/out"
mkdir "$W/out"; rm() { echo x >> "$W/rufe"; }
soll "a folder that stays" 1 31 - ordner_weg "$W/out"
# files of root that appear after the first look are taken over before the next attempt
find() { echo "$1/of-root"; }; sudo() { echo "$*" >> "$W/uebernommen"; }; : > "$W/uebernommen"
mkdir -p "$W/out"; rm() { echo x >> "$W/rufe"; [ "$(wc -l < "$W/rufe")" -lt 3 ] || command rm "$@"; }
soll "a folder in which root still writes" 0 3 - ordner_weg "$W/out"
if [ "$(grep -c "chown -hR .* $W/out" "$W/uebernommen")" = 2 ]; then echo "ok    taken over before each new attempt"
else echo "FAIL  taken over $(wc -l < "$W/uebernommen") times instead of twice"; schlecht=1; fi
unset -f rm sleep find sudo

# what a protocol says: a failed download, and the same words about the system under test
while IFS=$'\t' read -r erwartet zeile; do
  echo "$zeile" > "$W/zeile"; ist=nein; umgebungsfehler "$W/zeile" > /dev/null && ist=ja
  [ "$ist" = "$erwartet" ] && echo "ok    $erwartet: $zeile" || { echo "FAIL  $ist instead of $erwartet: $zeile"; schlecht=1; }
done <<'ZEILEN'
ja	E: Failed to fetch http://archive.ubuntu.com/ubuntu/pool/x.deb  Connection timed out
ja	curl: (6) Could not resolve host: archive.ubuntu.com
ja	W: Temporary failure resolving 'archive.ubuntu.com'
ja	warning: spurious network error (3 tries remaining): [28] Timeout was reached
ja	UMGEBUNG: Linux-Bereich nicht zu laden (4 Versuche, zuletzt 100)
nein	sh: write error: No space left on device
nein	netz: Could not resolve host: drucker.lan
nein	ok    a name that does not exist: Temporary failure in name resolution
ZEILEN

# Ubuntu packages and the Rust toolchain
prog() { printf '#!/bin/bash\n%s\n' "$2" > "$W/path/$1"; chmod +x "$W/path/$1"; }
prog sudo 'while [ "$1" = -n ]; do shift; done; [ ! -e $W/ohne-sudo ] || exit 1; exec "$@"'
prog id 'echo 1000'
prog dpkg-query 'case "${*: -1}" in da*) echo "install ok installed" ;; *) exit 1 ;; esac'
prog apt-get 'case "$*" in *indextargets*) cat $W/adresse ;; *update*) ;; *) echo x >> $W/rufe; echo "$*" >> $W/apt; exit $(cat $W/apt-code) ;; esac'
prog rustup 'case "$1 $2" in "toolchain list") cat $W/ketten ;; "component list"|"target list") cat $W/teile ;; "toolchain install") echo x >> $W/rufe; exit $(cat $W/rust-code) ;; default*) echo "$2" > $W/vorgabe ;; esac'
PATH=$W/path:$PATH
echo "$AN" > "$W/adresse"; echo 0 > "$W/apt-code"
soll "every package is there: apt is not called" 0 0 "alle 2 vorhanden" pakete_holen da1 da2
soll "one is missing" 0 1 - pakete_holen da1 neu
grep -q " neu$" "$W/apt" && ! grep -q da1 "$W/apt" || { echo "FAIL  apt was called with $(cat "$W/apt")"; schlecht=1; }
echo 100 > "$W/apt-code"; soll "a package nobody has, the mirror answers" 100 1 "kein Netzausfall" pakete_holen gibtesnicht
echo "$AUS" > "$W/adresse"; soll "the mirror is down" 75 3 "UMGEBUNG: Ubuntu-Pakete neu" pakete_holen neu
touch "$W/ohne-sudo"; soll "no sudo" 1 0 "RUNNER: packages missing and no passwordless sudo" pakete_holen neu
printf 'stable-x86_64\n1.97.0-x86_64-unknown-linux-gnu\n' > "$W/ketten"; printf 'cargo-x86_64\nrust-src\nclippy-x86_64\naarch64-unknown-linux-musl\n' > "$W/teile"; echo 1 > "$W/rust-code"
soll "the toolchain is there: nothing is loaded" 0 0 "vorhanden" werkzeugkette 1.97.0 rust-src clippy aarch64-unknown-linux-musl
[ "$(cat "$W/vorgabe")" = 1.97.0 ] || { echo "FAIL  not the default"; schlecht=1; }
erreichbar() { return 1; }
soll "a component is missing and the network is down" 75 3 "UMGEBUNG: Rust 1.97.0 (rustfmt)" werkzeugkette 1.97.0 rustfmt clippy
echo 0 > "$W/rust-code"; soll "another version" 0 1 - werkzeugkette 1.98.0
[ "$schlecht" = 0 ] && echo "UMGEBUNG-TEST: ALLES OK" || { echo "UMGEBUNG-TEST: FEHLER"; exit 1; }
