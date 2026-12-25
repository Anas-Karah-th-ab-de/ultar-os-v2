#!/usr/bin/env bash
# Baut die Sprachausgabe des Abbilds (OFFEN-PLAN 1.5) aus der unveränderten Quelle von eSpeak NG: ein festes Release, geprüft
# mit SHA-256, statisch gebunden (an wechselnder Adresse), mit den Stimmen für Arabisch, Deutsch und Englisch.
#   Aufruf: tools/sprachausgabe/baue-espeak.sh [ZIEL]      Vorgabe: out/sprachausgabe
#   ZIEL/bin/espeak-ng                das Programm: braucht keine Bibliothek und keine Datei, Laute und Wörterbücher sind darin
#   ZIEL/lizenzen/espeak-ng/          Lizenztexte, QUELLE.txt, dieses Skript und eingebaut.c
# eSpeak NG steht unter der GPL 3 oder neuer. Es läuft als eigenes Programm: Bildschirmleser und Sprachsteuerung geben ihm Text
# und bekommen Ton, nichts davon ist in ein Programm von Ultar gebunden (docs/technik/oberflaeche.md).
# Ohne MBROLA, libsonic, PulseAudio und Fäden: der Ton geht über den Tondienst. Braucht gcc, tar und curl; die Quelle wird in
# ESPEAK_LAGER aufgehoben (Vorgabe: out/lager), ein zweiter Bau braucht kein Netz.
set -euo pipefail
cd "$(dirname "$0")/../.."
EIGEN=(tools/sprachausgabe/baue-espeak.sh tools/sprachausgabe/eingebaut.c)
ZIEL=${1:-out/sprachausgabe}
LAGER=${ESPEAK_LAGER:-out/lager}
VERSION=1.52.0
SHA=bb4338102ff3b49a81423da8a1a158b420124b055b60fa76cfb4b18677130a23
QUELLE=https://github.com/espeak-ng/espeak-ng/archive/refs/tags/$VERSION.tar.gz
SPRACHEN=(ar de en)
STIMMEN=(sem/ar gmw/de gmw/en gmw/en-US)
DATEN=/pkg/espeak-ng/share/espeak-ng-data  # (nur der Name, unter dem das Programm seine eingebauten Teile kennt)

fehler() { echo "baue-espeak: $*" >&2; exit 1; }
mkdir -p "$LAGER" "$ZIEL"
ZIEL=$(cd "$ZIEL" && pwd)
STEMPEL="$VERSION $SHA $(cat "${EIGEN[@]}" | sha256sum | cut -d' ' -f1)"
if [ "$(cat "$ZIEL/stempel" 2>/dev/null)" = "$STEMPEL" ]; then echo "Sprachausgabe steht schon in $ZIEL"; exit 0; fi
ARCHIV=$LAGER/espeak-ng-$VERSION.tar.gz
if ! echo "$SHA  $ARCHIV" | sha256sum -c --quiet - 2>/dev/null; then
  curl -sSfL --retry 3 -o "$ARCHIV.neu" "$QUELLE" || fehler "die Quelle ist nicht zu holen: $QUELLE"
  echo "$SHA  $ARCHIV.neu" | sha256sum -c --quiet - || fehler "SHA-256 der Quelle falsch"
  mv "$ARCHIV.neu" "$ARCHIV"
fi
WERK=$(mktemp -d); trap 'rm -rf "$WERK"' EXIT
tar -xzf "$ARCHIV" -C "$WERK"
Q=$WERK/espeak-ng-$VERSION

# ---- das Programm: dieselben Teile wie in src/libespeak-ng/CMakeLists.txt, ohne die abgeschalteten -------------------------
mkdir -p "$WERK/bau" "$WERK/config"
cat > "$WERK/config/config.h" <<ENDE
#define HAVE_MKSTEMP 1
#define USE_ASYNC 0
#define USE_KLATT 1
#define USE_LIBPCAUDIO 0
#define USE_LIBSONIC 0
#define USE_MBROLA 0
#define USE_SPEECHPLAYER 0
#define PACKAGE_VERSION "$VERSION"
ENDE
TEILE=(common mnemonics error ieee80 compiledata compiledict dictionary encoding intonation langopts numbers phoneme phonemelist
  readclause setlengths soundicon spect ssml synthdata synthesize tr_languages translate translateword voices wavegen speech
  espeak_api klatt)
FLAGGEN=(-O2 -fPIE -fno-exceptions -fwrapv -fstack-protector-strong -D_FORTIFY_SOURCE=2 "-ffile-prefix-map=$WERK=."
  -DLIBESPEAK_NG_EXPORT=1 "-DPATH_ESPEAK_DATA=\"$DATEN\"" -I"$WERK/config" -I"$Q/src/include" -I"$Q/src/include/compat"
  -I"$Q/src/ucd-tools/src/include" -I"$Q/src/libespeak-ng")
