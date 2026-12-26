#!/usr/bin/env bash
# Checks ausgepackt.py: packages with all that may be in one are packed as build-apps.sh does it and really unpacked; what
# the file system then says they take is the number. That is so on an ext4 with blocks of 4 KiB, like the device's; on a
# build machine with another file system only the bounds are checked.
# Verdict line: "AUSGEPACKT: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
fail() { echo "AUSGEPACKT: FEHLER ($*)"; exit 1; }
packed() { tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$T/$1" -cf - . | gzip -9n >"$T/$1.tar.gz"; }
number() { python3 -I tools/release/ausgepackt.py "$T/$1.tar.gz"; }
unpacked() { mkdir "$T/da-$1"; tar -xzf "$T/$1.tar.gz" -C "$T/da-$1"; sync -f "$T/da-$1"; }

# 1 files of every length around a block, folders, links (one too long for its inode), a file with two names
P=$T/app; mkdir -p "$P/assets/tief/er" "$P/leer"
head -c 5000001 /dev/urandom >"$P/programm"; chmod 755 "$P/programm"; ln "$P/programm" "$P/noch-ein-name"
printf x >"$P/assets/klein"; : >"$P/assets/nichts"; head -c 4096 /dev/zero >"$P/assets/genau"
head -c 4097 /dev/zero >"$P/assets/tief/er/einer mehr"
ln -s ../klein "$P/assets/tief/kurz"; ln -s "../$(printf 'lang%.0s' $(seq 20))" "$P/assets/tief/lang"
packed app; said=$(number app); unpacked app
bytes=$(du -sb "$T/da-app" | cut -f1); there=$(du -s -B1 "$T/da-app" | cut -f1)
if [ "$(stat -f -c '%T %S' "$T")" = "ext2/ext3 4096" ]; then
  [ "$said" = "$there" ] || fail "said $said, on the disk $there"
  how="as on this disk"
else
  [ "$said" -ge "$bytes" ] && [ "$said" -le $((bytes + 12 * 4096)) ] || fail "said $said for $bytes bytes"
  how="not compared with this disk ($(stat -f -c %T "$T"))"
fi
# 2 a folder with many names and little in them: by its files alone it would be a tenth. (Linux keeps more room between the
# names of such a folder than the Ultar kernel: a difference below one part in twenty is that.)
mkdir "$T/viele"
for i in $(seq 1500); do printf '%s' "$i" >"$T/viele/ein-recht-langer-name-fuer-eine-kleine-datei-$i.txt"; done
packed viele; many=$(number viele); unpacked viele; there=$(du -s -B1 "$T/da-viele" | cut -f1)
[ "$many" -ge $((1520 * 4096)) ] || fail "said $many for 1500 files and the 90 kB of their names"
if [ "$how" = "as on this disk" ]; then
  [ "$many" -le "$there" ] && [ $(((there - many) * 20)) -lt "$there" ] || fail "said $many, on the disk $there"
fi
# 3 a damaged archive has no number: the build stops there
head -c 1000 "$T/app.tar.gz" >"$T/halb.tar.gz"
if number halb >"$T/zahl" 2>/dev/null; then fail "half an archive: $(cat "$T/zahl")"; fi
echo "AUSGEPACKT: ALLES OK ($said bytes for $bytes, $how; $many for 1500 small files)"
