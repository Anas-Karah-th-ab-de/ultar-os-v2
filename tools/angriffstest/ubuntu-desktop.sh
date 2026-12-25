# shellcheck shell=bash
# Ubuntu Desktop for vergleich.sh (sourced; uses its $T, $ACCEL, $CODE, $VARS, seed and fail): the disk Ubuntu's own installer
# makes from the desktop ISO that lies on this computer, without a network and with every answer the installer offers
# (autoinstall, "default selection"). Added to the system: the measurement ubuntu-innen.py, once after the start, and the
# kernel's messages on the serial port (as Canonical's server image has them), so that a stop of the kernel is seen.
# Nothing is loaded. Beside the ISO lie Canonical's SHA256SUMS and SHA256SUMS.gpg (releases.ubuntu.com/26.04); the finished
# disk is kept there as well, named after the ISO and the answers.

desktop_iso_pruefen() { # <iso>: DESKTOP_SUMME, checked against Canonical's signed list
  local iso=$1 dir want ring=/usr/share/keyrings/ubuntu-cdimage-keyring.gpg
  [ -r "$ring" ] || ring=/usr/share/keyrings/ubuntu-archive-keyring.gpg   # up to 24.04 the key is among the archive's
  dir=$(dirname "$iso")
  [ -f "$dir/SHA256SUMS" ] && [ -f "$dir/SHA256SUMS.gpg" ] || fail "SHA256SUMS and SHA256SUMS.gpg of Canonical are not beside $iso"
  gpgv --keyring "$ring" "$dir/SHA256SUMS.gpg" "$dir/SHA256SUMS" 2>"$T/gpgv" || { cat "$T/gpgv"; fail "signature of $dir/SHA256SUMS ($ring)"; }
  want=$(awk -v f="$(basename "$iso")" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1 }' "$dir/SHA256SUMS")
  DESKTOP_SUMME=$(sha256sum "$iso" | cut -d' ' -f1)
  [ -n "$want" ] && [ "$want" = "$DESKTOP_SUMME" ] || fail "checksum of $iso"
}

desktop_aus_iso() { # <iso> <path on it> <file>
  if command -v xorriso >/dev/null; then xorriso -osirrox on -indev "$1" -extract "$2" "$3" >/dev/null 2>&1 && chmod u+w "$3"
  else isoinfo -R -x "$2" -i "$1" >"$3" 2>/dev/null && [ -s "$3" ]; fi || fail "$2 is not on $1 (xorriso or isoinfo)"
}

desktop_platte() { # <iso>: DESKTOP, the installed disk
  local iso dir antworten ablage pw
  iso=$(cd "$(dirname "$1")" && pwd)/$(basename "$1"); dir=$(dirname "$iso")
  desktop_iso_pruefen "$iso"
  # a throw-away password nobody learns: the measurement needs no sign-in
  pw=$(head -c 24 /dev/urandom | base64 | openssl passwd -6 -stdin) || fail "openssl"
  antworten=$(python3 -I tools/angriffstest/vergleich.py desktop-antworten tools/angriffstest/ubuntu-innen.py -) || fail "answers"
  ablage=$dir/ubuntu-desktop-${DESKTOP_SUMME:0:12}-$(sha256sum <<<"$antworten" | cut -c1-12).qcow2
  DESKTOP=$ablage
  [ ! -f "$ablage" ] || { echo "$SYS: the disk of an earlier installation, $(basename "$ablage")"; return 0; }
  python3 -I tools/angriffstest/vergleich.py desktop-antworten tools/angriffstest/ubuntu-innen.py "$pw" >"$T/user-data" || fail "answers"
  printf 'instance-id: installation\n' >"$T/meta-data"
  seed antworten.iso user-data meta-data
  desktop_aus_iso "$iso" /casper/vmlinuz "$T/vmlinuz"; desktop_aus_iso "$iso" /casper/initrd "$T/initrd"
  qemu-img create -q -f qcow2 "$T/neu.qcow2" 32G || fail "disk"
  cp "$VARS" "$T/vars-inst.fd"
  echo "$SYS: Ubuntu's installer runs (no network)"
  timeout "${DESKTOP_FRIST:-5400}" qemu-system-x86_64 -machine q35 -accel "$ACCEL" -cpu "$([ "$ACCEL" = kvm ] && echo host || echo max)" -m 6144 -smp 4 \
    -drive "if=pflash,format=raw,readonly=on,file=$CODE" -drive "if=pflash,format=raw,file=$T/vars-inst.fd" \
    -drive "file=$T/neu.qcow2,if=virtio,format=qcow2,cache=unsafe" -drive "file=$iso,media=cdrom,readonly=on" \
    -drive "file=$T/antworten.iso,if=virtio,format=raw,readonly=on" -kernel "$T/vmlinuz" -initrd "$T/initrd" \
    -append "autoinstall console=ttyS0 --- quiet" -nic none -display none -monitor none -no-reboot \
    -serial "file:$OUT/$SYS-installation.log" >"$T/qemu-inst.out" 2>&1 || { tail -c 3000 "$OUT/$SYS-installation.log"; fail "the installer did not finish"; }
  # the installer switches the machine off when it is done; an empty disk means that it never started
  [ "$(qemu-img info --output=json "$T/neu.qcow2" | python3 -c 'import json,sys; print(json.load(sys.stdin)["actual-size"])')" -gt 2000000000 ] \
    || { tail -c 3000 "$OUT/$SYS-installation.log"; fail "nothing was installed"; }
  mv "$T/neu.qcow2" "$ablage.neu" && mv "$ablage.neu" "$ablage" || fail "$ablage"
}
