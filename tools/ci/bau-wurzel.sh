#!/usr/bin/env bash
# Die Bauumgebung des reproduzierbaren Abbilds (OFFEN-PLAN 7.28; docs/archiv/integration/ci.md „Bauwurzel“): ein Ubuntu 24.04
# mit festgeschriebenen Paketständen, gebaut mit mmdebstrap aus dem Paketarchiv eines festen Zeitpunkts
# (snapshot.ubuntu.com, Signatur des Ubuntu-Archivs geprüft). Damit bauen zwei Rechner mit verschiedenem Ubuntu
# dieselben Bytes: C-Bibliothek, C-Übersetzer, e2fsprogs, mtools, dosfstools, qemu-img, Python und BusyBox gehen in das
# Abbild ein. Kern, Prozessor, Rechnername, Ordner, umask, Zeitzone und Sprache bleiben die des jeweiligen Rechners bzw.
# der Variante von reproduzierbar.sh – genau das prüft der Vergleich.
#   bau-wurzel.sh bauen <wurzel> [<archiv>]      legt sie an (root oder sudo -n; nichts zu tun, wenn sie schon passt); mit
#                                                <archiv> (tar) aus diesem, wenn es passt, sonst baut es sie und legt
#                                                sie dort ab: der gehostete Rechner hebt es im Zwischenspeicher auf
#   bau-wurzel.sh starten <wurzel> <befehl …>    führt den Befehl darin aus, im Checkout, als der aufrufende Benutzer, mit
#                                                eigenem /tmp, mit CARGO_HOME und RUSTUP_HOME des Rechners
#   bau-wurzel.sh kennung                        die Kennung (Zeitpunkt, Pakete)
# In eigenen Namensräumen (unshare): nach dem Befehl bleibt keine Einhängung zurück.
# ULTAR_BAU_ZUSATZ="paket …": weitere Pakete, Teil der Kennung (tools/release/trockenlauf.py: die des Release-Ablaufs)
# Umgebung, die weitergegeben wird: EINMAL VARIANTE OUT JOBS PROGRAMME TEILE DATEI_MAX RECHNER (OUT: Pfad im Checkout).
set -euo pipefail
ZEITPUNKT=20261201T000000Z
SPIEGEL=${ULTAR_BAU_SPIEGEL:-https://snapshot.ubuntu.com/ubuntu/$ZEITPUNKT}
PAKETE="build-essential binutils-dev cmake clang libclang-dev pkg-config git python3 file openssl ca-certificates curl xz-utils zip unzip
 cpio bc mtools dosfstools qemu-utils e2fsprogs busybox-static locales util-linux${ULTAR_BAU_ZUSATZ:+ $ULTAR_BAU_ZUSATZ}"
SRC=$(cd "$(dirname "$0")/../.." && pwd -P)
kennung() { printf 'noble %s %s\n' "$ZEITPUNKT" "$(echo $PAKETE | tr ' ' ',')"; }
fail() { echo "BAU-WURZEL: FEHLER ($*)" >&2; exit 1; }
als_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo -n "$@"; fi; }
source "$SRC/tools/ci/umgebung.sh"

bauen() {
  local w=$1 archiv=${2:-} neu
  if [ -f "$w/.ultar-bau-wurzel" ] && [ "$(cat "$w/.ultar-bau-wurzel")" = "$(kennung)" ]; then
    echo "BAU-WURZEL: OK (vorhanden: $w)"; return
  fi
  # nur ein Ordner, den dieses Werkzeug angelegt hat, wird ersetzt
  [ ! -e "$w" ] || [ -f "$w/.ultar-bau-wurzel" ] || fail "$w gibt es schon und ist keine Bauwurzel"
  mkdir -p "$(dirname "$w")"
  if [ -s "$archiv" ]; then
    neu=$(mktemp -d "$w.neu.XXXXXX")
    if als_root tar --numeric-owner -xpf "$archiv" -C "$neu" && [ "$(cat "$neu/.ultar-bau-wurzel" 2>/dev/null)" = "$(kennung)" ]; then
      [ ! -e "$w" ] || als_root rm -rf --one-file-system "$w"
      als_root mv "$neu" "$w"; echo "BAU-WURZEL: OK (aus $archiv: $w)"; return
    fi
    echo "BAU-WURZEL: $archiv passt nicht, sie wird neu gebaut"; als_root rm -rf --one-file-system "$neu"
  fi
  command -v mmdebstrap >/dev/null || fail "mmdebstrap fehlt (Paket mmdebstrap)"
  [ -f /usr/share/keyrings/ubuntu-archive-keyring.gpg ] || fail "Schlüssel des Ubuntu-Archivs fehlt (Paket ubuntu-keyring)"
  neu=$(mktemp -d "$w.neu.XXXXXX")
  als_root chmod 755 "$neu"
  anlegen() { # auch ein zweites Mal: mmdebstrap will einen leeren Ordner
    als_root find "$neu" -xdev -mindepth 1 -delete
    # shellcheck disable=SC2086 # die Liste besteht aus Wörtern
    als_root mmdebstrap --quiet --mode=root --variant=apt --architectures=amd64 \
      --include="$(echo $PAKETE | tr ' ' ',')" \
      --aptopt='Acquire::Retries "5"' --aptopt='Acquire::Check-Valid-Until "false"' \
      --customize-hook='echo "de_DE.UTF-8 UTF-8" >"$1/etc/locale.gen"; chroot "$1" locale-gen >/dev/null' \
      noble "$neu" \
      "deb [signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] $SPIEGEL noble main universe" \
      "deb [signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] $SPIEGEL noble-updates main universe" \
      "deb [signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] $SPIEGEL noble-security main universe"
  }
  mit_wiederholung "Bauwurzel ($SPIEGEL)" "$SPIEGEL/dists/noble/Release" anlegen || { rc=$?; als_root rm -rf --one-file-system "$neu"; [ "$rc" != 75 ] || exit 75; fail "mmdebstrap"; }
  kennung | als_root tee "$neu/.ultar-bau-wurzel" >/dev/null
  [ ! -e "$w" ] || als_root rm -rf --one-file-system "$w"
  als_root mv "$neu" "$w"
  if [ -n "$archiv" ]; then
    # ungepackt: actions/cache packt selbst
    als_root tar --numeric-owner --one-file-system -C "$w" -cf - . > "$archiv.neu" && mv "$archiv.neu" "$archiv" \
      && echo "BAU-WURZEL: abgelegt in $archiv ($(du -h "$archiv" | cut -f1))"
  fi
  echo "BAU-WURZEL: OK (neu: $w)"
}

