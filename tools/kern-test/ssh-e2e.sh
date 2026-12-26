#!/usr/bin/env bash
# SSH into the Ultar kernel end to end: the pure-Rust server ultar-sshd runs on the Ultar kernel
# (Linux ABI, no Ubuntu compat area) and a Linux PC reaches it over QEMU user networking.
# Builds a static ultar-sshd, a test disk with only a fresh test key (never a real key), boots QEMU
# with a forward of a free host port to the guest's port 2222, waits for the port, then checks:
#   a) a command runs plus `uname`;  b) the exit code of a failing remote command arrives;
#   c) scp of a 1 MiB random file up and back, sha256 equal;  d) sftp `ls`;
#   e) a different key is rejected;  f) password auth is rejected;
#   g) three connections one after another and two at the same time work;
#   n) a shell with a terminal (bash, busybox): Ctrl+C, Ctrl+Z, jobs, bg and fg (N-168);
#   l) nothing a command started outlives its channel (cut connection, background job of an ended command, with
#      another connection open), and what left group and parent ends with the last connection;
#   i) who the access is (SECURITY-AUDIT S-03, plan 5.1): the listener is user 850 (not root, V-15/SA-5) with Rights::DEVELOPER only (308:
#      kill_any, set_id, file_admin), a session is user 851 without any kernel right, the port is open only for
#      the listener's user (offen tcp 2222 nutzer 850) – listed in system/core/ultar-init/tests/kernel_started.rs; its
#      id window is 850-851 (set_id, kill_any, chown reach no other user, SECURITY-AUDIT V-15);
#   k) a session cannot reach the key list: the folder of 850 is closed to it, the image's list is not writable,
#      `ultar-sshd schluessel` and an sftp put into the folder fail, a foreign key stays rejected;
#   j) the switch decides: a disk with program and key but no switch starts nothing, opens no firewall port and
#      answers on no port (what a shipped system is); a disk switched on like a device (/data/ultar/entwickler/an
#      in the folder of 850, key in authorized_keys there) is reachable, as user 851;
#   m) the first of these disks, switched on while it runs (`ultar-sshd an`), is reachable without a restart, also after
#      off and on again (7.6a).
# KERNPASSTHROUGH=1 / VIRTIO=0 / SHUTDOWN=0 as in other e2e tests. Verdict line: "SSH: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=out; mkdir -p $OUT
WORK=$(mktemp -d)
QEMU=""
trap 'if [ -n "$QEMU" ]; then kill "$QEMU" 2>/dev/null || true; fi; rm -rf "$WORK"' EXIT

fail=0
ok()   { echo "ok    $1"; }
bad()  { echo "FAIL  $1"; fail=1; }

# 1. static ultar-sshd (reines Rust, läuft auf dem Ultar-Kern wie auf dem Handy)
source tools/kern-test/gate-bin.sh; gate_bin SSH "${CARGO_TARGET_DIR:-target}" -p ultar-sshd
USSH="$BIN/ultar-sshd"; export ULTAR_SSHD="$USSH"

# 2. fresh TEST key pair – never a real key, regenerated every run
KEY=$OUT/ssh-e2e-test_ed25519
rm -f "$KEY" "$KEY.pub"
ssh-keygen -q -t ed25519 -N "" -C ultar-ssh-e2e -f "$KEY"
FREMD=$WORK/fremd_ed25519
ssh-keygen -q -t ed25519 -N "" -C fremd -f "$FREMD"

# 3. test disk with only that one key (ENTWICKLER_SCHLUESSEL overrides the developer's own ~/.ssh keys)
DISK=$OUT/ultar-kern-ssh-e2e.img
# the disk carries the host tools and their libraries; 256 MiB leave room on hosts with larger binaries
ROOT_MB="${ROOT_MB:-256}" ENTWICKLER=1 ENTWICKLER_SCHLUESSEL="$KEY.pub" DISK="$DISK" tools/kern-test/make-test-disk.sh >/dev/null

