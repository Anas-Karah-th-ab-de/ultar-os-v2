#!/usr/bin/env bash
# Reproduzierbare Builds (PRE-PRODUCTION-READY P7.1, Behebungsplan 6.2 / SECURITY-AUDIT S-14; docs/archiv/integration/release.md
# „Reproducible builds“): baut die gewählten Teile aus demselben Commit und vergleicht die SHA-256 jedes Artefakts.
#   bash tools/ci/reproduzierbar.sh [kern] [lader] [programme] [abbild]     (ohne Angabe: kern lader programme)
#     kern       kernel/ultar-kern → ultar-kern.efi (scripts/build-kern.sh, Release-Kern ohne Laborfeatures)
#     lader      kernel/ultar-loader → ultar-loader.efi (scripts/build-loader.sh, Release-Lader)
#     programme  statische Programme der Pakete in PROGRAMME (wie make-vmware.sh: +crt-static, trim-paths) und ein
#                .uap-Paket, das jeder Bau mit seinem upkg-sign aus seinem eigenen Checkout packt (fester Schlüssel)
#     abbild     tools/vm/make-vmware.sh mit INSTALLER_IMG=1 CHECK=0 und einem festen Systemschlüssel: kernel.efi und
#                system.ext4 (mit Verity-Bereich) des Updates, Installationsabbild und VMware-Zip; dazu als eigene
#                Einträge jede Datei des Systembaums (aus system.ext4 gelesen: <abbild>.baum/<pfad>), Dateisystem und
#                Verity-Bereich von system.ext4, die Partitionen des Installationsabbilds und die Einträge des Zips
#                (<artefakt>.teil/<teil>) – braucht die Werkzeuge von make-vmware.sh (ohne QEMU) und dauert lange (alle
#                Programme). BIN=<ordner> mit fertigen Programmen (make-vmware.sh) prüft nur die Abbildschritte.
# Drei Arten:
#   (ohne)                  Doppelbau auf diesem Rechner: Bau a, Bau b, dann der Vergleich
#   EINMAL=1 OUT=<ordner>   nur ein Bau (VARIANTE=a, Vorgabe, oder b) – je einer auf getrennten Rechnern (CI-Jobs
#                           reproducible-image): <ordner>/sha256.txt (die Liste), dateien/ (jedes gelistete Artefakt bis
#                           DATEI_MAX Bytes, Vorgabe 64 MiB; Abbilder nur als Prüfsumme), diagnose/ (Aufbau von
#                           system.ext4: dumpe2fs, Inodes jedes Ordners), bau.log
#   --vergleich <ordner-a> <ordner-b> [--teilmenge] [--zwei-rechner]
#                           vergleicht zwei solche Ordner (dateien/ darin oder daneben als <ordner>-dateien);
#                           --teilmenge: nur die Einträge des zweiten (ein Bau mit weniger Teilen, z. B. Kern und Lader
#                           auf einer anderen Ubuntu-Version)
#                           --zwei-rechner: Fehler, wenn beide Listen vom selben Rechner stammen oder einer sich nicht
#                           nennt (Zeile „# rechner“, Umgebung RECHNER beim Bau): zwei Bauten auf einem Rechner sind
#                           kein Vergleich zweier Umgebungen
# Die Varianten: a in …/a/ultar-os, umask 022, TZ=UTC, LANG=C.UTF-8, CARGO_HOME wie eingestellt; b in
# …/b/ein/anderer/pfad/ultar-os, umask 002 (Gruppen-Schreibrecht auf allen Dateien), TZ=Pacific/Kiritimati,
# LANG=de_DE.UTF-8, CARGO_HOME über einen anderen Pfad, alle Dateien des Checkouts eine Stunde jünger.
# Umgebung: JOBS (2, Bau-Jobs), PROGRAMME (Pakete), REPRO_DIR (Elternordner der Bauorte, Vorgabe $TMPDIR bzw. /tmp),
# KEEP=1 lässt die Bauorte stehen, DIFFOSCOPE=0 (ohne diffoscope), SCHLUESSEL_SAAT (Text, aus dem der Systemschlüssel
# der Pakete folgt; Vorgabe beim Doppelbau zufällig, mit EINMAL der Commit, damit beide Rechner denselben haben – ein
# OFFENER Prüfschlüssel: die Abbilder dieser Prüfung werden nie veröffentlicht, nur Prüfsummen und Programme).
# Gebaut wird der Commit HEAD samt nicht eingecheckter Änderungen (git diff HEAD) und neuer, nicht ignorierter
# Dateien. SOURCE_DATE_EPOCH ist die Zeit des Commits HEAD.
# Bei einem Unterschied: diffoscope, wenn installiert, sonst die ersten abweichenden Stellen und ihr Abschnitt.
# Zusätzlich darf kein Artefakt und keine Datei des Systembaums einen Bauort, CARGO_HOME, RUSTUP_HOME oder den
# Checkout als Pfad enthalten.
# Urteil: „REPRODUZIERBAR: ALLES OK“ (Exit 0) oder „REPRODUZIERBAR: FEHLER“ (Exit 1); EINMAL: „REPRODUZIERBAR: BAU OK“.
set -euo pipefail
export PATH=$PATH:/usr/sbin:/sbin   # mke2fs, debugfs, dumpe2fs
SRC=$(cd "$(dirname "$0")/../.." && pwd)
DATEI_MAX=${DATEI_MAX:-67108864}

