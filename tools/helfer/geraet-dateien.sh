#!/bin/sh
# Fragen an den Helfer am Gerät: legt vorher die Dateien bereit und prüft nachher, was geschah (OFFEN-PLAN 5.3a, 5.3b, 5.9–5.11,
# 5.16, 11.24 c). Die Fragen selbst stehen in docs/technik/helfer.md, „Fragen am Gerät“. Läuft in Ultar als
# root, nur busybox; die Person muss angemeldet sein (ihre Dateien liegen dann in /data/ultar/areas):
#
#   ssh root@<geraet> sh -s vorher <konto> < tools/helfer/geraet-dateien.sh
#   ssh root@<geraet> sh -s nachher <konto> < tools/helfer/geraet-dateien.sh
#   ssh root@<geraet> sh -s weg <konto> < tools/helfer/geraet-dateien.sh
#
# „vorher“ legt drei Dokumente und eine Übungs-Webseite an (nur 127.0.0.1:8095) und schreibt der Person die Gewohnheit, um diese
# Zeit „Dateien“ zu öffnen. „nachher“ liest nur. WURZEL=<ordner>: ein nachgebauter Baum statt des Geräts (Probe des Skripts).
R=${WURZEL:-}; WAS=${1:-}; P=${2:-}; F=0
D=$R/data/ultar/areas/documents; A=$R/data/ultar/agentd/people/$P; T=$R/data/ultar/apptest/people/$P; WEB=$R/data/ultar/uebungsziel
ok() { echo "OK          $*"; }
nein() { echo "FEHLER      $*"; F=$((F + 1)); }
offen() { echo "UNGEPRUEFT  $*"; }
[ -n "$P" ] || { echo "Aufruf: vorher|nachher|weg <konto>"; exit 2; }

lege() { # <name>: base64 von der Eingabe in die Dokumente der Person
  base64 -d >"$D/$1" || { nein "$1 nicht angelegt"; return; }
  chgrp 836 "$D/$1" 2>/dev/null; chmod 660 "$D/$1"; ok "$D/$1 liegt da ($(wc -c <"$D/$1") Byte)"
}

web_aus() { [ -s "$WEB.pid" ] && kill "$(cat "$WEB.pid")" 2>/dev/null; rm -f "$WEB.pid"; } # pkill gibt es auf dem Gerät nicht

