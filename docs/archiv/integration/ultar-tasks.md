# ultar-tasks – the task manager (app id `tasks`, "Aufgaben") and its service `ultar-taskd`

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (history graphs, load per processor, disk throughput, GPU memory; the list holds still under the
pointer; branch `offen/w4-kernb`; Linux, the kernel part in QEMU) / 2026-12-21 (FN-11, branch `offen/fn11-apps`, base `main` 93c369e; evidence of the new parts: Linux) / 2026-12-16 · checked against `main` 6498606 · Evidence: Linux (2026-12-16: 7 window tests with a stand-in service, 14 service tests against a made-up `/proc`, the init rule test)

## Purpose

What runs on the computer and how busy it is, in one window with four tabs:

- **Processes**: every process of the system (name, owner, CPU %, memory, threads, pid, in a window with room also
  what it reads and writes on the disks per second), sorted by CPU (the busiest first), with a search field. "End" for
  an app's process.
- **Performance**: one card each for the processors (all together, and each with its own load), the memory (used of
  total), graphics (time the GPU was busy, memory in the graphics buffers), every network interface (receive/send per
  second), every disk (read/written per second, how busy it is) and the space on every drive. Processors, memory,
  graphics, network and disks show the last two minutes as a history graph.
- **Services**: the system services of the service manager (state, pid, restarts, how they start)
  and the background programs of apps; start, stop, restart where allowed.
- **Startup**: what starts with the system and what starts only when asked (on demand).

Model for the layout: Argus (github.com/Ray-lea/Argus, AGPL-3.0-or-later, Windows only, Rust + GPUI).
Ultar is proprietary, so **no code** was taken – only the split into these four tabs.

## Structure

- Bus contract `ultar_bus::messages::tasks` (`tasks.snapshot`, `tasks.services`, `tasks.end`,
  `tasks.service`), texts of the confirmation in `system/core/ultar-bus/locales/tasks` (in the
  translators of the desktop and phone shells, which show the system dialog).
- Service `system/services/ultar-taskd` (user 860, no kernel rights, `syscalls = "app"`, on demand
  via `call:tasks`, ends after 60 s idle; cgroup 16 MB, 16 tasks): reads the host's `/proc` of the
  Ultar kernel (`kernel/ultar-kern/src/procfs.rs`: `stat` with a line per processor, `meminfo`, `uptime`, `cpuinfo`,
  `net/dev`, `diskstats`, `<pid>/status`, `<pid>/schedstat`, `<pid>/io`, `ultar/gpu_busy_ns`,
  `ultar/gpu_bytes`), asks the launcher
  (`launcher.list`) and the service manager (`init.status`) whose processes are whose, and reads
  `/etc/ultar/services/*.toml` for the start kind. An app cannot read the system's processes itself:
  it runs in a cell with its own pid namespace.
- App `apps/ultar-tasks`: `port.rs` (`Tasks`, `BusTasks` with a helper thread, `Fake`), `model.rs`
  (rows, sort, search, units), `history.rs` (the last two minutes of every value), `performance.rs` (the cards),
  `view.rs`, `app.rs`; window from `ultar-ui` (`Tabs`, `Table`, `SearchField`, `Progress`, `Graph`). Texts ar/en/de;
  Arabic right to left (the newest reading of a graph stands at the left).
- Rules (`rootfs/etc/ultar/bus-policy.toml`): `app.tasks` may call only the four `tasks.*` methods
  and `volumes.usage`; `system.taskd` may call `launcher.list/stop/start`, `init.status`,
  `init.control` with the narrow pseudo method `init.tasks`, and `sysdialog.authenticate`.

## Behaviour and limits

- CPU % and every rate are computed from two readings (first answer: no CPU %, no rates). A reading younger than 0.5 s stays the base
  of the next one, so two windows asking at once do not measure over a few milliseconds.
- Owner of a process: the main pids the launcher and the service manager name, then up the parent
  chain (at most 64 steps), then the user id (an app's own user; a service's user when only that
  service has it). Otherwise "system".
- **The list holds still while somebody aims at it** (`model::arrange`, `Hold`; found on G1, 2026-12-24: the list sorted
  by CPU turned under the pointer, and the click chose another process). While the pointer lies over the list no row
  moves: the values are the new ones, a process that ended keeps its row ("ended", cannot be chosen), a new one comes
  last. While a process is chosen the others keep their order. The person asking for an order (a click on a column, the
  search) sorts at once; the choice stays with its process (pid and name – a pid that was given again is another
  process). Equal values stand by name, then pid. What the person did is handled before a new reading of the same turn
  (`TasksApp::turn`): the click names a row by its place. Before "End" is carried out the process is looked up again; is
  it gone, or belongs its pid to another program, nothing is ended.