abschnitt() { # Datei Offset → Name des Abschnitts (objdump -h), der die Stelle enthält, sonst „Kopf/außerhalb“
  local idx name size vma lma off rest
  while read -r idx name size vma lma off rest; do
    [[ $idx =~ ^[0-9]+$ && $size =~ ^[0-9a-f]+$ && $off =~ ^[0-9a-f]+$ ]] || continue
    if (($2 >= 16#$off && $2 < 16#$off + 16#$size)); then echo "$name"; return; fi
  done < <(objdump -h "$1" 2>/dev/null)
  echo "Kopf/außerhalb"
}

unterschied() { # datei-a datei-b: diffoscope (nicht für Abbilder) oder die ersten abweichenden Stellen
  local fa=$1 fb=$2
  if [ "${DIFFOSCOPE:-1}" != 0 ] && command -v diffoscope >/dev/null && [ "$(stat -c %s "$fa")" -le "$DATEI_MAX" ]; then
    diffoscope --max-report-size 200000 --text - "$fa" "$fb" | head -80 || true
  else
    echo "             $(cmp -l "$fa" "$fb" 2>/dev/null | wc -l || true) Bytes verschieden, Größe a $(stat -c %s "$fa") b $(stat -c %s "$fb"); erste Stellen:"
    cmp -l "$fa" "$fb" 2>/dev/null | head -8 | while read -r off x y; do
      echo "             Offset $((off - 1)) ($(abschnitt "$fa" $((off - 1)))): $x → $y (oktal)"
    done || true
  fi
}

datei_zu() { # name dateien-ordner bauort → Pfad der Datei, wenn sie da ist
  if [ -n "$2" ] && [ -f "$2/$1" ]; then echo "$2/$1"; elif [ -n "$3" ] && [ -f "$3/$1" ]; then echo "$3/$1"; fi
}

dateien_von() { # Listenordner → sein Ordner mit den Dateien (dateien/ darin oder <ordner>-dateien daneben)
  if [ -d "$1/dateien" ]; then echo "$1/dateien"; elif [ -d "$1-dateien" ]; then echo "$1-dateien"; fi
}

# vergleiche <ordner-a> <ordner-b> <teilmenge 0|1>: Urteil über zwei Listen, Exit 0 nur wenn alles gleich ist
vergleiche() { # viertes Argument 1: die Listen müssen von zwei Rechnern sein
  local ra rb
  local da=$1 db=$2 teil=$3 zwei=${4:-0} la=$1/sha256.txt lb=$2/sha256.txt
  local fehler=0 gleich=0 verschieden=0 fehlt=0 grund="" h name ha hb fa fb l f orta ortb dda ddb ca cb
  local -A HA=() HB=()
  local -a NAMEN=()
  echo "== Vergleich $da ↔ $db$([ "$teil" = 0 ] || echo " (nur die Einträge von b)")"
  for l in "$la" "$lb"; do [ -s "$l" ] || { echo "FEHLT        Liste $l"; fehler=1; }; done
  if [ "$fehler" = 1 ]; then echo "REPRODUZIERBAR: FEHLER (Liste fehlt)"; return 1; fi
  for l in "$la" "$lb"; do sed -n 's/^# bau /   /p' "$l"; done
  ca=$(sed -n 's/^# bau commit \([0-9a-f]*\) .*/\1/p' "$la") cb=$(sed -n 's/^# bau commit \([0-9a-f]*\) .*/\1/p' "$lb")
  if [ -z "$ca" ] || [ "$ca" != "$cb" ]; then echo "VERSCHIEDEN  Commit (a ${ca:-?}, b ${cb:-?})"; fehler=1 grund="$grund, andere Commits"; fi
  ra=$(sed -n 's/^# rechner //p' "$la") rb=$(sed -n 's/^# rechner //p' "$lb")
  echo "   Rechner: a ${ra:-?}, b ${rb:-?}"
  if [ "$zwei" = 1 ] && { [ -z "$ra" ] || [ -z "$rb" ] || [ "$ra" = "$rb" ]; }; then
    echo "GLEICHER RECHNER (a ${ra:-ohne Angabe}, b ${rb:-ohne Angabe})"; fehler=1 grund="$grund, nicht zwei Rechner"
  fi
  # die Umgebungen (Werkzeuge, Runner-Abbild): ein Hinweis, warum etwas verschieden sein kann
  diff <(grep '^# umgebung ' "$la" || true) <(grep '^# umgebung ' "$lb" || true) |
    sed -n 's/^< # umgebung /   Umgebung a: /p; s/^> # umgebung /   Umgebung b: /p' || true
  for l in "$la" "$lb"; do
    grep -q '^# ende ok$' "$l" || { echo "UNVOLLSTÄNDIG $l (der Bau kam nicht ans Ende)"; fehler=1 grund="$grund, Bau unvollständig"; }
    if grep -q '^# pfad ' "$l"; then sed -n 's/^# pfad /PFAD         /p' "$l"; fehler=1 grund="$grund, Baupfade"; fi
  done
  while read -r h name; do
    [ "$h" = "#" ] && continue
    HA["$name"]=$h
    [ "$teil" = 1 ] || NAMEN+=("$name")
  done <"$la"
  while read -r h name; do
    [ "$h" = "#" ] && continue
    HB["$name"]=$h
    if [ "$teil" = 1 ] || [ -z "${HA["$name"]+x}" ]; then NAMEN+=("$name"); fi
  done <"$lb"
  orta=$(sed -n 's/^# ort //p' "$la") ortb=$(sed -n 's/^# ort //p' "$lb")
  dda=$(dateien_von "$da") ddb=$(dateien_von "$db")
  for name in "${NAMEN[@]}"; do
    ha=${HA["$name"]:-} hb=${HB["$name"]:-}
    if [ -z "$ha" ] || [ -z "$hb" ]; then
      echo "FEHLT        $name (nur in ${ha:+a}${hb:+b})"; fehler=1 fehlt=$((fehlt + 1)); continue
    fi
    if [ "$ha" = "$hb" ]; then
      gleich=$((gleich + 1))
      case $name in *.baum/* | *.teil/*) ;; *) echo "gleich       $ha  $name" ;; esac
      continue
    fi
    fehler=1 verschieden=$((verschieden + 1))
    echo "VERSCHIEDEN  $name"; echo "             a $ha"; echo "             b $hb"
    [ "$verschieden" -le "${DIFF_MAX:-12}" ] || continue
    fa=$(datei_zu "$name" "$dda" "$orta") fb=$(datei_zu "$name" "$ddb" "$ortb")
    if [ -n "$fa" ] && [ -n "$fb" ]; then unterschied "$fa" "$fb"; else echo "             (Datei nicht beider Bauten zur Hand)"; fi
  done
  # der Aufbau der ext4-Abbilder, wenn er sich unterscheidet (kein Urteil: das sprechen die Prüfsummen)
  if [ -d "$da/diagnose" ] && [ -d "$db/diagnose" ]; then
    for f in "$da"/diagnose/*; do
      [ -f "$f" ] && [ -f "$db/diagnose/${f##*/}" ] || continue
      cmp -s "$f" "$db/diagnose/${f##*/}" && continue
      echo "DIAGNOSE     ${f##*/} verschieden (erste Zeilen):"
      diff -u "$f" "$db/diagnose/${f##*/}" | head -60 || true
    done
  fi
  if [ "$fehler" = 0 ]; then
    echo "REPRODUZIERBAR: ALLES OK ($gleich Einträge gleich)"
    return 0
  fi
  echo "REPRODUZIERBAR: FEHLER ($verschieden verschieden, $fehlt nur in einem Bau, $gleich gleich$grund)"
  return 1
}

if [ "${1:-}" = --vergleich ]; then
  [ $# -ge 3 ] || { echo "Aufruf: reproduzierbar.sh --vergleich <ordner-a> <ordner-b> [--teilmenge] [--zwei-rechner]"; exit 2; }
  a=$2 b=$3 teilmenge=0 zwei=0; shift 3
  for o in "$@"; do case $o in --teilmenge) teilmenge=1 ;; --zwei-rechner) zwei=1 ;; *) echo "unbekannt: $o"; exit 2 ;; esac; done
  vergleiche "$a" "$b" "$teilmenge" "$zwei"
  exit 0
