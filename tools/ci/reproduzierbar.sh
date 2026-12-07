#!/usr/bin/env bash
# Reproduzierbare Builds (PRE-PRODUCTION-READY P7.1; docs/integration/release.md „Reproducible builds“):
# baut die gewählten Teile zweimal aus demselben Commit – in zwei verschiedenen Verzeichnissen, mit anderem umask,
# anderer Zeitzone, anderer Sprache und einem anderen Pfad zu CARGO_HOME – und vergleicht die SHA-256 jedes Artefakts.
#   bash tools/ci/reproduzierbar.sh [kern] [lader] [programme] [abbild]     (ohne Angabe: kern lader programme)
#     kern       kernel/ultar-kern → ultar-kern.efi (scripts/build-kern.sh, Release-Kern ohne Laborfeatures)
#     lader      kernel/ultar-loader → ultar-loader.efi (scripts/build-loader.sh, Release-Lader)
#     programme  statische Programme der Pakete in PROGRAMME (wie make-vmware.sh: +crt-static, trim-paths) und ein
#                .uap-Paket, das jeder Bau mit seinem upkg-sign aus seinem eigenen Checkout packt (fester Schlüssel)
#     abbild     tools/vm/make-vmware.sh mit INSTALLER_IMG=1 CHECK=0 und einem festen SYSTEM_KEY: Installationsabbild,
#                VMware-Zip, kernel.efi und system.ext4 (mit Verity-Bereich) des Updates – braucht die Werkzeuge
#                von make-vmware.sh und dauert lange (alle Programme zweimal)
# Umgebung: JOBS (2, Bau-Jobs je Bau), PROGRAMME (Pakete), REPRO_DIR (Elternverzeichnis der beiden Bauorte,
# Vorgabe $TMPDIR bzw. /tmp), KEEP=1 lässt die Bauorte stehen.
# Gebaut wird der Commit HEAD samt nicht eingecheckter Änderungen (git diff HEAD) und neuer, nicht ignorierter
# Dateien. SOURCE_DATE_EPOCH ist die Zeit des Commits HEAD.
# Bei einem Unterschied: diffoscope, wenn installiert, sonst die ersten abweichenden Stellen und ihr Abschnitt.
# Zusätzlich darf kein Artefakt einen der beiden Bauorte oder CARGO_HOME als Pfad enthalten.
# Urteil: „REPRODUZIERBAR: ALLES OK“ (Exit 0) oder „REPRODUZIERBAR: FEHLER“ (Exit 1).
set -euo pipefail
SRC=$(cd "$(dirname "$0")/../.." && pwd)
TEILE=${*:-kern lader programme}
for t in $TEILE; do case $t in kern | lader | programme | abbild) ;; *) echo "REPRODUZIERBAR: FEHLER (unbekannter Teil $t)"; exit 2 ;; esac; done
JOBS=${JOBS:-2}
PROGRAMME=${PROGRAMME:-ultar-init ultar-busd ultar-logd ultar-settingsd ultar-update ultar-pkg}
CARGO_HOME_ECHT=$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd -P)
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export SOURCE_DATE_EPOCH; SOURCE_DATE_EPOCH=$(git -C "$SRC" log -1 --format=%ct)
# Schalter, die der Kern zur Bauzeit liest (option_env!): nie in einem Release-Bau
for v in $(env | sed -n 's/^\(ULTAR_[A-Z0-9_]*\)=.*/\1/p'); do unset "$v"; done
unset CARGO_TARGET_DIR RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTFLAGS KERN_FEATURES LOADER_FEATURES

mkdir -p "${REPRO_DIR:-${TMPDIR:-/tmp}}"
BASE=$(mktemp -d "${REPRO_DIR:-${TMPDIR:-/tmp}}/ultar-repro.XXXXXX")
BASE=$(cd "$BASE" && pwd -P)
A=$BASE/a/ultar-os
B=$BASE/b/ein/anderer/pfad/ultar-os
aufraeumen() {
  if [ -n "${KEEP:-}" ]; then echo "Bauorte bleiben: $BASE (danach: rm -rf $BASE; git worktree prune)"; return; fi
  for d in "$A" "$B"; do [ -d "$d" ] && git -C "$SRC" worktree remove --force "$d" 2>/dev/null; done
  rm -rf "$BASE"; git -C "$SRC" worktree prune 2>/dev/null || true
}
trap aufraeumen EXIT

