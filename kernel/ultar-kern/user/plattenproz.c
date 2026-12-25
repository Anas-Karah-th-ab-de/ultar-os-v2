// A disk behind a driver process (kernel: svcdev/pci/block.rs, proc/lend.rs; driver:
// ultar-blocktreiber), seen from a program (tools/kern-test/platten-treiber.sh).
//
//   plattenproz warte                 wait for the disk of the driver process the kernel console
//                                     started (`treiberprozess /bin/ultar-blocktreiber 1af4:1042`)
//   plattenproz lies <datei> <summe> [<datei> <summe>]
//                                     read the files (two: at the same time, a thread each) and
//                                     compare length-and-content sums - the reads wait in the
//                                     kernel while the waiting processor runs the driver
//   plattenproz absturz <datei>       SIGKILL the driver: the disk stays, without driver; reading
//                                     a file not read before fails in time instead of hanging
//   plattenproz wechsel <datei> <mb>  the disk under / hangs on a driver the kernel carries and keeps
//                                     (tools/kern-test/start-platte.sh): write <mb> MB with syncs while
//                                     the driver is killed - the process that stands by takes over,
//                                     no call fails, the file reads back as written
//   plattenproz wechsel <datei> <mb> haengt
//                                     the same, but the driver does not end: it answers no more (its group
//                                     is put to sleep). The kernel ends it after the time of one request
//   plattenproz abbild <datei> <mb>   a child maps <mb> MB of a new file shared, writes them through the
//                                     mapping and ends without munmap: the kernel stores the file when
//                                     the ended address space goes, without the process lock (filemap
//                                     settle) - the parent reads it back as written
//   plattenproz ruhe <s>              wait (a program in the background gets its say)
//   plattenproz ende                  SIGKILL the driver and wait until its disk has none
//   plattenproz treiber frech|haengt  (started by `treiberprozess /bin/plattenproz 1af4:1042 -- treiber ...`)
//                                     a driver that breaks the rule of the bridge: it announces a
//                                     disk and then, with a request in hand, makes a system call
//                                     that is not made on loan (frech) or computes past the request's time (haengt).
//                                     The request fails after its time; the kernel goes on.
//
// Verdict lines: "PLATTENPROZ-WARTE: ALLES OK" / "PLATTENPROZ-LIES: ALLES OK" /
// "PLATTENPROZ-ABSTURZ: ALLES OK" / "PLATTENPROZ-ENDE: ALLES OK" / "PLATTENPROZ-WECHSEL: ALLES OK" / "PLATTENPROZ-ABBILD: ALLES OK".
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fails;
#define CHECK(c, ...)                                                                                                   \
    do {                                                                                                                \
        if (c) {                                                                                                        \
            printf("ok    ");                                                                                           \
        } else {                                                                                                        \
            printf("FEHLER ");                                                                                          \
            fails++;                                                                                                    \
        }                                                                                                               \
        printf(__VA_ARGS__);                                                                                            \
        printf("\n");                                                                                                   \
        fflush(stdout);                                                                                                 \
    } while (0)

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static int griffe(const char *needle) {
    char b[2048];
    int fd = open("/proc/ultar/pci-griffe", O_RDONLY);
    if (fd < 0) return 0;
    ssize_t k = read(fd, b, sizeof b - 1);
    close(fd);
    if (k < 0) return 0;
    b[k] = 0;
    return strstr(b, needle) != NULL;
}

/* The pid of the process that serves the disk right now (" bedient ... prozess:N"); 0: none. */
static pid_t serving_pid(void) {
    char b[2048];
    int fd = open("/proc/ultar/pci-griffe", O_RDONLY);
    if (fd < 0) return 0;
    ssize_t k = read(fd, b, sizeof b - 1);
    close(fd);
    if (k < 0) return 0;
    b[k] = 0;
    char *l = strstr(b, " bedient ");
    char *p = l ? strstr(l, " prozess:") : NULL;
    return p ? (pid_t)atoi(p + 9) : 0;
}

