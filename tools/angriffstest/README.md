# Attack test and comparison with Ubuntu

Proof instead of claims (OFFEN-PLAN AT-1, `docs/archiv/integration/angriffstest.md`):

* `prompt.md` – the prompt that lets people and AI agents (Claude and others) attack Ultar OS with the owner's
  permission: only a test instance of their own without internet, the targets, the limits, the report and where
  to send it. The website shows it on `/security/test/` and as `prompt.txt` beside that page (written by
  `tools/release/site-src/sitegen.py`); change it here only, then rebuild the site.
* `vergleich.sh ultar|ubuntu` – the same network attacks against the installed Ultar disk of this tree and against
  the unchanged Ubuntu 26.04 server cloud image, on the same virtual network card, from an attacker network
  namespace without a route anywhere else; then the same attacking program on both (`APP=0`: not) – the malicious
  app of the launcher test (`ultar-launcher-testapp attack`, `system/core/ultar-launcher/tests/helpers/attack.rs`):
  on Ubuntu an ordinary program of the person, on Ultar a store app in its cell on the Ultar kernel
  (`tools/kern-test/launcher-e2e.sh`). Writes `out/vergleich/<system>.json`.
  `vergleich.sh ubuntu-desktop` – the third side, Ubuntu 26.04 Desktop, on a computer that holds its ISO (nothing is
  loaded): `ubuntu-desktop.sh` checks it against Canonical's signed list and lets its own installer make a disk once.
  `vergleich.sh ultar instanz` only starts the system on that network and waits: the test instance of the prompt
  (attacker shell: `sudo ip netns exec vgk1 bash`, the system is 10.79.0.2).
* `vergleich.py` – the extra probes of the attacker (UDP services, ICMP, banners, ARP), the reading of Ubuntu's own
  measurement, and `bericht` for the table: Ultar, Ubuntu Server, Ubuntu Desktop when it was measured, and the attacking
  program as a store app, as a Linux program behind `ultar-foreign` (its lines in `out/vergleich/ultar-fremd-app.log`)
  and as a program of the person on Ubuntu.
* `ubuntu-innen.py` – what Ubuntu says about itself (listening sockets, processes and users, set-uid programs,
  seccomp of a user's program, firewall rules), run once by cloud-init (on the desktop by a service of the start); then it
  runs the attacking program (from the seed) as the first user of the computer against another program of that user, the user's files
  and the system.

The workflow `.github/workflows/vergleich.yml` runs both every Monday and in pull requests that change this folder;
its artifact `vergleich` holds `vergleich.json`. To show a run on the website, copy that file to
`tools/release/site-src/vergleich.json` and rebuild the site (`/why/#vergleich`).

Needs: root or `sudo -n`, `qemu-system-x86`, `qemu-utils`, `ovmf`, `dnsmasq-base`, `iproute2`, `python3`;
for Ubuntu also `genisoimage` (or `xorriso`), Rust 1.97 (the static test program), `gpgv`, `ubuntu-cloudimage-keyring`, `curl`; for Ultar what
`tools/vm/make-vmware.sh` needs (Rust 1.97 with rust-src, mtools, dosfstools, e2fsprogs).
