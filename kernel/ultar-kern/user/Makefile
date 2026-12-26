# Testprogramme für den Ultar-Kern (Ring 3, statisch, Linux-Systemaufrufe)
all: hallo hallo-glibc kerntest ereignis fadentest blocktest lauscher zelltest grenztest ausbruch rechtetest geraetetest weckertest spawntest marktest ext4test grossdatei mehrkern schlaftest fenstertest installtest bttest ausschalttest nettest dritest avxtest schutztest crypttest growtest zellnetz zellbind fremdtest winetest vorlader neustart-ultar fdtest weckziel filtertest zuteiltest sysfuzz stapeltest aslrtest pcitest netzproz usbproz tonproz plattenproz eigentmp ersatzbild dauerlast sitzungstest wechseltest ip6test tuntest kartentest forktest tastebild messtest abbildtest platztest halttest spitzentest fifotest
hallo: hallo.c
	gcc -Os -fno-builtin -ffreestanding -static -nostdlib -fno-pie -no-pie -fno-stack-protector -o $@ $<
hallo-glibc: hallo-glibc.c
	gcc -O2 -static -o $@ $<
clean:
	rm -f hallo hallo-glibc kerntest ereignis fadentest blocktest lauscher zelltest grenztest ausbruch rechtetest geraetetest weckertest spawntest marktest ext4test grossdatei mehrkern schlaftest fenstertest installtest bttest ausschalttest nettest dritest avxtest schutztest crypttest growtest zellnetz zellbind fremdtest winetest vorlader neustart-ultar fdtest weckziel filtertest zuteiltest sysfuzz stapeltest aslrtest pcitest netzproz usbproz tonproz plattenproz eigentmp ersatzbild dauerlast sitzungstest wechseltest ip6test tuntest kartentest forktest tastebild messtest abbildtest platztest halttest spitzentest fifotest
kerntest: kerntest.c
	gcc -O2 -static -pthread -o $@ $<
ereignis: ereignis.c
	gcc -O2 -static -o $@ $<
fadentest: fadentest.c
	gcc -O2 -static -pthread -o $@ $<
blocktest: blocktest.c
	gcc -O2 -static -pthread -o $@ $<
lauscher: lauscher.c
	gcc -O2 -static -o $@ $<
zelltest: zelltest.c zelltest-zelle.c zelltest-kennungen.c zelltest-nachbarn.c zelltest-beobachten.c zelltest.h orte.h
	gcc -O2 -Wall -Wextra -static -o $@ $(filter %.c,$^)
grenztest: grenztest.c grenztest-grenzen.c grenztest-anteile.c grenztest-listen.c grenztest-reste.c grenztest-angriff.c grenztest-stuecke.c grenztest.h
	gcc -O2 -Wall -Wextra -static -pthread -o $@ grenztest.c grenztest-grenzen.c grenztest-anteile.c grenztest-listen.c grenztest-reste.c grenztest-angriff.c grenztest-stuecke.c
# the security reviewer's attack program (its --dos modes are run by grenztest)
ausbruch: ../../../tools/kern-test/attacks/ausbruch.c
	gcc -O2 -static -pthread -Wno-unused-result -o $@ $<
# identities: user/group ids, file modes and owners, Unix socket nodes and SO_PEERCRED, fsync
rechtetest: rechtetest.c rechtetest-zeiger.c rechtetest.h
	gcc -O2 -Wall -Wextra -static -o $@ rechtetest.c rechtetest-zeiger.c
