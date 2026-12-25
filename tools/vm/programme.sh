# shellcheck shell=bash
# The static programs of the system image: one list and one build for tools/vm/make-vmware.sh and for the gates of the
# kernel chain (tools/kern-test/vorbau.sh) - the gates run the very programs that ship. Sourced from the repository's root.
#   abbild_programme <session crate> [cargo argument…]   (ultar-desktop | ultar-mobile) builds them; ABBILD_BIN is their folder
ABBILD_KISTEN="ultar-init ultar-luks ultar-unlock ultar-busd ultar-logd ultar-settingsd ultar-devd ultar-compositor \
  ultar-auth ultar-launcher ultar-sessiond ultar-powerd ultar-notifyd ultar-calendard ultar-contactsd \
  ultar-docsign ultar-print ultar-audiod ultar-mediad ultar-captured ultar-reader ultar-ocr ultar-netd ultar-btd \
  ultar-volumed ultar-mesh ultar-agentd ultar-voiced ultar-llm-bus ultar-modeld ultar-llm-cloud ultar-llm \
  ultar-displayd ultar-accountd ultar-call ultar-screend ultar-pkg ultar-foreign ultar-camerad \
  ultar-wayland ultar-sound ultar-sshd ultar-ident ultar-zufallsquelle ultar-netztreiber ultar-usbtreiber \
  ultar-tontreiber ultar-anzeigetreiber ultar-usb4treiber ultar-wlantreiber ultar-npu-treiber ultar-taskd \
  ultar-folderwatch ultar-eapd ultar-apptestd ultar-settings ultar-files ultar-store ultar-phone ultar-web ultar-editor ultar-pdf \
  ultar-doc ultar-sheet ultar-terminal ultar-remote ultar-camera ultar-images ultar-media ultar-disks \
  ultar-tasks ultar-backup ultar-calendar ultar-manual ultar-update ultar-installer-ui"
abbild_programme() {
  # trim-paths, C/C++ prefix maps, BAUPFAD_RUSTFLAGS; once (make-vmware.sh has them already)
  [ -n "${BAUPFAD_RUSTFLAGS:-}" ] || { source scripts/baupfad.sh; baupfad_umgebung; }
  # ULTAR_BAUPFAD_TARGET=<dir>: these programs in a target directory of their own. On a runner that keeps target/ the kernel
  # tests build the same crates with other RUSTFLAGS (-C target-feature=+crt-static alone); in one directory each build
  # undid the other and everything was compiled again. Unset: as before (release, reproducible).
  local td=(); [ -n "${ULTAR_BAUPFAD_TARGET:-}" ] && td=(env CARGO_TARGET_DIR="$ULTAR_BAUPFAD_TARGET")
  # SOURCE_DATE_EPOCH, also outside a release: without it llama.cpp's cmake takes AVX2, FMA and F16C for granted, and
  # the image's ultar-llm ends with SIGILL on a processor without them (OFFEN-PLAN 3.17)
  # shellcheck disable=SC2086,SC2046 # lists of words
  RUSTFLAGS=$BAUPFAD_RUSTFLAGS SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)} CARGO_PROFILE_RELEASE_DEBUG=0 "${td[@]}" \
    cargo build --locked --release --target x86_64-unknown-linux-gnu $(printf -- '-p %s ' $ABBILD_KISTEN "$1") \
    --features ultar-store/gui --bins "${@:2}" || return 1
  # shellcheck disable=SC2034 # read by the scripts that source this file
  ABBILD_BIN="${ULTAR_BAUPFAD_TARGET:-${CARGO_TARGET_DIR:-target}}/x86_64-unknown-linux-gnu/release"
}