# 4. free host port for the forward
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1]);s.close()')
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$WORK/vars.fd"
LOG="$WORK/qemu.log"
qemu-system-x86_64 -machine q35 -m "${MEM:-1024}" -smp "${SMP:-2}" -cpu max -display none -no-reboot \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file="$WORK/vars.fd" \
  -drive "file=$DISK,if=none,id=b,format=raw" -device virtio-blk-pci,drive=b \
  -netdev "user,id=n,hostfwd=tcp:127.0.0.1:$PORT-:2222" -device virtio-net-pci,netdev=n \
  -serial "file:$LOG" -monitor none -daemonize -pidfile "$WORK/qemu.pid"
QEMU=$(cat "$WORK/qemu.pid")

# every client opens its own connection: a ControlMaster/ControlPersist of the runner's ~/.ssh/config would
# carry later calls over the first, authenticated connection (a foreign key, a password, a closed access
# would then seem to get in, and the last connection would never end)
NOMUX=(-o ControlMaster=no -o ControlPath=none)
SSHOPTS=("${NOMUX[@]}" -p "$PORT" -i "$KEY" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
  -o UserKnownHostsFile=/dev/null -o BatchMode=yes -o ConnectTimeout=10 -o LogLevel=ERROR)
SSH=(ssh "${SSHOPTS[@]}" root@127.0.0.1)
SCP=(timeout 180 scp "${NOMUX[@]}" -P "$PORT" -i "$KEY" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
  -o UserKnownHostsFile=/dev/null -o BatchMode=yes -o LogLevel=ERROR)

# 5. wait until the developer access is up and answers
waited=0
while [ $waited -lt 300 ]; do
  if grep -aq '\[entwickler\] SSH-Zugang' "$LOG" 2>/dev/null && \
     "${SSH[@]}" -o ConnectTimeout=3 'true' 2>/dev/null; then break; fi
  if ! kill -0 "$QEMU" 2>/dev/null; then break; fi
  sleep 1; waited=$((waited + 1))
done
if [ $waited -ge 300 ]; then
  echo "FAIL  ultar-sshd became reachable on 127.0.0.1:$PORT"; tail -40 "$LOG"; exit 1
fi
ok "ultar-sshd reachable via 127.0.0.1:$PORT ($(grep -ao '\[entwickler\] SSH-Zugang.*' "$LOG" | head -1 || true))"

# a) command and uname
out="$("${SSH[@]}" 'echo SSH-OK; uname -a' 2>/dev/null || true)"
if printf '%s' "$out" | grep -q 'SSH-OK' && printf '%s' "$out" | grep -qE 'Linux|Ultar'; then
  ok "command runs and uname answers: $(printf '%s' "$out" | tr '\n' ' ' | head -c 80)"
else
  bad "command + uname (got: $(printf '%s' "$out" | tr '\n' ' ' | head -c 80))"
fi

# b) exit code of a failing remote command arrives
rc=0
"${SSH[@]}" 'echo vorexit; exit 7' > "$WORK/rc.out" 2>&1 || rc=$?
if [ "$rc" = 7 ]; then
  ok "exit code 7 of a failing remote command arrives (rc=$rc)"
else
  bad "exit code of failing command (want 7, got $rc, out: $(tr '\n' ' ' < "$WORK/rc.out" | head -c 80))"
fi

# c) scp 1 MiB up and back, sha256 equal
head -c 1048576 /dev/urandom > "$WORK/up.bin"
scp_ok=0
# (into /tmp as user 851: the kernel's /tmp is 1777 even where the disk has a mkdir-made 0755 /tmp)
if "${SCP[@]}" "$WORK/up.bin" root@127.0.0.1:/tmp/ssh-e2e-up.bin 2>"$WORK/scp.err" && \
   "${SCP[@]}" root@127.0.0.1:/tmp/ssh-e2e-up.bin "$WORK/down.bin" 2>>"$WORK/scp.err"; then
  a=$(sha256sum "$WORK/up.bin" | cut -d' ' -f1)
  b=$(sha256sum "$WORK/down.bin" | cut -d' ' -f1)
  if [ "$a" = "$b" ]; then scp_ok=1; ok "scp 1 MiB up and back, sha256 equal ($a)"; else bad "scp sha256 differs"; fi
else
  bad "scp up and back ($(tail -2 "$WORK/scp.err" | tr '\n' ' '))"
fi