fi

TEILE=${*:-kern lader programme}
for t in $TEILE; do case $t in kern | lader | programme | abbild) ;; *) echo "REPRODUZIERBAR: FEHLER (unbekannter Teil $t)"; exit 2 ;; esac; done
EINMAL=${EINMAL:-}
if [ -n "$EINMAL" ]; then
  VARIANTE=${VARIANTE:-a}
  case $VARIANTE in a | b) ;; *) echo "REPRODUZIERBAR: FEHLER (VARIANTE a oder b)"; exit 2 ;; esac
  [ -n "${OUT:-}" ] || { echo "REPRODUZIERBAR: FEHLER (EINMAL=1 braucht OUT=<ordner>)"; exit 2; }
  mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd -P)
  [ -z "$(ls -A "$OUT")" ] || { echo "REPRODUZIERBAR: FEHLER ($OUT ist nicht leer)"; exit 2; }
fi
JOBS=${JOBS:-2}
PROGRAMME=${PROGRAMME:-ultar-init ultar-busd ultar-logd ultar-settingsd ultar-update ultar-pkg}
CARGO_HOME_ECHT=$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd -P)
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export ULTAR_BAUPFAD_FEST=1   # the fixed build path or none (scripts/baupfad.sh)
export SOURCE_DATE_EPOCH; SOURCE_DATE_EPOCH=$(git -C "$SRC" log -1 --format=%ct)
# Schalter, die der Kern zur Bauzeit liest (option_env!): nie in einem Release-Bau
for v in $(env | sed -n 's/^\(ULTAR_[A-Z0-9_]*\)=.*/\1/p'); do unset "$v"; done
unset CARGO_TARGET_DIR RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTFLAGS KERN_FEATURES LOADER_FEATURES

