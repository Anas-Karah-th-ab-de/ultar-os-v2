# Sicherheitsaudit SA-1 – Vergleich mit GrapheneOS, Qubes OS, Ubuntu, Fedora (und Tails)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Stand · Gilt: ja – Momentaufnahme des Audits SA-1

## Methode und Grenzen

- **Ultar** wird nach seinen eigenen Belegen bewertet (Skala unten, Nachweise in `SECURITY-EVIDENCE-MATRIX.md`).
- **Vergleichssysteme** werden **nur nach offizieller Dokumentation** bewertet, abgerufen am 13.12.2026 (Quellen am Ende). Das sind
  **Herstellerangaben (H)**. SA-1 hat keines dieser Systeme selbst getestet; einzige Ausnahme ist der frühere Vergleich gegen ein
  Ubuntu-26.04-Server-Abbild aus dem Projekt (AT-1/AT-2, `docs/integration/angriffstest.md`), der hier nicht als Bewertung zählt.
- Eintrag **„3+ H“** = laut offizieller Dokumentation implementiert; ob unabhängige Tests (Stufe 4/5) vorliegen, hat SA-1 nicht
  geprüft. **UNBEKANNT** = die gelesene Dokumentation sagt nichts dazu. Keine Zahl ist geschätzt.
- Skala: 0 nicht vorhanden · 1 Konzept · 2 teilweise · 3 implementiert, nicht ausreichend getestet · 4 durch reproduzierbare Tests
  nachgewiesen · 5 durch unabhängige Prüfung bestätigt.
- **Kein Gesamtsieger.** Bedrohungsmodelle und Plattformen sind verschieden: GrapheneOS ist ein Smartphone-System (Pixel), Qubes ein
  Desktop-System mit Xen-Isolation, Ubuntu und Fedora sind Allzweck-Distributionen, Tails ein flüchtiges System für Anonymität.
  Ultar Plattform A (Desktop) wird mit Qubes/Ubuntu/Fedora verglichen; Ultar Plattform B (A30) mit GrapheneOS/AOSP.

## 1. Desktop: Ultar A gegen Qubes OS, Ubuntu LTS, Fedora