# benchmark: scp 16 MiB up and down, sha256 equal (numbers go into docs/archiv/integration/ssh.md)
head -c 16777216 /dev/urandom > "$WORK/up16.bin"
t0=$(date +%s.%N)
"${SCP[@]}" "$WORK/up16.bin" root@127.0.0.1:/tmp/ssh-e2e-up16.bin 2>/dev/null || true   # a failure shows below (sha256), the later checks still run
t1=$(date +%s.%N)
"${SCP[@]}" root@127.0.0.1:/tmp/ssh-e2e-up16.bin "$WORK/down16.bin" 2>/dev/null || true   # a failure shows below (sha256), the later checks still run
t2=$(date +%s.%N)
a16=$(sha256sum "$WORK/up16.bin" | cut -d' ' -f1)
b16=$(sha256sum "$WORK/down16.bin" 2>/dev/null | cut -d' ' -f1 || true)
up_s=$(awk "BEGIN{printf \"%.1f\", $t1-$t0}")
down_s=$(awk "BEGIN{printf \"%.1f\", $t2-$t1}")
if [ "$a16" = "$b16" ]; then
  echo "info  scp 16 MiB: up ${up_s}s, down ${down_s}s, sha256 equal"
else
  bad "scp 16 MiB sha256 differs"
fi

# receive-only (no disk): the same 16 MiB through the SSH data channel into `cat >/dev/null` –
# separates the network receive path from a slow file write on the target.
t3=$(date +%s.%N)
"${SSH[@]}" 'cat > /dev/null' < "$WORK/up16.bin" 2>/dev/null
t4=$(date +%s.%N)
cat_s=$(awk "BEGIN{printf \"%.1f\", $t4-$t3}")
echo "info  ssh receive-only 16 MiB (cat>/dev/null): ${cat_s}s"
# receiving must not fall far behind sending: a receive path that drops segments ahead of a gap made
# uploads ~15x slower than downloads (58.7 s against 3.8 s for 16 MiB before the reassembly queue)
if awk "BEGIN{exit !($up_s <= 3 * $down_s + 5)}"; then
  ok "upload keeps up with download (up ${up_s}s, down ${down_s}s)"
else
  bad "upload far slower than download (up ${up_s}s, down ${down_s}s)"
fi

# d) sftp ls
if printf 'ls /\nbye\n' | sftp "${NOMUX[@]}" -P "$PORT" -i "$KEY" -o IdentitiesOnly=yes \
     -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o BatchMode=yes root@127.0.0.1 > "$WORK/sftp.out" 2>/dev/null; then
  ok "sftp ls lists the root (e.g. $(grep -aoE '^/?(etc|bin|usr|tmp)' "$WORK/sftp.out" | head -1))"
else
  bad "sftp ls"
fi

# e) a different key is rejected (only the foreign key in the list – the good key must not ride along)
if ssh "${NOMUX[@]}" -p "$PORT" -i "$FREMD" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
     -o UserKnownHostsFile=/dev/null -o BatchMode=yes -o ConnectTimeout=10 -o LogLevel=ERROR \
     root@127.0.0.1 'true' >/dev/null 2>&1; then
  bad "a different key is rejected"
else
  ok "a different key is rejected"
fi

# f) password auth is rejected (no key, only password – the server offers no password method)
if command -v sshpass >/dev/null 2>&1; then
  if sshpass -p irgendeinpasswort ssh "${NOMUX[@]}" -p "$PORT" -o PreferredAuthentications=password \
       -o PubkeyAuthentication=no -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
       -o ConnectTimeout=10 -o LogLevel=ERROR root@127.0.0.1 'true' >/dev/null 2>&1; then
    bad "password auth is rejected"
  else
    ok "password auth is rejected"
  fi
else
  if ssh "${NOMUX[@]}" -p "$PORT" -o PreferredAuthentications=password -o PubkeyAuthentication=no \
       -o IdentitiesOnly=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
       -o BatchMode=yes -o ConnectTimeout=10 -o LogLevel=ERROR root@127.0.0.1 'true' >/dev/null 2>&1; then
    bad "password auth is rejected (no sshpass: BatchMode+sperre)"
  else
    ok "password auth is rejected (no sshpass: keyless+pw-only fails)"
  fi
fi