vorher() {
  [ -d "$D" ] || { nein "$D fehlt: Die Person ist nicht angemeldet"; return; }
  lege rechnung-mai.pdf <<'E'
JVBERi0xLjQKMSAwIG9iago8PC9UeXBlL0NhdGFsb2cvUGFnZXMgMiAwIFI+PgplbmRvYmoKMiAwIG9iago8PC9UeXBlL1BhZ2VzL0tpZHNbNCAwIFIgNi
AwIFJdL0NvdW50IDI+PgplbmRvYmoKMyAwIG9iago8PC9UeXBlL0ZvbnQvU3VidHlwZS9UeXBlMS9CYXNlRm9udC9IZWx2ZXRpY2EvRW5jb2RpbmcvV2lu
QW5zaUVuY29kaW5nPj4KZW5kb2JqCjQgMCBvYmoKPDwvVHlwZS9QYWdlL1BhcmVudCAyIDAgUi9NZWRpYUJveFswIDAgNTk1IDg0Ml0vUmVzb3VyY2VzPD
wvRm9udDw8L0YgMyAwIFI+Pj4+L0NvbnRlbnRzIDUgMCBSPj4KZW5kb2JqCjUgMCBvYmoKPDwvTGVuZ3RoIDEzMD4+CnN0cmVhbQpCVCAvRiAxNCBUZiA2
MCA3NjAgVGQgMjIgVEwgKFJlY2hudW5nIE5yLiAyMDI2LTExNykgVGogVCogKE1hbGVyYXJiZWl0ZW4gaW0gVHJlcHBlbmhhdXMpIFRqIFQqIChFaW56ZW
xoZWl0ZW4gYXVmIFNlaXRlIDIpIFRqIFQqIEVUCmVuZHN0cmVhbQplbmRvYmoKNiAwIG9iago8PC9UeXBlL1BhZ2UvUGFyZW50IDIgMCBSL01lZGlhQm94
WzAgMCA1OTUgODQyXS9SZXNvdXJjZXM8PC9Gb250PDwvRiAzIDAgUj4+Pj4vQ29udGVudHMgNyAwIFI+PgplbmRvYmoKNyAwIG9iago8PC9MZW5ndGggMT
M1Pj4Kc3RyZWFtCkJUIC9GIDE0IFRmIDYwIDc2MCBUZCAyMiBUTCAoUmVjaG51bmdzYmV0cmFnOiAxMjksNTAgRVVSKSBUaiBUKiAoWmFobGJhciBiaXMg
MTQuIEphbnVhciAyMDI3KSBUaiBUKiAoS29udG8gZGVyIEZpcm1hIEJlaXNwaWVsKSBUaiBUKiBFVAplbmRzdHJlYW0KZW5kb2JqCnhyZWYKMCA4CjAwMD
AwMDAwMDAgNjU1MzUgZiAKMDAwMDAwMDAwOSAwMDAwMCBuIAowMDAwMDAwMDU0IDAwMDAwIG4gCjAwMDAwMDAxMTEgMDAwMDAgbiAKMDAwMDAwMDE5OSAw
MDAwMCBuIAowMDAwMDAwMzEwIDAwMDAwIG4gCjAwMDAwMDA0ODkgMDAwMDAgbiAKMDAwMDAwMDYwMCAwMDAwMCBuIAp0cmFpbGVyPDwvU2l6ZSA4L1Jvb3
QgMSAwIFI+PgpzdGFydHhyZWYKNzg0CiUlRU9GCg==
E
  lege ausgaben.xlsx <<'E'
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
E
  lege brief.docx <<'E'
UEsDBBQAAAAIAAAAmV3JTxqw7gAAAK4BAAATAAAAW0NvbnRlbnRfVHlwZXNdLnhtbH2QvU7DMBSFd57C8opiBwaEUJwO/IzAUB7Asm8SC/va8r0N6dujtK
UDKszn5zs63WZJUcxQKWQ08ka1UgC67AOORn5sX5p7KYgtehszgpF7ILnpr7rtvgCJJUUkIyfm8qA1uQmSJZUL4JLikGuyTCrXURfrPu0I+rZt77TLyIDc
8Noh++4JBruLLJ4XBjwOqRBJisejcWUZaUuJwVkOGfWM/helORFUhXjw0BQKXS8pSn2RsCp/A065txlqDR7Eu638ahMYqb9y9dpnt0uArP6vubAzD0NwcM
6vbaVmB0QBxxTVWUk24M9+fbi7/wZQSwMEFAAAAAgAAACZXbmBRHGzAAAAKgEAAAsAAABfcmVscy8ucmVsc43PsY7CMBAE0J6vsLa/OFyBEIpDczqJFoUP
sOxNYmHvWl7fEf6ehgIQBe1o9EbT7ZcU1T8WCUwG1k0LCsmxDzQZOA2/X1tQUi15G5nQwBUF9v2qO2K0NTDJHLKoJUUSA3Oteae1uBmTlYYz0pLiyCXZKg
2XSWfrznZC/d22G10eDeifTHXwBsrBr0EN14yf2DyOweEPu7+EVN9MvDRADbZMWA1cuHjt73GzpAi67/TTxf4GUEsDBBQAAAAIAAAAmV1H5Lux8gAAAHYB
AAARAAAAd29yZC9kb2N1bWVudC54bWyFkLFOxDAQRHu+YuUa4kCBIEpy3VGl4k7UTryxLdnraO2Q3NfwI9flx1CQEBJConlTjGakmfqwBg/vyMlFasR9UQ
pAGqJ2ZBpxPh3vngSkrEgrHwkbccEkDu1NvVQ6DnNAyrAGT6laGmFzniop02AxqFTECWkNfowcVE5FZCOXyHriOGBKjkzw8qEsH2VQjkRbL1Uf9WXXaQfv
yO0rWgaDaDkjHFnN8IY98m0td3cnf3H6HdTIcEIOjmDcrgzaIXTKIyvu0WUkcCmDCtBFysrAHOAZzpaLf5s7l2FknEl7N1gkeOHtun0g/ZGU36vkz2PtJ1
BLAQIUAxQAAAAIAAAAmV3JTxqw7gAAAK4BAAATAAAAAAAAAAAAAACAAQAAAABbQ29udGVudF9UeXBlc10ueG1sUEsBAhQDFAAAAAgAAACZXbmBRHGzAAAA
KgEAAAsAAAAAAAAAAAAAAIABHwEAAF9yZWxzLy5yZWxzUEsBAhQDFAAAAAgAAACZXUfku7HyAAAAdgEAABEAAAAAAAAAAAAAAIAB+wEAAHdvcmQvZG9jdW
1lbnQueG1sUEsFBgAAAAADAAMAuQAAABwDAAAAAA==
E
  # Gewohnheit: an drei Tagen um diese Zeit „Dateien“ geöffnet (5.3b); wirkt mit dem Schalter „Vorschläge machen“
  n=$(date +%s)
  if [ -d "$A" ]; then
    printf '[{"tool":"open_app","value":"files","times":[%s,%s,%s]}]' $((n - 259200)) $((n - 172800)) $((n - 86400)) >"$A/habits.json"
    chown 834 "$A/habits.json" 2>/dev/null; chmod 600 "$A/habits.json"; ok "5.3b Gewohnheit steht in $A/habits.json"
  else offen "5.3b $A gibt es noch nicht: zuerst den Assistenten einschalten und etwas fragen"; fi
  # Übungs-Webseite mit drei Fehlern (5.16): offene .env, Kennwortfeld ohne Verschlüsselung, fehlende Schutzkopfzeilen
  mkdir -p "$WEB"; echo 'DB_PASSWORD=nur-zur-uebung' >"$WEB/.env"
  echo '<html><body><form method=post><input type=password name=p></form></body></html>' >"$WEB/index.html"
  web_aus; [ -n "$R" ] || { setsid busybox httpd -f -p 127.0.0.1:8095 -h "$WEB" >/dev/null 2>&1 </dev/null & echo $! >"$WEB.pid"; sleep 1; }
  if [ -n "$R" ] || busybox wget -q -O /dev/null http://127.0.0.1:8095/; then ok "5.16 Übungsziel http://127.0.0.1:8095"; else nein "5.16 Übungsziel antwortet nicht"; fi
}