| Bereich | Ultar A (Beleg) | Qubes OS | Ubuntu LTS | Fedora |
|---|---|---|---|---|
| Secure Boot | Mechanik 4 (OVMF, T1-02); Gerät 1 (keine eigenen Schlüssel eingeschrieben, V-04) | UNBEKANNT (nicht in den Systemanforderungen genannt) | 3+ H (shim → GRUB → signierter Kern, Lockdown im Integritätsmodus) | 3+ H (shim/signierter Kern; Details in SA-1 nicht abgerufen) |
| TPM | Messung 4 (swtpm), Sealing 0, Attestierung 0 | 3+ H nur für Anti Evil Maid (TPM „required for Anti Evil Maid“) | 3+ H Messung; TPM-FDE im Desktop-Installer laut Quelle „experimental in 24.04“ | UNBEKANNT |
| Rollback-Schutz | 4 (TPM-NV-Untergrenze, swtpm; Update-Rollback-Index E3) | UNBEKANNT | UNBEKANNT | UNBEKANNT |
| Kern-Härtung | 4 für W^X/NX/SMEP/SMAP/KPTI (QEMU); **ASLR 0, KASLR 0** (V-01) | 3+ H (Xen + Linux-Gäste) | 3+ H (ASLR inkl. Kern-ASLR, Stack-Protector, FORTIFY, PIE, Modul RO/NX laut Feature-Tabelle) | 3+ H (SELinux-Durchsetzung als Testfall der Installation) |
| Speicherisolation | 4 (Seitentabellen, Benutzerzeiger, SMAP; T2-01) | 3+ H (Hardware-Virtualisierung) | 3+ H | 3+ H |
| Prozessisolation | 4 (Rechte, Zellen, Filter; T2-01) | 3+ H zwischen VMs; **innerhalb eines Qubes keine Trennung** (Herstellerangabe) | 3+ H (AppArmor, seccomp, Namensräume eingeschränkt ab 24.04) | 3+ H (SELinux enforcing) |
| Treiberisolation | 2 (Treiber in Ring 0, nur DMA isoliert; V-07) | 3+ H (Netz- und USB-Geräte in eigenen VMs laut Qubes-Design) | 2 H (Treiber im Kern; IOMMU je nach Hardware) | 2 H (wie Ubuntu) |
| DMA-Schutz | 4 in QEMU (IOMMU-Pflicht, IR); Gerät in SA-1 0 | 3+ H (VT-d/AMD-Vi **Pflicht**) | 3+ H „depends on hardware support and firmware settings“ | UNBEKANNT |
| Netzisolation | 4 (Default-Deny, Port je Benutzer, Zell-Netz; T4-01) | 3+ H (Netz-VMs) | 2 H (ufw vorhanden, Standardzustand in der Quelle nicht genannt) | UNBEKANNT |
| Sandbox | 4 (App-Zellen, Bus Default-Deny) | 3+ H (VM je Bereich) | 3+ H (AppArmor/Snap) | 3+ H (SELinux) |
| Privilegientrennung | 3 (46/48 Dienste ohne root; Launcher und SSH-Lauscher stark, V-06/V-15) | 3+ H (dom0 klein, Arbeit in Qubes) | 3+ H | 3+ H |
| Update-Sicherheit | 4 Mechanik (Host + A/B in QEMU); Schlüssel online (V-02) | UNBEKANNT | UNBEKANNT (signiertes Archiv in der gelesenen Seite nur verlinkt) | 3+ H (signierte RPM-Inhalte als Änderungsvorschlag dokumentiert; Umsetzungsstand nicht geprüft) |
| Recovery | 4 (A/B, Rettungsabbild, Rückfall; AB-TEST 53, 3fb596b6) | UNBEKANNT | UNBEKANNT | UNBEKANNT |
| Exploit-Mitigation | 2 (W^X/SMEP/SMAP ja; ASLR fehlt; Retpoline/BHI fehlen) | 3+ H | 3+ H | 3+ H |
| Hardware-Attestierung | 0 | 3+ H nur als Anti Evil Maid | UNBEKANNT | UNBEKANNT |
| Lieferkette | 3 (Lock, deny, SBOM, Actions gepinnt, reproduzierbar E3; aber ein Konto ohne Review, Schlüssel online, V-02/V-03/V-10) | UNBEKANNT | UNBEKANNT | UNBEKANNT |

## 2. Mobil: Ultar B (Galaxy A30) gegen GrapheneOS und AOSP

Vorgabe des Inhabers 13.12.2026: Der A30-Code ist Altbestand und wird später komplett überholt; er zählt nicht in der Bewertung (Plattform D). Die Tabelle zeigt nur den heutigen Stand des Altbestands.

| Bereich | Ultar B | GrapheneOS | Android AOSP |
|---|---|---|---|
| Verified Boot | 0 (vbmeta leer, Flags 2; V-12) | 3+ H („Enhanced verified boot“, Prüfung von Firmware und OS bei jedem Start) | UNBEKANNT in SA-1 (AOSP-Doku nicht abgerufen) |
| Rollback-Schutz | 0 | 3+ H (Signaturschlüssel und Version gegen Downgrade; Bootloader/Radio-Versionsprüfung) | UNBEKANNT |
| Hardware-Keystore | 0 (nicht genutzt) | 3+ H (Secure Element, „very aggressive throttling“; StrongBox als Geräteanforderung) | UNBEKANNT |
| Hardware-Attestierung | 0 | 3+ H (Auditor, hardwaregestützt) | UNBEKANNT |
| App-Sandbox, SELinux, seccomp | UNBEKANNT/nicht belegt für B | 3+ H (verschärfte SELinux- und seccomp-bpf-Richtlinie) | UNBEKANNT |
| Memory Tagging | 0 (A30 ohne MTE) | 3+ H (hardened_malloc mit MTE, Kern-Allokatoren) | UNBEKANNT |
| ASLR | geerbt vom Linux-Kern 4.4 – nicht geprüft | 3+ H (über Linux/Android) | UNBEKANNT |
| Update-Sicherheit | UNBEKANNT (A30-Updates laut OFFEN-PLAN gestrichen) | 3+ H (Delta/OTA, signaturgeprüft, Rollback bei Fehlstart; Server ohne Signaturschlüssel) | UNBEKANNT |
| Privilegientrennung / Persistenz | 0 belegt | 3+ H (Auto-Neustart, USB-C nur Laden im gesperrten Zustand) | UNBEKANNT |