# i) who the access is. The kernel starts the listener as user 850 (not root, V-15) with Rights::DEVELOPER only (308), in the system
#    group; every session is user 851 without groups and without any kernel right. This is the documented
#    state (kernel_started.rs): a change here must change the list.
"${SSH[@]}" 'cat /proc/self/status; id -u; id -G; cat /proc/ultar/rechte; cat /proc/ultar/firewall' > "$WORK/wer.out" 2>/dev/null || true
if grep -qP '^Uid:\t851\t851\t851\t851$' "$WORK/wer.out" && grep -qP '^UltarRights:\t00000$' "$WORK/wer.out" \
   && grep -qx '851' "$WORK/wer.out"; then
  ok "a session is user 851 without any kernel right (Uid 851, UltarRights 00000, id -u 851)"
else
  bad "identity of a session ($(grep -aE 'Uid|Gid|UltarRights|^[0-9 ]+$' "$WORK/wer.out" | head -4 | tr '\n\t' '  '))"
fi
if grep -qE '^ *[0-9]+ +850 +850 +308 +1 +- +an +ultar-sshd$' "$WORK/wer.out"; then
  ok "the listener is user 850 (not root) with kill_any, set_id, file_admin only (308) in the system group ($(grep -E ' ultar-sshd$' "$WORK/wer.out" | head -1 | tr -s ' '))"
else
  bad "identity of the listener ($(grep -a ' ultar-sshd' "$WORK/wer.out" | head -2 | tr '\n' ' '))"
fi
# the protocol runs in a process of its own per connection, without a right (V-15): only the listener has any
if grep -qE '^ *[0-9]+ +851 +851 +0+ .* ultar-sshd$' "$WORK/wer.out" \
   && [ "$(grep -cE ' ultar-sshd$' "$WORK/wer.out")" = "$(($(grep -cE '^ *[0-9]+ +851 +851 +0+ .* ultar-sshd$' "$WORK/wer.out") + 1))" ]; then
  ok "the connection's protocol runs as user 851 without a right ($(grep -E ' 851 .* ultar-sshd$' "$WORK/wer.out" | head -1 | tr -s ' '))"
else
  bad "process of the connection ($(grep -a ' ultar-sshd' "$WORK/wer.out" | head -4 | tr '\n' ' '))"
fi
# before the sign-in too: a connection that says nothing is held by such a process, and 850 has only the listener
exec 6<>"/dev/tcp/127.0.0.1/$PORT"; sleep 1
"${SSH[@]}" 'cat /proc/ultar/rechte' > "$WORK/stumm.out" 2>/dev/null || true
exec 6>&- 6<&-
if [ "$(grep -cE '^ *[0-9]+ +851 +851 +0+ .* ultar-sshd$' "$WORK/stumm.out")" = 2 ] \
   && [ "$(grep -cE '^ *[0-9]+ +850 .* ultar-sshd$' "$WORK/stumm.out")" = 1 ]; then
  ok "a connection that has not signed in is served as user 851 without a right as well"
else
  bad "process of a connection before the sign-in ($(grep -a ' ultar-sshd' "$WORK/stumm.out" | tr '\n' ' '))"
fi
# its rights over other users reach only 850 (the folder's owner) and 851 (the sessions): SECURITY-AUDIT V-15
if grep -aq 'Kennungsfenster 850-851' "$LOG"; then
  ok "the listener's id window: set_id, kill_any and chown reach only 850-851 ($(grep -ao '\[entwickler\].*Kennungsfenster [0-9-]*' "$LOG" | head -1))"
else
  bad "id window of the listener ($(grep -ao '\[entwickler\].*' "$LOG" | head -1))"
fi
if grep -qx 'offen tcp 2222 nutzer 850' "$WORK/wer.out"; then
  ok "the port is open for the listener's user only (offen tcp 2222 nutzer 850)"
else
  bad "firewall rule of the access ($(grep -a '2222' "$WORK/wer.out" | head -2 | tr '\n' ' '))"
fi

# k) a session cannot reach the key list (no key that outlives it): the folder of 850 is closed, the image's
#    list is not writable, `ultar-sshd schluessel` fails, an sftp put into the folder fails
"${SSH[@]}" "ls /data/ultar/entwickler; echo rc-ls=\$?; echo boese >> /data/ultar/entwickler/authorized_keys; echo rc-liste=\$?; \
  echo boese >> /etc/ultar/entwickler.keys; echo rc-abbild=\$?; ultar-sshd schluessel '$(cat "$FREMD.pub")'; echo rc-schluessel=\$?" \
  > "$WORK/liste.out" 2>&1 || true