# device interfaces: device list, driver register, bind/unbind, ABI, uevents, health, rights
geraetetest: geraetetest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# wake-ups: posix_spawn/vfork at execve, AF_UNIX shutdown/close, accept, signalfd with threads
weckertest: weckertest.c weckertest-signale.c weckertest-futex.c weckertest-zeitgeber.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ weckertest.c weckertest-signale.c weckertest-futex.c weckertest-zeitgeber.c
# waiting per object: an event wakes the threads waiting for exactly this object (weckziel.sh)
weckziel: weckziel.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# threads of one program that want into the kernel while a sibling is at work there
marktest: marktest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# how much memory a program uses and used at most (/proc/<pid>/status, getrusage, wait4)
spitzentest: spitzentest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# named pipes, and a Unix socket that is bound and renamed
fifotest: fifotest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# stopping a process and letting it go on: signals, wait, the terminal, a shell with `bg` and `fg`
halttest: halttest.c halttest-terminal.c halttest.h
	gcc -O2 -Wall -Wextra -static -pthread -o $@ halttest.c halttest-terminal.c
# flock and process start (vfork released at exec), as the system updater needs them
spawntest: spawntest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# durable whole-file writes on ext4 (extent trees, honest fsync/close), with a hard stop in between
ext4test: ext4test.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# what a compositor needs: memfd and seals, shared mappings, SCM_RIGHTS, MSG_DONTWAIT, POLLOUT, poll timeouts,
# mremap, fb0 mmap and vblank, device node modes (seat group), evdev ioctls, /sys/class/input
fenstertest: fenstertest.c fenstertest-geraete.c fenstertest.h
	gcc -O2 -Wall -Wextra -static -pthread -o $@ fenstertest.c fenstertest-geraete.c
# installer mode: whole-disk nodes, rights, the boot disk never a target (tools/kern-test/installer-disk.sh)
installtest: installtest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# from a key press to the changed picture in /dev/fb0, on a device with a text field in focus
tastebild: tastebild.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# load per processor, what the disks move per disk, process and group (tools/kern-test/ext4-gross.sh)
messtest: messtest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# fallocate: blocks that get their place without being written (tools/kern-test/ext4-gross.sh)
platztest: platztest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# device nodes of the privileged services: /dev/ultar/uinput (virtual input devices) and /dev/ultar/hciN
bttest: bttest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# power off / restart from a process whose user window is in use (like ultar-init at the end)
ausschalttest: ausschalttest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# the wired network: /sys/class/net, DHCP lease, renew, static address, DNS, TCP to the host, ping, cable out/in
nettest: nettest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# GPU render node /dev/dri/renderD128: version, capabilities, device queries, refusals, right
dritest: dritest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# NPU node /dev/accel/accel0: version, parameters, buffers, jobs on the NPU, fault and recovery
acceltest: acceltest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# a file larger than the kernel's memory limit, written to an ext4 disk piece by piece
grossdatei: grossdatei.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# threads of one program on several cores at once (scaling, stale translations, execve/exit)
mehrkern: mehrkern.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# light sleep of a group: held, told about arriving data, resumed, ended while held
schlaftest: schlaftest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# AVX state: CPUID/XCR0, YMM registers across preemption, signal handlers and fork
avxtest: avxtest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<

schutztest: schutztest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ schutztest.c

# encrypted data partition: locked state, header node, wrong key, unlock, read/write (tools/kern-test/crypt-data.sh)
crypttest: crypttest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<

# the ext4 writer on a grown file system: inodes and blocks of new groups (tools/kern-test/ext4-grow.sh)
growtest: growtest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<

# network isolation of cells: namespaces, the "internet only" barrier, PR_SET_PDEATHSIG (tools/kern-test/zell-netz-e2e.sh)
zellnetz: zellnetz.c
	gcc -O2 -Wall -Wextra -static -o $@ $<

# single files in a cell's view and chown inside a cell (right CELL_CHOWN) (tools/kern-test/zell-bind-e2e.sh)
zellbind: zellbind.c
	gcc -O2 -Wall -Wextra -static -o $@ $<

# what programs of other systems need: exec signal reset, rmdir/unlink, close_range, fchdir, pseudo-terminals (tools/kern-test/fremd-kern.sh)
# position independent as the Android runtime: a fixed program keeps the first low window for its break (heap check)
fremdtest: fremdtest.c
	gcc -O2 -Wall -Wextra -static-pie -fPIE -o $@ $<

