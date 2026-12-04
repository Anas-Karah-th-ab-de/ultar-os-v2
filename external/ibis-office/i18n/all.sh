#!/usr/bin/env bash
# The whole Arabic run on a build server: translate what is missing with the local model, join, report.
# Usage: all.sh <upstream source tree> <work>          result: <this folder>/ar/*.tsv
set -u
here="$(cd "$(dirname "$0")" && pwd)"
en="$1/crates/ibis-office-base/i18n/en"; work="$2"
for owner in shell menu_planned fix docx xlsx pptx medical; do
  python3 "$here/run-local.py" "$en" "$work" --only "$owner"
done
python3 "$here/translate.py" check "$en" "$work" | tail -1
python3 "$here/translate.py" join "$en" "$work" "$here/ar"