# der Vergleich gilt der Werkzeugkette von rustup (release.md „Reproducible builds“): ein Rechner mit Ubuntus rustc-1.97
# nähme sonst für Kern und Lader diesen anderen Bau des Übersetzers (server3, 23.12.2026: Bauer c brach ab)
if command -v rustup >/dev/null; then export RUST_PAKET=0; fi

mkdir -p "${REPRO_DIR:-${TMPDIR:-/tmp}}"
BASE=$(mktemp -d "${REPRO_DIR:-${TMPDIR:-/tmp}}/ultar-repro.XXXXXX")
BASE=$(cd "$BASE" && pwd -P)
ort_von() { case $1 in a) echo "$BASE/a/ultar-os" ;; b) echo "$BASE/b/ein/anderer/pfad/ultar-os" ;; esac; }
aufraeumen() {
  if [ -n "${KEEP:-}" ]; then echo "Bauorte bleiben: $BASE (danach: rm -rf $BASE; git worktree prune)"; return; fi
  local d
  for d in "$(ort_von a)" "$(ort_von b)"; do [ -d "$d" ] && git -C "$SRC" worktree remove --force "$d" 2>/dev/null; done
  rm -rf "$BASE"; git -C "$SRC" worktree prune 2>/dev/null || true
}
trap aufraeumen EXIT
# was kein Artefakt enthalten darf: die Bauorte (beide liegen unter BASE), CARGO_HOME, RUSTUP_HOME, der Checkout
MUSTER_E=()
for p in "$BASE" "$CARGO_HOME_ECHT" "$RUSTUP_HOME" "$SRC"; do MUSTER_E+=(-e "$p"); done

