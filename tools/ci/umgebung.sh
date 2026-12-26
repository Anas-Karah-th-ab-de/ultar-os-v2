# shellcheck shell=bash
# "The computer or the network is broken" told apart from "the code is broken" (OFFEN-PLAN 7.28; docs/archiv/integration/ci.md
# "Umgebung oder Code"); sourced by scripts that load something from outside, or called:   umgebung.sh <function> <argument…>
#   mit_wiederholung <what> <url or -> <command…>
#       runs the command; when it fails, looks whether <url> answers. It does: the failure is the command's own and its
#       code comes back at once. It does not: waits and tries again (UMGEBUNG_VERSUCHE, 4 times; UMGEBUNG_PAUSE, 30 s,
#       doubled each time), then ends with 75 and one line "UMGEBUNG: …". With "-" (no address to ask) the command is
#       tried again each time and ends with 75 when the last try fails.
#   pakete_holen <Ubuntu package…>
#       installs those that are not there yet (as root or with sudo -n), through mit_wiederholung
#   werkzeugkette <Rust version> [component or target…]
#       makes them there and the default, through mit_wiederholung; a computer that has them loads nothing
#   messen <command…>
#       a test that measures time: red beside other work says nothing about the code. While the computer is busy (load above
#       half of its processors) it waits, UMGEBUNG_RUHE seconds (10) thirty times at most, and measures again, three times
#       in all. Red on a quiet computer comes back at once, red on one that is never quiet ends with 75.
#   ordner_weg <folder>
#       removes it, for a minute again and again; 1 when it is still there. What a cancelled build that runs as root
#       still creates meanwhile goes over to this user each time (26.12.2026: three links of dpkg stayed)
#   umgebungsfehler <file>
#       prints the first line of a protocol that names a failed download and returns 0; 1 when there is none.
# 75 (EX_TEMPFAIL) is how tore.py and the workflows know it: red as well, but with the words "Umgebung, nicht der Code".

erreichbar() { curl -fsS -o /dev/null --connect-timeout 15 --max-time 40 -r 0-0 "$1" 2>/dev/null; }

mit_wiederholung() {
  local was=$1 adresse=$2 versuch rc pause=${UMGEBUNG_PAUSE:-30} mal=${UMGEBUNG_VERSUCHE:-4}
  shift 2
  for versuch in $(seq "$mal"); do
    rc=0; "$@" || rc=$?
    [ "$rc" != 0 ] || return 0
    [ "$rc" != 75 ] || adresse=-
    if [ "$adresse" != - ] && erreichbar "$adresse"; then
      echo "umgebung: $was ist mit $rc gescheitert, obwohl ${adresse%%/dists*} antwortet - kein Netzausfall" >&2
      return "$rc"
    fi
    [ "$versuch" -lt "$mal" ] || break
    echo "umgebung: $was: Versuch $versuch von $mal gescheitert ($rc), neuer Versuch in $pause s" >&2
    sleep "$pause"; pause=$((pause * 2))
  done
  echo "UMGEBUNG: $was nicht zu laden ($mal Versuche, zuletzt $rc) - Netz oder Gegenstelle, nicht der Code" >&2
  return 75
}

beschaeftigt() { awk -v n="$(nproc)" '{exit !($1 > n / 2)}' /proc/loadavg; }

messen() {
  local versuch rc last
  for versuch in 1 2 3; do
    rc=0; "$@" || rc=$?
    [ "$rc" != 0 ] || return 0
    last="Last $(cut -d' ' -f1 /proc/loadavg) bei $(nproc) Prozessoren"
    beschaeftigt || { echo "umgebung: rot mit $rc auf einem ruhigen Rechner ($last): der Code" >&2; return "$rc"; }
    [ "$versuch" -lt 3 ] || break
    echo "umgebung: rot neben anderer Arbeit ($last): wartet auf Ruhe und misst noch einmal" >&2
    for _ in $(seq 30); do beschaeftigt || break; sleep "${UMGEBUNG_RUHE:-10}"; done
  done
  echo "UMGEBUNG: dreimal neben anderer Arbeit gemessen ($last) - kein Urteil über den Code" >&2
  return 75
}

# the build of a cancelled job goes on for a moment (as root, or without the marks by which the runner finds it) and fills the
# folder while `rm` empties it ("Directory not empty", run 51833618854); once its files are gone it gives up
ordner_weg() {
  for _ in $(seq 30); do
    rm -rf "$1" 2>/dev/null
    [ -e "$1" ] || return 0
    [ -z "$(find "$1" -xdev ! -user "$(id -u)" -print -quit 2>/dev/null)" ] \
      || sudo -n chown -hR "$(id -u):$(id -g)" "$1" 2>/dev/null
    sleep 2
  done
  rm -rf "$1"
  [ ! -e "$1" ]
}