starten() {
  local w=$1 v weiter=(); shift
  [ -f "$w/.ultar-bau-wurzel" ] && [ "$(cat "$w/.ultar-bau-wurzel")" = "$(kennung)" ] || fail "$w ist keine passende Bauwurzel (bauen)"
  export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
  [ -d "$RUSTUP_HOME/toolchains" ] || fail "keine Rust-Werkzeugkette in $RUSTUP_HOME"
  mkdir -p "$CARGO_HOME"
  local tk; tk=$(cd "$SRC" && rustup which cargo) || fail "rustup which cargo"
  for v in EINMAL VARIANTE OUT JOBS PROGRAMME TEILE DATEI_MAX RECHNER; do [ -z "${!v+x}" ] || weiter+=("$v=${!v}"); done
  als_root unshare --mount --pid --ipc --fork --kill-child bash -euc '
    w=$1 src=$2 ch=$3 rh=$4 uid=$5 gid=$6 tk=$7; shift 7
    mount --make-rprivate /
    mount --bind "$w" "$w"
    mkdir -p "$w/arbeit/ultar-os" "$w/arbeit/cargo" "$w/arbeit/rustup" "$w/arbeit/heim"
    mount --bind "$src" "$w/arbeit/ultar-os"
    mount --bind "$ch" "$w/arbeit/cargo"
    mount --bind "$rh" "$w/arbeit/rustup"; mount -o remount,bind,ro "$w/arbeit/rustup"
    mount -t proc proc "$w/proc"; mount --rbind /dev "$w/dev"
    # eigenes /tmp auf der Platte des Checkouts: der feste Baupfad /tmp/ultar-os-bau gehört nur diesem Bau
    t=$(mktemp -d "$src/out/.bau-tmp.XXXXXX"); chown "$uid:$gid" "$t"; chmod 1777 "$t"
    mount --bind "$t" "$w/tmp"
    cp -L /etc/resolv.conf "$w/etc/resolv.conf"
    chown "$uid:$gid" "$w/arbeit/heim"
    rc=0
    chroot --userspec="$uid:$gid" --groups= "$w" /usr/bin/env -i HOME=/arbeit/heim USER=bau TERM=dumb LANG=C.UTF-8 \
      PATH="/arbeit/rustup/${tk#"$rh"/}:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
      CARGO_HOME=/arbeit/cargo RUSTUP_HOME=/arbeit/rustup GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=safe.directory "GIT_CONFIG_VALUE_0=*" \
      "$@" || rc=$?
    umount "$w/tmp"; rm -rf --one-file-system "$t"
    exit "$rc"
  ' bau-wurzel "$(cd "$w" && pwd -P)" "$SRC" "$(cd "$CARGO_HOME" && pwd -P)" "$(cd "$RUSTUP_HOME" && pwd -P)" "$(id -u)" "$(id -g)" \
    "$(dirname "$tk")" "${weiter[@]}" bash -c 'cd /arbeit/ultar-os && exec "$@"' bau "$@"
}

case "${1:-}" in
  bauen) [ $# = 2 ] || [ $# = 3 ] || fail "bauen <wurzel> [<archiv>]"; bauen "$2" "${3:-}" ;;
  starten) [ $# -ge 3 ] || fail "starten <wurzel> <befehl>"; shift; mkdir -p "$SRC/out"; starten "$@" ;;
  kennung) kennung ;;
  *) sed -n '2,18p' "$0"; exit 2 ;;
esac