echo "== Commit $(git -C "$SRC" rev-parse --short HEAD), SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH ($(date -u -d "@$SOURCE_DATE_EPOCH" '+%F %T') UTC), Teile: $TEILE"
mkdir -p "$BASE/b/cargo"
ln -s "$CARGO_HOME_ECHT" "$BASE/b/cargo/home"   # derselbe Inhalt unter einem anderen Pfad
git -C "$SRC" diff HEAD --binary >"$BASE/aenderungen.diff"
for d in "$A:022" "$B:002"; do   # der zweite Checkout mit umask 002 (Gruppen-Schreibrecht auf allen Dateien)
  m=${d##*:} d=${d%:*}
  mkdir -p "$(dirname "$d")"
  (umask "$m"; git -C "$SRC" worktree add -q --detach "$d" HEAD
   if [ -s "$BASE/aenderungen.diff" ]; then git -C "$d" apply --whitespace=nowarn "$BASE/aenderungen.diff"; fi
   # neue, noch nicht hinzugefügte Dateien (nicht ignorierte) kommen mit
   (cd "$SRC" && git ls-files -z --others --exclude-standard | tar --null -T - -cf -) | tar -xf - -C "$d")
done
# alle Dateien des zweiten Bauorts eine Stunde jünger (Zeitstempel der Quellen dürfen nicht durchschlagen)
find "$B" -path "$B/.git" -prune -o -exec touch -h -d "@$(($(date +%s) + 3600))" {} +

# ein fester Systemschlüssel für beide Abbilder und das Testpaket (Ed25519-Signaturen sind deterministisch)
SCHLUESSEL=$BASE/system.key
schluessel() {
  [ -s "$SCHLUESSEL" ] && return 0
  (cd "$SRC" && CARGO_BUILD_JOBS=$JOBS cargo build -q --locked --release -p ultar-pkg --bin upkg-keygen --target-dir "$BASE/werkzeug")
  (umask 077; "$BASE/werkzeug/release/upkg-keygen" >"$SCHLUESSEL" 2>"$BASE/keygen.err")
  tail -1 "$BASE/keygen.err" >"$BASE/system.pub"
}
case " $TEILE " in *" programme "* | *" abbild "*) schluessel ;; esac

PAKETE=""; for p in $PROGRAMME; do PAKETE="$PAKETE -p $p"; done
bau() { # name dir umask tz lang cargo-home
  local name=$1 dir=$2
  echo "== Bau $name in $dir (umask $3, TZ=$4, LANG=$5, CARGO_HOME=$6)"
  (
    cd "$dir"; umask "$3"
    export TZ=$4 LANG=$5 LC_ALL=$5 CARGO_HOME=$6 CARGO_BUILD_JOBS=$JOBS CARGO_INCREMENTAL=0
    for t in $TEILE; do
      case $t in
        kern) bash scripts/build-kern.sh ;;
        lader) bash scripts/build-loader.sh ;;
        programme)
          # wie make-vmware.sh Schritt 1
          (source scripts/baupfad.sh; baupfad_umgebung
           CARGO_PROFILE_RELEASE_DEBUG=0 RUSTFLAGS=$BAUPFAD_RUSTFLAGS cargo build --locked --release --target x86_64-unknown-linux-gnu $PAKETE --bins)
          mkdir -p out/repro/paket
          printf 'id = "repro"\nversion = "0.0.1"\npublisher = "km-code-craft"\nkind = "native"\nname = "app.repro.name"\nexec = "/usr/bin/true"\n' >out/repro/paket/repro.toml
          target/x86_64-unknown-linux-gnu/release/upkg-sign out/repro/paket/repro.toml rootfs/etc/ultar out/repro/repro.uap "$SCHLUESSEL" >/dev/null
          ;;
        abbild)
          INSTALLER_IMG=1 CHECK=0 SYSTEM_KEY=$SCHLUESSEL SYSTEM_KEY_PUB=$BASE/system.pub UPDATE_OUT=out/repro/update \
            bash tools/vm/make-vmware.sh
          ;;
      esac
    done
  ) >"$BASE/bau-$name.log" 2>&1 || { tail -40 "$BASE/bau-$name.log"; echo "REPRODUZIERBAR: FEHLER (Bau $name, Protokoll oben)"; exit 1; }
}
T0=$(date +%s)
bau a "$A" 022 UTC C.UTF-8 "$CARGO_HOME_ECHT"
T1=$(date +%s)
bau b "$B" 002 Pacific/Kiritimati de_DE.UTF-8 "$BASE/b/cargo/home"
T2=$(date +%s)
echo "== Bauzeiten: a $((T1 - T0)) s, b $((T2 - T1)) s"