steht() { # <nummer> <datei> <teil> <muster> <worte>
  if [ ! -f "$D/$2" ]; then nein "$1 $2 fehlt"; return; fi
  if unzip -p "$D/$2" "$3" 2>/dev/null | tr -d '\n' | grep -Eq "$4"; then ok "$1 $2: $5"; else nein "$1 $2: $5 steht nicht darin"; fi
}

nachher() {
  blatt='xl/worksheets/sheet*.xml'
  steht 5.9 ausgaben.xlsx "$blatt" '<c r="D5"[^>]*><v>42(\.0+)?</v>' '42 in Zelle D5'
  steht 5.9 ausgaben.xlsx "$blatt" '<c r="B2"[^>]*><v>61\.2' 'B2 unverändert (das Blatt Januar gibt es nicht)'
  steht 5.11 brief.docx word/document.xml 'Grüße aus Ultar' 'der Satz am Ende'
  if grep -q '"name": *"[^"]*Arbeit' "$A/usual.json" 2>/dev/null; then
    ok "5.3b Arbeit: $(grep -o '"app"' "$A/usual.json" | wc -l) gemerkte Fensterplätze"
  else nein "5.3b „Arbeit“ ist nicht gemerkt"; fi
  if ls "$A"/flows/*.uflow >/dev/null 2>&1; then
    for f in "$A"/flows/*.uflow; do
      l=${f%.uflow}.last
      if [ -s "$l" ]; then ok "5.10 Ablauf ${f##*/} lief zuletzt $(cat "$l")"; else nein "5.10 Ablauf ${f##*/} ist nie gelaufen"; fi
    done
  else nein "5.10 kein Ablauf gespeichert"; fi
  if grep -q '"used": *[0-9]' "$A"/memory/*.note 2>/dev/null; then ok "5.3a die Notiz wurde nachgeschlagen (Ring Kern)"; else nein "5.3a keine Notiz wurde nachgeschlagen"; fi
  if [ -s "$T/report" ]; then ok "5.16 Bericht liegt bei der Person ($(wc -c <"$T/report") Byte), Protokoll $(wc -l <"$T/journal") Zeilen"
  else nein "5.16 kein Bericht"; fi
  if grep -aq '\.env' "$T/report" 2>/dev/null; then ok "5.16 die offene .env wurde gefunden"; else nein "5.16 die offene .env wurde nicht gefunden"; fi
}

case "$WAS" in
  vorher) vorher ;;
  nachher) nachher ;;
  weg) rm -f "$D/rechnung-mai.pdf" "$D/ausgaben.xlsx" "$D/brief.docx" "$A"/flows/hell.*; rm -rf "$WEB"; web_aus; ok "weggeräumt" ;;
  *) echo "Aufruf: vorher|nachher|weg <konto>"; exit 2 ;;
esac
echo "FEHLER GESAMT: $F"
[ $F = 0 ] && echo "HELFER $WAS: ALLES OK"
exit $F
