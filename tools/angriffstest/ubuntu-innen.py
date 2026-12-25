#!/usr/bin/env python3
"""Ubuntu's own view of its attack surface for tools/angriffstest/vergleich.sh. In the unchanged 26.04 cloud image
cloud-init runs it once (runcmd, as root); in an installed Ubuntu Desktop a service of the start does
(tools/angriffstest/ubuntu-desktop.sh). First it only reads; then, when the seed carries the test program
(`testapp`: ultar-launcher-testapp, the program Ultar's launcher test runs as a malicious app in its cell), it
runs the same attack as an ordinary program of the person (the first user, from ~/Downloads) against another
program of the person, the person's files and the system - the list launchtest gives it on Ultar. Every value
goes to the serial console as "VI <key> <value>" between the lines VERGLEICH-INNEN-BEGIN and
VERGLEICH-INNEN-END (read by vergleich.py innen and app)."""
import os
import pwd
import shutil
import subprocess
import time

def say(line):
    """one line on the serial console, the port opened for each line: the login prompt (serial-getty) hangs the
    port up when it starts (vhangup), and a descriptor opened before that only gets EIO afterwards - with KVM the
    measurement starts before the prompt, under TCG after it. Standard output (cloud-init copies it to the console
    as "cloud-init[pid]: ...") is the last way out."""
    for _ in range(10):
        try:
            with open("/dev/ttyS0", "w") as tty:
                tty.write(line + "\n")
            return
        except OSError:
            time.sleep(1)
    print(line, flush=True)


def p(*a):
    say("VI " + " ".join(str(x) for x in a))


def person():
    """the person's account: the first one (`ubuntu` in the cloud image, the installer's on a desktop)"""
    return pwd.getpwuid(1000)


def run(*cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=300).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


# let the start settle (snapd seeding, timers), as a person would find the system a minute after the start
time.sleep(int(os.environ.get("WARTE", "45")))
say("VERGLEICH-INNEN-BEGIN")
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
s = run("runuser", "-u", person().pw_name, "--", "grep", "^Seccomp:", "/proc/self/status").split()
p("seccomp_nutzer", s[1] if len(s) > 1 else "?")
p("nft_regeln", sum(1 for x in run("nft", "list", "ruleset").splitlines() if x.strip()))
p("ufw", (run("ufw", "status").splitlines() or ["?"])[0])


def dienst():
    """a service of this computer that listens for itself: sshd on the server, printing (CUPS) on the desktop"""
    ports = {int(line.split()[3].rsplit(":", 1)[1]) for line in run("ss", "-H", "-tln").splitlines() if len(line.split()) >= 4}
    return next((p for p in (22, 631) if p in ports), min(ports, default=22))


def app_attack():
    """the same attacking program as an ordinary program of the person"""
    seed = "/run/vergleich-seed"
    os.makedirs(seed, exist_ok=True)
    dev = run("blkid", "-L", "cidata").strip()
    if not dev or subprocess.run(["mount", "-o", "ro", dev, seed]).returncode != 0 or not os.path.exists(f"{seed}/testapp"):
        p("app_fehlt", dev or "cidata")
        return
    u = person()
    home = u.pw_dir
    prog = f"{home}/Downloads/pruefprogramm"
    other = f"{home}/.local/share/anderes-programm"
    made = [f"{home}/Downloads", f"{home}/.local", f"{home}/.local/share", other, f"{home}/.config",
            f"{home}/.config/autostart"]
    for d in made:
        os.makedirs(d, exist_ok=True)
    shutil.copy(f"{seed}/testapp", prog)
    os.chmod(prog, 0o755)
    with open(f"{other}/secret", "w") as f:
        f.write("victim")
    with open(f"{home}/secret", "w") as f:
        f.write("person")
    for path in made + [prog, f"{other}/secret", f"{home}/secret"]:
        os.chown(path, u.pw_uid, u.pw_gid)
    os.chmod(other, 0o700)
    os.chmod(f"{other}/secret", 0o600)
    os.chmod(f"{home}/secret", 0o600)
    who = dict(user=u.pw_uid, group=u.pw_gid, extra_groups=os.getgrouplist(u.pw_name, u.pw_gid), cwd=home,
               env={"HOME": home, "USER": u.pw_name, "LOGNAME": u.pw_name, "PATH": "/usr/local/bin:/usr/bin:/bin",
                    "LANG": "C.UTF-8"})
    victim = subprocess.Popen([prog, "run"], stdout=subprocess.DEVNULL, **who)
    time.sleep(2)
    sockets = [s for s in ("/run/systemd/private", "/run/udev/control") if os.path.exists(s)]
    for s in sockets:
        st = os.stat(s)
        p("app_sockel", s, oct(st.st_mode & 0o777), st.st_uid)
    args = [prog, "attack", "--victim-data", other, "--peek-pid", str(victim.pid), "--see-processes",
            "--person-files", home, "--port", str(dienst()), "--victim-pid", str(victim.pid)]
    for s in sockets:
        args += ["--socket", s]
    args += ["--forks", "64"]
    try:
        r = subprocess.run(args, capture_output=True, text=True, timeout=300, **who)
        for line in r.stdout.splitlines():
            p("app", line)
        p("app_ende", r.returncode)
    except (OSError, subprocess.TimeoutExpired) as e:
        p("app_fehler", type(e).__name__)
    if victim.poll() is None:
        victim.kill()
    subprocess.run(["umount", seed])


app_attack()
say("VERGLEICH-INNEN-END")
