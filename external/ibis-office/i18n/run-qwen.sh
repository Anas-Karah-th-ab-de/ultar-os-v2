#!/usr/bin/env bash
# Translates the missing or refused pieces with the Qwen agent of the developer PC (WSL; `claude-qwen` is a Windows command).
# Usage: run-qwen.sh <upstream i18n/en> <work on the Windows drive, e.g. /mnt/c/Users/…/ultar-office-i18n> [parallel=3]
set -u
here="$(cd "$(dirname "$0")" && pwd)"
en="$1"; work="$2"; parallel="${3:-3}"
mkdir -p "$work"
[ -n "$(ls "$work"/*.en.txt 2>/dev/null)" ] || python3 "$here/translate.py" split "$en" "$work"
cp "$here/AUFGABE.md" "$work/AUFGABE.md"
cd "$work" || exit 1
todo=$(python3 "$here/translate.py" check "$en" "$work" | awk '/^[a-z_]+\.[0-9]+ /{print $1}')
echo "$(echo "$todo" | grep -c .) pieces to translate"
one() {
  piece="$1"
  rm -f "$piece.ar.txt"
  cmd.exe /c claude-qwen -p --permission-mode acceptEdits "Lies AUFGABE.md im aktuellen Ordner und fuehre sie fuer das Stueck $piece aus." < /dev/null > "$piece.log" 2>&1
  [ -s "$piece.ar.txt" ] && echo "ok $piece" || echo "FEHLT $piece"
}
export -f one
echo "$todo" | grep . | xargs -P "$parallel" -I{} bash -c 'one {}'
python3 "$here/translate.py" check "$en" "$work" | tail -1