static unsigned char pattern(unsigned long i) { return (unsigned char)((i * 2654435761UL) >> 13); }

/* Writes `text` to the file `name` of the group of the driver that is to hang. */
#define GROUP "/sys/fs/cgroup/system/plattenproz"
static int group(const char *name, const char *text) {
    char path[128];
    snprintf(path, sizeof path, GROUP "/%s", name);
    int fd = open(path, O_WRONLY);
    int bad = fd < 0 || write(fd, text, strlen(text)) != (ssize_t)strlen(text);
    if (fd >= 0) close(fd);
    return bad;
}

/* The process `pid` answers nothing more, but does not end. */
static int hang(pid_t pid) {
    char line[16];
    snprintf(line, sizeof line, "%d", (int)pid);
    return (mkdir(GROUP, 0755) != 0 && errno != EEXIST) || group("cgroup.procs", line) || group("cgroup.freeze", "1");
}

/* The driver of the disk under `/` ends (or hangs) in the middle of a write: the kernel keeps a second
 * process that stands by, it takes the disk over, and nothing the program does fails. */
static int change(const char *path, unsigned long mb, int hangs) {
    static unsigned char buf[65536];
    pid_t before = serving_pid();
    CHECK(before > 1, "a process serves the disk (%d)", (int)before);
    pid_t killer = fork();
    if (killer == 0) {
        usleep(150000);
        _exit(hangs ? hang(before) : kill(before, SIGKILL) != 0);
    }
    int fd = open(path, O_CREAT | O_TRUNC | O_WRONLY, 0644);
    CHECK(fd >= 0, "open %s for writing", path);
    int st = -1;
    if (hangs) waitpid(killer, &st, 0); /* (a few MB are written faster than it falls asleep) */
    unsigned long total = mb << 20, done = 0, s = 0;
    int bad = 0;
    double t0 = now();
    while (fd >= 0 && done < total && !bad) {
        for (unsigned long i = 0; i < sizeof buf; i++) buf[i] = pattern(done + i);
        bad = write(fd, buf, sizeof buf) != (ssize_t)sizeof buf || ((done >> 16) % 8 == 7 && fsync(fd) != 0);
        done += sizeof buf;
    }
    CHECK(!bad && done == total, "%lu MB written and synced while the driver %s (%.1f s)", mb, hangs ? "hung" : "ended", now() - t0);
    if (fd >= 0) CHECK(fsync(fd) == 0 && close(fd) == 0, "last sync and close");
    if (!hangs) waitpid(killer, &st, 0);
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "%s the driver process %d", hangs ? "put to sleep:" : "SIGKILL to", (int)before);
    pid_t after = 0;
    for (int i = 0; i < 50 && (after <= 1 || after == before); i++) {
        after = serving_pid();
        if (after <= 1 || after == before) usleep(100000);
    }
    CHECK(after > 1 && after != before, "another process serves the disk now (%d)", (int)after);
    /* (its memory goes after its handle: with two processors a moment after the other one took over) */
    int gone = !hangs;
    for (int i = 0; i < 50 && !gone; i++) {
        gone = kill(before, 0) != 0 && rmdir(GROUP) == 0;
        if (!gone) usleep(100000);
    }
    if (hangs) CHECK(gone, "the one that hung is gone");
    fd = open(path, O_RDONLY);
    done = 0;
    bad = fd < 0;
    for (ssize_t k; !bad && (k = read(fd, buf, sizeof buf)) > 0; done += (unsigned long)k)
        for (ssize_t i = 0; i < k; i++) {
            bad |= buf[i] != pattern(done + (unsigned long)i);
            s = (s * 31 + buf[i]) & 0xffffffffUL;
        }
    if (fd >= 0) close(fd);
    CHECK(!bad && done == total, "read back: %lu bytes as written", done);
    printf("PLATTENPROZ-WECHSEL: summe %lu\n", (s + done) & 0xffffffffUL);
    printf(fails ? "PLATTENPROZ-WECHSEL: %d FEHLER\n" : "PLATTENPROZ-WECHSEL: ALLES OK\n", fails);
    return fails != 0;
}