uebersetze() { gcc "${FLAGGEN[@]}" -w -c "$1" -o "$WERK/bau/$2.o"; }
for t in "${TEILE[@]}"; do uebersetze "$Q/src/libespeak-ng/$t.c" "$t"; done
for t in "$Q"/src/ucd-tools/src/*.c; do uebersetze "$t" "ucd-$(basename "$t" .c)"; done
uebersetze "$Q/src/espeak-ng.c" haupt
BINDEN=(-static-pie -Wl,-z,relro,-z,now,-z,noexecstack -Wl,--build-id=none)
gcc "${BINDEN[@]}" -o "$WERK/werkzeug" "$WERK"/bau/*.o -lm  # liest seine Daten von der Platte: nur hier, um sie zu übersetzen

# ---- die Daten: Laute und Betonung aller Sprachen (ein Satz), Wörterbücher und Stimmen nur der drei -------------------------
S=$WERK/stamm; D=$S/espeak-ng-data  # (das Programm sucht die Lautquellen neben seinen Daten)
mkdir -p "$D/lang/sem" "$D/lang/gmw" "$D/voices"
cp -r "$Q/phsource" "$S/"
for s in "${STIMMEN[@]}"; do cp "$Q/espeak-ng-data/lang/$s" "$D/lang/$s"; done
E=(env -i "ESPEAK_DATA_PATH=$S" "$WERK/werkzeug")
(cd "$S/phsource" && "${E[@]}" --compile-intonations && "${E[@]}" --compile-phonemes) > "$WERK/daten.txt" 2>&1 ||
  { tail -5 "$WERK/daten.txt"; fehler "die Laute sind nicht zu übersetzen"; }
for s in "${SPRACHEN[@]}"; do
  (cd "$Q/dictsource" && "${E[@]}" --compile="$s") > "$WERK/daten.txt" 2>&1 ||
    { tail -5 "$WERK/daten.txt"; fehler "Wörterbuch $s"; }
  [ -s "$D/${s}_dict" ] || fehler "kein Wörterbuch $s"
done
rm -f "$D/phondata-manifest"

# ---- die Daten in das Programm: eine Tabelle der Namen, dazu die Bytes ---------------------------------------------------------
T=$WERK/tabelle.c; B=$WERK/inhalt.S; n=0
echo 'struct part { const char *name; const unsigned char *begin, *end; };' > "$T"
echo '.section .rodata' > "$B"
reihen="{\"$DATEN\", 0, 0},"
while IFS= read -r f; do
  if [ -d "$D/$f" ]; then reihen+=$'\n'"{\"$DATEN/$f\", 0, 0},"; continue; fi
  echo "extern const unsigned char b$n[], e$n[];" >> "$T"
  printf '.balign 16\n.globl b%s, e%s\nb%s: .incbin "%s"\ne%s: .byte 0\n' "$n" "$n" "$n" "$D/$f" "$n" >> "$B"
  reihen+=$'\n'"{\"$DATEN/$f\", b$n, e$n},"; n=$((n + 1))
done < <(cd "$D" && find . -mindepth 1 -printf '%P\n' | LC_ALL=C sort)
printf 'const struct part parts[] = {\n%s\n{0, 0, 0}};\n' "$reihen" >> "$T"
echo '.section .note.GNU-stack,"",%progbits' >> "$B"
gcc "${FLAGGEN[@]}" -Wall -c tools/sprachausgabe/eingebaut.c -o "$WERK/bau/eingebaut.o"
gcc -fPIE -c "$T" -o "$WERK/bau/tabelle.o"
gcc -c "$B" -o "$WERK/bau/inhalt.o"
ERSATZ=(stat fopen opendir readdir closedir setlocale time _dl_get_origin __getrlimit __getrlimit64)
gcc "${BINDEN[@]}" "${ERSATZ[@]/#/-Wl,--wrap=}" -o "$WERK/espeak-ng" "$WERK"/bau/*.o -lm
strip "$WERK/espeak-ng"
! readelf -d "$WERK/espeak-ng" | grep -q NEEDED || fehler "das Programm braucht eine Bibliothek"

A=$WERK/ausgabe; L=$A/lizenzen/espeak-ng
mkdir -p "$A/bin" "$L"
install -m 0755 "$WERK/espeak-ng" "$A/bin/espeak-ng"
cp "$Q"/COPYING* "${EIGEN[@]}" "$L/"
cat > "$L/QUELLE.txt" <<ENDE
eSpeak NG $VERSION, GPL-3.0-or-later (COPYING), Teile unter Apache-2.0, BSD-2-Clause und der Unicode-Lizenz.
Unveränderte Quelle: $QUELLE
SHA-256: $SHA
Gebaut mit dem beiliegenden Skript baue-espeak.sh; eingebaut.c legt die Sprachdaten in das Programm.

eSpeak NG $VERSION, GPL-3.0-or-later (COPYING), parts under Apache-2.0, BSD-2-Clause and the Unicode licence.
Unmodified source: $QUELLE
SHA-256: $SHA
Built with the enclosed script baue-espeak.sh; eingebaut.c puts the data of the languages into the program.
ENDE

# ---- es spricht wirklich, ohne eine Datei: jede Sprache gibt Ton von mindestens einer halben Sekunde ------------------------
sprich() { printf '%s\n' "$2" | env -i "$A/bin/espeak-ng" -v "$1" --stdin --stdout 2>/dev/null | wc -c; }
for probe in "ar|مرحبا بك في نظام أولتار" "de|Guten Tag, dies ist Ultar" "en-us|Good morning, this is Ultar"; do
  bytes=$(sprich "${probe%%|*}" "${probe#*|}")
  [ "$bytes" -gt 22050 ] || fehler "${probe%%|*}: kein Ton ($bytes Bytes)"
done
[ "$(sprich fr "Bonjour" || true)" -lt 1000 ] || fehler "eine Sprache ist da, die nicht dazugehört"
rm -rf "${ZIEL:?}"/{bin,share,lizenzen,stempel}
cp -r "$A"/. "$ZIEL/"
echo "$STEMPEL" > "$ZIEL/stempel"
echo "Sprachausgabe in $ZIEL: Programm $(stat -c %s "$ZIEL/bin/espeak-ng") Bytes, darin $n Teile der Sprachen"
