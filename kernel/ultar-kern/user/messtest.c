// messtest: the numbers a task manager shows (OFFEN-PLAN 11.22), against what really happened. The same program
// passes on Linux (the directory on a disk; "busy" on a machine that has other things to do).
//   messtest <directory on a disk> [busy]
//  1. /proc/stat has a line per processor; they add up; processors that work show it, idle ones too.
//  2. /proc/<pid>/io, getrusage, io.stat of the group and /proc/diskstats: 8 MiB written and stored, 8 MiB read back –
//     by the one that did it, not by its sleeping neighbour or its parent; the flushes of the disk are counted.
// Last line: MESSTEST: ALLES OK
#define _GNU_SOURCE
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

#define MIB (1024L * 1024)
#define MAXCPU 256
typedef unsigned long long u64;
static int bad;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    bad += !ok;
}

static const char *text_of(const char *path) {
    static char b[4][65536];
    static int next;
    char *t = b[next++ % 4];
    size_t n = 0;
    int fd = open(path, O_RDONLY);
    for (ssize_t k; fd >= 0 && n < sizeof b[0] - 1 && (k = read(fd, t + n, sizeof b[0] - 1 - n)) > 0;)
        n += k;
    if (fd >= 0)
        close(fd);
    t[n] = 0;
    return fd < 0 ? NULL : t;
}

struct load {
    int cpus;
    u64 all[2], one[MAXCPU][2]; // busy, idle
};

static void ticks(const char *line, u64 *busy, u64 *idle) {
    u64 v[8] = {0};
    sscanf(line, "%*s %llu %llu %llu %llu %llu %llu %llu %llu", &v[0], &v[1], &v[2], &v[3], &v[4], &v[5], &v[6], &v[7]);
    *idle = v[3] + v[4];
    *busy = v[0] + v[1] + v[2] + v[5] + v[6] + v[7];
}

static struct load load_now(void) {
    struct load l = {0};
    const char *t = text_of("/proc/stat");
    for (; t && *t; t = strchr(t, '\n') ? strchr(t, '\n') + 1 : "") {
        if (!strncmp(t, "cpu ", 4))
            ticks(t, &l.all[0], &l.all[1]);
        else if (!strncmp(t, "cpu", 3) && l.cpus < MAXCPU) {
            ticks(t, &l.one[l.cpus][0], &l.one[l.cpus][1]);
            l.cpus++;
        }
    }
    return l;
}

static int processors(void) {
    int n = 0;
    for (const char *t = text_of("/proc/cpuinfo"); t && (t = strstr(t, "processor\t:")); t++)
        n++;
    return n;
}

/* busy share of each processor in percent while `n` processes compute for a second */
static void work(int n, int share[MAXCPU]) {
    pid_t kids[MAXCPU];
    for (int i = 0; i < n; i++)
        if (!(kids[i] = fork()))
            for (volatile u64 k = 0;; k++)
                ;
    usleep(200000);
    struct load a = load_now();
    sleep(1);
    struct load b = load_now();
    for (int i = 0; i < n; i++)
        kill(kids[i], SIGKILL), waitpid(kids[i], NULL, 0);
    for (int i = 0; i < b.cpus; i++) {
        u64 busy = b.one[i][0] - a.one[i][0], idle = b.one[i][1] - a.one[i][1];
        share[i] = busy + idle ? (int)(100 * busy / (busy + idle)) : 0;
    }
}

static void processors_and_load(int busy) {
    struct load l = load_now();
    u64 sum[2] = {0};
    for (int i = 0; i < l.cpus; i++)
        sum[0] += l.one[i][0], sum[1] += l.one[i][1];
    check(l.cpus > 0 && l.cpus == processors(), "/proc/stat: a line for each processor");
    long off = labs((long)(sum[0] - l.all[0])) + labs((long)(sum[1] - l.all[1]));
    check(off <= 4L * l.cpus + 4, "/proc/stat: the processors add up");
    int share[MAXCPU] = {0}, least = 100, most_idle = 100, sum_of_one = 0;
    work(l.cpus, share);
    for (int i = 0; i < l.cpus; i++)
        least = share[i] < least ? share[i] : least;
    printf("       least busy processor while all compute: %d %%\n", least);
    check(least >= 60, "/proc/stat: every processor works while as many processes compute");
    work(1, share);
    for (int i = 0; i < l.cpus; i++)
        most_idle = share[i] < most_idle ? share[i] : most_idle, sum_of_one += share[i];
    printf("       one computes: %d %% of a processor in all, the idlest %d %%\n", sum_of_one, most_idle);
    check(busy || (sum_of_one >= 80 && (l.cpus < 2 || most_idle <= 50)), "/proc/stat: one process keeps one processor busy, not all");
}

static u64 field(const char *text, const char *key) {
    const char *at = text ? strstr(text, key) : NULL;
    return at ? strtoull(at + strlen(key), NULL, 10) : 0;
}

struct moved {
    u64 read, written, flushes; // (flushes: only of_disks)
};

static struct moved of_process(pid_t pid) {
    char path[64];
    snprintf(path, sizeof path, "/proc/%d/io", (int)pid);
    const char *t = text_of(path);
    return (struct moved){field(t, "\nread_bytes: ") + (t && !strncmp(t, "read_bytes: ", 12) ? strtoull(t + 12, NULL, 10) : 0), field(t, "\nwrite_bytes: ")};
}