# what Wine and other programs need: mmap placement, waitid, GS base, sigaltstack, fault siginfo, MAP_SHARED files (tools/kern-test/wine-kern.sh)
winetest: winetest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# bound to the address of Wine's preloader: a view of its own, and every address a Windows program insists on (the same gate)
vorlader: vorlader.c
	gcc -O2 -Wall -Wextra -static -no-pie -Wl,-Ttext-segment=0x7d400000 -pthread -o $@ $<

# access mode of descriptors, *at calls against a descriptor that is no directory, interfaces of a network
# namespace - the same answers as Linux (first boot of tools/kern-test/ci.sh)
# system call filter per process: profile app, inheritance, only narrower, fuzzing (security roadmap S4)
filtertest: filtertest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# allocation failure injection: the load run under the console command zuteilfehler (tools/kern-test/zuteilfehler.sh)
zuteiltest: zuteiltest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# fuzzing of the whole system call entry as nobody in a pid namespace, with and without the filter (tools/kern-test/sysfuzz.sh)
sysfuzz: sysfuzz.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# user stacks that run over their end: SIGSEGV, nothing beside them written (tools/kern-test/panik-test.sh)
stapeltest: stapeltest.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# address-space layout randomisation: program, stack, mmap and heap differ at every start (tools/kern-test/ci.sh)
aslrtest: aslrtest.c
	gcc -O2 -Wall -Wextra -static-pie -fPIE -o $@ $<
fdtest: fdtest.c fdtest-absender.c fdtest-datei.c fdtest-bereich.c fdtest-warten.c fdtest-unterwegs.c fdtest-gemacht.c fdtest-zeit.c fdtest-spaet.c fdtest-beobachten.c fdtest-weiterreichen.c fdtest-nurlesen.c fdtest-namen.c fdtest.h orte.h
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $(filter %.c,$^)

# developer loop on a real machine: restart into the same boot entry (tools/kern-test/s3dev.sh)
neustart-ultar: neustart-ultar.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# device handle /dev/ultar/pci for drivers in user mode (tools/kern-test/pci-griff.sh)
pcitest: pcitest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# the network card's driver as a process: start and crash (tools/kern-test/netz-treiber.sh)
netzproz: netzproz.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# the USB controller's driver as a process: input nodes, plug and unplug, crash (tools/kern-test/usb-treiber.sh)
usbproz: usbproz.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# the sound card's driver as a process: bridge ready, crash (tools/kern-test/ton-treiber.sh)
tonproz: tonproz.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# a disk's driver as a process: reads through the block bridge, crash (tools/kern-test/platten-treiber.sh)
plattenproz: plattenproz.c
	gcc -O2 -Wall -Wextra -static -pthread -o $@ $<
# own tmpfs as TMPDIR for programs that make symbolic links (OFFEN-PLAN 3.13)
eigentmp: eigentmp.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# a computer that starts without a screen: the kernel's stand-in and its end (tools/kern-test/ohne-bildschirm.sh)
ersatzbild: ersatzbild.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# load for a long time while memory, sockets, processes and descriptors are watched (tools/kern-test/dauerlast.sh)
dauerlast: dauerlast.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# a session whose PID 1 dies while its children live (konsole-zu.sh)
sitzungstest: sitzungstest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# an ejected drive as a raw node for the drive service alone (tools/kern-test/stick-formatieren.sh)
wechseltest: wechseltest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# IPv6 against the network of tools/kern-test/ipv6-netz.py
ip6test: ip6test.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# rules per network card and per app, the name service (karten-e2e.sh)
kartentest: kartentest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# the tunnel interface and the VPN lock (vpn-sperre.sh)
tuntest: tuntest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
# what fork shares and when it is copied (tools/kern-test/fork-kopie.sh)
# files written through a shared mapping: ftruncate, mmap, write, exit, many times
abbildtest: abbildtest.c
	gcc -O2 -Wall -Wextra -static -o $@ $<
forktest: forktest.c forktest-wege.c forktest.h
	gcc -O2 -Wall -Wextra -static -pthread -o $@ forktest.c forktest-wege.c
