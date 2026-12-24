#!/usr/bin/env bash
# The image without the device mesh (OHNE_VERBUND=1, tools/vm/ohne-verbund.sh), without building one: the lists and
# the configuration the image is made of. Verdict line: "OHNE-VERBUND: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
source tools/vm/ohne-verbund.sh
source tools/vm/system-apps.sh
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
bad=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; bad=1; fi; }
check "the list loses the one word" '[ "$(ohne_verbund_liste mesh a mesh meshed mesh b)" = "a meshed b" ]'
# a tree as make-vmware.sh fills it, with the mesh
mkdir -p "$W/usr/bin" "$W/etc/ultar/services"
cp rootfs/etc/ultar/firewall "$W/etc/ultar/"
cp rootfs/etc/ultar/services/{netd,mesh,printd}.toml "$W/etc/ultar/services/"
: >"$W/usr/bin/ultar-mesh"
check "the check finds a mesh that is left" '! ohne_verbund_pruefen "$W" >"$W/said"'
check "and names each part" 'grep -q "usr/bin/ultar-mesh services/mesh.toml firewall:47810" "$W/said"'
rm "$W/usr/bin/ultar-mesh" "$W/etc/ultar/services/mesh.toml"
ohne_verbund_baum "$W"
check "without it the tree passes" 'ohne_verbund_pruefen "$W"'
rules() { grep -vE "^#|^$" "$1"; }
check "only the two rules of the mesh went" \
  '[ "$(diff <(rules rootfs/etc/ultar/firewall) <(rules "$W/etc/ultar/firewall") | grep -c "^<")" = 2 ]'
check "the metadata address stays blocked" 'grep -qx "sperre ziel 169.254.169.254" "$W/etc/ultar/firewall"'
# Settings hears of it, no other app does
settings() { tr "|" "\n" <<<"$SYSTEM_APPS" | grep "^settings:"; }
OHNE_VERBUND=1 system_apps ar
check "Settings leaves the page out" 'settings | grep -q "\"--without\", \"mesh\"$"'
check "no other app gets the word" '[ "$(grep -o -- --without <<<"$SYSTEM_APPS" | wc -l)" = 1 ]'
system_apps ar
check "an ordinary image keeps it" '! grep -q -- --without <<<"$SYSTEM_APPS"'
# the image's apps get their language from the person's setting, the kernel tests give them one
check "a language given is in every manifest that takes one" '[ "$(grep -o -- "--lang\", \"ar" <<<"$SYSTEM_APPS" | wc -l)" -ge 14 ]'
system_apps ""
check "none given: no manifest names one" '! grep -q -- --lang <<<"$SYSTEM_APPS" && grep -q "editor:ultar-editor:" <<<"$SYSTEM_APPS"'
check "make-vmware.sh gives none" 'grep -q "^system_apps \"\" " tools/vm/make-vmware.sh'
# the language packs of the image hold every part a program asks for; a missing one shows English on a German device
sh scripts/locale-packs.sh "$W/packs" >/dev/null
parts() { git ls-files "system/core/ultar-bus/src/*.rs" | xargs grep -hoE "part!\(\"[a-z-]+\"" | cut -d\" -f2; }
check "the bus has parts of its own" '[ "$(parts | wc -l)" -ge 8 ]'
check "each of them is in every pack" 'for p in "$W"/packs/*/; do for n in $(parts); do [ -s "$p$n.ftl" ] || { echo "$p$n"; exit 1; }; done; done'
# make-vmware.sh uses each of them
for call in 'ohne_verbund_liste ultar-mesh' 'ohne_verbund_liste mesh' 'ohne_verbund_baum "$R"' 'ohne_verbund_pruefen "$R"'; do
  check "make-vmware.sh: $call" 'grep -qF -- "$call" tools/vm/make-vmware.sh'
done
[ "$bad" = 0 ] && echo "OHNE-VERBUND: ALLES OK" || { echo "OHNE-VERBUND: FEHLER"; exit 1; }