printf 'put %s /data/ultar/entwickler/authorized_keys\n' "$FREMD.pub" > "$WORK/put.batch"
sftp_put=0
sftp -b "$WORK/put.batch" "${NOMUX[@]}" -P "$PORT" -i "$KEY" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
  -o UserKnownHostsFile=/dev/null -o BatchMode=yes -o LogLevel=ERROR root@127.0.0.1 >/dev/null 2>&1 && sftp_put=1
if grep -q 'rc-ls=[1-9]' "$WORK/liste.out" && grep -q 'rc-liste=[1-9]' "$WORK/liste.out" \
   && grep -q 'rc-abbild=[1-9]' "$WORK/liste.out" && grep -q 'rc-schluessel=[1-9]' "$WORK/liste.out" && [ "$sftp_put" = 0 ]; then
  ok "a session cannot read or change the key list (folder, image list, ultar-sshd schluessel, sftp put refused)"
else
  bad "key list reachable from a session ($(grep -a 'rc-' "$WORK/liste.out" | tr '\n' ' ') sftp_put=$sftp_put)"
fi
if ssh "${NOMUX[@]}" -p "$PORT" -i "$FREMD" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
     -o UserKnownHostsFile=/dev/null -o BatchMode=yes -o ConnectTimeout=10 -o LogLevel=ERROR \
     root@127.0.0.1 'true' >/dev/null 2>&1; then
  bad "the foreign key got in after a session tried to add it"
else
  ok "the foreign key stays rejected after a session tried to add it"
fi

# g) three connections one after another and two at the same time
seq_ok=1
for i in 1 2 3; do
  if ! "${SSH[@]}" 'echo seq-OK' 2>/dev/null | grep -q seq-OK; then seq_ok=0; fi
done
if [ "$seq_ok" = 1 ]; then ok "three connections one after another work"; else bad "three sequential connections"; fi

"${SSH[@]}" 'echo par-A; sleep 2' > "$WORK/parA.out" 2>/dev/null & pA=$!
"${SSH[@]}" 'echo par-B'               > "$WORK/parB.out" 2>/dev/null & pB=$!
wait "$pA" || true; wait "$pB" || true
if grep -q par-A "$WORK/parA.out" && grep -q par-B "$WORK/parB.out"; then
  ok "two connections at the same time work"
else
  bad "two parallel connections (A: $(cat "$WORK/parA.out" 2>/dev/null | tr '\n' ' '), B: $(cat "$WORK/parB.out" 2>/dev/null | tr '\n' ' '))"
fi

# n) a shell with a terminal, used as a person does: what is typed reaches the program in the foreground, Ctrl+C ends it and
#    not the shell, Ctrl+Z stops one, `jobs`, `bg`, `fg` (N-168). bash finds its terminal at its error output, busybox opens
#    /dev/tty: until 26.12.2026 that was always the kernel's console
cat > "$WORK/terminal.py" <<'EOF'
import fcntl, os, pty, select, struct, subprocess, sys, termios, time
keys, tty = pty.openpty()
fcntl.ioctl(tty, termios.TIOCSWINSZ, struct.pack("4H", 30, 100, 0, 0))
ssh = subprocess.Popen(sys.argv[1:], stdin=tty, stdout=tty, stderr=tty, start_new_session=True)
os.close(tty)
said, heard = b"", 0
def fails(text):
    ssh.kill(); sys.exit(text)
def more(limit):
    try: return os.read(keys, 4096) if select.select([keys], [], [], max(0, limit - time.time()))[0] else b""
    except OSError: return b""
def step(what, typed, word, never=()):
    global said, heard
    time.sleep(0.7)   # as slow as a person: the program before has started or ended
    os.write(keys, typed)
    begin, limit = heard, time.time() + 20
    while (at := said.find(word, heard)) < 0:
        text = more(limit)
        if not text: fails("%s: no %r after %r" % (what, word, said[begin:]))
        said += text
    heard = at + len(word)
    if any(n in said[begin:heard] for n in never): fails("%s: %r" % (what, said[begin:heard]))