echo "== Commit $(git -C "$SRC" rev-parse --short=12 HEAD), SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH ($(date -u -d "@$SOURCE_DATE_EPOCH" '+%F %T') UTC), Teile: $TEILE${EINMAL:+, ein Bau (Variante $VARIANTE)}"
git -C "$SRC" diff HEAD --binary >"$BASE/aenderungen.diff"
auschecken() { # variante: ein git worktree des Commits mit den Änderungen, b mit umask 002 und jüngeren Dateien
  local v=$1 d m=022
  d=$(ort_von "$v"); [ "$v" = b ] && m=002
  mkdir -p "$(dirname "$d")"
  (umask "$m"; git -C "$SRC" worktree add -q --detach "$d" HEAD
   if [ -s "$BASE/aenderungen.diff" ]; then git -C "$d" apply --whitespace=nowarn "$BASE/aenderungen.diff"; fi
   # neue, noch nicht hinzugefügte Dateien (nicht ignorierte) kommen mit
   (cd "$SRC" && git ls-files -z --others --exclude-standard | tar --null -T - -cf -) | tar -xf - -C "$d")
  if [ "$v" = b ]; then
    mkdir -p "$BASE/b/cargo"
    ln -sfn "$CARGO_HOME_ECHT" "$BASE/b/cargo/home"   # derselbe Inhalt unter einem anderen Pfad
    # alle Dateien eine Stunde jünger (Zeitstempel der Quellen dürfen nicht durchschlagen)
    find "$d" -path "$d/.git" -prune -o -exec touch -h -d "@$(($(date +%s) + 3600))" {} +
  fi
}

# Der Systemschlüssel der Pakete, für beide Bauten derselbe (Ed25519-Signaturen sind deterministisch): der geheime
# Schlüssel ist die SHA-256 der Saat (das Format von upkg-keygen), der öffentliche folgt mit openssl daraus
SCHLUESSEL=$BASE/system.key
schluessel() {
  local saat=${SCHLUESSEL_SAAT:-} geheim
  if [ -z "$saat" ]; then
    if [ -n "$EINMAL" ]; then saat="ultar-repro:$(git -C "$SRC" rev-parse HEAD)"
    else saat=$(od -An -tx1 -N32 /dev/urandom | tr -d ' \n'); fi
  fi
  geheim=$(printf '%s' "$saat" | sha256sum | cut -c1-64)
  (umask 077; printf '%s\n' "$geheim" >"$SCHLUESSEL")
  printf '302e020100300506032b657004220420%s' "$geheim" |
    python3 -I -c 'import sys; sys.stdout.buffer.write(bytes.fromhex(sys.stdin.read()))' |
    openssl pkey -inform DER -pubout -outform DER | tail -c 32 | od -An -tx1 -v | tr -d ' \n' >"$BASE/system.pub"
  echo >>"$BASE/system.pub"
  [ "$(wc -c <"$BASE/system.pub")" = 65 ] || { echo "REPRODUZIERBAR: FEHLER (öffentlicher Schlüssel)"; exit 1; }
}
case " $TEILE " in *" programme "* | *" abbild "*) schluessel ;; esac

PAKETE=""; for p in $PROGRAMME; do PAKETE="$PAKETE -p $p"; done
teil_bauen() { # teil (im Bauort, in der Umgebung der Variante)
  case $1 in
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
      INSTALLER_IMG=1 CHECK=0 LICENCE_TEXTS=1 SYSTEM_KEY=$SCHLUESSEL SYSTEM_KEY_PUB=$BASE/system.pub UPDATE_OUT=out/repro/update \
        bash tools/vm/make-vmware.sh
      ;;
  esac
}

