#!/usr/bin/env bash
# beelink-einschreiben.sh – schreibt in einem laufenden Linux (root, Firmware im Setup-Modus) db, dbx und KEK ein
# (docs/archiv/integration/secure-boot.md, "Beelink G1: enrolment as done on 2026-12-19").
#   beelink-einschreiben.sh sichern <dir>             vorher, im User-Modus: PK/KEK/db/dbx des Herstellers als .esl,
#                                                     jedes Zertifikat als <var>-<n>.cer, Namen auf dem Terminal
#   beelink-einschreiben.sh schreiben <enrol-dir> <sicherung-dir>
#        db  = <enrol-dir>/db.esl (Ultar-Lieferung, aus sb.sh enrol) + die Microsoft UEFI CA 2011 und 2023 der Sicherung
#              (ohne sie startet shim/Ubuntu nicht mehr; Windows-CAs werden nicht wieder eingetragen)
#        dbx = die gesicherte Sperrliste des Herstellers, KEK = <enrol-dir>/KEK.esl
# PK schreibt efi-updatevar ohne privaten Schluessel nicht ("Can't update variable without a key"): PK.cer auf die ESP
# legen und im Firmware-Menue eintragen (Expert Key Management -> Platform Key -> Update -> Datei,
# "Public Key Certificate"). Nur oeffentliche Zertifikatslisten; kein privater Schluessel auf dem Geraet.
# Braucht efitools, openssl, python3.
set -euo pipefail
die() { echo "SB-BEELINK: FEHLER ($*)" >&2; exit 1; }
V=/sys/firmware/efi/efivars
GG=8be4df61-93ca-11d2-aa0d-00e098032b8c
MS=77fa9abd-0359-4d32-bd60-28f4e78f784b   # Owner-GUID von Microsoft
# efivarfs liefert eine Variable nur in einem Lesezugriff: erst ganz lesen, dann zerlegen
setup_mode() { cat "$V/SetupMode-$GG" | od -An -tu1 | awk '{print $5}'; }

sichern() {
  local d=$1 v; mkdir -p "$d"
  for v in PK KEK db dbx; do efi-readvar -v "$v" -o "$d/$v.esl" >/dev/null 2>&1 || echo "SB-BEELINK: $v leer"; done
  python3 -I - "$d" <<'PY'
import os, struct, subprocess, sys, uuid
X509 = uuid.UUID('a5c059a1-94e4-4aa7-87b5-ab155c2bf072')
d = sys.argv[1]
for v in ('PK', 'KEK', 'db'):
    p = os.path.join(d, v + '.esl')
    if not os.path.exists(p):
        continue
    b, o, i = open(p, 'rb').read(), 0, 0
    while o + 28 <= len(b):
        t = uuid.UUID(bytes_le=b[o:o+16]); ls, hs, _ = struct.unpack_from('<III', b, o + 16)
        if t == X509:
            c = b[o+28+hs+16:o+ls]
            open(os.path.join(d, f'{v}-{i}.cer'), 'wb').write(c)
            s = subprocess.run(['openssl', 'x509', '-inform', 'DER', '-noout', '-subject'], input=c,
                               capture_output=True).stdout.decode().strip()
            print(v, i, s)
        o += ls; i += 1
PY
}

schreiben() {
  local e=$1 s=$2 f n
  [ "$(setup_mode)" = 1 ] || die "Firmware nicht im Setup-Modus"
  for f in db.esl KEK.esl; do [ -s "$e/$f" ] || die "$e/$f fehlt (sb.sh enrol)"; done
  [ -s "$s/dbx.esl" ] || die "$s/dbx.esl fehlt (erst: sichern)"
  local tmp; tmp=$(mktemp -d); trap 'rm -rf "$tmp"' RETURN
  n=0
  for f in "$s"/db-*.cer; do
    openssl x509 -inform DER -in "$f" -noout -subject | grep -Eq 'CN ?= ?Microsoft (Corporation )?UEFI CA 20(11|23)' || continue
    openssl x509 -inform DER -in "$f" -out "$tmp/ms$n.pem"        # cert-to-efi-sig-list liest nur PEM
    cert-to-efi-sig-list -g "$MS" "$tmp/ms$n.pem" "$tmp/ms$n.esl" >/dev/null; n=$((n + 1))
  done
  [ "$n" -ge 1 ] || die "keine Microsoft UEFI CA in der Sicherung - Ubuntu/shim wuerde nicht mehr starten"
  # nach jedem Schreiben setzt efivarfs die Variable unveraenderlich: vor jedem Schritt chattr -i
  unlock() { chattr -i "$V"/"$1"-* 2>/dev/null || true; }
  unlock db; efi-updatevar -e -f "$e/db.esl" db || die "db"
  for f in "$tmp"/ms*.esl; do unlock db; efi-updatevar -a -e -f "$f" db || die "db + $f"; done
  unlock dbx; efi-updatevar -e -f "$s/dbx.esl" dbx || die "dbx"
  unlock KEK; efi-updatevar -e -f "$e/KEK.esl" KEK || die "KEK"
  echo "SB-BEELINK: db (Ultar + $n Microsoft UEFI CA), dbx, KEK geschrieben; jetzt PK im Firmware-Menue"
  for f in KEK db; do efi-readvar -v "$f" | grep -E 'Subject:' -A1 | grep CN= | sed "s/^ */$f: /"; done
}

case "${1:-}" in
  sichern) [ $# = 2 ] || die "usage: sichern <dir>"; sichern "$2" ;;
  schreiben) [ $# = 3 ] || die "usage: schreiben <enrol-dir> <sicherung-dir>"; schreiben "$2" "$3" ;;
  *) sed -n 2,13p "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
