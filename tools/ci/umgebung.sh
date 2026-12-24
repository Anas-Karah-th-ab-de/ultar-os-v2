# shellcheck shell=bash
# "The computer or the network is broken" told apart from "the code is broken" (OFFEN-PLAN 7.28; docs/integration/ci.md
# "Umgebung oder Code"); sourced by scripts that load something from outside.
#   mit_wiederholung <what> <url or -> <command…>
#       runs the command; when it fails, looks whether <url> answers. It does: the failure is the command's own and its
#       code comes back at once. It does not: waits and tries again (UMGEBUNG_VERSUCHE, 4 times; UMGEBUNG_PAUSE, 30 s,
#       doubled each time), then ends with 75 and one line "UMGEBUNG: …". With "-" (no address to ask) the command is
#       tried again each time and ends with 75 when the last try fails.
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

# the words of a download that failed, each as the named program prints it and none that a gate could print about the system
# it tests ("No space left on device" is also what the full disk of a virtual machine says: tore.py looks at the computer
# itself for that, and for KVM)
UMGEBUNG_WORTE='^UMGEBUNG: |Could not resolve host: ([a-z0-9-]+\.)*(ubuntu\.com|rust-lang\.org|crates\.io|github\.com|githubusercontent\.com|debian\.org)|Temporary failure resolving |Failed to fetch https?://|spurious network error|failed to download from .https?://|Could not get lock /var/lib/(dpkg|apt)'
umgebungsfehler() { grep -aE -m1 "$UMGEBUNG_WORTE" "$1"; }