# --- die Liste eines Baus: LISTE (sha256.txt), DATEIEN, DIAGNOSE ---
ziel_setzen() { LISTE=$1/sha256.txt DATEIEN=$1/dateien DIAGNOSE=$1/diagnose; mkdir -p "$1"; }
pfade_pruefen() { # name datei-oder-ordner: Baupfade darin werden als „# pfad“ in die Liste geschrieben
  local treffer p
  while IFS= read -r treffer; do
    for p in "${MUSTER_E[@]}"; do
      if [ "$p" != -e ] && LC_ALL=C grep -q -a -F -- "$p" "$treffer"; then
        printf '# pfad %s%s enthält %s\n' "$1" "${treffer#"$2"}" "$p" >>"$LISTE"
      fi
    done
  done < <(LC_ALL=C grep -r -l -a -F "${MUSTER_E[@]}" -- "$2" 2>/dev/null || true)
  return 0
}
eintragen() { # name datei [nur]: Prüfsumme in die Liste; ohne „nur“ die Datei bis DATEI_MAX nach dateien/ und die Pfadprüfung
  [ -f "$2" ] || { echo "REPRODUZIERBAR: FEHLER (Artefakt fehlt: $1)"; exit 1; }
  printf '%s  %s\n' "$(sha256sum "$2" | cut -c1-64)" "$1" >>"$LISTE"
  [ "${3:-}" = nur ] && return 0
  # upload-artifact nimmt keine Pfade mit " : < > | * ?
  if [ "$(stat -c %s "$2")" -le "$DATEI_MAX" ] && [[ $1 != *[\":\<\>\|\*\?]* ]]; then
    mkdir -p "$DATEIEN/$(dirname "$1")"; cp "$2" "$DATEIEN/$1"
  fi
  pfade_pruefen "$1" "$2"
}
teile_eintragen() { # name: Zeilen „<sha256> <teil>“ von der Standardeingabe als <name>.teil/<teil>
  local h teil
  while read -r h teil; do printf '%s  %s.teil/%s\n' "$h" "$1" "$teil" >>"$LISTE"; done
}
ext4_eintragen() { # name datei: das Abbild, Dateisystem und Verity-Bereich, jede Datei darin, sein Aufbau
  local n baum=$BASE/baum p
  eintragen "$1" "$2" nur
  n=$(LC_ALL=C dumpe2fs -h "$2" 2>/dev/null | awk -F: '/^Block count:/ { c = $2 } /^Block size:/ { s = $2 } END { printf "%d\n", c * s }')
  [ "$n" -gt 0 ] || { echo "REPRODUZIERBAR: FEHLER (kein ext4 in $1)"; exit 1; }
  { printf '%s ext4\n' "$(head -c "$n" "$2" | sha256sum | cut -c1-64)"
    printf '%s verity\n' "$(tail -c +"$((n + 1))" "$2" | sha256sum | cut -c1-64)"; } | teile_eintragen "$1"
  rm -rf "$baum"; mkdir -p "$baum"
  debugfs -R "rdump / $baum" "$2" >/dev/null 2>&1 || true
  [ -n "$(find "$baum" -type f -print -quit)" ] || { echo "REPRODUZIERBAR: FEHLER (nichts aus $1 gelesen)"; exit 1; }
  while IFS= read -r -d '' p; do
    p=${p#./}
    printf '%s  %s.baum/%s\n' "$(sha256sum "$baum/$p" | cut -c1-64)" "$1" "$p" >>"$LISTE"
    if [ "$(stat -c %s "$baum/$p")" -le "$DATEI_MAX" ] && [[ $p != *[\":\<\>\|\*\?]* ]]; then
      mkdir -p "$DATEIEN/$1.baum/$(dirname "$p")"; cp "$baum/$p" "$DATEIEN/$1.baum/$p"
    fi
  done < <(cd "$baum" && find . -type f -print0 | LC_ALL=C sort -z)
  pfade_pruefen "$1.baum" "$baum"
  mkdir -p "$DIAGNOSE"
  # die Lizenztexte aller fremden Teile liegen im gebauten Abbild (OFFEN-PLAN 7.34 f)
  python3 -I "$SRC/tools/ci/lieferkette.py" --pruefe-abbild "$baum" | tee "$DIAGNOSE/lizenztexte.txt" ||
    { echo "REPRODUZIERBAR: FEHLER (Lizenztexte in $1)"; exit 1; }
  LC_ALL=C TZ=UTC dumpe2fs "$2" >"$DIAGNOSE/${1##*/}.dumpe2fs.txt" 2>/dev/null || true
  (cd "$baum" && find . -type d | LC_ALL=C sort | sed 's|^\.||; s|^$|/|; s|^|ls -p |') >"$BASE/ls.cmds"
  LC_ALL=C TZ=UTC debugfs -f "$BASE/ls.cmds" "$2" >"$DIAGNOSE/${1##*/}.inodes.txt" 2>/dev/null || true
  rm -rf "$baum" "$BASE/ls.cmds"
}
gpt_eintragen() { # name datei: das Abbild, jede Partition und alles außerhalb (GPT-Köpfe, Lücken)
  eintragen "$1" "$2" nur
  python3 -I - "$2" <<'PY' | teile_eintragen "$1"
import hashlib, re, struct, sys
with open(sys.argv[1], "rb") as f:
    size = f.seek(0, 2)
    f.seek(512)
    head = f.read(92)
    if head[:8] != b"EFI PART":
        sys.exit("kein GPT")
    lba, count, esize = struct.unpack_from("<QII", head, 72)
    f.seek(lba * 512)
    table = f.read(count * esize)
    parts = []
    for i in range(count):
        e = table[i * esize:(i + 1) * esize]
        if e[:16] == bytes(16):
            continue
        first, last = struct.unpack_from("<QQ", e, 32)
        name = re.sub(r"[^A-Za-z0-9._-]", "_", e[56:128].decode("utf-16-le").rstrip("\0"))
        parts.append((first * 512, (last + 1) * 512, f"{i + 1}-{name}"))
    parts.sort()
    def feed(d, start, end):
        f.seek(start)
        while start < end:
            b = f.read(min(end - start, 1 << 20))
            if not b:
                sys.exit("Abbild zu kurz")
            d.update(b)
            start += len(b)
    outside, pos = hashlib.sha256(), 0
    for start, end, name in parts:
        feed(outside, pos, start)
        d = hashlib.sha256()
        feed(d, start, end)
        print(d.hexdigest(), name)
        pos = end
    feed(outside, pos, size)
    print(outside.hexdigest(), "0-ausserhalb")
PY
}
zip_eintragen() { # name datei: das Zip und jeder Eintrag (entpackt)
  eintragen "$1" "$2" nur
  python3 -I - "$2" <<'PY' | teile_eintragen "$1"
import hashlib, sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    for info in z.infolist():
        d = hashlib.sha256()
        with z.open(info) as s:
            for b in iter(lambda: s.read(1 << 20), b""):
                d.update(b)
        print(d.hexdigest(), info.filename)
PY
}
teil_eintragen() { # teil bauort
  local f
  case $1 in
    kern) eintragen kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi "$2/kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi" ;;
    lader) eintragen kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi "$2/kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi" ;;
    programme)
      while IFS= read -r f; do eintragen "${f#"$2"/}" "$f"; done < <(find "$2/target/x86_64-unknown-linux-gnu/release" -maxdepth 1 -type f -perm /111 | LC_ALL=C sort)
      eintragen out/repro/repro.uap "$2/out/repro/repro.uap" ;;
    abbild)
      eintragen out/repro/update/kernel.efi "$2/out/repro/update/kernel.efi"
      ext4_eintragen out/repro/update/system.ext4 "$2/out/repro/update/system.ext4"
      gpt_eintragen out/vmware/UltarOS-v2-installer.img "$2/out/vmware/UltarOS-v2-installer.img"
      zip_eintragen out/vmware/UltarOS-v2-installer.zip "$2/out/vmware/UltarOS-v2-installer.zip" ;;
  esac
}
umgebung() { # bauort: die Werkzeuge, deren Ausgabe in die Artefakte eingeht (ein Hinweis beim Vergleich)
  local w bb
  echo "# umgebung system $(. /etc/os-release 2>/dev/null && echo "$PRETTY_NAME") $(uname -m)"
  [ -z "${ImageOS:-}" ] || echo "# umgebung runner $ImageOS ${ImageVersion:-}"
  for w in rustc cargo; do echo "# umgebung $w $(cd "$1" && "$w" -V 2>&1 | head -1)"; done
  echo "# umgebung cc $(cc --version 2>/dev/null | head -1)"
  echo "# umgebung glibc $(ldd --version 2>/dev/null | head -1)"
  case " $TEILE " in *" abbild "*)
    echo "# umgebung mke2fs $(mke2fs -V 2>&1 | head -1)"
    echo "# umgebung mtools $(mcopy -V 2>/dev/null | head -1)"
    truncate -s 1M "$BASE/probe.fat"
    echo "# umgebung dosfstools $(mkfs.vfat -v "$BASE/probe.fat" 2>&1 | head -1)"
    rm -f "$BASE/probe.fat"
    echo "# umgebung qemu-img $(qemu-img --version 2>/dev/null | head -1)"
    echo "# umgebung python3 $(python3 -V 2>&1)"
    bb=$(cd "$1" && bash scripts/static-busybox.sh)
    echo "# umgebung busybox ${bb:+$(sha256sum "$bb" | cut -c1-16) $bb}" ;;
  esac
  # die Paketstände (Ubuntu): ein Runner-Abbild mit neueren Paketen erklärt einen Unterschied
  if command -v dpkg-query >/dev/null; then
    echo "# umgebung pakete $(dpkg-query -W -f '${Package}=${Version} ' libc6-dev gcc binutils e2fsprogs mtools dosfstools qemu-utils busybox-static python3 zlib1g 2>/dev/null)"
  fi
}

bau() { # variante protokoll: baut jeden Teil in ihrem Bauort und trägt ihn sofort in die Liste ein
  local v=$1 log=$2 d um tz lang ch t
  d=$(ort_von "$v")
  case $v in
    a) um=022 tz=UTC lang=C.UTF-8 ch=$CARGO_HOME_ECHT ;;
    b) um=002 tz=Pacific/Kiritimati lang=de_DE.UTF-8 ch=$BASE/b/cargo/home ;;
  esac
  auschecken "$v"
  { echo "# bau commit $(git -C "$SRC" rev-parse HEAD)$([ -s "$BASE/aenderungen.diff" ] && echo " mit-aenderungen") source_date_epoch $SOURCE_DATE_EPOCH variante $v teile $TEILE"
    echo "# ort $d"
    [ -z "${RECHNER:-}" ] || echo "# rechner $RECHNER"
    LC_ALL=C umgebung "$d"; } >"$LISTE"
  echo "== Bau $v in $d (umask $um, TZ=$tz, LANG=$lang, CARGO_HOME=$ch)"
  for t in $TEILE; do
    ( cd "$d"; umask "$um"
      export TZ=$tz LANG=$lang LC_ALL=$lang CARGO_HOME=$ch CARGO_BUILD_JOBS=$JOBS CARGO_INCREMENTAL=0
      teil_bauen "$t"
    ) >>"$log" 2>&1 || { tail -40 "$log"; echo "REPRODUZIERBAR: FEHLER (Bau $v, Teil $t, Protokoll oben)"; exit 1; }
    teil_eintragen "$t" "$d"
  done
  echo "# ende ok" >>"$LISTE"
}

if [ -n "$EINMAL" ]; then
  ziel_setzen "$OUT"
  T0=$(date +%s)
  bau "$VARIANTE" "$OUT/bau.log"
  echo "== Bauzeit $(($(date +%s) - T0)) s, $(grep -vc '^#' "$LISTE") Einträge in $LISTE"
  if grep -q '^# pfad ' "$LISTE"; then
    sed -n 's/^# pfad /PFAD         /p' "$LISTE"
    echo "REPRODUZIERBAR: FEHLER (Baupfade in Artefakten)"; exit 1
  fi
  echo "REPRODUZIERBAR: BAU OK (Variante $VARIANTE, $TEILE)"
  exit 0
fi
T0=$(date +%s)
ziel_setzen "$BASE/liste-a"; bau a "$BASE/bau-a.log"
T1=$(date +%s)
ziel_setzen "$BASE/liste-b"; bau b "$BASE/bau-b.log"
T2=$(date +%s)
echo "== Bauzeiten: a $((T1 - T0)) s, b $((T2 - T1)) s"
vergleiche "$BASE/liste-a" "$BASE/liste-b" 0