static struct moved of_disks(void) {
    struct moved m = {0};
    for (const char *t = text_of("/proc/diskstats"); t && *t; t = strchr(t, '\n') ? strchr(t, '\n') + 1 : "") {
        u64 r = 0, w = 0, f = 0;
        if (sscanf(t, "%*d %*d %*s %*u %*u %llu %*u %*u %*u %llu %*u %*u %*u %*u %*u %*u %*u %*u %llu", &r, &w, &f) >= 2)
            m.read += r * 512, m.written += w * 512, m.flushes += f;
    }
    return m;
}

/* the group's own count; `there` 0: this system has none for it */
static struct moved of_group(int *there) {
    char path[400];
    const char *own = text_of("/proc/self/cgroup"), *at = own ? strstr(own, "0::") : NULL;
    snprintf(path, sizeof path, "/sys/fs/cgroup%.*s/io.stat", at ? (int)strcspn(at + 3, "\n") : 0, at ? at + 3 : "");
    const char *t = text_of(path);
    struct moved m = {0};
    *there = t != NULL;
    for (; t && *t; t = strchr(t, '\n') ? strchr(t, '\n') + 1 : "") {
        const char *r = strstr(t, "rbytes="), *w = strstr(t, "wbytes=");
        m.read += r ? strtoull(r + 7, NULL, 10) : 0, m.written += w ? strtoull(w + 7, NULL, 10) : 0;
    }
    return m;
}

static int written(const char *name, long mib) {
    static char block[MIB];
    memset(block, 'u', sizeof block);
    int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0644), ok = fd >= 0;
    for (long i = 0; ok && i < mib; i++)
        ok = write(fd, block, sizeof block) == sizeof block;
    ok = ok && fsync(fd) == 0;
    // (Linux keeps the pages: the next reader takes them from the disk again)
    posix_fadvise(fd, 0, 0, POSIX_FADV_DONTNEED);
    close(fd);
    return ok;
}

static int read_back(const char *name, long mib) {
    static char block[MIB];
    long n = 0;
    int fd = open(name, O_RDONLY);
    for (ssize_t k; fd >= 0 && (k = read(fd, block, sizeof block)) > 0;)
        n += k;
    if (fd >= 0)
        close(fd);
    return n == mib * MIB;
}

static u64 since(u64 now, u64 then) {
    return now > then ? now - then : 0;
}

static void disks(void) {
    int group = 0;
    struct rusage u;
    pid_t sleeper = fork();
    if (!sleeper)
        for (;;)
            pause();
    struct moved me = of_process(getpid()), all = of_disks(), g = of_group(&group);
    check(written("messtest-datei", 8), "8 MiB are written and stored");
    usleep(50000); // (booked with the processor time, at the latest at the next tick)
    struct moved me2 = of_process(getpid()), all2 = of_disks(), g2 = of_group(&group);
    u64 mine = since(me2.written, me.written);
    printf("       written: this process %llu, its group %llu, the disks %llu bytes\n", mine, since(g2.written, g.written), since(all2.written, all.written));
    check(mine >= 8 * MIB && mine < 80 * MIB, "/proc/<pid>/io: written by the one that did");
    check(since(all2.written, all.written) >= 8 * MIB, "/proc/diskstats: the disk wrote it");
    // (Linux sends none to a disk that says it has no write cache)
    printf("       flushes of the disks for one stored file: %llu\n", since(all2.flushes, all.flushes));
    check(all2.flushes > all.flushes || access("/proc/ultar", F_OK) != 0, "/proc/diskstats: its flushes");
    check(!group || since(g2.written, g.written) >= 8 * MIB, "io.stat: the group wrote it");
    check(getrusage(RUSAGE_SELF, &u) == 0 && u.ru_oublock >= 8 * MIB / 512, "getrusage: blocks out");
    struct moved its = of_process(sleeper);
    check(its.written < MIB && its.read < MIB, "/proc/<pid>/io: a process that sleeps moved nothing");
    kill(sleeper, SIGKILL), waitpid(sleeper, NULL, 0);

    check(read_back("messtest-datei", 8), "8 MiB are read back");
    usleep(50000);
    struct moved me3 = of_process(getpid()), all3 = of_disks();
    printf("       read: this process %llu, the disks %llu bytes\n", since(me3.read, me2.read), since(all3.read, all2.read));
    check(since(me3.read, me2.read) >= 8 * MIB, "/proc/<pid>/io: read by the one that did");
    check(since(all3.read, all2.read) >= 8 * MIB, "/proc/diskstats: the disk read it");

    pid_t kid = fork();
    if (!kid)
        _exit(written("messtest-kind", 4) ? 0 : 1);
    int state = 1;
    siginfo_t end;
    // (it has ended and is not taken yet; Linux adds its bytes to the parent's when it is)
    waitid(P_PID, kid, &end, WEXITED | WNOWAIT);
    struct moved me4 = of_process(getpid());
    waitpid(kid, &state, 0);
    check(state == 0 && since(me4.written, me3.written) < MIB, "/proc/<pid>/io: a child's bytes are not the parent's");
    check(getrusage(RUSAGE_CHILDREN, &u) == 0 && u.ru_oublock >= 4 * MIB / 512, "getrusage: the children's after wait");
    unlink("messtest-datei"), unlink("messtest-kind");
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc < 2 || chdir(argv[1]) != 0) {
        printf("MESSTEST: FEHLER usage: messtest <directory on a disk>\n");
        return 2;
    }
    processors_and_load(argc > 2 && !strcmp(argv[2], "busy"));
    disks();
    if (bad)
        printf("MESSTEST: %d FEHLER\n", bad);
    else
        printf("MESSTEST: ALLES OK\n");
    return bad != 0;
}
