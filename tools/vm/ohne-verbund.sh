# shellcheck shell=bash
# An image without the device mesh, for a customer who does not want it on the device at all (OFFEN-PLAN 6.6,
# docs/archiv/integration/ultar-mesh.md "An image without the mesh"): OHNE_VERBUND=1 for tools/vm/make-vmware.sh.
# "Off" in Settings is something else: there the service is on the device and listens to nothing.
# Sourced from the repository's root:
#   ohne_verbund_liste <word> <words…>  the words without <word> (the image's programs, its services)
#   ohne_verbund_baum <tree>            takes the mesh's port rules out of the tree's firewall
#   ohne_verbund_pruefen <tree>         fails (1, and says what) when anything of the mesh is left in the tree
# What stays on purpose: the user number 833 and the bus rules of system.mesh (nobody holds that identity in such an
# image; one ids.toml and one policy for every image). Settings leaves its page out (`--without mesh`,
# tools/vm/system-apps.sh); the shells show tile, menus and dialogs only when the service answers.

ohne_verbund_liste() {
  local out=$1 word rest=""
  shift
  for word in "$@"; do [ "$word" = "$out" ] || rest="$rest $word"; done
  printf '%s\n' "${rest# }"
}

ohne_verbund_baum() {
  local wall=$1/etc/ultar/firewall
  grep -v '^offen .*47810 nutzer 833$' "$wall" >"$wall.neu"
  cat "$wall.neu" >"$wall"; rm -f "$wall.neu"
}

ohne_verbund_pruefen() {
  local tree=$1 left=""
  [ ! -e "$tree/usr/bin/ultar-mesh" ] || left="$left usr/bin/ultar-mesh"
  [ ! -e "$tree/etc/ultar/services/mesh.toml" ] || left="$left services/mesh.toml"
  if grep -v '^#' "$tree/etc/ultar/firewall" | grep -q 47810; then left="$left firewall:47810"; fi
  # no service file starts it under another name
  if grep -rlE '^exec *= *".*/ultar-mesh"' "$tree/etc/ultar/services" | grep -q .; then left="$left services:exec"; fi
  [ -z "$left" ] || { echo "OHNE-VERBUND: FEHLER, im Abbild:$left"; return 1; }
}
