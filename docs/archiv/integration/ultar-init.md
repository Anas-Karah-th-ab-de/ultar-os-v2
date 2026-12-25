# ultar-init – the service manager (PID 1)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-10 · checked against `main` e88cb039 (branch `integration/produktionsreife-1`); "Identities and rights of the shipped services" and "Rights of PID 1" against branch `claude/project-thread-xyrk2o` (remediation plan 5.6, 6.3; Linux tests 2026-12-10, QEMU `RECHTETEST-INIT`, `dienste-e2e`, `init-e2e` with its CI pending) · Evidence: QEMU TCG (`make-vmware.sh`: all services ready, `settled` after 21 s, 2026-12-05); device (boots the Beelink as PID 1; `seat` as uid 848 with the kernel right `device_nodes`, 2026-12-05); QEMU (`tools/kern-test/init-e2e.sh`, last step of `ci.sh`)

## Purpose

`ultar-init` is the first process. It keeps the PID-1 duties (mounts, modules, firmware helper, emergency exit,
reaping, never ending on its own) and runs the services itself: confined, in order, with readiness, logged. Each
service gets the user and the kernel rights of its service file and nothing else. Services that are only needed at
times are started on demand (`docs/architecture/dienste-bei-bedarf.md`).

## Structure

| Where | Content |
|---|---|
| `system/core/ultar-init` | service manager (library + `ultar-init` + `uinit`): `spec.rs` (service files), `order.rs`, `groups.rs`, `launch.rs`, `start.rs`, `output.rs`, `unit.rs`, `supervisor*.rs`, `wake.rs` (triggers), `control.rs`; boot modules `boot`, `diag`, `hw`, `rescue`, `fwhelper` |
| `system/hal/ultar-sys` | `switch_identity` (groups, gid, uid; read back), `new_session`, `set_controlling_terminal`, `set_inherited`, `set_signal_mask`; module `machine` (console, group root, uptime, kernel arguments) |
| `system/core/ultar-service` | `log::output` (the output channel: frame format, checks, fuzz test); `socket::bind_listener_for` (hands a socket to a group before its mode is set) |
| `system/services/ultar-logd` | `--listen-output PATH` (lines of services from init, stored as source kind `output`, free text like kernel lines: cleaned, limited per service, shown to `log.read_all` only, withheld by `ulog export` unless asked); `--group GID` per listener |
| `system/core/ultar-bus` | contract `init.status` / `init.control` (`messages/init.rs`); `SourceKind::Output` in the log contract |
| `rootfs/etc/ultar/services/*.toml` | 44 service files: identity and the narrowest rights each one uses, every right and every root justified in the file |
| `rootfs/etc/ultar/ids.toml` | fixed users and groups |
| `rootfs/etc/ultar/bus-policy.toml` | `system.init` registers `init`; `system.admin` may call `init.*` |
| `tools/kern-test/init-e2e.sh`, `examples/inittest.rs` | the end-to-end run on the Ultar kernel |

The kernel starts `ultar-init` as PID 1 itself (`kernel/ultar-kern/src/start.rs`, `spawn_init`). Every program the
kernel starts on its own is listed with its reason in `system/core/ultar-init/tests/kernel_started.rs`
(`KERNEL_STARTED`): `ultar-init`, `ultar-shell`, `ultar-sshd` (developer access, port 2222, keys only, as user 850), in a
test kernel the programs typed at its console, in a laboratory kernel `/bin/sh` with the record loop of the remote
hardware test, and the kernel's test programs. `ultar-sshd` therefore has no service file.

When PID 1 ends while its services live, the kernel ends them too and starts the session again, at most three times in a
row (`start::sitzung`; ten minutes of running count as a fresh start); then the screen offers restart and power off
(`docs/architecture/kern-altlast-3.7.md`, S5).

### Service files – keys

