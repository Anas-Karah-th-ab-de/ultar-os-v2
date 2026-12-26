# Läuft in Ultar als root (Laborkern mit `ferntest`, ultar/pruefung.sh auf der Startpartition der Zielplatte);
# geschrieben von vorbereiten.py, das die Zeile PHASE=… davorsetzt (mit --modell auch MODELL=<Sekunden>). Nur busybox. Ergebnis auf dem Stick
# (Partition ULTAR-PRUEF, ultar-pruef/ergebnis-<phase>.txt) und in /data/lebenslauf-protokoll/.
BUS=/run/ultar/bus/system.sock; D=/data/lebenslauf; L=/data/lebenslauf-protokoll
umask 022; mkdir -p $L; E=$L/$PHASE.txt; : > $E; P=
for i in $(seq 90); do
  for d in /media/*/ultar-pruef; do [ -f "$d/kennung" ] && P=$d; done
  [ -n "$P" ] && break; sleep 1
done
sag() { echo "$*" >> $E; }
ablegen() { sync; [ -n "$P" ] && cp $E "$P/ergebnis-$PHASE.txt"; sync; }
[ -n "$P" ] || sag "FEHLER kein Stick"
if [ -n "$P" ] && grep -q "^FERTIG" "$P/ergebnis-$PHASE.txt" 2>/dev/null; then exit 0; fi
summe() { sag "SUMME $(cd $D && find . -type f | sort | while read -r f; do sha256sum "$f"; done | sha256sum | cut -c1-64) $(find $D -type f | wc -l)"; }
upd() { uupdate "$@" --socket $BUS --lang en >> $E 2>&1; sag "ENDE $1 $?"; }
warte() { # Text in `uupdate status`, höchstens 300 s
  for i in $(seq 150); do
    if uupdate status --socket $BUS --lang en 2>/dev/null | grep -qF "$1"; then sag "ERREICHT $1"; return 0; fi
    sleep 2
  done
  uupdate status --socket $BUS --lang en >> $E 2>&1; sag "NICHT $1"; return 1
}
sekunde() { cut -d. -f1 /proc/uptime; }
modell() { # das Modellpaket vom Stick (5.14c): was der Installer wählte und was der Modelldienst daraus gemacht hat
  [ -n "$MODELL" ] || return 0
  M=/data/ultar/models; von=$(sekunde)
  while [ ! -e $M/.installer-choice ] && [ $(($(sekunde) - von)) -lt $MODELL ]; do sleep 2; done
  sag "WAHL $(sed -n '/^\[models\]/,$p' /data/ultar/install/selection.toml | tr '\n' ' ')"
  sag "MODELL $(cat $M/.installer-choice 2>/dev/null || echo fehlt) $(($(sekunde) - von))"
  find $M -type f ! -name '.*' ! -path '*/.*' ! -name installed.toml | while read -r f; do
    sag "MODELLDATEI ${f##*/} $(stat -c %s "$f") $(sha256sum < "$f" | cut -c1-64)"
  done
}
Z=/data/ultar/entwickler; H=/data/ultar/entwickler-heim
zu() { rm -rf $Z/an $Z/authorized_keys $H/auftrag $H/ende; }  # der Zugang einer Sitzung, auch einer abgebrochenen
zu
sag "PHASE $PHASE"; sag "SLOT $(cat /proc/ultar/boot_slot)"; sag "VERSUCH $(cat /proc/ultar/boot_trial)"
sag "VERITY $(grep -E 'zustand|fassung' /proc/ultar/verity | tr '\n' ' ')"; sag "KERN $(cat /proc/version 2>/dev/null)"
sag "DATEN $(cat /sys/kernel/ultar/crypt) $(cat /sys/kernel/ultar/seal | tr '\n' ' ')"
warte "Running version:"
case $PHASE in
  erststart)
    mkdir -p $D/tief/ordner
    for n in 0 1 4095 65536 262147 1500001 33554432; do head -c $n /dev/urandom > $D/datei-$n; cp $D/datei-$n $D/tief/ordner/; done
    sync; summe; modell ;;
  update) summe; upd offline "$P/n1.uup"; upd apply; upd status ;;
  probe)
    summe
    for i in $(seq 150); do [ "$(cat /proc/ultar/boot_trial)" = bestaetigt ] && break; sleep 2; done
    sag "BESTAETIGT $(cat /proc/ultar/boot_trial)"; upd status ;;
  defekt) summe; upd offline "$P/defekt.uup"; upd apply; upd status ;;
  rueckkehr) summe; upd status; upd history 1; upd offline "$P/n0.uup"; upd apply ;;
  dauer)
    summe; W=/boot/efi/ultar/dauerlast; [ -f $W ] || sag "FEHLER $W fehlt"
    read -r minuten schritt < "$P/dauer-minuten"
    $W $minuten $schritt > $L/dauerlast.txt 2>&1 & pid=$!
    # Dienste, die erst bei Bedarf laufen und wieder enden, sind kein Ausfall
    sag "BEI_BEDARF $(for f in /etc/ultar/services/*.toml; do grep -q '^wake' "$f" && sed -n 's|^exec *= *".*/\([^/"]*\)".*|\1|p' "$f"; done | tr '\n' ' ')"
    tick=0
    while kill -0 $pid 2>/dev/null; do
      if [ $((tick % (schritt / 10))) = 0 ]; then
        dma=$(sed -n 's/^dma-fehler: \([0-9]*\).*/\1/p' /proc/ultar/iommu)
        sag "STAND $(cut -d' ' -f1 /proc/uptime) $(grep MemAvailable /proc/meminfo | tr -dc 0-9) $(ls /proc | grep -c '^[0-9]') $(grep -c ' 07 ' /proc/net/tcp) ${dma:-0}"
        sag "DIENSTE $(for p in /proc/[0-9]*; do n=$(cat $p/comm 2>/dev/null); case $n in ultar-*) echo "$n:${p#/proc/}" ;; esac; done | sort | tr '\n' ' ')"
        [ $((tick % 360)) = 0 ] && summe
        cp $E "$P/ergebnis-$PHASE.txt"; cp $L/dauerlast.txt "$P/dauerlast.txt"; sync
      fi
      tick=$((tick + 1)); sleep 10
    done
    wait $pid; sag "ENDE dauerlast $?"; cat $L/dauerlast.txt | grep -v "^KERN" | tail -14 >> $E; cp $L/dauerlast.txt "$P/dauerlast.txt"
    summe; upd status ;;
  geraet)
    G=/boot/efi/ultar/geraet; summe
    # was der Kern über sich sagt (geraet-ablesen.sh --datei wertet es aus)
    sag "ABLESEN"; uname -a >> $E
    for f in cpu-schutz kpti sysfilter verity rechte firewall boot_slot sicherheit; do sag "=== $f"; cat /proc/ultar/$f >> $E 2>&1; done
    # the device identity (7.17): names and modes, how long the TPM's key is, never what is inside
    sag "=== ident"; ls -ln /data/ultar/ident /run/ultar/ident >> $E 2>&1; sag "schluessel $(wc -c < /proc/ultar/ident_key 2>/dev/null)"
    sag "=== ende"
    for f in geraet iommu protokoll; do sag "--- $f"; tail -c 6000 /proc/ultar/$f >> $E 2>&1; sag; done
    # in Ruhe messen: der Anlauf der Dienste zählt nicht
    while [ "$(cut -d. -f1 /proc/uptime)" -lt 240 ]; do sleep 5; done
    for t in "geraet-kern.sh $G" geraet-dienste.sh geraet-paket.sh "geraet-verbund.sh $G" "netz-geraet.sh lesen" "netz-geraet.sh ipv6" "netz-geraet.sh sperre 192.0.2.1" \
      "geraet-modell.sh" "geraet-helfer.sh" "geraet-platte.sh $G"; do
      sag "SKRIPT $t"; sh $G/$t >> $E 2>&1; sag; sag "ENDE ${t%% *} $?"; cp $E "$P/ergebnis-$PHASE.txt"
    done
    [ -x $G/avxtest ] && { sag "SKRIPT avxtest"; $G/avxtest 2>&1 | tail -n 3 >> $E; sag "ENDE avxtest"; }
    [ -x $G/grossdatei ] && { sag "SKRIPT grossdatei"; $G/grossdatei names /data 2>&1 | tail -n 5 >> $E; sag "ENDE grossdatei"; } ;;
  sitzung)
    mkdir -p $Z $H/auftrag; cp /boot/efi/ultar/geraet/schluessel.pub $Z/authorized_keys; : > $Z/an; rm -f $Z/aus
    chmod 700 $Z $H $H/auftrag; chmod 600 $Z/*; chown -R 850:850 $Z; chown -R 851:851 $H
    fern() { usettings --socket $BUS --lang en set sharing.remote_control $1 >> $E 2>&1; sag "ENDE fern $?"; }
    fern true; ablegen
    while [ ! -e $H/ende ]; do  # <name>.sh -> <name>.txt, dann <name>.rc
      for a in $H/auftrag/*.sh; do
        [ -f "$a" ] || continue
        b=${a%.sh}; mv "$a" "$b.lauf"
        (sh "$b.lauf" > "$b.txt" 2>&1; r=$?; chown 851:851 "$b.txt"; echo $r > "$b.rc") &
      done
      sleep 1
    done
    zu; fern false; summe; sag "SITZUNG beendet" ;;
  abschluss) summe; upd status; sag "KONTO $(ls -l /data/ultar/auth | grep -c users)"; modell ;;
esac
sag "INTEGRITAET $(cat /proc/ultar/integritaet | tr '\n' ' ')"
sag FERTIG; ablegen
# geordnet zu Ende (init beendet die Dienste, /data wird ausgehängt): der Kaltstart der Frist ist ein Stromausfall, und das
# Dateisystem hat kein Journal – er konnte eine Datei halb gelöscht hinterlassen. Die Frist bleibt für den Fehlerfall.
sync; kill -INT 1
