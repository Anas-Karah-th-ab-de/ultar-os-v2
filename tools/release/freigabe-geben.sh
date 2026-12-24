#!/usr/bin/env bash
# The owner approves a delivery on his own computer (docs/archiv/integration/delivery.md, "Signing service"):
#
#   freigabe-geben.sh <build run id> [<ssh key> [<name>]]
#
# fetches the artifact delivery-in of that Delivery run (gh), checks its SHA256SUMS, shows what was built (kind,
# channel, edition, commit, files), asks, writes the approval list (freigabe.sh liste, commit of the build), signs it
# with the owner's SSH key (freigabe.sh zeichnen, default ~/.ssh/id_ed25519, name default $FREIGABE_NAME or "anas")
# and starts the Delivery again with build_run and freigabe. The signing service on the runner ultar-signer then signs
# exactly these files, within the approval's window. Nothing secret leaves this computer: only the list and the
# signature. Needs gh (logged in), ssh-keygen, python3.
set -euo pipefail
cd "$(dirname "$0")/../.."
RUN=${1:?"freigabe-geben.sh <build run id> [<ssh key> [<name>]]"}
KEY=${2:-$HOME/.ssh/id_ed25519}
NAME=${3:-${FREIGABE_NAME:-anas}}
[[ $RUN =~ ^[0-9]+$ ]] || { echo "FREIGABE: Lauf-Id nur aus Ziffern" >&2; exit 1; }
[ -r "$KEY" ] || { echo "FREIGABE: kein Schlüssel $KEY" >&2; exit 1; }
REPO=${FREIGABE_REPO:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT

read -r path branch concl sha < <(gh api "repos/$REPO/actions/runs/$RUN" -q '"\(.path) \(.head_branch) \(.conclusion) \(.head_sha)"')
[ "$path" = .github/workflows/deliver.yml ] && [ "$branch" = main ] && [ "$concl" = success ] \
  || { echo "FREIGABE: Lauf $RUN ist kein erfolgreicher Delivery-Bau auf main ($path $branch $concl)" >&2; exit 1; }
gh run download "$RUN" -R "$REPO" -n delivery-in -D "$W/rel"
(cd "$W/rel" && sha256sum -c --quiet SHA256SUMS) || { echo "FREIGABE: Prüfsummen des Baus stimmen nicht" >&2; exit 1; }
python3 - "$W/rel/ultar-build.json" "$sha" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
if m.get("commit") != sys.argv[2]:
    sys.exit("FREIGABE: ultar-build.json nennt einen anderen Commit als der Lauf")
for k in ("kind", "channel", "edition", "runtime", "apps", "model", "commit"):
    if m.get(k):
        print("  %-8s %s" % (k, m[k]))
PY
echo "  Dateien:"; (cd "$W/rel" && find . -type f -printf '    %P  %s Bytes\n' | sort)
read -r -p "Diese Lieferung signieren lassen? [ja/N] " answer
[ "$answer" = ja ] || { echo "FREIGABE: abgebrochen"; exit 1; }

FREIGABE_COMMIT=$sha bash tools/release/freigabe.sh liste "$W/rel" "$W/freigabe.txt" >/dev/null
bash tools/release/freigabe.sh zeichnen "$W/freigabe.txt" "$KEY" "$NAME" >/dev/null
tar -C "$W" -czf "$W/freigabe.tgz" freigabe.txt "freigabe.txt.$NAME.sig"
B64=$(base64 -w0 "$W/freigabe.tgz")
[ ${#B64} -lt 60000 ] || { echo "FREIGABE: Freigabe zu groß für eine Workflow-Eingabe (${#B64} Zeichen)" >&2; exit 1; }
KIND=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["kind"])' "$W/rel/ultar-build.json")
gh workflow run deliver.yml -R "$REPO" --ref main -f kind="$KIND" -f build_run="$RUN" -f freigabe="$B64"
echo "FREIGABE: Lauf gestartet (kind $KIND, Bau $RUN, Commit ${sha:0:12}) – in Actions die Umgebung ultar-release bestätigen."
