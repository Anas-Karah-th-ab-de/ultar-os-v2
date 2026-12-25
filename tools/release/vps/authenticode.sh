# shellcheck shell=sh
# Authenticode (UEFI Secure Boot, db key) of the release's start images on the release server
# (docs/archiv/integration/secure-boot.md, "Release chain"; PRE-PRODUCTION-REMEDIATION-PLAN 2.1 and 2.5, audit B-07, B-11).
# Sourced by sign-verity.sh (". authenticode.sh") and by its test (tools/release/test-authenticode.sh); not a program
# of its own. Nothing is built here: the builder delivers the images, this only signs them. Needs sbsign and sbverify
# (sbsigntool), openssl, GNU dd/head/stat; mtools for the installation medium.
#
# Order (docs/archiv/integration/boot-ab.md, "Start-image signature"): Authenticode FIRST, then the 256-byte start-image
# trailer (uverity-mk kern-sign) behind the signed PE image. The trailer then covers the certificate table, and the
# loader hands the firmware exactly the signed PE image (pe::image_len counts the certificate table). The other
# order breaks the start: sbsign hashes the trailer as image data and puts the certificate table behind it, the loader
# finds no trailer any more (kern-check: truncated). sb_file and sb_part therefore refuse an image that has data
# behind it (uverity-mk kern-len: after=data) or carries Authenticode already (authenticode=yes).
#
# The db key – never the update key, never PK or KEK (those stay offline):
#   SB_DB_KEY    default /var/lib/ultar-sign/sb/db.key: a PEM key ENCRYPTED with a passphrase (an unencrypted key is
#                refused, B-11), or a PKCS#11 URI "pkcs11:…" (smartcard or HSM token through the openssl engine
#                pkcs11 of libengine-pkcs11-openssl; SB_PKCS11_MODULE names the token's PKCS#11 module, e.g.
#                /usr/lib/x86_64-linux-gnu/opensc-pkcs11.so; the PIN in the URI as pin-source=file:… or asked).
#                Needs OpenSSL 3: OpenSSL 4 removed engines, a token key is refused there with that reason
#                Or "ext:<name>": the key stays in a key service (AWS KMS in the GitHub delivery, docs/archiv/integration/delivery.md);
#                ultar-sb-sign (tools/ultar-sb-sign; ULTAR_SB_SIGN, default /usr/local/lib/ultar-sign/ultar-sb-sign) builds
#                the Authenticode signature itself and has only the digest signed by the program in ULTAR_SIGNER – no
#                OpenSSL engine, works with OpenSSL 3 and 4
#   SB_DB_CERT   default /var/lib/ultar-sign/sb/db.crt: its certificate, the one enrolled as db on the devices; a
#                laboratory or development certificate (tools/secureboot/sb.sh lab-keys) is refused
#   passphrase:  SB_PASS_FILE, else $CREDENTIALS_DIRECTORY/ultar-sb-db-pass (systemd credential of the portal's agent),
#                else asked on the terminal by openssl. The key is decrypted once per run into a private directory
#                (on /dev/shm when there) and removed by sb_close.
# Functions: sb_open, sb_close, sb_file <mk> <file>, sb_part <mk> <disk> <part>, sb_fat <mk> <disk> <part> <path>,
# sb_check <mk> <file> [--part <name>], sb_medium <mk> <disk>, sb_medium_check <mk> <disk>.

sb_fail() { echo "AUTHENTICODE: FEHLER ($*)" >&2; exit 1; }