`user`, `group` (default: `user`), `groups` (≤ 16), `rights` (`all` – refused at start unless named in `init.toml`'s
`all_rights_allowed` – or names from `RIGHT_NAMES` in `spec.rs`: `mount net_admin load_driver kill_any set_time
raw_device reboot manage_groups set_id file_admin bluetooth input_inject sound camera cell_chown compute
device_consent device_nodes`, `device_consent` only for `ultar-devd` (`usb4.md`); **default: none**), `id_window` (`"lo-hi"`, `lo <= hi < 2^31`: the only ids besides its own
that `set_id`, `kill_any` and the owner changes of `file_admin` still reach – launch step `--ids`, set after the
rights are dropped and read back, `kernel-identities.md`; launcher `20000-50015`; default: none), `id_window_files` (`true`, only beside `id_window`: the window bounds
`file_admin` as a whole – launch step `--ids-dateien`, kernel `IdWindow::files`; launcher since SA-8; default: off), `slice` (`system` | `session` |
`apps`, default `system`), `dirs` (created, owned by the service, `0700`; what lies below and belongs to someone
else – state of releases that ran the service as root – is handed over, links not followed, ≤ 10 000 entries),
`public_dirs` (the same with `0755`, for socket directories), `netz` (`"aus"` | `"an"`, OFFEN-PLAN 7.33 a: with `aus` the
kernel refuses the service and every child any internet socket, loopback included, `EACCES`; Unix sockets stay – launch
step `--netz aus`, `prctl(PR_ULTAR_NET_OFF)`, read back, a kernel without it starts nothing. **Without the key the service has
the network** and its start record says so: `start NAME pid=N netz=ohne-angabe`. Every shipped file names one of the two;
`an` only for the services listed with a reason in `tests/shipped_services.rs`, never for a driver process), `notify` (started only when `READY` arrived),
`start_timeout_ms` (default 10 s), `stop_timeout_ms` (default `shutdown_grace_ms`). Unknown keys, unknown rights,
relative paths, bad names, out-of-bound values: the file is refused as a whole (`refused file=… reason=…`).
The internal rights are fixed to services in `spec.rs`: `compute` only for `llm`, `voiced` and `ocrd` (`COMPUTE_SERVICES`; GPU and NPU nodes),
`device_nodes` only for `seat` (`DEVICE_NODE_SERVICES`); a file of any other name that asks for them is refused.

Start on demand: `manual` (not started at boot), `wake` (triggers `call:`, `topic:`, `path:`, `timer:`),
`idle_stop` (seconds of quiet after which the service is stopped), `switch` (the one system identity that may switch
the service with `init.switch`, see `docs/integration/ultar-llm-bus.md`), `editions`, `oneshot`, `restart`, `after`.
Details: `docs/architecture/dienste-bei-bedarf.md`.
A service with a trigger that ended well or was not needed yet **rests** (`init.status` and `uinit status`: `resting`, since
2026-12-25); its end stands in the journal as `exit NAME pid=N code=0 … at rest`, waking it does not count in `restarts`,
and a trigger that comes in the moment it leaves starts it again.
A `oneshot` unit runs once per start, whatever its end; with `restart = "on-failure"` a failed run is repeated with the usual
back-off (the app registrations: an app must not be missing until the next start). After a failed step the journal has the last line
it wrote: `output NAME: …`.
The journal marks a `oneshot` unit on its lines: `start NAME pid=N one-time step: WHAT` (with a `description`) and
`exit NAME pid=N code=C ran_ms=T one-time step done[: WHAT]` for every one-time step, so the boot checks
(`tools/vm/vmware-vm.py`) can tell a step that ended as planned (code 0) from a service that ended.

Ids of the system services: **801 busd, 802 logd, 803 settingsd, 804 devd** (gid = uid). The sockets of a
service are open to its group only (`0660`); busd is a member of 802–804, logd of 801/803/804, so each can hand
its sockets to those groups (owner → own group needs no right on Linux and on the Ultar kernel). The
administrator's sockets and init's sockets stay `0600` (root with `file_admin`).

`init.toml` (all optional): `service_dirs`, `group_root` (default `/sys/fs/cgroup` as PID 1, none otherwise),
`output_socket` (`/run/ultar/log/init.sock`), `bus_socket` (`/run/ultar/bus/init.sock`), `bus_policy`,
`control_socket` (`/run/ultar/ctl.sock`), `net_allowed`, `launcher`, `shutdown_grace_ms`, `all_rights_allowed`
(service names that may ask for `all`; default empty: such a file is refused when it would start, journal
`refused … reason=rights_all_refused`, not restarted – fail closed).

### Identities and rights of the shipped services

Users and groups: `rootfs/etc/ultar/ids.toml` (fixed ids; `tools/vm/make-vmware.sh` writes `/etc/passwd` and
`/etc/group` from it; the shipped-file test requires every id a service file names to be listed there, and the
group `seat` (812) to hold the compositor and nobody else).

