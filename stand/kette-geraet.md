# kette – Gerätelauf (Punkte 7.13, 7.14, 7.16, 7.17, 7.23, 7.26), alles nur lesend, zusammen unter einer Minute

Die Phase `geraet` von `tools/geraet-lebenszyklus` reicht für 7.13, 7.14, 7.16, 7.17 (Auswertung: `tools/kern-test/geraet-ablesen.sh --datei <datei>`).
Zwei Bedingungen und zwei kurze Zusätze:

1. **Erst nach dem ZWEITEN Start nach der Neuinstallation ablesen.** Beim ersten Start liegt das Geheimnis der Kennung noch kurz als Datei da; „no plain file on
   the disk“ (7.17) gilt ab dem zweiten. Direkt über den Entwicklerzugang: `tools/kern-test/geraet-ablesen.sh root@<gerät> -p 2222`
   Erwartet: letzte Zeile `GERAET-ABLESEN: ALLES OK`, darüber u. a. `ok    7.14: KPTI off, this CPU does not need it`,
   `ok    7.17: installation secret sealed under the TPM's key, no plain file on the disk`.
2. **Mit offener SSH-Sitzung ablesen** (sonst steht bei V-15 nur „note“, 7.23).
3. Zusatz 7.13: `filtertest` (liegt neben `schutztest` in `kernel/ultar-kern/user`, statisch gebaut) hinüberkopieren und starten; erwartet `FILTERTEST: ALLES OK`.
4. Zusatz 7.26, danach unter Ubuntu am selben Rechner als root: `python3 tools/kern-test/tpmnv.py --geraet <Fassung des Pakets>`; erwartet
   `TPM-ANKER: ALLES OK (INTC, floor <Fassung>)`. Am 25.12.2026 mit 9018 schon grün; mit einer HÖHEREN Fassung zeigt der Lauf zusätzlich, dass die Untergrenze steigt.
