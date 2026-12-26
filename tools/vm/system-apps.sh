# shellcheck shell=bash
# The system apps of the image: one source for tools/vm/make-vmware.sh (installs each as a package signed with
# the system key, through the launcher, at every start) and tools/kern-test/apps-e2e.sh (starts each through the
# launcher on the Ultar kernel and judges its window). Sourced from the repository's root.
#   system_apps <language|""> [<edition>]   sets SYSTEM_APPS: "launcher id:program:manifest arguments|…"
#                            (edition phone: with the small office apps doc and sheet, see below; desktop is the default)
#                            "": no language in the manifests, each app starts in the person's, which the launcher hands
#                            over as ULTAR_LANG – so in every image: with `--lang ar` in the manifest a device set up in
#                            German showed Files, Settings, the editor and the browser in Arabic (G1, 24.12.2026).
#                            A language is for the kernel tests, which read the screen.
#   system_app_manifest <id> <program> <manifest arguments> <version> [<program directory, /usr/bin>]
#                            prints the app's manifest
#   SYSTEM_APP_HELPERS       what a system app starts beside itself: Files reads a RAR archive with ultar-unrar
#                            (apps/ultar-files/src/fs/rar.rs). The image and the gates take it from here, so that no gate has a
#                            program the image lacks (25.12.2026: no device could open a .rar, and apps-funktion.sh could)
# shellcheck disable=SC2034 # read by the scripts that source this file
SYSTEM_APP_HELPERS="ultar-unrar"

system_apps() {
  local lang=$1 edition=${2:-desktop} ui settings
  # The launcher passes no environment of its own; the apps reach the compositor and the apps' bus socket,
  # app.shared, through these. The phone draws its own window header: its manifest asks for
  # ui.client-header (granted to system apps at installation).
  ui="\"--compositor\", \"/run/ultar/ui/compositor.sock\", \"--bus\", \"/run/ultar/appbus/bus.sock\"${lang:+, \"--lang\", \"$lang\"}"
  settings=$ui
  # an image without the device mesh (tools/vm/ohne-verbund.sh): Settings has no page for it
  [ "${OHNE_VERBUND:-0}" = 1 ] && settings="$ui, \"--without\", \"mesh\""
  SYSTEM_APPS="settings:ultar-settings:$settings|files:ultar-files:$ui|store:ultar-store:|phone:ultar-phone:$ui|editor:ultar-editor:$ui|pdf:ultar-pdf:$ui|terminal:ultar-terminal:$ui|remote:ultar-remote:$ui|camera:ultar-camera:$ui|images:ultar-images:$ui|media:ultar-media:$ui|disks:ultar-disks:$ui|tasks:ultar-tasks:$ui|backup:ultar-backup:$ui|calendar:ultar-calendar:$ui|manual:ultar-manual:$ui|browser:ultar-web:\"--socket\", \"/run/ultar/ui/compositor.sock\"${lang:+, \"--lang\", \"$lang\"}"
  # The desktop's documents and workbooks are Ultar Office's (external/ibis-office, the package office-suite that
  # make-vmware.sh adds with OFFICE_STAGING); the small apps doc and sheet are the phone's only.
  if [ "$edition" = phone ]; then SYSTEM_APPS="$SYSTEM_APPS|doc:ultar-doc:$ui|sheet:ultar-sheet:$ui"; fi
}

system_app_manifest() {
  local id=$1 prog=$2 args=$3 version=$4 dir=${5:-/usr/bin} perms="" open="" service="" limits="memory_mb = 384"
  # what the app declares: the [permissions] table of its own manifest (apps/<crate>/ultar-app.toml,
  # one source with the release packages) - bus access (the launcher binds the apps' bus socket only
  # then and names the app to the broker as app.<id>), file areas, network, ui rights. An app without
  # a manifest (the browser) declares nothing and gets no bus.
  if [ -f "apps/$prog/ultar-app.toml" ]; then
    perms=$(awk '/^\[permissions\]/{p=1;next} /^\[/{p=0} p' "apps/$prog/ultar-app.toml")
  fi
  # What it opens: the [open] table of its own manifest (Files: trash/file/files, the editor:
  # files); without one nothing is handed over. Settings opens on a page (quick settings:
  # "Wi-Fi settings", the wired tile …): the launcher accepts settings://<page> and hands the
  # page over as `--area <page>`.
  if [ -f "apps/$prog/ultar-app.toml" ] && grep -q '^\[open\]' "apps/$prog/ultar-app.toml"; then
    open=$'[open]\n'$(awk '/^\[open\]/{p=1;next} /^\[/{p=0} p' "apps/$prog/ultar-app.toml")$'\n'
  fi
  # its limits: the [limits] table of its own manifest (the browser: WebKit's page and network
  # processes each hold their own copy of the engine library, 384 MB made their start fail with
  # "failed to map segment", G1 15.12.2026); without one 384 MB
  if [ -f "apps/$prog/ultar-app.toml" ] && grep -q '^\[limits\]' "apps/$prog/ultar-app.toml"; then
    # (memory never below the 384 MB every system app had before)
    limits=$(awk '/^\[limits\]/{p=1;next} /^\[/{p=0} p' "apps/$prog/ultar-app.toml" | sed '/^[[:space:]]*#/d;/^[[:space:]]*$/d' |
      awk -F= '$1 ~ /^[[:space:]]*memory_mb[[:space:]]*$/ { v = $2 + 0; if (v < 384) v = 384; print "memory_mb = " v; m = 1; next } { print }
               END { if (!m) print "memory_mb = 384" }')
  fi
  # its service for the helper (OFFEN-PLAN 5.11): the [service] table of its own manifest, with the program of
  # the image and the apps' bus socket (as for the window: the launcher passes no arguments of its own)
  if [ -f "apps/$prog/ultar-app.toml" ] && grep -q '^\[service\]' "apps/$prog/ultar-app.toml"; then
    service=$'[service]\n'$(awk '/^\[service\]/{p=1;next} /^\[/{p=0} p' "apps/$prog/ultar-app.toml" |
      sed -E "s|^(exec[[:space:]]*= )\"/app/|\1\"$dir/|; s|^(args[[:space:]]*= \[.*)\]|\1, \"--bus\", \"/run/ultar/appbus/bus.sock\"]|; /^#/d")$'\n'
  fi
  [ "$id" = settings ] && open=$'[open]\nschemes = ["settings"]\npage_arg = "--area"\nrunning = true\n'
  # with the app's names from its catalogues (the launcher's questions, tools/release/app-names.py)
  local names=cat
  [ -d "apps/$prog" ] && names="python3 -I tools/release/app-names.py apps/$prog"
  $names <<MANIFEST
id = "$id"
version = "$version"
publisher = "km-code-craft"
kind = "native"
name = "app.$id.name"
exec = "$dir/$prog"
args = [$args]

$open
[permissions]
$perms

$service
[limits]
$limits
MANIFEST
}