sb_open() {
  for t in sbsign sbverify openssl dd head stat; do command -v "$t" >/dev/null || sb_fail "$t missing (apt install sbsigntool openssl)"; done
  SB_KEY_IN=${SB_DB_KEY:-/var/lib/ultar-sign/sb/db.key}
  SB_CRT=${SB_DB_CERT:-/var/lib/ultar-sign/sb/db.crt}
  [ -r "$SB_CRT" ] || sb_fail "no Secure Boot db certificate $SB_CRT (docs/archiv/integration/secure-boot.md, release keys)"
  SB_SUBJ=$(openssl x509 -in "$SB_CRT" -noout -subject 2>/dev/null) || sb_fail "$SB_CRT is not a certificate"
  case "$SB_SUBJ" in
  *[Ll]aborator*|*[Dd]evelopment*) sb_fail "$SB_CRT is a laboratory key ($SB_SUBJ); a release is signed with the release db key" ;;
  esac
  if [ -z "${SB_TMP:-}" ]; then
    if [ -d /dev/shm ] && [ -w /dev/shm ]; then SB_TMP=/dev/shm; else SB_TMP=${TMPDIR:-/tmp}; fi
  fi
  SB_DIR=$(mktemp -d "$SB_TMP/ultar-sb.XXXXXX") || sb_fail "no private directory in $SB_TMP"
  chmod 0700 "$SB_DIR"
  SB_ENGINE=
  case "$SB_KEY_IN" in
  ext:*)
    SB_ENGINE=ext; SB_KEY=$SB_KEY_IN
    SB_TOOL=${ULTAR_SB_SIGN:-/usr/local/lib/ultar-sign/ultar-sb-sign}
    [ -x "$SB_TOOL" ] || { sb_close; sb_fail "ultar-sb-sign missing ($SB_TOOL; tools/ultar-sb-sign) for the key $SB_KEY_IN"; }
    [ -n "${ULTAR_SIGNER:-}" ] || { sb_close; sb_fail "ULTAR_SIGNER is not set (the signer program for $SB_KEY_IN)"; }
    ;;
  pkcs11:*)
    SB_ENGINE=pkcs11; SB_KEY=$SB_KEY_IN
    # OpenSSL 4 has no engines any more (`openssl version -e` is gone with them; Ubuntu 26.10, device check
    # HW-5f70e717 C1): say so, the hint below would send the reader to a package that cannot help there
    openssl version -e >/dev/null 2>&1 || { sb_close; sb_fail "PKCS#11: this $(openssl version 2>/dev/null | cut -d' ' -f1-2) has no engines; a token signs through the engine pkcs11 of OpenSSL 3 (sign on the release server)"; }
    sb_engine_conf "$SB_DIR" || { sb_close; sb_fail "PKCS#11: set SB_PKCS11_MODULE to the token's module (and install libengine-pkcs11-openssl)"; }
    ;;
  *)
    [ -r "$SB_KEY_IN" ] || sb_fail "no Secure Boot db key $SB_KEY_IN (docs/archiv/integration/secure-boot.md, release keys)"
    if ! grep -q -e '-----BEGIN ENCRYPTED PRIVATE KEY-----' -e '^Proc-Type: 4,ENCRYPTED' "$SB_KEY_IN"; then
      sb_close
      sb_fail "$SB_KEY_IN is not encrypted with a passphrase; a release db key is (B-11, tools/secureboot/sb.sh keys)"
    fi
    sb_pass=${SB_PASS_FILE:-}
    if [ -z "$sb_pass" ] && [ -n "${CREDENTIALS_DIRECTORY:-}" ] && [ -r "$CREDENTIALS_DIRECTORY/ultar-sb-db-pass" ]; then
      sb_pass=$CREDENTIALS_DIRECTORY/ultar-sb-db-pass
    fi
    SB_KEY=$SB_DIR/db.key
    if [ -n "$sb_pass" ]; then
      (umask 077; openssl pkey -in "$SB_KEY_IN" -passin "file:$sb_pass" -out "$SB_KEY" 2>/dev/null) \
        || { sb_close; sb_fail "cannot open $SB_KEY_IN with the passphrase of $sb_pass"; }
    else
      (umask 077; openssl pkey -in "$SB_KEY_IN" -out "$SB_KEY") || { sb_close; sb_fail "cannot open $SB_KEY_IN"; }
    fi
    # the key must be the certificate's
    k=$(openssl pkey -in "$SB_KEY" -pubout 2>/dev/null) && c=$(openssl x509 -in "$SB_CRT" -noout -pubkey 2>/dev/null) \
      && [ "$k" = "$c" ] || { sb_close; sb_fail "$SB_KEY_IN does not belong to $SB_CRT"; }
    ;;
  esac
}

# sb_engine_conf <dir>: an openssl configuration that loads AND initialises the engine pkcs11 with the module
# SB_PKCS11_MODULE (sbsign only names the engine; an engine it finds uninitialised crashes in RSA_sign, sbsigntool
# 0.9.4 with libengine-pkcs11-openssl 0.4.12, seen 2026-12-08); exported as OPENSSL_CONF
sb_engine_conf() {
  [ -n "${SB_PKCS11_MODULE:-}" ] && [ -r "$SB_PKCS11_MODULE" ] || return 1
  sb_edir=$(openssl version -e | sed -n 's/^ENGINESDIR: "\(.*\)"$/\1/p')
  [ -r "$sb_edir/pkcs11.so" ] || return 1
  printf '%s\n' 'openssl_conf = openssl_init' '[openssl_init]' 'engines = engine_section' '[engine_section]' \
    'pkcs11 = pkcs11_section' '[pkcs11_section]' 'engine_id = pkcs11' "dynamic_path = $sb_edir/pkcs11.so" \
    "MODULE_PATH = $SB_PKCS11_MODULE" 'init = 1' >"$1/openssl.cnf"
  OPENSSL_CONF=$1/openssl.cnf; export OPENSSL_CONF
}

sb_close() {
  [ -n "${SB_DIR:-}" ] && rm -rf "$SB_DIR"
  SB_DIR=
}

