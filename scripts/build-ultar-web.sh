#!/bin/bash
# Abgelöst (OFFEN 9.16, 21.12.2026). Dieses Skript baute früher den Browser selbst gegen die WPE-Laufzeit
# (WebKit im Browser-Prozess). Heute ist der Browser (`apps/ultar-web`) ein statisches Rust-Programm ohne
# Engine-Code; die volle Engine ist ein eigener Host `ultar-web-engine` in einem Bündel unter /usr/lib/ultar/web:
#
#   PC (x86_64):  tools/release/web-pc.sh <buildroot-ausgabe>     (docs/archiv/integration/wpe-engine.md „PC“)
#   TV-Box (ARMv7): tools/release/web-bundle.sh --arch armv7 …    (Artefakte der Workflows tvbox-web/-host)
#   Laufzeit (Buildroot): tools/ultar-web-br/LIESMICH.md
#
# Die alte Fassung steht in der Git-Historie.
echo "build-ultar-web.sh ist abgelöst: tools/release/web-pc.sh (PC) oder tools/release/web-bundle.sh (TV-Box)" >&2
exit 2