## 3. Datenschutz: Tails als Referenz

| Aspekt | Ultar | Tails (H) |
|---|---|---|
| Flüchtigkeit | dauerhaftes System, `/data` verschlüsselt | läuft nur im RAM, „never writes anything to the hard disk“ |
| Persistenz | immer | optional, verschlüsselt |
| Netzverkehr | direkt; Tor als App-Baustein (`ultar-tor`), kein Zwang | alles über Tor, andere Verbindungen blockiert |
| Spuren | Protokolle (logd, Kette) bleiben | keine ohne Persistent Storage |

Ultar ist kein flüchtiges Anonymitätssystem und sollte nicht so beworben werden.

## 4. Antworten

- **Wo ist Ultar besser (mit Beleg)?** Gegen Allzweck-Distributionen in der **Grundeinstellung**: nach der Installation kein offener
  Port, kein Ping, Dienste ohne root, Default-Deny am Bus (T4-01, EV-18). Im Projekt-Vergleich AT-2 (älterer Commit, KVM-CI) stand
  Ultar 0 offene Ports / App-Angriff 17 von 17 abgewehrt gegen Ubuntu-Server 1 Port (22) / 8 von 16 gelungen – das ist ein
  Vergleich der **Standardkonfiguration**, nicht der möglichen Härtung von Ubuntu. Der kleine eigene Netzstapel ohne IPv6 hat
  weniger Angriffsfläche; ob er weniger Fehler hat, ist **nicht** belegt.
- **Wo ist Ultar schlechter?** ASLR/KASLR fehlen (alle Vergleichssysteme haben sie laut Doku); Treiber nicht isoliert (Qubes
  isoliert Netz/USB in VMs); keine Hardware-Attestierung, kein Sealing; Wurzelschlüssel online; Plattform B ohne Verified Boot
  (GrapheneOS deutlich voraus); kein unabhängiges Audit, kein langjähriger Betrieb.
- **Wo fehlen Vergleichsdaten?** Rollback-Schutz, Recovery, Attestierung und Lieferkette von Qubes/Ubuntu/Fedora (in der gelesenen
  Dokumentation nicht beschrieben); AOSP insgesamt (nicht abgerufen); jede Wirksamkeitsmessung der Vergleichssysteme.

## Quellen (abgerufen 13.12.2026; Herstellerangaben)

- GrapheneOS Features: https://grapheneos.org/features
- GrapheneOS FAQ: https://grapheneos.org/faq
- Qubes OS Sicherheitsziele: https://doc.qubes-os.org/en/latest/developer/system/security-design-goals.html
- Qubes OS Systemanforderungen: https://doc.qubes-os.org/en/latest/user/hardware/system-requirements.html
- Ubuntu Sicherheitsfunktionen: https://documentation.ubuntu.com/security/docs/security-features/security-features-overview
- Ubuntu Kern-/Hardware-/Start-Grenze: https://ubuntu.com/server/docs/reference/security-architecture/kernel-hardware-boundary/
- Fedora Testfall SELinux: https://fedoraproject.org/wiki/QA:Testcase_base_selinux
- Fedora Signed RPM Contents: https://fedoraproject.org/wiki/Changes/Signed_RPM_Contents
- Tails: https://tails.net/about
- NIST SSDF SP 800-218: https://csrc.nist.gov/pubs/sp/800/218/final

Die Fedora-Dokumentationsseiten (docs.fedoraproject.org) waren am 13.12.2026 durch eine Zugangssperre (Anubis) nicht abrufbar; daher
UNBEKANNT in mehreren Fedora-Zeilen.
