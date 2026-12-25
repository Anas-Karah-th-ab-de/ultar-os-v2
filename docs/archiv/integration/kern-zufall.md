# Zufallsdienst des Ultar-Kerns (ChaCha20-DRBG, Entropie-Quellen, Gesundheitstests)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 05.12.2026 · geprüft gegen `main` ddef2a80 + Zweig `fix/zufall-entropie` · Beleg: Linux (Host-Tests `ultar-zufall`, 18 Tests) und QEMU/TCG (05.12.2026: nur Jitter, Jitter + virtio-rng, `-cpu max`); Gerät unbelegt

## Zweck

Jede Zufallszahl im Kern (TCP-Folgenummern, Ports, Schlüssel, Marken, `AT_RANDOM`, `getrandom`,
`/dev/random`, `/dev/urandom`) kommt aus einem Generator: ChaCha20-DRBG hinter einem SHA-256-Entropie-Pool. Er gibt
nur aus, wenn er aus geprüften Quellen mit 256 angerechneten Bit gesät ist – nie einen schwachen Ersatz.

## Aufbau

Code: Logik in `system/core/ultar-zufall` (no_std, ohne `unsafe`, auf dem Host getestet), Prozessorbefehle, Sperre
und Schnittstelle in `kernel/ultar-kern/src/zufall.rs`; `getrandom` in `syscall.rs` (`sys_getrandom`).

- **Pool** (`drbg::Drbg::mischen`): jede Eingabe geht mit ihrem Kredit durch SHA-256 in einen 256-Bit-Pool. Bei
  256 Bit Kredit wird der Schlüssel neu aus dem Pool abgeleitet (Reseed-Zähler `reseeds`), der Pool läuft über einen
  zweiten Hash weiter; erst dann gilt der Generator als **gesät**.
- **Ausgabe** (`Drbg::erzeugen`): ChaCha20-Blöcke (RFC 8439, 64-Bit-Blockzähler, Nonce 0). Nach **jeder** Anfrage
  wird der nächste Block der neue Schlüssel (fast key erasure). Nach 1 MiB Ausgabe wird der Schlüssel neu aus dem
  Pool abgeleitet; der Kern mischt vorher frische RDSEED-/RDRAND-Werte ohne Kredit ein. Ungesät: `NichtGesaet`,
  nichts wird geschrieben.
- **Quellen und Kredit**:

| Quelle | Kredit | Prüfung |
|---|---|---|
| RDSEED | 64 Bit je Wert | Stapel von 8 Werten: 0, alle Bits 1 oder wiederholter Wert (auch gegen den letzten Wert des vorigen Stapels) → Stapel verworfen, Befehl bis zum Neustart aus (`cpu::pruefen`; AMD 15h/16h nach Resume: immer `0xFFFF…`, Zen 5: RDSEED 0) |
| RDRAND | 32 Bit je Wert | wie RDSEED |
| Zeit-Jitter (RDTSC-Differenzen um kleine, datenabhängige Speicherarbeit) | 1/16 Bit je Probe | NIST SP 800-90B §4.4 (unten) |
| virtio-rng | 64 Bit je 8 Byte | keine eigene (der Wirt bürgt) |

- **Gesundheitstests der Jitter-Rohquelle** (`gesundheit`), auf den rohen Proben vor dem Hash. Angesetzte
  Min-Entropie H = 0,5 Bit je Probe, Fehlalarm α = 2^-20 je Test:
  - Repetition Count Test: C = 1 + ⌈20 / H⌉ = **41** gleiche Proben in Folge → Fehler.
  - Adaptive Proportion Test: Fenster W = 512, C = 1 + CRITBINOM(512, 2^-0,5, 1 − 2^-20) = **410** → Fehler (der
    Host-Test rechnet beide Grenzen nach).
  - Start-up-Test: die ersten **1024** Proben nach dem Start und nach jedem Fehler werden geprüft, gehen in den
    Hash, bekommen aber keinen Kredit. Danach laufen beide Tests fortlaufend weiter.
  - Kredit 1/16 Bit je bestandener Probe – achtmal weniger als die 0,5 Bit, die die Grenzen verteidigen
    (Übersammel-Faktor 8): Säen nur aus Jitter braucht 1024 + 4096 Proben.
  - Fehler: die Proben der laufenden Sammlung werden verworfen (kein Hash, kein Kredit), der Start-up-Test beginnt
    neu. Nach **3** Fehlern seit dem Start ist die Quelle bis zum Neustart aus (Wiederholen bis zum Bestehen würde
    die bestehenden Proben auswählen).