# the words of a download that failed, each as the named program prints it and none that a gate could print about the system
# it tests ("No space left on device" is also what the full disk of a virtual machine says: tore.py looks at the computer
# itself for that, and for KVM)
UMGEBUNG_WORTE='^UMGEBUNG: |Could not resolve host: ([a-z0-9-]+\.)*(ubuntu\.com|rust-lang\.org|crates\.io|github\.com|githubusercontent\.com|debian\.org)|Temporary failure resolving |Failed to fetch https?://|spurious network error|failed to download from .https?://|Could not get lock /var/lib/(dpkg|apt)'
umgebungsfehler() { grep -aE -m1 "$UMGEBUNG_WORTE" "$1"; }

pakete_holen() {
  local p fehlt=() als=() adresse
  for p in "$@"; do
    dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || fehlt+=("$p")
  done
  [ "${#fehlt[@]}" -gt 0 ] || { echo "pakete: alle $# vorhanden"; return 0; }
  [ "$(id -u)" = 0 ] || als=(sudo -n)
  "${als[@]}" true 2>/dev/null || { echo "RUNNER: packages missing and no passwordless sudo: sudo apt-get install ${fehlt[*]}" >&2; return 1; }
  echo "pakete: ${fehlt[*]} werden geladen"
  # a stalled connection hung a hosted runner here for 44 minutes without a line (07.12.2026): give up on a stalled download
  # after 60 s, wait at most 5 minutes for the dpkg lock; each try at most 15 minutes
  apt_lauf() {
    local opts=(-o Acquire::Retries=5 -o Acquire::http::Timeout=60 -o Acquire::https::Timeout=60 -o DPkg::Lock::Timeout=300)
    # `update` fails as a whole when one source does not answer, although the lists of all others are fresh (HW-5f70e717
    # A3): the install decides, with the lists there are
    "${als[@]}" timeout 900 apt-get "${opts[@]}" update -qq \
      || echo "pakete: apt-get update reported a problem (a package source that does not answer?) - installing with the lists there are"
    "${als[@]}" env DEBIAN_FRONTEND=noninteractive timeout 900 apt-get "${opts[@]}" install -y -qq --no-install-recommends "${fehlt[@]}"
  }
  # shellcheck disable=SC2016 # apt fills these in
  adresse=$(apt-get indextargets --format '$(SITE)/dists/$(RELEASE)/Release' 2>/dev/null | sort -u | head -1 || true)
  mit_wiederholung "Ubuntu-Pakete ${fehlt[*]}" "${adresse:--}" apt_lauf
}

werkzeugkette() {
  local tk=$1 x da="" fehlt=() zusatz=() adresse
  shift
  if rustup toolchain list 2>/dev/null | grep -qE "^$tk(-|$)"; then
    da=$(rustup component list --installed --toolchain "$tk" 2>/dev/null; rustup target list --installed --toolchain "$tk" 2>/dev/null)
  else fehlt=("$tk"); fi
  for x in "$@"; do
    grep -qE "^$x(-|$)" <<<"$da" || fehlt+=("$x")
    case "$x" in *-*-*) zusatz+=(--target "$x") ;; *) zusatz+=(--component "$x") ;; esac
  done
  if [ "${#fehlt[@]}" -gt 0 ]; then
    case "$tk" in
      nightly-*) adresse=https://static.rust-lang.org/dist/${tk#nightly-}/channel-rust-nightly.toml.sha256 ;;
      *) adresse=https://static.rust-lang.org/dist/channel-rust-$tk.toml.sha256 ;;
    esac
    mit_wiederholung "Rust $tk (${fehlt[*]})" "$adresse" rustup toolchain install "$tk" --profile minimal "${zusatz[@]}" || return
  else echo "werkzeugkette: Rust $tk $* vorhanden"; fi
  case "$tk" in nightly-*) ;; *) rustup default "$tk" ;; esac
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -uo pipefail
  case "${1:-}" in pakete_holen | werkzeugkette | mit_wiederholung | messen | umgebungsfehler) "$@" ;; *) echo "umgebung.sh pakete_holen|werkzeugkette|mit_wiederholung|messen|umgebungsfehler …"; exit 2 ;; esac
fi
