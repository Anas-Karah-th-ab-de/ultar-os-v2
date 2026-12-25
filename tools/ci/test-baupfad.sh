#!/usr/bin/env bash
# scripts/baupfad.sh: builds of one checkout go side by side, builds of two checkouts never – each sees the link of its
# own checkout from its start to its end. A stand-in for cargo notes start, link and end. Verdict: BAUPFAD-TEST: ALLES OK.
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
mkdir "$W/bin"
cat > "$W/bin/cargo" <<'C'
#!/usr/bin/env bash
wer=$(readlink "$ULTAR_BAUPFAD"); wer=${wer##*/}
echo "$(date +%s%N) an $wer $$" >> "$PROTOKOLL"
sleep 0.4
jetzt=$(readlink "$ULTAR_BAUPFAD"); jetzt=${jetzt##*/}
echo "$(date +%s%N) aus $wer $$ $jetzt" >> "$PROTOKOLL"
C
chmod +x "$W/bin/cargo"
for k in a b; do mkdir -p "$W/$k/scripts" "$W/$k/kiste"; cp scripts/baupfad.sh "$W/$k/scripts/"; done
export ULTAR_BAUPFAD="$W/verweis" PROTOKOLL="$W/protokoll" PATH="$W/bin:$PATH"
pids=()
for n in 1 2 3; do for k in a b; do
  ( source "$W/$k/scripts/baupfad.sh"; baupfad_cargo kiste build "$n" ) & pids+=($!)
done; done
for p in "${pids[@]}"; do wait "$p"; done
python3 -I - "$W/protokoll" <<'PY'
import sys
an, laufend, zugleich, falsch = 0, {}, 0, []
for z in sorted(open(sys.argv[1]).read().splitlines(), key=lambda z: int(z.split()[0])):
    f = z.split()
    if f[1] == "an":
        an += 1
        laufend[f[3]] = f[2]
        if len(set(laufend.values())) > 1:
            falsch.append("zwei Ausgecheckte zugleich")
        zugleich = max(zugleich, len(laufend))
    else:
        laufend.pop(f[3])
        if f[4] != f[2]:
            falsch.append(f"Verweis unter {f[2]} auf {f[4]} geändert")
if an != 6 or falsch or zugleich < 2:
    print(f"BAUPFAD-TEST: FEHLER (Bauten {an}, höchstens zugleich {zugleich}, {falsch[:2]})")
    sys.exit(1)
print(f"BAUPFAD-TEST: ALLES OK (6 Bauten, höchstens {zugleich} zugleich, nie zwei Ausgecheckte)")
PY
