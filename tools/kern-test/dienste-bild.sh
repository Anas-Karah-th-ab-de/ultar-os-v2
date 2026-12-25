#!/usr/bin/env bash
# Sourced from the repository's root by dienste-e2e.sh, eap-e2e.sh and regeln-e2e.sh: the kernel's test image with the shipped system
# services as static programs and the test program dienstetest.
#   services_build           builds them, unless DIENSTE_BIN names a directory that has them; DIENSTE_BIN is set afterwards
#   services_image <file>    a larger copy of IMG (built by scripts/build-kern.sh if empty) with them in /bin
# shellcheck shell=bash
SERVICE_PROGRAMS="ultar-init ultar-busd ultar-logd ultar-authd ultar-accountd ultar-sessiond ultar-powerd ultar-notifyd ultar-calendard ultar-audiod ultar-mediad ultar-netd ultar-btd ultar-volumed ultar-agentd ultar-folderwatch ultar-eapd ultar-apptestd ultar-taskd"

services_build() {
  if [ -n "${DIENSTE_BIN:-}" ]; then return; fi
  local target=x86_64-unknown-linux-gnu
  local -a crates=()
  # (the program ultar-authd is in the crate ultar-auth)
  # (of the Code-Werkstatt only the cell of its tests, OFFEN-PLAN 11.21: the kernel's filter is asked here)
  for p in ${SERVICE_PROGRAMS/ultar-authd/ultar-auth} ultar-codewerk; do crates+=(-p "$p"); done
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target $target "${crates[@]}" --bins
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target $target -p ultar-powerd --example dienstetest
  DIENSTE_BIN="${CARGO_TARGET_DIR:-target}/$target/release"
}

services_image() {
  local out=$1 dir b
  if [ -z "${IMG:-}" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
  dir=$(mktemp -d "$(dirname "$out")/bild.XXXXXX")
  # the static programs do not fit the 64 MiB test image
  truncate -s 256M "$out"; mkfs.vfat -F 32 -n ULTAR-KERN "$out" >/dev/null
  mcopy -s -n -i "$IMG" "::/*" "$dir/"; mcopy -s -i "$out" "$dir"/* ::/
  # (the tool of the test mode is a second program of the crate ultar-apptestd)
  for b in $SERVICE_PROGRAMS ultar-apptest-cell ultar-codewerk-zelle examples/dienstetest; do
    cp "$DIENSTE_BIN/$b" "$dir/program"; strip "$dir/program" 2>/dev/null || true
    mcopy -o -i "$out" "$dir/program" "::/bin/$(basename "$b")"
  done
  rm -rf "$dir"
}
