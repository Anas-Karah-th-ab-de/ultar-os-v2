#!/bin/bash
# Probe der Lieferung `models` (ultar-modelpack sign-ext und stick, gh-deliver.py index models, model-stick.sh,
# Installation) mit einem Wegwerf-Schlüssel statt des Store-Schlüssels. Braucht target/release/ultar-modelpack
# (cargo build --release -p ultar-modelpack) und openssl. Aufruf aus der Wurzel des Repos.
set -eu
MP=${ULTAR_MODELPACK:-$PWD/target/release/ultar-modelpack}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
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
echo "TEST-MODELS: OK"
