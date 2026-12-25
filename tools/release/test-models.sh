#!/bin/bash
# Probe der Lieferung `models` (modell-holen.py gegen einen Ersatz für Hugging Face, ultar-modelpack sign-ext und stick,
# gh-deliver.py index models mit und ohne Teile, model-stick.sh, Installation vom Stick und vom Server) mit einem
# Wegwerf-Schlüssel statt des Store-Schlüssels. Braucht target/release/ultar-modelpack
# (cargo build --release -p ultar-modelpack --features net) und openssl. Aufruf aus der Wurzel des Repos.
set -eu
MP=${ULTAR_MODELPACK:-$PWD/target/release/ultar-modelpack}
T=$(mktemp -d); PIDS=()
trap 'for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$T"' EXIT
fail() { echo "TEST-MODELS: FEHLER: $*" >&2; exit 1; }
mkdir -p "$T/keys" "$T/trust" "$T/src" "$T/pack" "$T/rel" "$T/m"
openssl genpkey -algorithm ed25519 -out "$T/keys/store.pem" 2>/dev/null
PUB=$(openssl pkey -in "$T/keys/store.pem" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n' | sed 's/^302a300506032b6570032100//')
echo "$PUB" >"$T/store.ed25519"
chmod 700 "$T/trust"; echo "$PUB" >"$T/trust/test.ed25519"; chmod 600 "$T/trust/test.ed25519"
{ printf GGUF; head -c 3000000 /dev/urandom; } >"$T/src/mini.gguf"
printf 'abcd' >"$T/src/mini.gguf.mtp-vocab"
"$MP" make "$T/pack" --id mini --tier gross --version 1 --ram-mb 100 --gpu vulkan --name-ar a --name-en b \
  --file "chat=$T/src/mini.gguf=Apache-2.0" --file "mtp-subset=$T/src/mini.gguf.mtp-vocab=Apache-2.0" >/dev/null
cp "$T/pack/mini.modelpack.toml" "$T/rel/"
S=tools/release/secret-signer.sh
# Signieren mit dem Signierprogramm der Lieferung; ein anderer als der erwartete Schlüssel wird abgelehnt
echo 00 >"$T/wrong"
! ULTAR_KEY_DIR=$T/keys "$MP" sign-ext "$T/rel/mini.modelpack.toml" --signer $S --expect "$T/wrong" 2>/dev/null \
  || fail "falscher Schlüssel angenommen"
ULTAR_KEY_DIR=$T/keys "$MP" sign-ext "$T/rel/mini.modelpack.toml" --signer $S --expect "$T/store.ed25519" >/dev/null
"$MP" verify "$T/rel/mini.modelpack.toml" --trusted "$T/trust" >/dev/null || fail "Signatur"
# Index des Releases: nur Manifest und Signatur
cp "$T/rel/mini.modelpack.toml" "$T/rel/mini.modelpack.toml.sig" "$T/m/"
python3 -I tools/release/gh-deliver.py index models "$T/m" "$T/out" --commit test >/dev/null
python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["kind"]=="models" and d["tag"]=="models-mini-1", d; assert sorted(d["files"])==["ultar-models/mini.modelpack.toml","ultar-models/mini.modelpack.toml.sig"], d' \
  "$T/out/ultar-delivery.json" || fail "Index"
# Stick, Finden, Installieren: gleiche Bytes
ULTAR_MODELPACK=$MP ULTAR_TRUSTED=$T/trust sh tools/release/model-stick.sh "$T/rel/mini.modelpack.toml" "$T/src" "$T/stick" \
  2>/dev/null | grep -q '^pack mini 1 gross' || fail "Stick nicht gefunden"
"$MP" install "$T/stick/ultar-models/mini.modelpack.toml" --from "$T/stick/ultar-models" --to "$T/root" \
  --trusted "$T/trust" >/dev/null 2>&1 || fail "Installation"
cmp -s "$T/root/llm/mini.gguf" "$T/src/mini.gguf" && cmp -s "$T/root/llm/mini.gguf.mtp-vocab" "$T/src/mini.gguf.mtp-vocab" \
  || fail "installierte Dateien"
# eine veränderte Datei kommt nicht auf den Stick
printf 'abce' >"$T/src/mini.gguf.mtp-vocab"
! ULTAR_MODELPACK=$MP sh tools/release/model-stick.sh "$T/rel/mini.modelpack.toml" "$T/src" "$T/stick2" 2>/dev/null \
  || fail "veränderte Datei angenommen"
[ ! -e "$T/stick2/ultar-models/mini.modelpack.toml" ] || fail "Manifest trotz Fehler auf dem Stick"

# --- der ganze Weg ohne Stick: holen → schneiden → signieren → Release mit Teilen → Gerät holt vom Server --------
export ULTAR_MODELPACK=$MP ULTAR_MODELL_PAUSE=0
hf() { # <variable für die Adresse> <weitere Optionen…>
  local var=$1 port=$T/port-$RANDOM; shift
  python3 -I tools/release/fake-huggingface.py "$T/hf" "$port" "$@" >/dev/null 2>"$port.log" </dev/null &
  PIDS+=($!)
  for _ in $(seq 50); do [ -s "$port" ] && break; sleep 0.1; done
  [ -s "$port" ] || fail "fake-huggingface.py startet nicht"
  printf -v "$var" 'http://127.0.0.1:%s' "$(cat "$port")"
}
mkdir -p "$T/hf/wer/chat-GGUF" "$T/hf/wer/hoeren" "$T/hf/store" "$T/q"
# ein winziges GGUF mit general.license
python3 -c 'import os,struct,sys
def t(s): return struct.pack("<Q",len(s))+s
kopf=b"GGUF"+struct.pack("<IQQ",3,0,2)
for k,v in ((b"general.name",b"Mini"),(b"general.license",sys.argv[2].encode())): kopf+=t(k)+struct.pack("<I",8)+t(v)
open(sys.argv[1],"wb").write(kopf+os.urandom(70000000))' "$T/hf/wer/chat-GGUF/mini-q4.gguf" apache-2.0
head -c 900000 /dev/urandom >"$T/hf/wer/hoeren/ggml-base.bin"
cat >"$T/q/klein-mini.quelle.toml" <<'Q'
id = "klein-mini"
tier = "klein"
version = "2026.12.24"
ram_mb = 100
part_mb = 64
[name]
ar = "ن"
en = "Mini"
de = "Mini"

[[datei]]
role = "chat"
repo = "wer/chat-GGUF"
path = "mini-q4.gguf"
licence = "Apache-2.0"

[[datei]]
role = "stt"
repo = "wer/hoeren"
path = "ggml-base.bin"
licence = "Apache-2.0"
Q
Q=$T/q/klein-mini.quelle.toml HOLEN=(python3 -I tools/release/modell-holen.py)
hf HF --break 9000000
abgelehnt() { # <was> <grund> <befehl…>
  local was=$1 grund=$2; shift 2
  if "$@" >"$T/nein.log" 2>&1; then fail "angenommen: $was"; fi
  grep -q -- "$grund" "$T/nein.log" || { cat "$T/nein.log" >&2; fail "$was: anderer Grund als \"$grund\""; }
}
abgelehnt "Quelle ohne festgehaltene Fassung" "festlegen" env ULTAR_MODELLQUELLE="$HF" "${HOLEN[@]}" holen "$Q" "$T/w0" "$T/p0"
ULTAR_MODELLQUELLE=$HF "${HOLEN[@]}" festlegen "$Q" >/dev/null || fail "festlegen"
# der Anbieter bricht nach je 9 MB ab: fortgesetzt; gleiche Bytes, drei Teile
ULTAR_MODELLQUELLE=$HF "${HOLEN[@]}" holen "$Q" "$T/w1" "$T/p1" >"$T/holen.log" || { cat "$T/holen.log" >&2; fail "holen"; }
cmp -s "$T/w1/mini-q4.gguf" "$T/hf/wer/chat-GGUF/mini-q4.gguf" || fail "geholte Datei"
[ "$(find "$T/p1" -type f | wc -l)" = 4 ] || fail "Manifest und drei Teile erwartet"
hf MIT --licence mit
abgelehnt "andere Lizenz beim Anbieter" "Lizenz beim Anbieter 'mit'" env ULTAR_MODELLQUELLE="$MIT" "${HOLEN[@]}" holen "$Q" "$T/w2" "$T/p2"
sed 's/^licence = .*/licence = "MIT"/' "$Q" >"$T/w2q"; mkdir -p "$T/q2"; mv "$T/w2q" "$T/q2/klein-mini.quelle.toml"
abgelehnt "andere Lizenz im Modell" "im Modell steht die Lizenz" env ULTAR_MODELLQUELLE="$MIT" "${HOLEN[@]}" holen "$T/q2/klein-mini.quelle.toml" "$T/w3" "$T/p3"
sed 's/^licence = .*/licence = "gemma"/' "$Q" >"$T/q2/klein-mini.quelle.toml"
abgelehnt "eine nicht erlaubte Lizenz" "nicht erlaubt" "${HOLEN[@]}" holen "$T/q2/klein-mini.quelle.toml" "$T/w4" "$T/p4"
abgelehnt "ein zu großes Paket" "auf den Stick" env ULTAR_MODELL_MAX_GB=0.05 "${HOLEN[@]}" holen "$Q" "$T/w5" "$T/p5"
abgelehnt "eine unverschlüsselte Quelle" "nur https" env ULTAR_MODELLQUELLE=http://example.org "${HOLEN[@]}" holen "$Q" "$T/w6" "$T/p6"
printf x >>"$T/hf/wer/hoeren/ggml-base.bin"
abgelehnt "eine beim Anbieter ersetzte Datei" "groesser als festgehalten\|nicht die festgehaltene" env ULTAR_MODELLQUELLE="$HF" "${HOLEN[@]}" holen "$Q" "$T/w7" "$T/p7"

M=klein-mini.modelpack.toml; mkdir -p "$T/m2"
ULTAR_KEY_DIR=$T/keys "$MP" sign-ext "$T/p1/$M" --signer $S --expect "$T/store.ed25519" >/dev/null
mv "$T/p1/$M.sig" "$T/m2/"; cp "$T/p1/$M" "$T/m2/"
IDX=(python3 -I tools/release/gh-deliver.py index models "$T/m2")
"${IDX[@]}" "$T/out2" --commit test --parts "$T/p1" >/dev/null || fail "Index mit Teilen"
FEHLT=$(find "$T/p1" -type f -regextype posix-extended -regex '.*/[0-9a-f]{64}' | head -1); mv "$FEHLT" "$T/teil"
abgelehnt "ein fehlender Teil" "is missing" "${IDX[@]}" "$T/out3" --commit test --parts "$T/p1"
printf x >"$FEHLT"; abgelehnt "ein veränderter Teil" "has other bytes" "${IDX[@]}" "$T/out4" --commit test --parts "$T/p1"
# was das Portal ausliefert: jede Datei des Index unter ihrem Pfad, dazu die Liste der Manifeste; das Gerät holt es
python3 -c 'import json,os,shutil,sys
out,ziel=sys.argv[1:]; d=json.load(open(out+"/ultar-delivery.json")); assert d["models"]["complete"], d["models"]
os.makedirs(ziel+"/ultar-models")
for pfad,e in d["files"].items(): shutil.copyfile(out+"/"+e["asset"], ziel+"/"+pfad)
open(ziel+"/ultar-models/packs.txt","w").write(d["models"]["id"]+".modelpack.toml\n")' "$T/out2" "$T/hf/store" || fail "Auslieferung"
"$MP" fetch klein-mini --server "$HF/store" --to "$T/geraet" --trusted "$T/trust" >/dev/null || fail "Gerät holt vom Server"
cmp -s "$T/geraet/llm/mini-q4.gguf" "$T/w1/mini-q4.gguf" && cmp -s "$T/geraet/voice/ggml-base.bin" "$T/w1/ggml-base.bin" \
  || fail "vom Server installierte Dateien"
mkdir -p "$T/fremd"; chmod 700 "$T/fremd"
abgelehnt "ein Paket, dessen Schlüssel das Gerät nicht kennt" "no signed pack" \
  "$MP" fetch klein-mini --server "$HF/store" --to "$T/geraet2" --trusted "$T/fremd"
# --- modelle.py: Probe eines Servers, Netzrecht des Dienstes an und aus, Quellen festlegen --------------------------
MO=(python3 -I tools/release/modelle.py)
hf GANZ
"${MO[@]}" probe "$GANZ/store" --trusted "$T/trust" | grep -q '^MODELLE: OK 1 Paket(e), 3 Teil(e)' || fail "Probe des Servers"
abgelehnt "ein Server mit fremder Unterschrift" "keine Unterschrift" "${MO[@]}" probe "$GANZ/store" --trusted "$T/fremd"
abgelehnt "eine unverschlüsselte Adresse" "nur eine https-Adresse" "${MO[@]}" probe http://example.org/store
hf OHNE --no-range
abgelehnt "ein Server ohne Range" "Antwort 200" "${MO[@]}" probe "$OHNE/store"
hf WEITER --redirect
abgelehnt "ein Server, der umleitet" "Umleitungen folgt das Geraet nicht" "${MO[@]}" probe "$WEITER/store"
W=$T/wurzel; D=rootfs/etc/ultar/services/modeld.toml; L=system/core/ultar-init/tests/shipped_services.rs
for f in "$D" "$L"; do mkdir -p "$W/$(dirname "$f")"; cp "$f" "$W/$f"; done
abgelehnt "Einschalten ohne bestandene Probe" "Antwort 404" env ULTAR_WURZEL="$W" "${MO[@]}" an "$GANZ/leer"
cmp -s "$D" "$W/$D" && cmp -s "$L" "$W/$L" || fail "geändert trotz Fehler"
ULTAR_WURZEL=$W "${MO[@]}" an "$GANZ/store" --trusted "$T/trust" | grep -q '^MODELLE: AN' || fail "Einschalten"
grep -q "^    \"--server\", \"$GANZ/store\",\$" "$W/$D" && grep -q '^netz = "an"$' "$W/$D" && grep -q '("modeld", ' "$W/$L" \
  || fail "Netz und Adresse in der Dienstdatei"
abgelehnt "zweimal eingeschaltet" "schon eine Adresse" env ULTAR_WURZEL="$W" "${MO[@]}" an "$GANZ/store"
ULTAR_WURZEL=$W "${MO[@]}" aus >/dev/null && cmp -s "$D" "$W/$D" && cmp -s "$L" "$W/$L" || fail "Ausschalten nimmt nicht alles zurück"
mkdir -p "$W/tools/release/models" "$T/hf/unsloth/Qwen3-1.7B-GGUF" "$T/hf/ggerganov/whisper.cpp"
cp "$T/w1/mini-q4.gguf" "$T/hf/unsloth/Qwen3-1.7B-GGUF/Qwen3-1.7B-Q4_K_M.gguf"; cp "$T/w1/ggml-base.bin" "$T/hf/ggerganov/whisper.cpp/"
abgelehnt "eine andere Lizenz als vereinbart" "Lizenz beim Anbieter" \
  env ULTAR_WURZEL="$W" ULTAR_MODELLQUELLE="$GANZ" "${MO[@]}" quellen klein  # der Ersatz nennt überall Apache-2.0, whisper ist MIT
grep -q '^repo = "unsloth/Qwen3-1.7B-GGUF"$' "$W/tools/release/models/klein-qwen3-1.7b.quelle.toml" || fail "Quelle der Stufe klein"
# was die Stufen liefern, ist auch das, was das Gerät empfiehlt: dieselbe Datei, dieselbe Ablage
python3 -I - tools/release/modelle.py system/services/ultar-llm/src/models/catalog.rs <<'P' || fail "Stufen und Katalog nennen verschiedene Modelle"
import re, runpy, sys
stufen = runpy.run_path(sys.argv[1])["STUFEN"]
katalog = re.findall(r'hf_repo: "([^"]+)",\s+hf_file: "([^"]+)"', open(sys.argv[2], encoding="utf-8").read())
fehlt = [d[1:3] for s in stufen.values() for d in s[3] if d[0] == "chat" and tuple(d[1:3]) not in katalog]
sys.exit(f"nicht im Katalog: {fehlt}" if fehlt or len(stufen) != 2 else 0)
P
echo "TEST-MODELS: OK"
