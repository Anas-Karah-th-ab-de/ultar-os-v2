#!/bin/sh
# Oberfläche am Gerät: legt eine Probeseite und Dateien bereit, sieht nebenher zu und sagt nachher, was geschah
# (OFFEN-PLAN 1.5, 1.9, 2.10b, 7.6a, 7.10a, 11.1, 11.8, 11.12, 11.14, 2.24). Zu den Klicks dazwischen: docs/archiv/integration/ultar-web.md, „On the device“.
# Läuft in Ultar als root, nur busybox; die Person muss angemeldet sein (ihre Dateien liegen dann in /data/ultar/areas):
#
#   sh geraet-ober.sh vorher <konto>     Dateien, Probeseite http://203.0.113.96:8096/, Zuschauer
#   sh geraet-ober.sh aussen <konto>     ein anderes Programm schreibt in die offene Textdatei (11.1)
#   sh geraet-ober.sh nachher <konto>    je Punkt OK oder FEHLER, letzte Zeile „OBER nachher: ALLES OK“
#   sh geraet-ober.sh sprache <konto>    ohne Handgriff: spricht der Bildschirmleser, sind die farbigen Emoji da (1.5)
#   sh geraet-ober.sh weg <konto>        räumt alles weg
#
# Der Browser öffnet nichts auf diesem Gerät und nichts im Heimnetz (apps/ultar-web, privacy/guard.rs). Darum bekommt das Gerät für die
# Probe eine Adresse aus dem Bereich für Beispiele (RFC 5737) dazu; das Programm tuntest daneben hält sie, hinaus geht davon nichts.
# Ist IPv6 an, spielt tuntest auch einen Nachbarn im eigenen Netz mit öffentlicher Adresse: 2001:db8:77:9::2 (browser.txt, „ipv6-tunnel“).
#
# WURZEL=<ordner>: ein nachgebauter Baum statt des Geräts (Probe des Skripts), dort ADR=127.0.0.1.
R=${WURZEL:-}; WAS=${1:-}; P=${2:-}; F=0; ADR=${ADR:-203.0.113.96}; IP=$ADR:8096
export ULTAR_BUS_SOCKET="${ULTAR_BUS_SOCKET:-/run/ultar/bus/system.sock}" # ohne ihn antwortet usettings nicht
A=$R/data/ultar/areas; D=$A/documents; W=$R/data/ultar/ober-probe; V=$W/verlauf
SSH=$R/data/ultar/entwickler/authorized_keys; CAM=$R/data/ultar/camerad/people/$P/apps
WEB=$R/data/ultar/appdata/browser; BAR=$R/data/ultar/desktop/$P/bar.json
LISTE=.ultar-unsaved # daraus sagt der Starter, was ein Programm nicht zurückbrachte (ultar-launcher, unsaved.rs)
TERMINE=$R/data/ultar/calendar; PKG=$R/usr/lib/ultar/pkg/espeak-ng/bin/espeak-ng
KEY=AAAAC3NzaC1lZDI1NTE5AAAAICvYc9VDJeQqNPKSLFUyXB/HGbgfmFdE/VQlZLkOwNEU
ok() { echo "OK          $*"; }
nein() { echo "FEHLER      $*"; F=$((F + 1)); }
[ -n "$P" ] || { echo "Aufruf: vorher|aussen|nachher|sprache|weg <konto>"; exit 2; }

lege() { # <name> [<rechte>]: von der Eingabe in die Dokumente der Person
  cat >"$D/$1" || { nein "$1 nicht angelegt"; return; }
  chgrp 836 "$D/$1" 2>/dev/null; chmod "${2:-660}" "$D/$1"
}

hat() { grep -q -- "$1" "$2" 2>/dev/null; }
warte() { i=0; while [ ! -s "$1" ] && [ $i -lt 20 ]; do sleep 1; i=$((i + 1)); done; } # <datei>: bis etwas darin steht
browser() { find "$WEB" -name "$1" 2>/dev/null | head -1; }

# Der Stand als Zeilen; nur was sich ändert, kommt in den Verlauf
stand() {
  hat "$KEY" "$SSH" && echo "schluessel da" || echo "schluessel weg"
  hat '^camera$' "$CAM" && echo "kamera immer" || echo "kamera frei"
  hat "$IP" "$(browser bookmarks.tsv)" && echo "lesezeichen da" || echo "lesezeichen weg"
  hat 'Meine Probe' "$(browser bookmarks.tsv)" && echo "name neu" || echo "name alt"
  hat "$IP" "$(browser history.tsv)" && echo "besuch da" || echo "besuch weg"
  t=$(browser '*.kdbx'); [ -n "$t" ] && echo "tresor $(sha256sum "$t" | cut -c1-12)" || echo "tresor weg"
  [ -f "$BAR" ] && echo "leiste $(sha256sum "$BAR" | cut -c1-12)" || echo "leiste ohne"
  grep -rqs 'Probe-Termin' "$TERMINE" && echo "termin da" || echo "termin weg"
  case "$(usettings get appearance.wallpaper.mode 2>/dev/null)" in *custom*) echo "hintergrund eigen" ;; *) echo "hintergrund system" ;; esac
}

