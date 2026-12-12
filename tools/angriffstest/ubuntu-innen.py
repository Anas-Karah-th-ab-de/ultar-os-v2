#!/usr/bin/env python3
"""Ubuntu's own view of its attack surface for tools/angriffstest/vergleich.sh. cloud-init runs it once (runcmd,
as root) in the unchanged 26.04 cloud image; it only reads and changes nothing. Every value goes to the serial
console as "VI <key> <value>" between the lines VERGLEICH-INNEN-BEGIN and VERGLEICH-INNEN-END
(read by vergleich.py innen)."""
import os
import pwd
import subprocess
import time

out = open("/dev/ttyS0", "w")


def p(*a):
    out.write("VI " + " ".join(str(x) for x in a) + "\n")
    out.flush()


def run(*cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=300).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


# let the start settle (snapd seeding, timers), as a person would find the system a minute after the start
time.sleep(int(os.environ.get("WARTE", "45")))
out.write("VERGLEICH-INNEN-BEGIN\n")
osr = dict(line.rstrip("\n").split("=", 1) for line in open("/etc/os-release") if "=" in line)
p("os", osr.get("PRETTY_NAME", "").strip('"'))
rel = os.uname().release
p("kern", rel)
try:
    p("kern_bytes", os.path.getsize(f"/boot/vmlinuz-{rel}"))
except OSError:
    pass
mod = 0
for d, _, files in os.walk(f"/lib/modules/{rel}"):
    for f in files:
        q = os.path.join(d, f)
        if not os.path.islink(q):
            mod += os.path.getsize(q)
p("module_bytes", mod)
p("module_geladen", sum(1 for _ in open("/proc/modules")))
for line in run("ss", "-H", "-tuln").splitlines():
    f = line.split()
    if len(f) >= 5:
        p("lauscht", f[0], f[4])
# processes: no kernel threads, not this measurement and its parents, nothing of cloud-init's own units (they
# exist only because the image is started with cloud-init: its output pipes and socket helpers)
mine, pid = set(), os.getpid()
while pid > 1:
    mine.add(pid)
    pid = int(open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()[1])
for d in os.listdir("/proc"):
    if not d.isdigit() or int(d) in mine:
        continue
    try:
        st = open(f"/proc/{d}/stat").read()
        comm = st[st.index("(") + 1:st.rindex(")")]
        ppid = int(st.rsplit(")", 1)[1].split()[1])
        if int(d) == 2 or ppid == 2 or "cloud-" in open(f"/proc/{d}/cgroup").read():
            continue
        uid = int(next(x for x in open(f"/proc/{d}/status") if x.startswith("Uid:")).split()[2])
    except (OSError, StopIteration, ValueError, IndexError):
        continue
    try:
        name = pwd.getpwuid(uid).pw_name
    except KeyError:
        name = str(uid)
    p("prozess", name, comm.replace(" ", "_"))
for line in run("find", "/", "-xdev", "-perm", "-4000", "-type", "f").splitlines():
    p("setuid_datei", line)
p("dienste_laufend", len(run("systemctl", "list-units", "--type=service", "--state=running", "--no-legend", "--plain").splitlines()))
s = run("runuser", "-u", "ubuntu", "--", "grep", "^Seccomp:", "/proc/self/status").split()
p("seccomp_nutzer", s[1] if len(s) > 1 else "?")
p("nft_regeln", sum(1 for x in run("nft", "list", "ruleset").splitlines() if x.strip()))
p("ufw", (run("ufw", "status").splitlines() or ["?"])[0])
out.write("VERGLEICH-INNEN-END\n")
out.flush()