# die Artefakte, relativ zum Bauort
ARTEFAKTE=()
for t in $TEILE; do
  case $t in
    kern) ARTEFAKTE+=(kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi) ;;
    lader) ARTEFAKTE+=(kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi) ;;
    programme)
      while IFS= read -r f; do ARTEFAKTE+=("${f#"$A"/}"); done < <(find "$A/target/x86_64-unknown-linux-gnu/release" -maxdepth 1 -type f -perm /111 | LC_ALL=C sort)
      ARTEFAKTE+=(out/repro/repro.uap) ;;
    abbild) ARTEFAKTE+=(out/vmware/UltarOS-v2-installer.img out/vmware/UltarOS-v2-installer.zip out/repro/update/kernel.efi out/repro/update/system.ext4) ;;
  esac
done

abschnitt() { # Datei Offset → Name des Abschnitts (objdump -h), der die Stelle enthält, sonst „Kopf/außerhalb“
  local idx name size vma lma off rest
  while read -r idx name size vma lma off rest; do
    [[ $idx =~ ^[0-9]+$ && $size =~ ^[0-9a-f]+$ && $off =~ ^[0-9a-f]+$ ]] || continue
    if (($2 >= 16#$off && $2 < 16#$off + 16#$size)); then echo "$name"; return; fi
  done < <(objdump -h "$1" 2>/dev/null)
  echo "Kopf/außerhalb"
}
FEHLER=0
for rel in "${ARTEFAKTE[@]}"; do
  fa=$A/$rel fb=$B/$rel
  if [ ! -f "$fa" ] || [ ! -f "$fb" ]; then echo "FEHLT        $rel"; FEHLER=1; continue; fi
  ha=$(sha256sum "$fa" | cut -c1-64) hb=$(sha256sum "$fb" | cut -c1-64)
  if [ "$ha" = "$hb" ]; then
    echo "gleich       $ha  $rel"
  else
    FEHLER=1
    echo "VERSCHIEDEN  $rel"; echo "             a $ha"; echo "             b $hb"
    if command -v diffoscope >/dev/null; then
      diffoscope --max-report-size 200000 --text - "$fa" "$fb" | head -80 || true
    else
      echo "             $(cmp -l "$fa" "$fb" 2>/dev/null | wc -l || true) Bytes verschieden, Größe a $(stat -c %s "$fa") b $(stat -c %s "$fb"); erste Stellen:"
      cmp -l "$fa" "$fb" 2>/dev/null | head -8 | while read -r off x y; do
        echo "             Offset $((off - 1)) ($(abschnitt "$fa" $((off - 1)))): $x → $y (oktal)"
      done || true
    fi
  fi
  # keine Baupfade im Artefakt (die Datei ist in beiden Bauten gleich oder oben schon gemeldet)
  for p in "$A" "$B" "$BASE" "$CARGO_HOME_ECHT" "$RUSTUP_HOME"; do
    case $rel in out/vmware/* | out/repro/update/system.ext4) continue ;; esac   # Abbilder: die Programme darin werden einzeln geprüft
    if LC_ALL=C grep -q -a -F "$p" "$fa"; then echo "PFAD         $rel enthält $p"; FEHLER=1; fi
  done
done
if [ "$FEHLER" = 0 ]; then echo "REPRODUZIERBAR: ALLES OK (${#ARTEFAKTE[@]} Artefakte, $TEILE)"; else echo "REPRODUZIERBAR: FEHLER"; exit 1; fi
