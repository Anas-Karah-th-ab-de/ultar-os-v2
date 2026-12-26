#!/usr/bin/env bash
# Baut auf dem Baurechner das Paket der Geräteprüfung „Lebenszyklus“ aus EINEM Labor-Installationsmedium
# (docs/archiv/integration/installer-boot.md, „Life cycle on a device“):
#   paket.sh <labor-medium.img> <fassung> <ordner>
# Das Medium: make-vmware.sh INSTALLER_IMG=1 LABOR=1 LAB_ROLLBACK_INDEX=<fassung>; <fassung> mindestens die Untergrenze des
# Laders auf dem Prüfgerät (docs/STAND.md 1.1m) – paket.sh vergleicht sie mit dem Kern des Mediums.
# Ergebnis in <ordner>: stick-n.img und stick-n1.img (Medium der Fassung N und N+1, dazu die Partition ULTAR-PRUEF mit den
# Update-Bündeln n0 (N), n1 (N+1), defekt (N+2, ein Block nach dem Signieren geändert)), kern-n.efi, lebenslauf, paket.json.
# Alle installierten Kerne und Rettungsabbilder sind der Laborkern mit `ferntest` (das Gerät kommt nach einer Frist von
# selbst zurück); der Kern, der vom Stick startet, bleibt der des Mediums. Update-Schlüssel: Wegwerfschlüssel dieses
# Pakets; ebenso der für Modellpakete, dessen privater Teil als modell.pem beiliegt (vorbereiten.py installieren --modell).
# Nie veröffentlichen: Laborkern, offener Entwicklungsschlüssel, modell.pem.
# SB_DB=<Ordner mit db.key, db.crt>: jedes EFI-Programm des Pakets bekommt vor dem Ultar-Anhang Authenticode mit diesem
# Prüfschlüssel (nie der Schlüssel einer Lieferung) – für einen Lauf mit eingeschaltetem Secure Boot (docs/archiv/integration/secure-boot.md).
# KERN_FERNTEST=<efi>, BIN=<Ordner mit uupdate-sign, lebenslauf>, UVERITY_MK=<Programm>, VERBUND_PROBEN=<Archiv>: schon
# Gebautes nehmen.
# LABOR_KERN="xhci-irq …": der Laborkern bekommt diese Merkmale dazu – etwas, das ausgeliefert noch aus ist, am Gerät fahren.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "GERAET-PAKET: FEHLER ($*)"; exit 1; }
[ $# = 3 ] || { sed -n 2,14p "$0"; exit 2; }
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
MEDIUM=$(realpath "$1"); N=$2; OUT=$3
[[ "$N" =~ ^[0-9]+$ ]] || fail "Fassung: eine Zahl"
[ ! -e "$OUT" ] || fail "$OUT gibt es schon"
mkdir -p "$OUT/teile"; OUT=$(realpath "$OUT"); T=$OUT/teile
DEV=system/core/ultar-secure/keys/verity-dev.secret
if [ -z "${KERN_FERNTEST:-}" ]; then
  FERNTEST_LABOR=1 KERN_FEATURES="verity-labor ferntest${LABOR_KERN:+ $LABOR_KERN}" env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$T/bau.log" 2>&1 || { tail -20 "$T/bau.log"; fail "Laborkern"; }
  KERN_FERNTEST=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
fi
if [ -z "${BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu -p ultar-update -p ab-agent --bins >"$T/bau.log" 2>&1 || { tail -20 "$T/bau.log"; fail "Programme"; }
  BIN=${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release
fi
if [ -z "${UVERITY_MK:-}" ]; then
  cargo build --release -q -p ultar-verity --features werkzeug --bin uverity-mk || fail "uverity-mk"
  UVERITY_MK=${CARGO_TARGET_DIR:-target}/release/uverity-mk
fi
export UVERITY_MK
FERNTEST_LABOR=1 bash tools/release/check-kern-ferntest.sh "$KERN_FERNTEST" >/dev/null || fail "der Kern hat kein ferntest"
grep -aq "ULTAR-KENNUNG:FERNTEST=AN" "$KERN_FERNTEST" || fail "der Kern hat kein ferntest"

sb() { # <efi>: Authenticode, wenn verlangt
  [ -n "${SB_DB:-}" ] || return 0
  sbsign --key "$SB_DB/db.key" --cert "$SB_DB/db.crt" --output "$1.sb" "$1" >/dev/null 2>&1 && mv "$1.sb" "$1" &&
    sbverify --cert "$SB_DB/db.crt" "$1" >/dev/null 2>&1 || fail "Authenticode $1"
}
if [ -n "${SB_DB:-}" ]; then
  openssl x509 -in "$SB_DB/db.crt" -noout -subject | grep -qi laborator || fail "SB_DB: nur ein Prüfschlüssel (Name mit „laboratory“)"
fi
make -s -C kernel/ultar-kern/user dauerlast weckziel eigentmp avxtest grossdatei fdtest messtest || fail "dauerlast und Messprogramme"
# Verbund und Starter des Abbilds (geraet-verbund.sh, geraet-gegenstelle.sh): die Prüfungen selbst, ohne Programme daneben
[ -n "${VERBUND_PROBEN:-}" ] || { VERBUND_PROBEN=$T/verbund-proben.tgz; bash tools/kern-test/verbund-proben.sh "$VERBUND_PROBEN" || fail "Prüfungen des Verbunds"; }

# 1) Das Medium zerlegen
python3 - "$MEDIUM" "$T" "$N" <<'PY' || fail "Medium"
import os, sys
sys.path.insert(0, "tools/geraet-lebenszyklus")
import gemeinsam as g
medium, out, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
t = g.gpt(medium)
fassung = g.kernfassung(medium, "ultar-kernel")
if fassung != n:
    sys.exit(f"Kern des Mediums hat Fassung {fassung}, verlangt ist {n}: mit LAB_ROLLBACK_INDEX={n} bauen")
for name, datei in (("ULTAR-INSTALL", "install.fat"), ("ULTAR-EFI", "esp.fat"), ("ultar-compat", "system.ext4"), ("ultar-data", "data.ext4")):
    (at, size, _), = t[name]
    with open(medium, "rb") as f, open(os.path.join(out, datei), "wb") as o:
        f.seek(at)
        while size:
            b = f.read(min(size, 1 << 22))
            o.write(b); size -= len(b)
PY
# die Startpartition offen (auf dem Medium ist sie geparkt)
python3 - "$T/esp.fat" <<'PY'
import sys
f = open(sys.argv[1], "r+b"); b = f.read(1)[0]
if b in (0x14, 0x16): f.seek(0); f.write(bytes([b ^ 0xFF]))
PY
# nur das Dateisystem, ohne den Verity-Bereich dahinter
BLK=$(dumpe2fs -h "$T/system.ext4" 2>/dev/null | sed -n 's/^Block count: *//p'); BS=$(dumpe2fs -h "$T/system.ext4" 2>/dev/null | sed -n 's/^Block size: *//p')
[ -n "$BLK" ] && [ -n "$BS" ] || fail "Systemabbild"
truncate -s $((BLK * BS)) "$T/system.ext4"
for d in /usr/bin/uupdate /usr/bin/ultar-updated /bin/busybox /etc/ultar/update.conf; do
  debugfs -R "stat $d" "$T/system.ext4" 2>/dev/null | grep -q "Type: regular" || fail "im Systemabbild fehlt $d"
done
debugfs -R "cat /etc/ultar/update.conf" "$T/system.ext4" >"$T/update.conf" 2>/dev/null
wert() { sed -n "s/^$1=//p" "$T/update.conf" | head -1; }

# 2) Je Fassung System (Update-Schlüssel, update.conf), Kern, Rettungsabbild
"$BIN/uupdate-sign" keygen --secret "$T/release.secret" --public "$T/pruef.ed25519" --lang en >/dev/null || fail "Schlüssel"
# für Modellpakete vom Stick (5.14c, modell.py): Das Modell liegt auf dem Gerät, dort wird unterschrieben
(umask 077; openssl genpkey -algorithm ed25519 -out "$OUT/modell.pem" 2>/dev/null) || fail "Schlüssel für Modellpakete"
openssl pkey -in "$OUT/modell.pem" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n' >"$T/modell.ed25519"
grep -qxE '[0-9a-f]{64}' "$T/modell.ed25519" || fail "Schlüssel für Modellpakete"
V=$(wert version); IFS=. read -r A B C <<<"$V"
version() { echo "$A.$B.$((C + $1))"; } # n+0 = die Fassung des Mediums, dann fortlaufend
for i in 0 1 2; do
  S=$T/system-$i.ext4; IDX=$((N + i))
  cp "$T/system.ext4" "$S"
  sed -e "s/^version=.*/version=$(version $i)/" -e "s/^rollback_index=.*/rollback_index=$IDX/" "$T/update.conf" >"$T/update-$i.conf"
  printf '%s\n' "rm /etc/ultar/update.conf" "write $T/update-$i.conf /etc/ultar/update.conf" "sif /etc/ultar/update.conf uid 0" \
    "sif /etc/ultar/update.conf gid 0" "sif /etc/ultar/update.conf mode 0100644" "write $T/pruef.ed25519 /etc/ultar/update-keys/pruef.ed25519" \
    "sif /etc/ultar/update-keys/pruef.ed25519 uid 0" "sif /etc/ultar/update-keys/pruef.ed25519 gid 0" \
    "sif /etc/ultar/update-keys/pruef.ed25519 mode 0100644" "write $T/modell.ed25519 /etc/ultar/trusted-keys/lebenszyklus.ed25519" \
    "sif /etc/ultar/trusted-keys/lebenszyklus.ed25519 uid 0" "sif /etc/ultar/trusted-keys/lebenszyklus.ed25519 gid 0" \
    "sif /etc/ultar/trusted-keys/lebenszyklus.ed25519 mode 0100644" >"$T/befehle"
  debugfs -w -f "$T/befehle" "$S" >"$T/debugfs.log" 2>&1
  debugfs -R "cat /etc/ultar/update.conf" "$S" 2>/dev/null | cmp -s - "$T/update-$i.conf" || fail "update.conf der Fassung $IDX"
  debugfs -R "cat /etc/ultar/trusted-keys/lebenszyklus.ed25519" "$S" 2>/dev/null | cmp -s - "$T/modell.ed25519" || fail "Modellschlüssel der Fassung $IDX"
  e2fsck -fn "$S" >"$T/fsck.log" 2>&1 || { tail -5 "$T/fsck.log"; fail "Systemabbild $IDX"; }
  bash tools/release/mkverity.sh "$S" $IDX --sign-lab >/dev/null || fail "Verity $IDX"
  for r in kernel rescue; do
    cp "$KERN_FERNTEST" "$T/$r-$i.efi"; sb "$T/$r-$i.efi"
    "$UVERITY_MK" kern-sign --image "$T/$r-$i.efi" --role $r --version $IDX --key $DEV >/dev/null || fail "Startbild $r $IDX"
  done
done
# defekt: ein Block der Inode-Tabelle nach dem Signieren geändert – der Kern lehnt das Einhängen ab
AT=$(debugfs -R 'imap <2>' "$T/system-2.ext4" 2>/dev/null | sed -n 's/.*located at block \([0-9]*\), offset \(0x[0-9a-f]*\).*/\1 \2/p')
[ -n "$AT" ] || fail "Inode-Tabelle"
python3 - "$T/system-2.ext4" "$BS" $AT <<'PY'
import sys
at = int(sys.argv[3]) * int(sys.argv[2]) + int(sys.argv[4], 16) + 0x10
f = open(sys.argv[1], "r+b"); f.seek(at); b = f.read(1); f.seek(at); f.write(bytes([b[0] ^ 0x5a]))
PY

# 3) Bündel
JETZT=$(date +%s)
buendel() { # Nummer Name
  local M=$T/m-$1 K=$T/kernel-$1.efi S=$T/system-$1.ext4
  "$BIN/uupdate-sign" manifest --out "$M.txt" --version "$(version "$1")" --rollback-index $((N + $1)) --channel stable \
    --edition "$(wert edition)" --arch "$(wert arch)" --devices "$(wert device)" --min-version 0.0.1 \
    --notes-key update.notes.generic --created $((JETZT - 3600)) --expires $((JETZT + 30 * 86400)) --payload "kernel=$K" \
    --payload "system=$S:$("$UVERITY_MK" root --image "$S")" --lang en >/dev/null || fail "Manifest $2"
  "$BIN/uupdate-sign" sign --manifest "$M.txt" --key "$T/release.secret" --out "$M.sig" --lang en >/dev/null || fail "Signatur $2"
  "$BIN/uupdate-sign" bundle --signed "$M.sig" --out "$T/$2.uup" --payload "kernel=$K" --payload "system=$S" --lang en >/dev/null || fail "Bündel $2"
}
buendel 0 n0; buendel 1 n1; buendel 2 defekt

# 4) Sticks
MIB=$(($(du -cm "$T/n0.uup" "$T/n1.uup" "$T/defekt.uup" | tail -1 | cut -f1) + 96))
truncate -s "${MIB}M" "$T/pruef.fat"; mkfs.vfat -F 32 -n ULTAR-PRUEF "$T/pruef.fat" >/dev/null
mmd -i "$T/pruef.fat" ::/ultar-pruef
printf 'Ultar Lebenszyklus\n' >"$T/kennung"
mcopy -i "$T/pruef.fat" "$T/kennung" "$T/n0.uup" "$T/n1.uup" "$T/defekt.uup" ::/ultar-pruef/
# auch der Kern, der das Medium startet, kennt die Frist: ein Installationslauf ohne Bedienung kommt sonst nicht zurück
cp "$KERN_FERNTEST" "$T/start.efi"; sb "$T/start.efi"
mcopy -o -i "$T/install.fat" "$T/start.efi" ::/EFI/BOOT/BOOTX64.EFI || fail "Startkern des Mediums"
if [ -n "${SB_DB:-}" ]; then
  while read -r f; do # der Lader, überall, wo er auf der Startpartition liegt
    mcopy -o -n -i "$T/esp.fat" "$f" "$T/lader.efi" && cp "$T/lader.efi" "$OUT/lader-unsigniert.efi" && sb "$T/lader.efi" &&
      mcopy -o -i "$T/esp.fat" "$T/lader.efi" "$f" || fail "Lader $f"
  done < <(mdir -/ -b -i "$T/esp.fat" ::/ | grep -i '\.efi$' | grep -vi rescue)
  [ -f "$OUT/lader-unsigniert.efi" ] || fail "kein Lader auf der Startpartition"
fi
for i in 0 1; do
  cp "$T/esp.fat" "$T/esp-$i.fat"; mcopy -o -i "$T/esp-$i.fat" "$T/rescue-$i.efi" ::/EFI/ULTAR/RESCUE.EFI
  NAME=stick-n.img; [ $i = 0 ] || NAME=stick-n1.img
  python3 tools/kern-test/gptimg.py "$OUT/$NAME" "ULTAR-INSTALL:esp:$T/install.fat" "ULTAR-EFI:linux:$T/esp-$i.fat" \
    "ultar-kernel:raw:$T/kernel-$i.efi" "ultar-compat:linux:$T/system-$i.ext4" "ultar-data:linux:$T/data.ext4" \
    "ULTAR-PRUEF:linux:$T/pruef.fat" >/dev/null || fail "$NAME"
  python3 tools/release/esp-park.py "$OUT/$NAME" hide >/dev/null || fail "$NAME parken"
done
cp "$T/kernel-0.efi" "$OUT/kern-n.efi"; cp "$BIN/lebenslauf" kernel/ultar-kern/user/dauerlast "$OUT/"
mkdir -p "$OUT/proben"; (cd kernel/ultar-kern/user && cp weckziel eigentmp avxtest grossdatei fdtest messtest "$OUT/proben/")
gcc -O2 -static -o "$OUT/proben/schreibtempo" tools/kern-test/schreibtempo.c || fail "schreibtempo"
cp "$VERBUND_PROBEN" "$OUT/proben/verbund-proben.tgz"
rm -r "${OUT:?}/teile"
python3 - "$OUT" "$N" "$(git rev-parse HEAD 2>/dev/null || echo unbekannt)" <<'PY'
import hashlib, json, os, sys
out, n, commit = sys.argv[1:4]
def summe(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 22), b""): h.update(b)
    return h.hexdigest()
dateien = sorted(os.path.relpath(os.path.join(d, x), out) for d, _, namen in os.walk(out) for x in namen)
json.dump({"fassung": int(n), "commit": commit, "sha256": {x: summe(os.path.join(out, x)) for x in dateien}},
          open(os.path.join(out, "paket.json"), "w"), indent=1)
PY
echo "GERAET-PAKET: OK ($OUT, Fassung $N, $((N + 1)), defekt $((N + 2)); $(du -sh "$OUT" | cut -f1))"
