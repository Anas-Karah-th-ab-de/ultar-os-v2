#!/usr/bin/env bash
# What the gates of tools/kern-test/ci.sh need built, every piece once (docs/archiv/integration/ci.md "Vorbau"). Before 24.12.2026
# each gate built for itself: the kernel twice in every job, eleven laboratory kernels one after the other (55-97 s each on
# one processor), the services eight times with other package lists.
#   vorbau.sh <piece>…       builds these pieces side by side into $VORBAU/<piece>/ (default out/vorbau), one line each
#   vorbau.sh --liste        the names of all pieces
# Pieces:
#   kern           ultar-kern.efi (the shipped kernel, checked), konsole.efi (its test kernel), esp.img (the test image with
#                  the ring-3 programs and busck), user/ (those programs)
#   lader          release.efi, labor.efi, tpm-probe.efi, tpm-fault.efi, sb-auth.efi and the host program uverity-mk
#   kern-verity    laboratory kernel of the verified start (secureboot.sh, installer-e2e.sh)
#   kern-ab        ab.efi and panik.efi for ab-test.sh (trial deadline ULTAR_PROBE_S, watchdog ULTAR_WDT_S)
#   kern-panik, kern-ferntest, kern-recovery, kern-xhci, kern-start   the test kernels of panik-test.sh, ferntest-ende.sh,
#                  treiber-recovery.sh, xhci-kern.sh and start-platte.sh
#   programme      bin/: the static programs of the system image and of the gates, bin/examples/ their test programs, haken/
#                  the same with the compositor's test hooks (desktop-e2e.sh), host/ programs for the build computer
#   abbild         UltarOS-v2.vmdk (tools/vm/make-vmware.sh, the private VMware image) and test.password, for the input gates;
#                  after kern-verity, lader and programme
#   fremdbereich   linux.tar and mousepad.deb: the Linux area of foreign-app-kern.sh (tools/foreign/make-linux-runtime.sh)
#   fremdwindows   linux.tar: the same area as the component for Windows programs has it (COMPONENTS=windows), for foreign-e2e.sh
# Store: with ULTAR_VORBAU_LAGER=<folder> (the CI on the owner's runners) a piece is kept there under the tree of HEAD and
# the tools of the computer; the next job on this computer takes it after comparing its SHA-256 list, a second job that
# wants it at the same time waits instead of building it again. Only for a checkout without changes. The Linux areas are
# kept by the files they are built from and used for BEREICH_TAGE days (7); when their mirror does not answer, up to 30.
# VORBAU_FERTIG=1: what is in $VORBAU is taken as it is (gegenprobe.py builds single pieces with a fault in them); with
# VORBAU_PROBE=1 the piece `kern` leaves out the shipped kernel (konsole.efi stands for it) and the checks of a shipped one.
# Exit 0 when every piece is there; 75 when what failed was a download (tools/ci/umgebung.sh), else 1.
set -euo pipefail
cd "$(dirname "$0")/../.."
REPO=$PWD
VORBAU=${VORBAU:-out/vorbau}
LAGER=${ULTAR_VORBAU_LAGER:-}
KERNZIEL=kernel/ultar-kern/target
LADERZIEL=kernel/ultar-loader/target
STUECKE="kern lader kern-verity kern-ab kern-panik kern-ferntest kern-recovery kern-xhci kern-start programme abbild fremdbereich fremdwindows"
# the A/B gate: how long a trial may stay unconfirmed. With KVM a start is confirmed within seconds; under emulation the
# start alone takes most of a minute (ab-test.sh; the three trials that nobody confirms wait this long each)
export ULTAR_PROBE_S=${ULTAR_PROBE_S:-$([ -w /dev/kvm ] && [ "${ULTAR_KVM:-1}" != 0 ] && echo 75 || echo 200)} ULTAR_WDT_S=${ULTAR_WDT_S:-20}
export CARGO_INCREMENTAL=0
[ -d /usr/lib/rust-1.97/bin ] && [ "${RUST_PAKET:-1}" != 0 ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
source tools/ci/umgebung.sh

# ---- the pieces: each function fills the folder $1 ----

bau_kern() {
  # the build changes no checked-in file (device report 11.12., B4)
  local vorher nachher p
  vorher=$(git status --porcelain --untracked-files=no 2>/dev/null || true)
  [ "${VORBAU_PROBE:-0}" = 0 ] || export KERN_KONSOLE=nur
  # COMPOSITOR_BIN: build-kern.sh puts a compositor into the image that an earlier build left in target/ - the same tree must
  # give the same image, and the gates bring their own
  IMG=1 COMPOSITOR_BIN=/keiner bash scripts/build-kern.sh
  nachher=$(git status --porcelain --untracked-files=no 2>/dev/null || true)
  if [ "$vorher" != "$nachher" ]; then
    echo "FAIL  the kernel build changed checked-in files:"; diff <(echo "$vorher") <(echo "$nachher") | grep '^[<>]' | head -10; return 1
  fi
  if [ "${VORBAU_PROBE:-0}" = 0 ]; then cp --remove-destination "$KERNZIEL/x86_64-unknown-uefi/release/ultar-kern.efi" "$1/ultar-kern.efi"
  else cp --remove-destination "$KERNZIEL/konsole/ultar-kern.efi" "$1/ultar-kern.efi"; fi
  cp --remove-destination "$KERNZIEL/konsole/ultar-kern.efi" "$1/konsole.efi"
  # the system bus runs on the kernel in the first boot of the gates (BUSCK=<file>: a prebuilt one)
  if [ -z "${BUSCK:-}" ]; then
    RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release -p ultar-bus --example selfcheck --target x86_64-unknown-linux-gnu
    BUSCK="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/selfcheck"
  fi
  cp --sparse=always out/ultar-kern-esp.img "$1/esp.img"
  mcopy -o -i "$1/esp.img" "$BUSCK" ::/bin/busck
  mkdir "$1/user"
  while read -r p; do
    if [ -x "kernel/ultar-kern/user/$p" ]; then cp "kernel/ultar-kern/user/$p" "$1/user/"; fi
  done < <(mdir -b -i "$1/esp.img" ::/bin | sed 's#.*/##' | tr -d '\r')
}

# nebeneinander <command>…: the commands (each one word: a function or a quoted line for bash) side by side; the first code
# that is not 0
nebeneinander() {
  local pids=() c r rc=0
  for c in "$@"; do ( set -euo pipefail; eval "$c" ) & pids+=($!); done
  for c in "${pids[@]}"; do r=0; wait "$c" || r=$?; [ "$rc" != 0 ] || rc=$r; done
  return "$rc"
}
bau_lader() {
  nebeneinander \
    'LOADER_TARGET=target/vorbau-release bash scripts/build-loader.sh' \
    'LOADER_TARGET=target/vorbau-labor LOADER_FEATURES=labor bash scripts/build-loader.sh' \
    'cd kernel/ultar-loader; CARGO_TARGET_DIR=$PWD/target/vorbau-proben RUSTC_BOOTSTRAP=1 cargo build --release -q --features probe --bin tpm-probe --bin tpm-fault --bin sb-auth' \
    'cargo build --release -q --locked -p ultar-verity --features werkzeug --bin uverity-mk'
  local p
  cp "$LADERZIEL/vorbau-release/x86_64-unknown-uefi/release/ultar-loader.efi" "$1/release.efi"
  cp "$LADERZIEL/vorbau-labor/x86_64-unknown-uefi/release/ultar-loader.efi" "$1/labor.efi"
  for p in tpm-probe tpm-fault sb-auth; do cp "$LADERZIEL/vorbau-proben/x86_64-unknown-uefi/release/$p.efi" "$1/"; done
  cp "${CARGO_TARGET_DIR:-target}/release/uverity-mk" "$1/"
}

# laborkern <folder> <name of the file> <target directory> <features>: a kernel of the gates in a target directory of its own,
# so that several are built side by side and the shipped kernel stays as it is
laborkern() {
  ( source scripts/baupfad.sh; export RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR=$REPO/$KERNZIEL/$3
    baupfad_cargo kernel/ultar-kern build --locked --release --features "$4" )
  cp "$KERNZIEL/$3/x86_64-unknown-uefi/release/ultar-kern.efi" "$1/$2"
}
bau_kern-verity() { laborkern "$1" ultar-kern.efi verity-labor verity-labor; }
bau_kern-ab() {
  # with the console of the kernel tests, through which the gate drives the installed system; and the kernel that panics
  nebeneinander "laborkern '$1' ab.efi ab 'verity-labor konsole'" "bash tools/kern-test/ab-panikkern.sh '$1/panik.efi'"
  printf 'ULTAR_PROBE_S=%s ULTAR_WDT_S=%s\n' "$ULTAR_PROBE_S" "$ULTAR_WDT_S" > "$1/fristen"
}
bau_kern-panik() { ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_WDT_S=10 ULTAR_BLICK_S=10 laborkern "$1" ultar-kern.efi panik konsole; }
bau_kern-ferntest() { ULTAR_TEST_FEHLER=1 ULTAR_FERNTEST_HERZ_S=20 laborkern "$1" ultar-kern.efi ferntest "ferntest konsole"; }
bau_kern-recovery() { ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_HAENGER_S=4 laborkern "$1" ultar-kern.efi testkern konsole; }
bau_kern-xhci() { ULTAR_TEST_FEHLER=1 laborkern "$1" ultar-kern.efi xhci-irq "konsole xhci-irq"; }
bau_kern-start() {
  # carries ultar-blocktreiber (scripts/build-kern.sh, feature startplatte)
  KERN_TARGET=target/startplatte KERN_FEATURES=startplatte KERN_KONSOLE=nur bash scripts/build-kern.sh
  cp "$KERNZIEL/startplatte/konsole/ultar-kern.efi" "$1/ultar-kern.efi"
}

# the test programs beside the image's programs, <package>:<example>; and programs the build computer runs, <package>:<bin>
PROBEN="ultar-init:inittest ultar-launcher:launchtest ultar-launcher:foreignapp ultar-launcher:appstest ultar-launcher:appsprobe \
  ultar-desktop:desktoptest ultar-shell-host:huelldoppel phone-e2e:modemdoppel phone-e2e:telefontest ultar-displayd:svctest settings-e2e:settingstest \
  ultar-powerd:dienstetest ultar-hal-gfx:helligkeit ultar-btd:btd-e2e ultar-call:pcmtest ultar-call:kameratest ultar-volumed:formatieren \
  ultar-volumed:platten ultar-vpnd:vpnprobe ultar-eap:eap-partner ultar-foreign:componenttest ultar-foreign:foreigntest ultar-foreign:foreigninstall \
  ultar-mesh:meshpaar ultar-catalog:catalog-sign ultar-backup:sicherungstest"
HOST_PROGRAMME="ultar-driverpkg:udrv ultar-ext4grow:ultar-ext4grow ultar-luks:ultar-luks ultar-modelpack:ultar-modelpack \
  ultar-fertigung:ultar-fertigung"
HOST_PROBEN="ultar-luks:laufwerk"
# gebaut: reads cargo's messages, prints the paths of the programs this build made or found up to date (never a leftover)
gebaut() {
  python3 -I -c 'import json, sys
for z in sys.stdin:
    if z.startswith("{") and json.loads(z).get("executable"):
        print(json.loads(z)["executable"])'
}
# statisch <cargo arguments…>: static programs that are not in the image, into the target directory of the gates; their paths
statisch() {
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    --message-format=json-render-diagnostics "$@" | gebaut
}
# the image's own programs, built as make-vmware.sh builds them (its job takes them from here with BIN=)
programme_abbild() {
  ( export ULTAR_BAUPFAD_TARGET=${ULTAR_BAUPFAD_TARGET:-$REPO/target/abbild} LC_ALL=C.UTF-8
    source tools/vm/programme.sh
    abbild_programme ultar-desktop -q --message-format=json-render-diagnostics | gebaut ) | xargs -d '\n' cp -t "$1/bin/"
}
# not in the image: the block driver the start kernel carries, the office host of helfer-e2e.sh, the agent of ab-test.sh, the
# test cell of the Code-Werkstatt (an app of its own, asked in dienste-e2e.sh); the test programs; the compositor with its hooks
programme_proben() {
  local p
  statisch --bins -p ultar-blocktreiber -p ultar-office-suite -p ab-agent -p ultar-codewerk | xargs -d '\n' cp -t "$1/bin/"
  # shellcheck disable=SC2046,SC2086 # lists of words
  statisch $(for p in $PROBEN; do echo "-p ${p%%:*} --example ${p##*:}"; done) | xargs -d '\n' cp -t "$1/bin/examples/"
  cp "$(statisch -p ultar-compositor --features ultar-compositor/test-hooks --bin ultar-compositor)" "$1/compositor-haken"
}
# what the build computer itself runs
programme_rechner() {
  local p; export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$REPO/target}/rechner
  for p in $HOST_PROGRAMME; do
    cargo build -q --locked --release -p "${p%%:*}" --bin "${p##*:}"; cp "$CARGO_TARGET_DIR/release/${p##*:}" "$1/host/"
  done
  for p in $HOST_PROBEN; do
    cargo build -q --locked --release -p "${p%%:*}" --example "${p##*:}"; cp "$CARGO_TARGET_DIR/release/examples/${p##*:}" "$1/host/"
  done
}
bau_programme() {
  mkdir -p "$1/bin/examples" "$1/haken" "$1/host"
  # side by side, each in a target directory of its own (cargo runs one build per directory): one after the other they took
  # 14 of the 24 to 37 minutes of the first QEMU job on a computer (run 51703965456, 25.12.2026)
  nebeneinander "programme_abbild '$1'" "programme_proben '$1'" "programme_rechner '$1'"
  # the same programs with the compositor's test hooks, for the gate that looks into it
  cp -al "$1/bin/." "$1/haken/"; mv -f "$1/compositor-haken" "$1/haken/ultar-compositor"
}