zuschauer() { # läuft höchstens zwei Stunden nebenher
  stand >"$W/alt"; sed 's/^/anfang /' "$W/alt" >"$V"; i=0
  while [ ! -e "$W/ende" ] && [ $i -lt 3600 ]; do
    sleep 2; i=$((i + 1)); stand >"$W/neu"
    cmp -s "$W/alt" "$W/neu" && continue
    grep -vxFf "$W/alt" "$W/neu" | sed "s/^/$(date +%H:%M:%S) /" >>"$V"; mv "$W/neu" "$W/alt"
  done
}

sprache() { # die Sprachausgabe läuft genau so lange, wie sie zu hören ist (der Ton geht nur knapp vor dem Ohr her)
  if [ -x "$PKG" ]; then ok "1.5 Sprachausgabe im Abbild"; else nein "1.5 ${PKG#"$R"} fehlt"; return; fi
  if [ -s "$R/usr/share/ultar/lizenzen/espeak-ng/COPYING" ]; then ok "1.5 ihr Lizenztext"; else nein "1.5 ihr Lizenztext fehlt"; fi
  if [ -n "$(find "$R/usr/share/ultar/fonts/Zsye" -type f -size +100 2>/dev/null)" ]; then ok "1.5 farbige Emoji im Abbild"
  else nein "1.5 farbige Emoji fehlen (fonts/Zsye)"; fi
  usettings set accessibility.screen_reader true >/dev/null || { nein "1.5 der Bildschirmleser lässt sich nicht einschalten"; return; }
  n=0; i=0; g= # jede Ansage ist ein eigener Prozess; fünfmal in der Sekunde nachsehen, eine Ansage dauert oft nur eine
  while [ $i -lt 50 ]; do
    for p in $(pidof espeak-ng); do case "$g " in *" $p "*) ;; *) g="$g $p"; n=$((n + 1)) ;; esac; done
    i=$((i + 1)); sleep 0.2
  done
  usettings reset accessibility.screen_reader >/dev/null
  if [ $n -ge 1 ]; then ok "1.5 gesprochen: $n Ansagen in 10 Sekunden"; else nein "1.5 nichts gesprochen"; fi
  i=0; while pidof espeak-ng >/dev/null && [ $i -lt 10 ]; do i=$((i + 1)); sleep 1; done
  if pidof espeak-ng >/dev/null; then nein "1.5 die Sprachausgabe bleibt übrig"; else ok "1.5 danach still"; fi
}

ende() { # Zuschauer, Probeserver und Adresse eines früheren Laufs
  [ -d "$W" ] || return 0
  : >"$W/ende"; for p in $(cat "$W/pid" 2>/dev/null); do kill "$p" 2>/dev/null; done; sleep 3
}