step("a shell", b"echo da$((40+2))\n", b"da42")
step("cat", b"cat\n", b"cat\r\n")
step("cat reads what is typed", b"hello\n", b"hello\r\nhello\r\n")
step("Ctrl+C ends cat", b"\x03", b"^C")
step("and not the shell", b"echo still$((40+2))\n", b"still42")
step("Ctrl+Z", b"env sleep 100\n", b"sleep 100\r\n")
step("Ctrl+Z", b"\x1a", b"Stopped")
step("bg", b"bg\n", b"sleep 100")
step("jobs", b"jobs\n", b"Running")
step("fg", b"fg\n", b"sleep 100\r\n")
step("Ctrl+C after fg", b"\x03", b"^C")
step("no job is left", b"jobs; echo none$((40+2))\n", b"none42", (b"Running", b"Stopped"))
os.write(keys, b"exit 5\n")
while more(time.time() + 10): pass
sys.exit(0 if ssh.wait(10) == 5 else "exit code of the shell: %s" % ssh.returncode)
EOF
for schale in "" "exec busybox sh -i"; do
  if python3 "$WORK/terminal.py" "${SSH[@]}" -tt ${schale:+"$schale"} > "$WORK/terminal.out" 2>&1; then
    ok "a terminal (${schale:-the login shell}): typing, Ctrl+C, Ctrl+Z, jobs, bg and fg reach the program"
  else
    bad "a terminal (${schale:-the login shell}): $(tail -3 "$WORK/terminal.out" | tr '\n' ' ' | head -c 300)"
  fi
done

# l) nothing a command started outlives its channel (device report HW-5f70e717 I3: after a cut connection `dd`
#    went on filling the disk, and no later session may signal it – the kernel allows only own descendants).
#    A second connection stays open meanwhile, so that it is the end of the CHANNEL that ends the programs and not
#    the sweep after the last connection. A command with a pipe and a job that closed its output runs; the PC side
#    is cut; a new session sees none of them any more. A command that ends takes its background job along. What
#    left its group and lost its parent stays until the last connection is gone, then it ends as well.
zaehlen='cat /proc/[0-9]*/cmdline 2>/dev/null | tr "\000" " " | grep -o "sleep 30[0-9]" | wc -l'
zahl() { "${SSH[@]}" "$zaehlen" 2>/dev/null | tr -dc 0-9; }
"${SSH[@]}" 'sleep 100' >/dev/null 2>&1 & pH=$!
"${SSH[@]}" 'sleep 300 | sleep 301 & sleep 302 >/dev/null 2>&1 & wait' >/dev/null 2>&1 & pL=$!
laufen=0
for _ in $(seq 1 10); do
  sleep 1
  laufen=$(zahl); [ "${laufen:-0}" -ge 3 ] && break
done
kill "$pL" 2>/dev/null || true; wait "$pL" 2>/dev/null || true
rest=9
for _ in $(seq 1 10); do
  sleep 1
  rest=$(zahl); [ "${rest:-9}" = 0 ] && break
done
if [ "${laufen:-0}" -ge 3 ] && [ "${rest:-9}" = 0 ]; then
  ok "a cut connection ends the command with all it started ($laufen matches while it ran, 0 left; another connection open)"
else
  bad "programs of a cut connection: ${laufen:-?} matches while it ran, ${rest:-?} left (wanted 3 or more, then 0)"
fi
"${SSH[@]}" 'sleep 305 >/dev/null 2>&1 & echo fertig' > "$WORK/hinter.out" 2>/dev/null || true
sleep 2
rest=$(zahl)
if grep -q fertig "$WORK/hinter.out" && [ "${rest:-9}" = 0 ]; then
  ok "a command that ends takes its background job along (0 left)"
else
  bad "background job of an ended command: ${rest:-?} left ($(tr '\n' ' ' < "$WORK/hinter.out" | head -c 80))"
fi
# job control of the shell gives the job a group of its own; the shell ends, so the job has no parent either
"${SSH[@]}" 'set -m; sleep 309 >/dev/null 2>&1 & sleep 1; echo los' > "$WORK/los.out" 2>/dev/null || true
sleep 2
frei=$(zahl)
kill "$pH" 2>/dev/null || true; wait "$pH" 2>/dev/null || true
sleep 3   # the last connection is gone now: the service ends every process of the session user
rest=$(zahl)
if grep -q los "$WORK/los.out" && [ "${frei:-0}" -ge 1 ] && [ "${rest:-9}" = 0 ]; then
  ok "what left its group and its parent ends with the last connection (${frei:-?} before, 0 after)"