Checked by `tests/shipped_services.rs` (11 tests): no file asks for `all`; a service without its own user must be
in `ROOT_ALLOWED` and carry a `# root:` reason; every kept right has a `# right NAME:` reason. Where each right is
enforced by the Ultar kernel: `mount` (mount,
chroot, pivot_root, unshare/clone of namespaces), `load_driver` (modules, `/sys` control files), `net_admin`
(`/proc/ultar/firewall`), `file_admin` (permission bypass, chown/chmod of others' files).

`ROOT_ALLOWED` has two entries since 2026-12-10 (remediation plan 5.6): `firstboot`, `ident`. Every other service file
names its own user. The test also keeps the list of the eight network-facing services: none root, each with its
system call profile (`app`, or `time`/`mount` only together with their right; `integration/kernel-isolation.md`).

| Service | Runs as | Rights | Why (short; the file has the full reason) |
|---|---|---|---|
| bus, logd, settingsd, devd | 801–804 | none | |
| compositor | 811, group seat 812 | raw_device | display and input; the seat's nodes are root:seat 0660 |
| seat | 848 (root on Linux) | device_nodes | `ultar-devd-seat`: group and mode of root's device nodes in `/dev` (Linux: as root, CAP_CHOWN/CAP_FOWNER) |
| heartbeat | 65534 (nobody) | none | prints and sleeps |
| llm | 810 | compute | the GPU's compute node; socket `/run/ultar/llm/llm.sock` (`public_dirs`, `--socket`); started and stopped by `system.llmbus` (`switch`) |
| mesh | 833 | none | `ultar-mesh`; the first one, `ultar-verbund` (852), is gone since 2026-12-24 |
| updated | 841 | raw_device | profile `app`; the kernel opens the A/B nodes (BOOTCTL, kernel/system a/b) for root or uid 841 with `raw_device`, never the data partition's node for 841 |
| firstboot | root | raw_device, file_admin | `ULTAR-BOOTCTL` (root only) and the hand-over of the account file to authd; installation image, once |
| ident | root, group ident 849 | none | `/proc/ultar/ident` (root only) and the installation secret (`0640 root:ident`, read by the launcher); once at every start, then ends |

The other services (rights in their files): `accountd` (file_admin), `audiod` (sound), `btd` (net_admin, bluetooth,
input_inject), `call` and `camerad` (camera), `captured` (file_admin), `foreign` (mount, set_id, cell_chown),
`installer` (raw_device), `launcher` (mount, set_id, file_admin, manage_groups, kill_any, camera), `netd`
(net_admin, set_time), `volumed` (mount); all others keep no kernel right (`screend` neither since 2026-12-24: the
compositor carries out what a viewer does, right `ui.remote-input`).

#### Rights of PID 1 (remediation plan 6.3, SECURITY-AUDIT K-11)

The kernel no longer starts `ultar-init` with every right but with `Rights::INIT` (`proc::spawn_init`): every right
except `load_driver` (`0x1fffb`). Rights only shrink, so init must hold what any service keeps, plus its own needs:
`mount`, `set_id`, `file_admin` and `manage_groups` to start a service, `reboot` for power off and restart. No service
keeps `load_driver` (the modules in `init.toml`/`modules.list` are for Linux kernels; none is shipped). A service – also
one with `all` – never gets more than this set. `tests/init_rights.rs` keeps the set with a reason per right and fails
when a service file asks for more, when the set holds a right nobody needs, or when it differs from the kernel bit for
bit; in QEMU `init /bin/rechtetest` (`RECHTETEST-INIT: ALLES OK`) checks PID 1. The console, the self test and the
developer access stay kernel starts with their own sets.

## Behaviour and limits

### How a service starts

1. Order: depth from the `after` lists (`order.rs`); a cycle is refused (`dependency_cycle`), the rest runs. A
   dependant starts when its dependencies are `running` (with `notify`: after `READY`) or done successfully.
2. Init prepares the service's directories and its memory group `<root>/<slice>/<name>` with the limits of
   `[cgroup]` (only `memory.* pids.* cpu.* io.*` keys, plain values). On the Ultar kernel: `memory.max`,
   `memory.high` (slowed down above it instead of ended), `pids.max`, `cpu.weight` (its part of a busy machine
   beside the other services, 1–10000, 100 without the key) and `cpu.max` (`"20000 100000"`: at most 20 ms in every
   100 ms) – `kernel-memory-groups.md`, Design 10 and 11. Detected, not assumed: no tree (no
   `cgroup.procs` at the root) → services run without groups (`platform groups=no`); a tree without a file for a
   `memory.*`/`pids.*` limit → the start is refused (fail closed); a controller the kernel has none of (`io.*` on
   the Ultar kernel, `cpu.*` before 2026-12-24) is skipped and named in the journal.
3. Init executes **itself** as launcher (`ultar-init --launch …`, no `unsafe`, no `pre_exec`): the launcher moves
   into the group, starts a session, takes the console (console services), switches groups/gid/uid (read back),
   sets no-new-privileges, drops every kernel right the service does not keep (read back; only where the kernel
   has rights), unblocks the signals and executes the program. Every step that fails ends the launcher with its own
   code (120–127, journal `launch=…`) before the service ran.
4. Standard output and error go through pipes to init, which forwards each line (≤ 512 bytes) to the log
   service's output socket; while the log service is not there the lines wait in a ring of 512 lines / 128 KiB
   (the oldest go first, counted). Console services keep `/dev/console`.
5. `notify = true`: the write end of a pipe is inherited (`ULTAR_READY_FD`); `READY` within `start_timeout_ms`
   makes the service `running`. A deadline that passes or a pipe closed before `READY` ends the process
   (`ready_timeout` / `not_ready`) and counts as a failure. The deadline and `ran_ms` count from the moment
   this service was really started, not from the loop pass that started a whole batch (one pass may start 20
   services, each start takes its time); before a deadline judges a service, a report still waiting unread in
   its pipe is read. Init reads the readiness and output pipes non-blocking: a pipe reported readable that
   holds nothing any more is "no news", never a wait of PID 1.
6. Ends: `restart` policy; failures back off 200 ms · 2ⁿ up to 30 s; 10 short failed runs in a row (run < 10 s)
   give the service up (`failed`, `reason=crash_loop`) until it is started on request. After every end the rest
   of its process group and memory group is ended.

Without root (development, tests) init cannot switch ids: a service naming another user is refused
(`identity_needs_root`), the others run as init's user.

### Shutdown

`SIGTERM`/`SIGINT` (restart as PID 1, exit otherwise), `SIGUSR2`/`SIGPWR` (power off), `poweroff`/`reboot` on the
control socket: no more starts; services stop in waves, deepest dependants first, the log service last; each gets
`SIGTERM` to its process group, `SIGKILL` (and `cgroup.kill`) after its stop deadline; before the last wave the
waiting output gets up to 1 s to reach the log service. Then (PID 1) everything else is killed, file systems
are unmounted, power off or restart.

### Status and control

* Bus service `init` (`ultar_bus::messages::init`): `init.status` → name, state, pid, uid, restarts, last end;
  `init.control` (start | stop | restart) → state after the request; errors `Service(1)` unknown, `(2)` already,
  `(3)` shutting down. The broker's policy gives the calls to `system.admin`; init additionally requires
  `init.admin` from the same policy file (read at start and on `SIGHUP`), so a policy that lets an app call
  `init.status` does not make it an administrator.
* `uinit [--bus PATH] [--token-file FILE | --token-fd N] [--lang ar|en|de] status | start|stop|restart SERVICE`
  (default bus: the administrator's socket), messages in Arabic, English, German.
* The text control socket of earlier releases (`ultar-ctl`, admin web page, scripts) answers as before
  (`status` table with the same five columns, `start|stop|restart|reload|uptime|poweroff|reboot|rescue`).

### Limits

* On Linux the rights list is not enforced (no capability drop); a root service keeps root's capabilities there.
  A service with a user keeps none of them: the launcher only switches the ids. A root service that needs a
  capability on Linux (`seat` in the Galaxy A30 tree) cannot get
  a user until the launcher keeps the declared rights as capabilities (`docs/ROADMAP-SECURITY.md`, "Stand 7.2").
* Exit codes 120–127 of a service itself are read as launcher failures in the journal word (only the word).
* On Linux hybrid cgroup v1 machines the tree is "not there" (only cgroup2 at the group root is used).
* Output lines are limited per service in the log service, but all services share init's queue share there;
  a service printing without end can delay others' lines (they wait in init's ring, which drops the oldest).
* The Ultar kernel's `/proc/<pid>/status` reported uid 0 for everyone when the end-to-end run was written (it checks
  identities through peer credentials, directory owners and the bus instead); unchecked on 4eee87dd.