vorher() {
  [ -d "$D" ] || { nein "$D fehlt: Die Person ist nicht angemeldet"; return; }
  ende; rm -rf "$W"; mkdir -p "$W/www"; chmod 755 "$W" "$W/www"
  printf 'Zeile eins\nZeile zwei\n' | lege ober-text.txt
  printf 'Diese Datei ist schreibgeschützt.\n' | lege ober-fest.txt 440
  printf 'Probe eins\n' | lege probe-eins.txt; printf 'Probe zwei, laengere.\n' | lege probe-zwei.txt
  printf 'ssh-ed25519 %s ober-probe\n' "$KEY" | lege ober-schluessel.txt
  printf '😀 🐈 🇸🇾 🍐\n' | lege ober-emoji.txt; : | lege ober-verlauf.txt
  base64 -d >"$W/www/probe-bild.png" <<'E'
iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAIAAADYYG7QAAAAU0lEQVR42u3XMQ0AIAwEQJQwIwJNyEETspBQmhBYLvn5e1vbUvsIs2YLc6unAAEBAQEBJU
Evh530AAEBAQEBZUG2PRAQEBCQv8z5AQQEBAT0FbQBLntfl2uC5RYAAAAASUVORK5CYII=
E
  cat >"$W/www/index.html" <<'E'
<!doctype html><html lang=de><head><meta charset=utf-8><title>Probe 0 von 8</title><style>
body{margin:16px;font:18px sans-serif;background:#fff;color:#111;width:900px}
.z{margin:0;height:56px;display:flex;align-items:center;gap:16px;border-bottom:1px solid #ccc}
.z b{width:330px;white-space:nowrap} .z i{margin-left:auto;font-style:normal;color:#a00} .z i.ok{color:#080}
input,select,button,textarea,div.f{font:18px sans-serif;height:36px;width:260px;box-sizing:border-box}
textarea,div.f{height:52px;border:1px solid #888;overflow:auto;white-space:pre-wrap}
</style></head><body><h1 id=n>0 von 8</h1>
<div class=z><b>1 Auswahl: Birne</b><select id=e1><option>Apfel<option>Birne<option>Kirsche</select></div>
<div class=z><b>2 Fragen: OK, OK, hallo, OK</b><button id=e2>Fragen</button></div>
<div class=z><b>3 Dateien: probe-eins, probe-zwei</b><input id=e3 type=file multiple></div>
<div class=z><b>4 Adresse des Links ins Feld</b><a id=l href="https://example.com/ziel-der-probe">Link</a><input id=e4></div>
<div class=z><b>5 Bild sichern (Rechtsklick)</b><img id=e5 src=probe-bild.png width=48 height=48></div>
<div class=z><b>6 Rechtsklick: ausschneiden</b><input id=e6 value="Ausschnitt 6"></div>
<div class=z><b>7 Drei Zeilen kopieren</b><textarea id=q></textarea></div>
<div class=z><b>&nbsp;&nbsp;und hier einfügen</b><textarea id=e7></textarea></div>
<div class=z><b>8 hier auch einfügen</b><div class=f id=e8 contenteditable></div></div>
<div class=z><b>9 Schriften (von selbst)</b><span>漢字 ひカ 한글 กข سطر 😀😺</span><i id=o9></i></div>
<script>
var drei='Zeile eins\nسطر ثانٍ\nZeile drei', fertig={}, $=function(i){return document.getElementById(i)};
$('q').value=drei;
function sag(nr,was){ // das Ergebnis steht im Protokoll des Probeservers
  new Image().src='/m/'+nr+'/'+encodeURIComponent(was)+'/'+Date.now();
  if(was=='ok')fertig[nr]=1;
  var o=$('o'+nr); if(!o){o=document.createElement('i');o.id='o'+nr;$('e'+nr).parentNode.appendChild(o)}
  o.textContent=was=='ok'?'gut':was; o.className=was=='ok'?'ok':''; // „ok“ hieße wie der Knopf der Dialoge
  var z=Object.keys(fertig).length; $('n').textContent=document.title=(z==8?'Probe fertig: ':'Probe ')+z+' von 8';
}
$('e1').onchange=function(){sag(1,this.value=='Birne'?'ok':'falsch')};
$('e2').onclick=function(){alert('Eine Meldung der Seite');var c=confirm('Weiter?');var a=prompt('Bitte hallo eingeben','');
  sag(2,c===true&&a==='hallo'?'ok':'falsch-'+c+'-'+a)};
$('e3').onchange=function(){var d=Array.from(this.files).map(function(f){return f.name+'='+f.size}).sort().join(',');
  sag(3,d=='probe-eins.txt=11,probe-zwei.txt=22'?'ok':'falsch-'+d)};
$('e4').oninput=function(){sag(4,this.value.trim()==$('l').href?'ok':'falsch')};
$('e6').oninput=function(){sag(6,this.value===''?'ok':'falsch')};
$('e7').oninput=function(){sag(7,this.value===drei?'ok':'falsch-'+this.value.split('\n').length+'-Zeilen')};
$('e8').oninput=function(){var z=this.innerText.replace(/\n+$/,'').split(/\n+/);
  sag(8,z.join('\n')===drei?'ok':'falsch-'+z.length+'-Zeilen')};
$('l').onclick=function(){return false};
function bild(z){var c=document.createElement('canvas');c.width=c.height=40;var g=c.getContext('2d');
  g.font='30px sans-serif';g.fillText(z,2,32);return g.getImageData(0,0,40,40).data}
window.onload=function(){ // fehlt eine Schrift, sind zwei verschiedene Zeichen dasselbe Kästchen
  var fehlt=[['zh','漢','字'],['ja','ひ','カ'],['ko','한','글'],['th','ก','ข'],['ar','س','ط']].filter(function(p){
    var a=bild(p[1]),b=bild(p[2]);return a.join()==b.join()||!a.some(function(x){return x})}).map(function(p){return p[0]});
  sag(9,fehlt.length?'fehlt-'+fehlt.join('-'):'ok');
  var e=bild('😀'),bunt=0;for(var i=0;i<e.length;i+=4)
    if(e[i+3]&&Math.max(e[i],e[i+1],e[i+2])-Math.min(e[i],e[i+1],e[i+2])>40)bunt++;
  new Image().src='/m/emoji/'+(bunt>50?'farbig':'einfarbig')+'/0';
};
</script></body></html>
E
  chmod 644 "$W"/www/*; cat "$0" >"$W/skript.sh"
  for d in "$R"/data/ultar/appdata/foreign.*; do # als hätte dieses Programm „Probe-Brief.txt“ nicht zurückgebracht
    [ -d "$d" ] || continue
    echo Probe-Brief.txt >>"$d/$LISTE"; chown "$(stat -c %u:%g "$d")" "$d/$LISTE"
    echo "$d" >"$W/fremd"; break
  done
  t=${0%/*}/tuntest # ein älteres kennt „adresse“ nicht und stellte die Netzkarte um
  case $ADR in 127.*) ;; *)
    grep -q TUNTEST-adresse "$t" || { nein "$t fehlt oder ist zu alt"; return; }
    n=2001:db8:77:9::; grep -q TUNTEST-nachbar "$t" || n=
    # shellcheck disable=SC2086 # ohne Nachbarn kein leeres Wort
    setsid "$t" adresse "$ADR" $n >"$W/adresse.log" 2>&1 </dev/null & echo $! >"$W/pid"; warte "$W/adresse.log"
    grep -q "$ADR ok" "$W/adresse.log" || nein "die Adresse $ADR: $(cat "$W/adresse.log") (läuft ein VPN?)" ;;
  esac
  setsid busybox httpd -f -vv -p "$IP" -h "$W/www" >"$W/seite.log" 2>&1 </dev/null &
  echo $! >>"$W/pid"; sleep 1
  if busybox wget -q -O /dev/null http://$IP/; then ok "Probeseite http://$IP/"; else nein "Probeseite antwortet nicht"; fi
  setsid sh "$W/skript.sh" zuschauer "$P" >/dev/null 2>&1 </dev/null &
  warte "$V"; if [ -s "$V" ]; then ok "Zuschauer läuft"; else nein "Zuschauer läuft nicht"; fi
}

seite() { # <nr> <worte>: der letzte Bericht der Probeseite dazu
  z=$(grep -oE "(url:|GET )/m/$1/[^/ ]*" "$W/seite.log" 2>/dev/null | tail -1 | cut -d/ -f4) # „url:“ schreiben ältere busybox
  if [ "$z" = ok ]; then ok "2.10b $2"; else nein "2.10b $2: ${z:-nicht gemacht}"; fi
}

folge() { # <nummer> <worte> <zeile> [<zeile> …]: kamen diese Zeilen in dieser Reihenfolge?
  n=$1; w=$2; shift 2; ab=1
  for z in "$@"; do
    i=$(tail -n +$ab "$V" 2>/dev/null | grep -v '^anfang' | grep -n -m1 -- " $z" | cut -d: -f1)
    [ -n "$i" ] || { nein "$n $w: „$z“ kam nicht"; return; }
    [ $ab = 1 ] && i=$((i + $(grep -c '^anfang' "$V")))
    ab=$((ab + i))
  done
  ok "$n $w"
}

gleich() { # <nummer> <worte> <erwartet> <gefunden>
  if [ "$3" = "$4" ]; then ok "$1 $2"; else nein "$1 $2: ${4:-nichts}"; fi
}

nachher() {
  sleep 3; : >"$W/ende"
  seite 1 "Auswahlliste"; seite 2 "Meldung, Rückfrage und Eingabe der Seite"; seite 3 "zwei Dateien über die Systemauswahl"
  seite 4 "Linkadresse kopiert und eingefügt"; seite 6 "Ausschneiden im Feld"; seite 7 "drei Zeilen in ein Textfeld eingefügt"
  seite 8 "drei Zeilen in einen bearbeitbaren Teil eingefügt"; seite 9 "Schrift für Chinesisch, Japanisch, Koreanisch, Thai, Arabisch"
  b=$(sha256sum "$W/www/probe-bild.png" | cut -d' ' -f1)
  if find "$A" -type f -size -2 -exec sha256sum {} + 2>/dev/null | grep -q "^$b"; then ok "2.10b Bild gespeichert, Byte für Byte gleich"
  else nein "2.10b kein gespeichertes Bild gefunden"; fi
  gleich 11.1 "die fremde Änderung steht noch in ober-text.txt" "von aussen" "$(tail -n 1 "$D/ober-text.txt" 2>/dev/null)"
  k=$(grep -lr 'Ausschnitt 6' "$A" 2>/dev/null | grep -v '/ober-text.txt$' | head -1)
  if [ -n "$k" ]; then ok "11.1, 2.10b der eigene Text (aus dem Browser ausgeschnitten) liegt in der Kopie ${k##*/}"
  else nein "11.1 keine Kopie mit „Ausschnitt 6“"; fi
  gleich 11.1 "ober-fest.txt (schreibgeschützt) unverändert" 'Diese Datei ist schreibgeschützt.' "$(cat "$D/ober-fest.txt" 2>/dev/null)"
  folge 7.6a "Schlüssel hinzugefügt und wieder entfernt" "schluessel da" "schluessel weg"
  folge 7.10a "„Immer“ für die Kamera gegeben und zurückgenommen" "kamera immer" "kamera frei"
  folge 11.8 "Lesezeichen gesetzt, umbenannt, entfernt" "lesezeichen da" "name neu" "lesezeichen weg"
  folge 11.8 "Besuch im Verlauf, dann gelöscht" "besuch da" "besuch weg"
  t=$(browser '*.kdbx'); [ -n "$t" ] && t=$(od -An -tx1 -N 12 "$t" | tr -d ' \n' | cut -c1-16,21-24)
  gleich 11.8 "Tresor angelegt (KeePass 4)" 03d9a29a67fb4bb50400 "$t"
  folge 11.8 "eine Anmeldung im Tresor gesichert" "tresor [0-9a-f]" "tresor [0-9a-f]"
  gleich 11.14 "aus dem Verlauf der Zwischenablage eingefügt" zweieins "$(cat "$D/ober-verlauf.txt" 2>/dev/null)"
  folge 11.14 "Termin angelegt und wieder gelöscht" "termin da" "termin weg"
  z=$(uupdate policy --socket "$ULTAR_BUS_SOCKET" --lang en 2>/dev/null | sed -n 's/^Time window (\(.*\)): .*/\1/p')
  case "$(usettings get datetime.timezone.name 2>/dev/null)" in
    *"${z:-nichts}"*) ok "2.24 das Zeitfenster der Updates gilt in der Zeitzone $z" ;;
    *) nein "2.24 das Zeitfenster der Updates gilt in „${z:-nichts}“, nicht in der Zeitzone der Einstellungen" ;;
  esac
  folge 11.12 "eigenes Hintergrundbild, danach wieder das des Systems" "hintergrund eigen" "hintergrund system"
  if [ ! -s "$W/fremd" ]; then echo "            11.12 Mitteilung nicht geprüft: kein Programm eines anderen Systems eingebaut"
  elif hat Probe-Brief "$(cat "$W/fremd")/$LISTE"; then nein "11.12 „Probe-Brief.txt ist nicht gespeichert“ kam nicht"
  else ok "11.12 Mitteilung „Probe-Brief.txt ist nicht gespeichert“ kam"; fi
  folge 1.9 "Leiste geändert und für die Person gespeichert" "leiste [0-9a-f]"
  gleich 1.5 "Emoji auf der Probeseite in Farbe" farbig "$(grep -oE '(url:|GET )/m/emoji/[a-z]*' "$W/seite.log" 2>/dev/null | tail -1 | cut -d/ -f4)"
  echo "Leiste: $(cut -c1-200 "$BAR" 2>/dev/null)"
  echo "Verlauf:"; cat "$V"
}

case "$WAS" in
  vorher) vorher ;;
  zuschauer) zuschauer; exit 0 ;;
  aussen) printf 'Zeile eins\nZeile zwei\nvon aussen\n' >"$D/ober-text.txt" && ok "ober-text.txt von außen geändert" ;;
  nachher) nachher ;;
  sprache) sprache ;;
  weg) ende; [ -s "$W/fremd" ] && sed -i '/^Probe-Brief.txt$/d' "$(cat "$W/fremd")/$LISTE" 2>/dev/null; rm -rf "$W"
    rm -f "$D"/ober-*.txt "$D"/probe-eins.txt "$D"/probe-zwei.txt; ok "weggeräumt" ;;
  *) echo "Aufruf: vorher|aussen|nachher|sprache|weg <konto>"; exit 2 ;;
esac
echo "FEHLER GESAMT: $F"
[ $F = 0 ] && echo "OBER $WAS: ALLES OK"
exit $F