# sb_sign_pe <in> <out>: Authenticode with the db key, checked with its certificate
sb_sign_pe() {
  if [ "$SB_ENGINE" = ext ]; then
    "$SB_TOOL" authenticode --in "$1" --out "$2" --cert "$SB_CRT" --key "$SB_KEY" >"$SB_DIR/sbsign.log" 2>&1
  elif [ -n "$SB_ENGINE" ]; then
    sbsign --engine "$SB_ENGINE" --key "$SB_KEY" --cert "$SB_CRT" --output "$2" "$1" >"$SB_DIR/sbsign.log" 2>&1
  else
    sbsign --key "$SB_KEY" --cert "$SB_CRT" --output "$2" "$1" >"$SB_DIR/sbsign.log" 2>&1
  fi || { cat "$SB_DIR/sbsign.log" >&2; sb_fail "sbsign $1"; }
  sbverify --cert "$SB_CRT" "$2" >/dev/null 2>&1 || sb_fail "sbverify $2"
}

# sb_state <mk> <file> [--part <name>]: sets SB_LEN, SB_AUTH (yes|no), SB_AFTER (end|zero|data)
sb_state() {
  sb_mk=$1; shift
  sb_info=$("$sb_mk" kern-len --image "$@") || sb_fail "$1: no PE image"
  SB_LEN=${sb_info%% *}
  case "$sb_info" in *authenticode=yes*) SB_AUTH=yes ;; *) SB_AUTH=no ;; esac
  case "$sb_info" in *after=end*) SB_AFTER=end ;; *after=zero*) SB_AFTER=zero ;; *) SB_AFTER=data ;; esac
}

# sb_ready <what>: refuses an image that must not get Authenticode now
sb_ready() {
  [ "$SB_AUTH" = no ] || sb_fail "$1 carries Authenticode already (signed twice?)"
  [ "$SB_AFTER" != data ] || sb_fail "$1 has data behind its PE image (a start-image signature?): Authenticode comes before it"
}

# sb_file <mk> <file>: Authenticode of a file in place; a zeroed place behind the image is dropped (kern-sign appends
# the trailer afterwards)
sb_file() {
  sb_state "$1" "$2"
  sb_ready "$2"
  head -c "$SB_LEN" "$2" >"$SB_DIR/in.efi"
  sb_sign_pe "$SB_DIR/in.efi" "$SB_DIR/out.efi"
  cat "$SB_DIR/out.efi" >"$2" || sb_fail "writing $2"
  rm -f "$SB_DIR/in.efi" "$SB_DIR/out.efi"
  echo "AUTHENTICODE: OK ($2: $(stat -c %s "$2") bytes)"
}

# sb_part <mk> <disk> <part>: Authenticode of the PE image at the start of a raw partition (ultar-kernel); the
# partition must keep room for the trailer behind the longer image
sb_part() {
  sb_where=$("$1" part --image "$2" --part "$3") || sb_fail "$2 has no partition $3"
  sb_off=${sb_where% *}; sb_size=${sb_where#* }
  sb_state "$1" "$2" --part "$3"
  sb_ready "$2 ($3)"
  dd if="$2" of="$SB_DIR/in.efi" bs=1M iflag=skip_bytes,count_bytes skip="$sb_off" count="$SB_LEN" status=none \
    || sb_fail "reading $3 of $2"
  sb_sign_pe "$SB_DIR/in.efi" "$SB_DIR/out.efi"
  sb_new=$(stat -c %s "$SB_DIR/out.efi")
  [ $((sb_new + 256)) -le "$sb_size" ] || sb_fail "$3 of $2: no room for image $sb_new + trailer 256 in $sb_size bytes"
  dd if="$SB_DIR/out.efi" of="$2" bs=1M oflag=seek_bytes seek="$sb_off" conv=notrunc status=none || sb_fail "writing $3 of $2"
  rm -f "$SB_DIR/in.efi" "$SB_DIR/out.efi"
  echo "AUTHENTICODE: OK ($2 $3: $sb_new bytes)"
}

# sb_fat <mk> <disk> <part> <path>: Authenticode of a file on a FAT partition of a disk image
# sb_esp_open <file> <offset>: a parked start partition (tools/release/esp-park.py: the first byte of its FAT boot
# sector inverted, so the firmware's boot menu does not offer it) opened for mtools; prints parked|open
sb_esp_open() {
  sb_b=$(od -An -tx1 -j "$2" -N1 "$1" | tr -d ' \n')
  case "$sb_b" in
    14|16) printf "\\$(printf %03o $((0x$sb_b ^ 0xff)))" | dd of="$1" bs=1 seek="$2" conv=notrunc status=none; echo parked ;;
    *) echo open ;;
  esac
}