- **Sperre (SMP)**: ein `spin::Mutex` mit abgeschalteten Unterbrechungen um den ganzen Zustand (Generator,
  Test-Zustand, letzte Prozessorwerte). Zwei Kerne können keine Aktualisierung überschreiben oder denselben
  Schlüsselstrom ausgeben (Schlüsselwechsel und Zähler unter derselben Sperre); die Proben einer Jitter-Sammlung
  stammen von einem Kern ohne fremde Zwischenstände im Test; eine Unterbrechung, die Zufall will, kann sich nicht
  auf dem eigenen Kern verklemmen. Preis: während des Säens drehen andere Kerne, die Zufall wollen, in der Sperre.
  Protokollzeilen werden erst nach dem Freigeben geschrieben.

## Verhalten und Grenzen

- **Ungesät** (kein RDSEED/RDRAND, das die Prüfung besteht, Jitter-Quelle durchgefallen oder aus, noch kein
  virtio-rng): `getrandom` ohne `GRND_NONBLOCK` schläft 10 ms und wird wiederholt, mit `GRND_NONBLOCK` → `EAGAIN`;
  `GRND_INSECURE` wartet ebenfalls (Linux gäbe hier ungesäte Bytes aus); unbekannte Flags oder
  `GRND_RANDOM|GRND_INSECURE` → `EINVAL`. Lesen aus `/dev/random`/`/dev/urandom` schläft und wird wiederholt.
  Kern-interne Aufrufer (`zufall::bytes`/`u64`, z. B. `AT_RANDOM`, TCP) warten, bis eine Quelle liefert (Sperre
  frei, Unterbrechungen wie vorher, damit virtio-rng einmischen kann) und melden das einmal im Protokoll. Ohne jede
  Quelle bleibt so ein Aufrufer stehen – gewollt: kein stiller Rückfall auf schwache Werte.
- `init` beim Start meldet `[zufall] chacha20-drbg gesaet, quellen: …` oder eine WARNUNG „NICHT gesaet“; verworfene
  Quellen stehen mit Grund im Protokoll (`RDRAND verworfen: …`, `Jitter verworfen: Repetition Count Test …`).
- `sicherheit` zeigt `zufall chacha20-drbg gesaet|ungesaet (quellen)`; Jitter erscheint nur, wenn eine Sammlung
  die Tests bestanden hat.
- Grenzen: H = 0,5 Bit ist eine konservative Annahme, keine Messung nach SP 800-90B §6 (keine IID-/Non-IID-
  Schätzung über eine Million Proben auf Zielhardware). virtio-rng und andere Quellen von außen werden nicht
  geprüft. Die Prüfung der Prozessorwerte erkennt Festwerte und Wiederholungen, keinen subtil verzerrten Generator.

## Prüfung

```bash
CARGO_BUILD_JOBS=2 cargo test -p ultar-zufall          # 18 Tests: SHA-256, ChaCha20 (RFC 8439 §2.3.2, A.1),
                                                       # Health-Tests, DRBG, RDRAND-Prüfung
bash scripts/build-kern.sh && IMG=1 bash scripts/build-kern.sh
CPU="qemu64,-rdrand,-rdseed" SMP=2 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "sicherheit" "/bin/schutztest"
```

* Linux (05.12.2026): 18/18 Tests – konstante Quelle → Repetition Count Test, 94 % bzw. 80 % ein Wert ohne lange
  Folgen → Adaptive Proportion Test, gleichverteilte, 8-wertige und 2-wertige Quellen bestehen mit 256 Bit nach
  genau 1024 + 4096 Proben; nach einem Fehler erst wieder Start-up-Test, nach 3 Fehlern aus; DRBG: keine Ausgabe
  ungesät, Bekannt-Antwort der ersten Ausgabe, neuer Schlüssel nach jeder Anfrage, Reseed nach 1 MiB, keine
  wiederholten 16-Byte-Blöcke über 3 MiB und mehrere Reseeds.
* QEMU/TCG (05.12.2026): `-cpu qemu64,-rdrand,-rdseed` → `[zufall] chacha20-drbg gesaet, quellen: jitter`
  (Jitter besteht die Tests); dazu `virtio-rng-pci` → `jitter+virtio-rng`; `-cpu max` →
  `rdseed+rdrand+jitter`. `schutztest` prüft in allen drei Fällen getrandom (mit/ohne `GRND_NONBLOCK`), `EINVAL`
  für falsche Flags und `/dev/urandom` (SCHUTZTEST: ALLES OK).
* Nicht belegt: der Weg „ungesät“ im laufenden Kern (Blockieren, `EAGAIN`) – nur in den Host-Tests der Logik; ein
  AMD-Prozessor mit dem RDRAND-Fehler; Jitter auf echter Hardware ohne RDRAND.

## Offen

- siehe `docs/ROADMAP-SECURITY.md` S3b – Min-Entropie-Schätzung nach SP 800-90B §6 auf Zielhardware, Prüfung
  von virtio-rng-Eingaben.