bau_abbild() {
  local v=$REPO/$VORBAU s
  for s in kern-verity lader programme; do [ -f "$v/$s/SUMMEN" ] || stueck "$s"; done
  # digits only (the lock screen starts with the Arabic layout), and not guessable: the installer refuses those
  (umask 077; printf '739104826153\n' >"$1/test.password")
  ACCEL=$([ -w /dev/kvm ] && echo kvm || echo tcg) VM_PASSWORD_FILE=$1/test.password CHECK=0 BIN=$v/programme/bin TOOL_BIN=$v/programme/bin \
    KERN_LAB=$v/kern-verity/ultar-kern.efi LOADER_LABOR=$v/lader/labor.efi UVERITY_MK=$v/lader/uverity-mk bash tools/vm/make-vmware.sh
  mv out/vmware/UltarOS-v2/UltarOS-v2.vmdk "$1/"
}

# bereich <folder> <VAR=value>…: the Linux area as linux.tar, and the test package beside it when one was asked for
bereich() {
  local ziel=$1 root=() t rc=0 p; shift
  [ "$(id -u)" = 0 ] || root=(sudo -n)
  t=$(mktemp -d "$REPO/$VORBAU/bereich.XXXXXX")
  mit_wiederholung "Linux-Bereich (archive.ubuntu.com)" "http://archive.ubuntu.com/ubuntu/dists/resolute/Release" \
    "${root[@]}" env TMPDIR="$t" "$@" sh tools/foreign/make-linux-runtime.sh "$t/aus" || rc=$?
  if [ "$rc" = 0 ]; then
    "${root[@]}" tar -C "$t/aus" --numeric-owner -cf "$t/linux.tar" linux
    "${root[@]}" chown "$(id -u):$(id -g)" "$t/linux.tar"
    mv "$t/linux.tar" "$ziel/linux.tar"
    for p in "$t"/aus/*.deb; do
      if [ -f "$p" ]; then "${root[@]}" chown "$(id -u):$(id -g)" "$p"; cp "$p" "$ziel/"; fi
    done
  fi
  "${root[@]}" rm -rf "$t"
  return "$rc"
}
bau_fremdbereich() { bereich "$1" TEST_PACKAGE=mousepad; }
bau_fremdwindows() { bereich "$1" COMPONENTS=windows; }

# ---- keys and the store ----

# the tools of this computer: another compiler or C library gives other programs
werkzeuge() { { rustc -vV; gcc -dumpfullversion; ldd --version | head -1; uname -m; } 2>/dev/null; }
schluessel() { # <piece>: the key, empty when the piece must not be kept
  local was=""
  case "$1" in
    fremdbereich) was=$(cat tools/foreign/make-linux-runtime.sh tools/foreign/bwrap-shim.c | sha256sum) ;;
    fremdwindows) was=$(cat tools/foreign/make-linux-runtime.sh tools/foreign/bwrap-shim.c tools/foreign/wine/*.* \
      tools/foreign/wine/ultar-wine-app tools/foreign/wine/pick/* | sha256sum) ;;
    *) [ -z "$(git status --porcelain --untracked-files=no 2>/dev/null)" ] || return 0
       was=$(git rev-parse 'HEAD^{tree}' 2>/dev/null) || return 0 ;;
  esac
  printf '%s\n' "$was" "$(werkzeuge)" "$([ "$1" != kern-ab ] || echo "$ULTAR_PROBE_S $ULTAR_WDT_S")" "${ULTAR_BAUPFAD:-}" | sha256sum | cut -c1-40
}
# the place in the store: one folder per tree (the oldest go as a whole), the Linux area for itself
platz_im_lager() { case "$1" in fremd*) echo "$LAGER/bereich/$2" ;; *) echo "$LAGER/baum-$(git rev-parse 'HEAD^{tree}' | cut -c1-16)/$1-$2" ;; esac; }
alter_tage() { echo $(( ($(date +%s) - $(stat -c %Y "$1/SUMMEN")) / 86400 )); }
aus_dem_lager() { # <place> <target>: 0 when the copy is whole
  [ -f "$1/SUMMEN" ] || return 1
  rm -rf "$2"; mkdir -p "$2"
  cp -a --sparse=always "$1/." "$2/" 2>/dev/null && (cd "$2" && sha256sum --quiet -c SUMMEN) >/dev/null 2>&1 && return 0
  echo "vorbau: $1 ist beschädigt oder unvollständig und wird neu gebaut"; rm -rf "$1"; return 1
}
ins_lager() { # <folder> <place>
  local neu; mkdir -p "$(dirname "$2")"; neu=$(mktemp -d "$(dirname "$2")/.neu.XXXXXX")
  # a full disk must not fail a gate: the piece is there, only the next job builds it again
  if cp -a --sparse=always "$1/." "$neu/" && rm -rf "$2" && mv "$neu" "$2"; then
    # four trees stay: this one, the one before and two of other branches
    ls -1dt "$LAGER"/baum-* 2>/dev/null | tail -n +5 | xargs -r rm -rf
  else rm -rf "$neu"; echo "vorbau: nicht ins Lager gelegt ($LAGER)"; fi
}
bauen() { # <piece> <target>: the lock of the store closed (sccache would keep it)
  rm -rf "$2"; mkdir -p "$2"
  # a bash of its own: in a subshell before `||` bash ignores `set -e`, and a build that broke in the middle went on and
  # counted as done (24.12.2026, found in the first run: the programs were missing and the piece had none)
  local rc=0
  bash "$REPO/tools/kern-test/vorbau.sh" --bau "$1" "$2" 8<&- || rc=$?
  [ "$rc" = 0 ] || return "$rc"
  (cd "$2" && find . -type f ! -name SUMMEN -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SUMMEN)
}
# what gates look for at its usual place: the shipped kernel, the test kernel, the test image, the ring-3 programs
auslegen() {
  [ "$1" = kern ] || return 0
  mkdir -p "$KERNZIEL/x86_64-unknown-uefi/release" "$KERNZIEL/konsole" out &&
    cp --remove-destination "$2/ultar-kern.efi" "$KERNZIEL/x86_64-unknown-uefi/release/ultar-kern.efi" &&
    cp --remove-destination "$2/konsole.efi" "$KERNZIEL/konsole/ultar-kern.efi" &&
    cp --remove-destination --sparse=always "$2/esp.img" out/ultar-kern-esp.img &&
    cp --remove-destination -t kernel/ultar-kern/user "$2"/user/*
}
# the kernel under test is the shipped one: without the laboratory feature ferntest (OFFEN-PLAN 7.1b), without the GPL-2.0
# DisplayLink driver, without the kernel console, which only the test image's kernel has. Also of a piece from the store
pruefen() {
  [ "$1" = kern ] && [ "${VORBAU_PROBE:-0}" = 0 ] || return 0
  FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$2/ultar-kern.efi" || { echo "FAIL  kernel built with ferntest"; return 1; }
  DISPLAYLINK_LABOR=0 bash tools/release/check-kern-gpl.sh "$2/ultar-kern.efi" || { echo "FAIL  kernel built with displaylink (GPL)"; return 1; }
  bash tools/release/check-kern-konsole.sh "$2/ultar-kern.efi" || { echo "FAIL  kernel built with the console"; return 1; }
}
stueck() { # <piece>: into $VORBAU/<piece>
  local name=$1 ziel=$VORBAU/$1 key="" platz="" t0=$SECONDS woher=gebaut rc=0
  mkdir -p "$VORBAU"
  if [ "${VORBAU_FERTIG:-0}" = 1 ]; then
    [ -f "$ziel/SUMMEN" ] && auslegen "$name" "$ziel" && echo "ok    VORBAU $name: vorgegeben" && return 0
    echo "FAIL  VORBAU $name: $ziel fehlt"; return 1
  fi
  [ -z "$LAGER" ] || key=$(schluessel "$name")
  if [ -n "$key" ]; then
    platz=$(platz_im_lager "$name" "$key"); mkdir -p "$(dirname "$platz")"
    exec 8>"$platz.sperre"; flock 8   # another job of this computer builds it: wait for its result
    if [[ "$name" = fremd* ]] && [ -f "$platz/SUMMEN" ] && { [ "${ULTAR_VORBAU_FRISCH:-0}" = 1 ] || [ "$(alter_tage "$platz")" -ge "${BEREICH_TAGE:-7}" ]; }; then
      bauen "$name" "$ziel" || rc=$?
      if [ "$rc" = 75 ] && [ "$(alter_tage "$platz")" -lt 30 ] && aus_dem_lager "$platz" "$ziel"; then
        rc=0; woher="aus dem Lager, $(alter_tage "$platz") Tage alt, weil der Spiegel nicht antwortet"
      elif [ "$rc" = 0 ]; then ins_lager "$ziel" "$platz"; fi
    elif aus_dem_lager "$platz" "$ziel"; then
      woher="aus dem Lager"; [[ "$name" = fremd* ]] || touch "$(dirname "$platz")"
    else
      bauen "$name" "$ziel" || rc=$?
      [ "$rc" != 0 ] || ins_lager "$ziel" "$platz"
    fi
    exec 8>&-
  else
    bauen "$name" "$ziel" || rc=$?
  fi
  [ "$rc" = 0 ] && { pruefen "$name" "$ziel" && auslegen "$name" "$ziel" || rc=1; }
  if [ "$rc" = 0 ]; then echo "ok    VORBAU $name: $woher [$((SECONDS - t0)) s]"
  else echo "FAIL  VORBAU $name: $([ "$rc" = 75 ] && echo "UMGEBUNG, siehe oben" || echo "rc $rc") [$((SECONDS - t0)) s]"; fi
  return "$rc"
}

# other pieces, for test-vorbau.sh
[ -z "${VORBAU_STUECKE:-}" ] || source "$VORBAU_STUECKE"
if [ "${1:-}" = --bau ]; then
  trap 'echo "vorbau.sh: $BASH_COMMAND endete mit $?"' ERR
  "bau_$2" "$3"; exit
fi
if [ "${1:-}" = --liste ]; then printf '%s\n' $STUECKE; exit 0; fi
[ "$#" -gt 0 ] || { echo "vorbau.sh <piece>… (--liste)"; exit 2; }
for n in "$@"; do case " $STUECKE " in *" $n "*) ;; *) echo "vorbau.sh: no piece $n (--liste)"; exit 2 ;; esac; done
if [ "$#" = 1 ]; then stueck "$1"; exit; fi
declare -A lauf
for n in "$@"; do ( stueck "$n" ) > "$VORBAU-$n.log" 2>&1 & lauf[$n]=$!; done
ende=0
for n in "$@"; do
  r=0; wait "${lauf[$n]}" || r=$?
  if [ "$r" = 0 ]; then tail -1 "$VORBAU-$n.log"; else cat "$VORBAU-$n.log"; ende=$r; fi
done
exit "$ende"