# sb_esp_close <file> <offset> <parked|open>: parks it again when it was parked
sb_esp_close() {
  [ "$3" = parked ] || return 0
  sb_b=$(od -An -tx1 -j "$2" -N1 "$1" | tr -d ' \n')
  case "$sb_b" in
    eb|e9) printf "\\$(printf %03o $((0x$sb_b ^ 0xff)))" | dd of="$1" bs=1 seek="$2" conv=notrunc status=none ;;
  esac
}

sb_fat() {
  command -v mcopy >/dev/null || sb_fail "mtools missing (files on the medium's FAT partitions)"
  sb_where=$("$1" part --image "$2" --part "$3") || sb_fail "$2 has no partition $3"
  sb_off=${sb_where% *}
  sb_park=$(sb_esp_open "$2" "$sb_off")
  mcopy -n -i "$2@@$sb_off" "::$4" "$SB_DIR/fat.efi" 2>/dev/null || sb_fail "$2 has no $4 on $3"
  sb_file "$1" "$SB_DIR/fat.efi" >/dev/null
  mcopy -o -i "$2@@$sb_off" "$SB_DIR/fat.efi" "::$4" || sb_fail "writing $4 back to $3 of $2"
  sb_esp_close "$2" "$sb_off" "$sb_park"
  echo "AUTHENTICODE: OK ($2 $3:$4: $(stat -c %s "$SB_DIR/fat.efi") bytes)"
  rm -f "$SB_DIR/fat.efi"
}

# sb_check <mk> <file> [--part <name>]: the PE image (without a trailer behind it) carries a valid Authenticode of
# the db key – what the firmware gets from the loader or reads from the start partition
sb_check() {
  sb_mk=$1; sb_f=$2; shift 2
  sb_state "$sb_mk" "$sb_f" "$@"
  [ "$SB_AUTH" = yes ] || sb_fail "$sb_f $*: no Authenticode"
  sb_off=0
  if [ "${1:-}" = --part ]; then sb_where=$("$sb_mk" part --image "$sb_f" --part "$2") && sb_off=${sb_where% *}; fi
  dd if="$sb_f" of="$SB_DIR/check.efi" bs=1M iflag=skip_bytes,count_bytes skip="$sb_off" count="$SB_LEN" status=none \
    || sb_fail "reading $sb_f"
  sbverify --cert "$SB_CRT" "$SB_DIR/check.efi" >/dev/null 2>&1 || sb_fail "$sb_f $*: Authenticode does not verify with $SB_CRT"
  rm -f "$SB_DIR/check.efi"
  echo "AUTHENTICODE-CHECK: OK ($sb_f $*: image $SB_LEN bytes, after=$SB_AFTER)"
}

# sb_fat_check <mk> <disk> <part> <path>
sb_fat_check() {
  sb_where=$("$1" part --image "$2" --part "$3") || sb_fail "$2 has no partition $3"
  sb_park=$(sb_esp_open "$2" "${sb_where% *}")
  mcopy -n -i "$2@@${sb_where% *}" "::$4" "$SB_DIR/fatc.efi" 2>/dev/null || sb_fail "$2 has no $4 on $3"
  sb_esp_close "$2" "${sb_where% *}" "$sb_park"
  sb_check "$1" "$SB_DIR/fatc.efi" >"$SB_DIR/fatc.out"
  sed "s|$SB_DIR/fatc.efi|$2 $3:$4|" "$SB_DIR/fatc.out"
  rm -f "$SB_DIR/fatc.efi"
}

# sb_medium <mk> <disk>: every start image of an installation medium (tools/vm/make-vmware.sh INSTALLER_IMG=1):
# the kernel the medium starts directly (ULTAR-INSTALL, no loader in front: secure-boot.md), the release loader and
# RESCUE.EFI the installer copies to the installed start partition (ULTAR-EFI) and the kernel of slot A
# (ultar-kernel). RESCUE.EFI and ultar-kernel get their trailer afterwards (sign-verity.sh sign_medium_start).
sb_medium() {
  sb_fat "$1" "$2" ULTAR-INSTALL /EFI/BOOT/BOOTX64.EFI
  sb_fat "$1" "$2" ULTAR-EFI /EFI/BOOT/BOOTX64.EFI
  sb_fat "$1" "$2" ULTAR-EFI /EFI/ULTAR/RESCUE.EFI
  sb_part "$1" "$2" ultar-kernel
}

# sb_medium_check <mk> <disk>: after the trailers, all four still carry a valid Authenticode
sb_medium_check() {
  sb_fat_check "$1" "$2" ULTAR-INSTALL /EFI/BOOT/BOOTX64.EFI
  sb_fat_check "$1" "$2" ULTAR-EFI /EFI/BOOT/BOOTX64.EFI
  sb_fat_check "$1" "$2" ULTAR-EFI /EFI/ULTAR/RESCUE.EFI
  sb_check "$1" "$2" --part ultar-kernel
}