else
  bad "a program that left group and parent: ${frei:-?} before (wanted 1 or more), ${rest:-?} after the last connection ($(tr '\n' ' ' < "$WORK/los.out" | head -c 80))"
fi

# h) switching off closes the access at run time (no service restart): `ultar-sshd aus` over SSH, then
#    within a few seconds a new connection must fail (the service watches its switch every 2 s)
"${SSH[@]}" 'ultar-sshd aus' > "$WORK/aus.out" 2>&1 || true
closed=0
for _ in $(seq 1 15); do
  sleep 1
  if ! "${SSH[@]}" -o ConnectTimeout=3 'echo still-open' 2>/dev/null | grep -q still-open; then closed=1; break; fi
done
if [ "$closed" = 1 ] && grep -q "Entwickler-Zugang aus" "$WORK/aus.out"; then
  ok "ultar-sshd aus closes the access at run time"
else
  bad "access still open after ultar-sshd aus ($(tr '\n' ' ' < "$WORK/aus.out" | head -c 120))"
fi

# j) the switch decides whether the kernel starts the access at all
stop_qemu() {
  kill "$QEMU" 2>/dev/null || true
  for _ in $(seq 1 40); do kill -0 "$QEMU" 2>/dev/null || break; sleep 0.25; done
  QEMU=""
}
boot() { # disk, log [console socket]: the same machine and port forward as above
  local serial=(-serial "file:$2")
  [ -n "${3:-}" ] && serial=(-chardev "socket,id=con,path=$3,server=on,wait=off,logfile=$2" -serial chardev:con)
  cp /usr/share/OVMF/OVMF_VARS_4M.fd "$WORK/vars.fd"; rm -f "$WORK/qemu.pid"
  qemu-system-x86_64 -machine q35 -m "${MEM:-1024}" -smp "${SMP:-2}" -cpu max -display none -no-reboot \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
    -drive if=pflash,format=raw,file="$WORK/vars.fd" \
    -drive "file=$1,if=none,id=b,format=raw" -device virtio-blk-pci,drive=b \
    -netdev "user,id=n,hostfwd=tcp:127.0.0.1:$PORT-:2222" -device virtio-net-pci,netdev=n \
    "${serial[@]}" -monitor none -daemonize -pidfile "$WORK/qemu.pid"
  QEMU=$(cat "$WORK/qemu.pid")
}
konsole() { # socket, line: typed at the test kernel's serial console
  python3 -c 'import socket,sys,time
s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(1)
for c in sys.argv[2].encode()+b"\r": s.send(bytes([c])); time.sleep(0.02)
time.sleep(2)' "$1" "$2" || true
}
up() { # log: the kernel finished its start (the access would have been started before this line)
  for _ in $(seq 1 300); do
    if grep -aq '\[kern\] bereit nach' "$1" 2>/dev/null; then return 0; fi
    kill -0 "$QEMU" 2>/dev/null || return 1
    sleep 1
  done
  return 1
}
banner() { # what the port says first; empty when nothing listens in the guest
  timeout 8 python3 -c 'import socket,sys
s=socket.socket(); s.settimeout(5)
try:
    s.connect(("127.0.0.1",int(sys.argv[1]))); print(s.recv(32).decode("ascii","replace").strip())
except OSError:
    pass' "$PORT" 2>/dev/null || true
}
stop_qemu
OHNE=$OUT/ultar-kern-ssh-e2e-ohne.img
ROOT_MB="${ROOT_MB:-256}" ENTWICKLER=1 ENTWICKLER_SCHALTER=ohne ENTWICKLER_SCHLUESSEL="$KEY.pub" DISK="$OHNE" tools/kern-test/make-test-disk.sh >/dev/null
boot "$OHNE" "$WORK/ohne.log" "$WORK/ohne.sock"
if up "$WORK/ohne.log"; then
  sleep 10   # longer than the 2 s in which a started service would look at its switch
  if grep -aq '\[entwickler\]' "$WORK/ohne.log"; then
    bad "no switch: the kernel still started the access ($(grep -ao '\[entwickler\].*' "$WORK/ohne.log" | head -1))"
  else
    ok "no switch (program and key on the disk): the kernel does not start ultar-sshd"
  fi
  if grep -aqE '\[firewall\] offen tcp 2222' "$WORK/ohne.log"; then
    bad "no switch: the firewall opened port 2222 ($(grep -ao '\[firewall\] offen tcp 2222.*' "$WORK/ohne.log" | head -1))"
  else
    ok "no switch: the firewall keeps port 2222 closed"
  fi
  b="$(banner)"
  if [ -z "$b" ] && ! "${SSH[@]}" -o ConnectTimeout=3 'true' 2>/dev/null; then
    ok "no switch: port 2222 answers nothing, no session"
  else
    bad "no switch: the port answers ($b)"
  fi
  # m) switched on while the system runs (OFFEN-PLAN 7.6a): the kernel looks every 2 s, no restart
  konsole "$WORK/ohne.sock" "/usr/bin/ultar-sshd an"
  reached=0
  for _ in $(seq 1 20); do
    if "${SSH[@]}" -o ConnectTimeout=3 'id -u' 2>/dev/null | grep -qx 851; then reached=1; break; fi
    sleep 1
  done
  if [ "$reached" = 1 ] && grep -aqE '\[firewall\] offen tcp 2222' "$WORK/ohne.log"; then
    ok "switched on at run time: reachable without a restart, session as 851"
  else
    bad "switched on at run time: not reachable"; tail -15 "$WORK/ohne.log"
  fi
  # and off and on again: the listener ends when the switch goes off, the kernel starts a new one
  "${SSH[@]}" 'ultar-sshd aus' >/dev/null 2>&1 || true
  zu=0; for _ in $(seq 1 15); do sleep 1; [ -z "$(banner)" ] && { zu=1; break; }; done
  konsole "$WORK/ohne.sock" "/usr/bin/ultar-sshd an"
  reached=0
  for _ in $(seq 1 30); do
    if "${SSH[@]}" -o ConnectTimeout=3 'id -u' 2>/dev/null | grep -qx 851; then reached=1; break; fi
    sleep 1
  done
  if [ "$zu$reached" = 11 ]; then ok "switched off and on again at run time: closed, then reachable without a restart"
  else bad "switched off and on again at run time (closed: $zu, reachable again: $reached)"; tail -15 "$WORK/ohne.log"; fi