- **What the kernel counts** (11.22 c, contract `tasks.snapshot` version 2): the load of each processor from the
  `cpuN` lines of `/proc/stat`; the traffic of a disk (all its partitions together) and the time it was busy from
  `/proc/diskstats` (Linux layout with all 20 columns: also what a drive let go of and how often its write cache was
  emptied, which counts as work); what a process moved on the disks itself from `/proc/<pid>/io` (`read_bytes`, `write_bytes` –
  what the disk did, not what came from the cache; writing that the kernel does later for everybody belongs to
  nobody). The graphics memory is what the programs hold in graphics buffers (`/proc/ultar/gpu_bytes`); on the
  integrated units the system runs on that is part of the main memory, so there is no "used of total". A device
  without a graphics unit has no such line and the card says so.
- **History**: the window asks every two seconds, on every tab, and keeps 61 readings per value (two minutes) in its
  own memory; nothing is stored, a new window begins empty. A reading is put where it belongs in time: while nobody
  asked (the device slept) the graph has a gap. A share has the scale 0–100 %, network and disks a scale that ends at
  1, 2 or 5 with zeros (never below 10 KB/s) and is written over the lines; received and read go up from the middle,
  sent and written down – told apart by side, not only by colour. What a graph shows is said to a screen reader as a
  sentence ("now 6.9 %, at most 70.3 % in the last two minutes"). A new reading changes the cards that stand: the page
  stays where it was scrolled, and is built anew only when a card comes or goes (a stick was put in).
  Entwurf Welle 4, Freigabe des Inhabers steht aus (`design/entwuerfe`, board "Aufgaben, Leistung").
- **Ending**: only an app's process, and only through the launcher (`launcher.stop`, same as closing
  the app) after a question in the window. A service's process answers "is the service X" (use the
  Services tab), any other process "belongs to the system". The service never sends a signal.
- **Services**: start/stop/restart only after the person in front confirms in the **system dialog**
  (administrator password, `sysdialog.authenticate` v2 with the action bound to the service name).
  The service checks the grant (digest of the subject, at most 60 s old). Then `init.control`; the
  service manager itself refuses, for the caller `system.taskd`, every protected service (bus, logd,
  launcher, compositor, shells, lock, sysdialog, authd, accountd, sessiond, devd, seat, settingsd,
  updated, firstboot, installer, tasks/taskd) and every service running as root (error 5,
  `ERROR_PROTECTED`). An app's background program is stopped/started through the launcher.
- One system dialog at a time (else "busy"); the window does not freeze while it waits.
- Settings of a service (enable at boot) are not changed from here: the files under `/etc/ultar/services` are part of
  the signed image.

## Verification

- `cargo test --locked -p ultar-tasks` (2026-12-16): `model_tests` 3; `tests/window.rs` 7 –
  busiest first and "End" only after the question; a service's process is not ended and the answer
  names the service; search and sort; a service change goes to the service and a protected one
  offers no buttons; an app's background program stopped after the question; every button inside
  the window on a phone (ar, de) and without a service it says so; every text in every language.
  2026-12-25: 7 unit tests, `tests/window.rs` 12 – with real pointer and touch events: the list under the pointer,
  a tap in the turn of a new reading, a pid given again; each of the three is red without the change (the tap chose
  process 3 instead of 2). The performance tab: two minutes of readings, a gap where nobody asked, the round end of a
  scale, a new reading leaves the page where it was scrolled.
  Pictures: `ULTAR_TASKS_SHOTS=<dir>`.
- `cargo test --locked -p ultar-taskd` (17; 2026-12-25 also `cpuN`, `diskstats`, `<pid>/io`, `ultar/gpu_bytes`): `/proc` parsing (stat, meminfo, net/dev, status,
  schedstat), CPU share between two readings, owners through the parent chain, start kinds from the
  service files, refusals (protected, root), the grant check (only for this service, at most 60 s old, not from
  the future), two snapshots at once keep one base reading.
- `cargo test --locked -p ultar-init`: `the_task_service_may_not_touch_protected_or_root_services`;
  `ultar-busd` service-file tests with user 860; `ultar-bus` contract names; desktop
  `base_apps` (17 apps, the bar holds 16 – pinned in turns).
- Ultar kernel in QEMU: `kerntest` and `messtest` (what the kernel counts per processor, disk, process and group);
  `dienste-e2e.sh` (step `load.rs`): the shipped service file, the real broker and `ultar-init` – the question of the
  task manager wakes the service, a busy processor and the process that keeps it busy show their load, the disk the
  programs came from has its bytes, the bus belongs to the service "bus".
- Not run: on a device.
- QEMU (CI run 50672914325, `main` 8dbafcb, 2026-12-20, job `apps-kern`): "APP tasks: OK (launcher pid, window after
  3 s with content, still there 15 s later)" – the app starts on the Ultar kernel through the launcher; with the real
  broker, `ultar-init` and on the device it has not run (OFFEN-PLAN 11.22).

## Open

- see OFFEN-PLAN 11.22 – a look on the device (graphics memory and load there come from the real unit).