* `heartbeat` is a service file in the tree only; no image build names it.

## Verification

* Unit: service files (all keys, defaults, refusals, the shipped files), order and cycles, groups (limits,
  unsupported controller skipped vs. refused, key/value checks), launcher command line (round trip, refusals),
  output (line cutting, bounded ring, delivery once the log service listens), units (back-off, crash loop,
  readiness parsing, a flooding readiness pipe is cut off), supervisor with real processes (order after
  readiness, readiness deadline, crash loop, requests, stop deadline → `SIGKILL`, output, cycles), start
  (identity rules with and without root, directories, hand-over of a root-owned tree), control (admin rule).
* Process (`tests/process.rs`, `tests/bus_control.rs`, real `ultar-init` not as PID 1): order and reverse stop
  order, output to a stand-in log service, memory group with limits and the launcher's pid in `cgroup.procs`,
  as root: user/groups/no-new-privileges/owned directory; as non-root: another user refused; restarts and
  requests; readiness deadline; bus: administrator steers, an identity without `init.admin` is refused, `uinit`
  exit codes. All run as root and as a user without root with umask 002.
* logd: `tests/output.rs` (stored cleaned, administrators only, limited per service, listener refuses records).
* End to end (`examples/inittest.rs`): init starts the **shipped** logd, bus, settingsd and devd definitions
  (paths moved below a work directory), each as its own user; checks the users (bus status, peer credentials of
  their sockets, owners and modes of their directories), that logd stored init-forwarded output, and a clean
  shutdown of init. Linux (root, debug and static release builds): `INIT: ALLES OK`, all four services exit 0.
  **Ultar kernel** in QEMU (`tools/kern-test/init-e2e.sh`,
  `--groups`: the kernel's group tree, rights dropped): `INIT: ALLES OK` – the four services start in order, each
  reports `READY`, runs as 801–804 in `system/<name>` with its limits; shutdown in reverse order. Journal of the run:

  ```text
  platform groups=yes rights=yes ids=root
  start logd pid=4 / ready logd / start bus pid=12 / ready bus / start devd / start settingsd / … / settled
  INIT: services running as their users: [("bus", 801), ("devd", 804), ("logd", 802), ("settingsd", 803)]
  shutdown begin / exit settingsd code=0 / exit devd code=72 / exit bus code=72 / exit logd code=0 / shutdown done
  INIT: ALLES OK
  ```

  `tools/kern-test/ci.sh` runs it as its last step.
* `tests/kernel_started.rs` (3 tests): the kernel's program starts equal `KERNEL_STARTED`.
* Device (Beelink, image `634cfaa4`, 2026-12-05): `ultar-devd-seat` runs as uid 848 with only the kernel right
  `device_nodes` (`docs/STAND.md`). Not tested: console services, `uinit` over the bus on a device.

## Open

- see OFFEN-PLAN 7.2 – `updated` runs as uid 0 (decision of the owner: no work before the release).
- see OFFEN-PLAN 3.6 – triggers `topic:`/`path:`/`timer:` are built, no shipped service uses them.

## History

- 2026-12-05: `make-vmware.sh` failed with `ready_timeout` for 14 services (CI run 47515947958 and locally under
  QEMU TCG): one loop pass started all of them and gave each the deadline of the pass's start (`ran_ms=10532`
  for all, although started over 9 s), and readiness reports stayed unread until the pass ended. Fixed in
  `supervisor.rs` (deadline from the real start, pending reports read first; two tests). In some starts init
  then stopped for good inside `read` on a service pipe that `poll` had reported readable (kernel state of PID 1
  in QEMU: `Blocked(Net)`, `read(27)`, right after `ready agentd`); the pipes are non-blocking since (`unit.rs`,
  one test). The services were slow
  to report for two further reasons, both fixed in the kernel: every service closed inherited descriptors up to a
  soft `RLIMIT_NOFILE` of 65536 (now 1024, `docs/integration/kernel-cpu-schutz.md`), and every read of the
  verified system partition was hashed again (`docs/integration/verity-start.md`, data block cache).

- 2026-12-04: the service files `compat-bind`, `entwickler`, `fingerabdruck`, `gnss`, `llm-compat`, `modem`,
  `selftest`, `shell`, `tontest`, `ui`, `webtest`, `wifitest` were removed; no image started them.
- A `posix_spawn` parent (`CLONE_VM|CLONE_VFORK`) used to be held until the child ended, and busd/devd ended with
  code 72 on `SIGTERM`; both fixed in the kernel (`docs/integration/kernel-process-wakeups.md`), the `gid`
  workaround in `start.rs` and `inittest` is removed.