else
  bad "no switch: the kernel did not come up"; tail -20 "$WORK/ohne.log"
fi
stop_qemu
DATEN=$OUT/ultar-kern-ssh-e2e-daten.img
ROOT_MB="${ROOT_MB:-256}" ENTWICKLER=1 ENTWICKLER_SCHALTER=daten ENTWICKLER_SCHLUESSEL="$KEY.pub" DISK="$DATEN" tools/kern-test/make-test-disk.sh >/dev/null
boot "$DATEN" "$WORK/daten.log"
reached=0
for _ in $(seq 1 300); do
  if grep -aq '\[entwickler\] SSH-Zugang' "$WORK/daten.log" 2>/dev/null && \
     "${SSH[@]}" -o ConnectTimeout=3 'true' 2>/dev/null; then reached=1; break; fi
  kill -0 "$QEMU" 2>/dev/null || break
  sleep 1
done
if [ "$reached" = 1 ] && "${SSH[@]}" 'id -u' 2>/dev/null | grep -qx 851 && banner | grep -q '^SSH-2.0-UltarOS'; then
  ok "switched on like a device (/data/ultar/entwickler/an in the folder of 850, key in authorized_keys): reachable, session as 851"
else
  bad "switched on through /data/ultar/entwickler/an: not reachable"; tail -20 "$WORK/daten.log"
fi
rm -f "$OHNE" "$DATEN"

if [ -n "${SSH_KEEP:-}" ]; then
  cp "$LOG" "$SSH_KEEP"; echo "SSH-KEEP: $LOG → $SSH_KEEP"
fi

if [ "$fail" = 0 ]; then
  echo "SSH: ALLES OK"
else
  echo "--- QEMU log tail ---"; tail -25 "$LOG"
  echo "SSH: FEHLER"; exit 1
fi