/* The last mapping of a written file goes with the end of its process: the kernel stores the file
 * then, without the process lock (a disk behind a driver process needs it to be served). */
static int mapped_end(const char *path, unsigned long mb) {
    static unsigned char buf[65536];
    unsigned long total = mb << 20, done = 0;
    pid_t child = fork();
    if (child == 0) {
        int fd = open(path, O_CREAT | O_TRUNC | O_RDWR, 0644);
        if (fd < 0 || ftruncate(fd, (off_t)total) != 0) _exit(3);
        unsigned char *m = mmap(NULL, total, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (m == MAP_FAILED) _exit(4);
        close(fd);
        for (unsigned long i = 0; i < total; i++) m[i] = pattern(i);
        _exit(0); /* no msync, no munmap: the end of the process drops the mapping */
    }
    int st = -1;
    double t0 = now();
    CHECK(waitpid(child, &st, 0) == child && WIFEXITED(st) && WEXITSTATUS(st) == 0, "child wrote %lu MB through a shared mapping and ended (%.1f s, status %d)", mb, now() - t0, st);
    int fd = open(path, O_RDONLY), bad = fd < 0;
    for (ssize_t k; !bad && (k = read(fd, buf, sizeof buf)) > 0; done += (unsigned long)k)
        for (ssize_t i = 0; i < k; i++) bad |= buf[i] != pattern(done + (unsigned long)i);
    if (fd >= 0) close(fd);
    CHECK(!bad && done == total, "read back after the end: %lu bytes as written", done);
    printf(fails ? "PLATTENPROZ-ABBILD: %d FEHLER\n" : "PLATTENPROZ-ABBILD: ALLES OK\n", fails);
    return fails != 0;
}

/* The pid of the driver process (the kernel console started it: `treiberprozess`); 0: none. */
static pid_t driver_pid(void) {
    DIR *d = opendir("/proc");
    struct dirent *e;
    pid_t found = 0;
    while (d && (e = readdir(d))) {
        char p[300], c[256];
        int pid = atoi(e->d_name);
        if (pid <= 0) continue;
        snprintf(p, sizeof p, "/proc/%d/cmdline", pid);
        int fd = open(p, O_RDONLY);
        if (fd < 0) continue;
        ssize_t k = read(fd, c, sizeof c - 1);
        close(fd);
        if (k > 0 && pid != getpid() && (c[k] = 0, strstr(c, "ultar-blocktreiber") || strstr(c, "plattenproz"))) found = pid;
    }
    if (d) closedir(d);
    return found;
}

/* "@/x" names the file x of the driver process's disk: the first folder /media/treiberprozess-*. */
static const char *resolve(const char *arg) {
    static char out[4][400];
    static int k;
    if (arg[0] != '@') return arg;
    char *o = out[k++ % 4], m[4096];
    snprintf(o, 400, "/media/keine-platte%s", arg + 1);
    int fd = open("/proc/mounts", O_RDONLY);
    ssize_t n = fd < 0 ? -1 : read(fd, m, sizeof m - 1);
    if (fd >= 0) close(fd);
    char *at = n > 0 ? (m[n] = 0, strstr(m, "/media/treiberprozess-")) : NULL;
    if (at) snprintf(o, 400, "%.*s%.150s", (int)strcspn(at, " \n"), at, arg + 1);
    return o;
}

struct file {
    const char *path;
    unsigned long want, got, bytes;
    int err;
};

/* Sum over length and content: s = s * 31 + byte, then + length (the script computes the same). */
static void *sum(void *arg) {
    struct file *f = arg;
    static __thread unsigned char buf[65536];
    int fd = open(f->path, O_RDONLY);
    if (fd < 0) {
        f->err = errno;
        return NULL;
    }
    unsigned long s = 0;
    for (;;) {
        ssize_t k = read(fd, buf, sizeof buf);
        if (k < 0) f->err = errno;
        if (k <= 0) break;
        for (ssize_t i = 0; i < k; i++) s = (s * 31 + buf[i]) & 0xffffffffUL;
        f->bytes += (unsigned long)k;
    }
    close(fd);
    f->got = (s + f->bytes) & 0xffffffffUL;
    return NULL;
}

#define UPCI_BIND 0x55504301UL
#define UPCI_IRQ 0x55504307UL
#define UPCI_BLK_ATTACH 0x55504310UL
#define UPCI_BLK_NEXT 0x55504311UL
#define UPCI_BLK_DONE 0x55504312UL

/* bus << 8 | dev << 3 | func of the first device vendor:device, or -1 */
static long find_dev(unsigned vendor, unsigned device);
/* the first virtio disk (1af4:1042) */
static long find_disk(void) { return find_dev(0x1af4, 0x1042); }

static long find_dev(unsigned vendor, unsigned device) {
    DIR *d = opendir("/sys/bus/pci/devices");
    struct dirent *e;
    long found = -1;
    while (d && found < 0 && (e = readdir(d))) {
        unsigned b, s, f;
        char p[300], id[2][16] = {"", ""};
        if (sscanf(e->d_name, "0000:%x:%x.%u", &b, &s, &f) != 3) continue;
        for (int i = 0; i < 2; i++) {
            snprintf(p, sizeof p, "/sys/bus/pci/devices/%s/%s", e->d_name, i ? "device" : "vendor");
            int fd = open(p, O_RDONLY);
            if (fd >= 0 && read(fd, id[i], 15) < 0) id[i][0] = 0;
            if (fd >= 0) close(fd);
        }
        if (strtoul(id[0], 0, 16) == vendor && strtoul(id[1], 0, 16) == device) found = (long)(b << 8 | s << 3 | f);
    }
    if (d) closedir(d);
    return found;
}

/* A driver that announces a disk of 1 MiB and breaks the bridge's rule with a request in hand. */
static int bad_driver(const char *how) {
    static unsigned char buf[128 * 1024];
    int fd = open("/dev/ultar/pci", O_RDWR);
    long at = find_disk();
    unsigned long disk[2] = {2048, 512};
    /* (one message interrupt: the handle's read waits only with one; the device never sends it) */
    long attached = -1;
    if (fd >= 0 && at >= 0 && syscall(SYS_ioctl, fd, UPCI_BIND, at) == 0 && syscall(SYS_ioctl, fd, UPCI_IRQ, 1) >= 0) {
        /* the kernel's block layer may be busy on another processor: EAGAIN means try again, as the
           shipped drivers do (ultar-blocktreiber, ultar-usbtreiber); at most 5 s */
        for (int i = 0; i < 250; i++) {
            attached = syscall(SYS_ioctl, fd, UPCI_BLK_ATTACH, disk);
            if (attached >= 0 || errno != EAGAIN) break;
            usleep(20000);
        }
    }
    if (attached < 0) {
        printf("PLATTENPROZ-TREIBER: FEHLER (fd %d, geraet %ld, errno %d)\n", fd, at, errno);
        return 1;
    }
    printf("PLATTENPROZ-TREIBER: BEREIT (%s)\n", how);
    for (;;) {
        unsigned long mask, rec[6] = {0, 0, 0, 0, (unsigned long)buf, sizeof buf};
        if (read(fd, &mask, 8) != 8) {
            printf("PLATTENPROZ-TREIBER: FEHLER (warten, errno %d)\n", errno);
            return 1;
        }
        if (syscall(SYS_ioctl, fd, UPCI_BLK_NEXT, rec) < 0) continue;
        /* haengt: computes past the request's time (10 s) without a word, then goes on. (Not for
           ever: with one processor a program that only computes keeps the kernel console waiting.) */
        if (!strcmp(how, "haengt"))
            for (double start = now(); now() - start < 13.0;) {
            }
        syscall(SYS_getppid); /* frech: not made on loan */
        memset(buf, 0xa5, sizeof buf);
        unsigned long done[3] = {rec[0], 0, (unsigned long)buf};
        syscall(SYS_ioctl, fd, UPCI_BLK_DONE, done);
    }
}

#define UPCI_PORT_IN 0x55504313UL
#define UPCI_PORT_OUT 0x55504314UL
#define UPCI_PORT_STR 0x55504315UL

/* one port call: its result, or -errno */
static long port_call(int fd, unsigned long req, unsigned long arg) {
    long r = syscall(SYS_ioctl, fd, req, arg);
    return r < 0 ? -errno : r;
}

static void port_want(const char *what, long got, int ok) {
    printf("%s %s (%ld)\n", ok ? "ok   " : "FEHLER", what, got);
    if (!ok) fails++;
}

/* The ports of an IDE controller in compatibility mode (8086:7010): its channels are reachable,
   nothing else of the machine - not the keyboard controller, not the PCI configuration ports. */
static int ports(void) {
    static unsigned char sector[1024];
    int fd = open("/dev/ultar/pci", O_RDWR);
    long at = find_dev(0x8086, 0x7010), r;
    if (fd < 0 || at < 0) {
        printf("PLATTENPROZ-PORTS: FEHLER (fd %d, geraet %ld)\n", fd, at);
        return 1;
    }
    port_want("ungebunden: kein port", port_call(fd, UPCI_PORT_IN, 0x1f7 | 1UL << 16), port_call(fd, UPCI_PORT_IN, 0x1f7 | 1UL << 16) == -EINVAL);
    if (syscall(SYS_ioctl, fd, UPCI_BIND, at) != 0) {
        printf("PLATTENPROZ-PORTS: FEHLER (binden, errno %d)\n", errno);
        return 1;
    }
    r = port_call(fd, UPCI_PORT_IN, 0x1f7 | 1UL << 16);
    port_want("status des ersten kanals lesbar", r, r >= 0 && r <= 0xff);
    r = port_call(fd, UPCI_PORT_IN, 0x376 | 1UL << 16);
    port_want("steuerport des zweiten kanals lesbar", r, r >= 0);
    r = port_call(fd, UPCI_PORT_OUT, 0x3f6 | 1UL << 16 | 2UL << 32);
    port_want("steuerport des ersten kanals schreibbar", r, r == 0);
    r = port_call(fd, UPCI_PORT_IN, 0x60 | 1UL << 16);
    port_want("tastatur-controller 0x60 abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_OUT, 0xcf8 | 4UL << 16 | 0x80000000UL << 32);
    port_want("pci-konfiguration 0xcf8 abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_OUT, 0x64 | 1UL << 16 | 0xfeUL << 32);
    port_want("neustart ueber 0x64 abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_IN, 0x1f8 | 1UL << 16);
    port_want("gleich hinter dem kanal abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_IN, 0x3f7 | 1UL << 16);
    port_want("neben dem steuerport (diskette) abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_IN, 0x1f6 | 4UL << 16);
    port_want("breite ueber das kanalende hinaus abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_IN, 0x1f1 | 2UL << 16);
    port_want("ungerade breite adresse abgewiesen", r, r == -EPERM);
    r = port_call(fd, UPCI_PORT_IN, 0x1f0 | 3UL << 16);
    port_want("breite 3 abgewiesen", r, r == -EPERM);
    unsigned long str[3] = {0x60, 4, (unsigned long)sector};
    r = port_call(fd, UPCI_PORT_STR, (unsigned long)str);
    port_want("wortfolge an 0x60 abgewiesen", r, r == -EPERM);
    unsigned long big[3] = {0x1f0, 257, (unsigned long)sector};
    r = port_call(fd, UPCI_PORT_STR, (unsigned long)big);
    port_want("wortfolge ueber einen sektor abgewiesen", r, r == -EINVAL);
    unsigned long wild[3] = {0x1f0, 4, 0x10};
    r = port_call(fd, UPCI_PORT_STR, (unsigned long)wild);
    port_want("wortfolge in fremden speicher abgewiesen", r, r == -EFAULT);
    printf("PLATTENPROZ-PORTS: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 3 && !strcmp(argv[1], "treiber")) return bad_driver(argv[2]);
    if (argc >= 2 && !strcmp(argv[1], "ports")) return ports();
    if (argc >= 4 && !strcmp(argv[1], "wechsel")) return change(argv[2], strtoul(argv[3], NULL, 10), argc >= 5);
    if (argc >= 4 && !strcmp(argv[1], "abbild")) return mapped_end(argv[2], strtoul(argv[3], NULL, 10));
    if (argc >= 3 && !strcmp(argv[1], "ruhe")) return sleep((unsigned)atoi(argv[2])) != 0;
    if (argc >= 2 && !strcmp(argv[1], "ende")) {
        pid_t pid = driver_pid();
        CHECK(pid > 1 && kill(pid, SIGKILL) == 0, "SIGKILL to the driver process %d", (int)pid);
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = griffe(" ohne-treiber ");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "the disk stays in the block layer, without driver");
        printf(fails ? "PLATTENPROZ-ENDE: %d FEHLER\n" : "PLATTENPROZ-ENDE: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 2 && !strcmp(argv[1], "warte")) {
        int there = 0;
        for (int i = 0; i < 100 && !there; i++) {
            there = griffe("platte treiberprozess") && griffe(" bedient ");
            if (!there) usleep(200000);
        }
        CHECK(there, "the driver process serves a disk of the block layer");
        printf(fails ? "PLATTENPROZ-WARTE: %d FEHLER\n" : "PLATTENPROZ-WARTE: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 4 && !strcmp(argv[1], "lies")) {
        struct file f[2] = {{resolve(argv[2]), strtoul(argv[3], 0, 10), 0, 0, 0}, {argc >= 6 ? resolve(argv[4]) : NULL, argc >= 6 ? strtoul(argv[5], 0, 10) : 0, 0, 0, 0}};
        pthread_t t[2];
        int n = f[1].path ? 2 : 1;
        double start = now();
        for (int i = 0; i < n; i++) pthread_create(&t[i], NULL, sum, &f[i]);
        for (int i = 0; i < n; i++) pthread_join(t[i], NULL);
        for (int i = 0; i < n; i++)
            CHECK(!f[i].err && f[i].got == f[i].want, "%s: %lu bytes, sum %lu (want %lu, errno %d)", f[i].path, f[i].bytes, f[i].got, f[i].want, f[i].err);
        printf("      %.2f s\n", now() - start);
        printf(fails ? "PLATTENPROZ-LIES: %d FEHLER\n" : "PLATTENPROZ-LIES: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 3 && !strcmp(argv[1], "absturz")) {
        pid_t pid = driver_pid();
        CHECK(pid > 1 && griffe(" bedient "), "driver %d serves the disk", (int)pid);
        CHECK(kill(pid, SIGKILL) == 0, "SIGKILL to the driver process");
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = griffe(" ohne-treiber ");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "after the crash: the disk stays in the block layer, without driver");
        struct file f = {resolve(argv[2]), 0, 0, 0, 0};
        double start = now();
        sum(&f);
        double took = now() - start;
        CHECK(f.err == EIO && took < 5.0, "reading %s without a driver fails with EIO (errno %d) after %.2f s instead of hanging", f.path, f.err, took);
        printf(fails ? "PLATTENPROZ-ABSTURZ: %d FEHLER\n" : "PLATTENPROZ-ABSTURZ: ALLES OK\n", fails);
        return fails != 0;
    }
    fprintf(stderr, "plattenproz warte | lies <datei> <summe> [<datei> <summe>] | absturz <datei> | abbild <datei> <mb> | ruhe <s> | ende | treiber frech|haengt\n");
    return 2;
}
