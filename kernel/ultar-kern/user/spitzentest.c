/* How much memory a program uses and used at most, and how busy the machine is, as Linux tells it; every line holds there:
 *  1. /proc/self/status: VmPeak >= VmSize, VmHWM >= VmRSS, VmSize >= VmRSS.
 *  2. a mapping: reserving it makes VmSize larger, touching it VmRSS; when it is gone both are back, VmPeak and VmHWM stay.
 *     The same for the heap, for a file a program may write privately, for several of them that go in one call, and for a
 *     mapping that moves (mremap).
 *  3. getrusage names the most; a child begins with what it has, not with its parent's most; what an ended child had at
 *     most its parent hears from wait4 and RUSAGE_CHILDREN.
 *  4. execve: VmHWM begins anew with the program, ru_maxrss belongs to the process.
 *  5. /proc/loadavg: programs that compute raise all three averages, by the steps Linux takes, and are counted; sysinfo
 *     says the same.
 * Prints "SPITZENTEST: ALLES OK" when everything holds. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/sysinfo.h>
#include <sys/wait.h>
#include <unistd.h>

#define MIB (1024L * 1024)
/* what the program itself, its C library and the counters' own coarseness may add (KiB) */
#define SLACK 3072

static int failures;
static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    fflush(stdout);
    if (!ok) failures++;
}

struct mem { long peak, size, hwm, rss; };

/* -1: the line is missing */
static long field(const char *status, const char *name) {
    const char *at = strstr(status, name);
    return at ? strtol(at + strlen(name), NULL, 10) : -1;
}

static struct mem now(void) {
    static char buf[8192];
    int fd = open("/proc/self/status", O_RDONLY);
    ssize_t n = fd < 0 ? 0 : read(fd, buf, sizeof buf - 1);
    if (fd >= 0) close(fd);
    buf[n > 0 ? n : 0] = 0;
    struct mem m = {field(buf, "VmPeak:"), field(buf, "VmSize:"), field(buf, "VmHWM:"), field(buf, "VmRSS:")};
    return m;
}

static long most(int who) {
    struct rusage u;
    return getrusage(who, &u) == 0 ? u.ru_maxrss : -1;
}

static int about(long is, long want) { return is >= want - SLACK && is <= want + SLACK; }

static void say(const char *what, struct mem m) {
    printf("       %s: VmPeak %ld VmSize %ld VmHWM %ld VmRSS %ld\n", what, m.peak, m.size, m.hwm, m.rss);
}

/* Something of `mib` that was there, `used` of it touched, came (`with`) and went again (`after`). */
static void came_and_went(const char *what, struct mem before, struct mem with, struct mem after, long mib, long used) {
    char line[160];
    snprintf(line, sizeof line, "%s: VmSize and VmRSS grow with it", what);
    check(about(with.size, before.size + mib * 1024) && about(with.rss, before.rss + used * 1024), line);
    snprintf(line, sizeof line, "%s: both are back when it is gone", what);
    check(about(after.size, before.size) && about(after.rss, before.rss), line);
    snprintf(line, sizeof line, "%s: VmPeak and VmHWM remember it", what);
    int ok = after.peak >= before.size + mib * 1024 - SLACK && after.hwm >= before.rss + used * 1024 - SLACK;
    check(ok && after.peak >= after.size && after.hwm >= after.rss, line);
    say("before", before);
    say("with it", with);
    say("after", after);
}

static void mapping(void) {
    struct mem before = now();
    char *p = mmap(NULL, 48 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) { check(0, "mmap of 48 MiB"); return; }
    struct mem reserved = now();
    check(about(reserved.size, before.size + 48 * 1024) && about(reserved.rss, before.rss), "a mapping nobody touched: only VmSize grows");
    memset(p, 1, 24 * MIB);
    struct mem with = now();
    munmap(p, 48 * MIB);
    came_and_went("a mapping", before, with, now(), 48, 24);
    check(most(RUSAGE_SELF) >= with.rss - SLACK, "getrusage names the most, not what is there now");
}

static void heap(void) {
    struct mem before = now();
    char *p = sbrk(32 * MIB);
    if (p == (void *)-1) { check(0, "a heap of 32 MiB more"); return; }
    memset(p, 1, 32 * MIB);
    struct mem with = now();
    sbrk(-32 * MIB);
    came_and_went("the heap", before, with, now(), 32, 32);
}

/* 16 MiB; -1: there is none. */
static int data_file(void) {
    int fd = open("/tmp/spitzentest.dat", O_RDWR | O_CREAT | O_TRUNC, 0600);
    static char block[64 * 1024];
    memset(block, 7, sizeof block);
    for (int i = 0; fd >= 0 && i < 256; i++)
        if (write(fd, block, sizeof block) != sizeof block) { check(0, "a file of 16 MiB"); return -1; }
    return fd;
}

static void file(int fd) {
    struct mem before = now();
    char *p = mmap(NULL, 16 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0);
    if (p == MAP_FAILED) { check(0, "a private mapping of a file"); return; }
    for (long at = 0; at < 16 * MIB; at += 4096) p[at]++;
    struct mem with = now();
    munmap(p, 16 * MIB);
    came_and_went("a file written privately", before, with, now(), 16, 16);
}

/* Side by side: 8 MiB touched, 8 MiB of the file written, 8 MiB nobody touched, 8 MiB of nothing. */
static void several(int fd) {
    struct mem before = now();
    char *p = mmap(NULL, 32 * MIB, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED || munmap(p + 24 * MIB, 8 * MIB) != 0) { check(0, "room for several mappings"); return; }
    char *a = mmap(p, 8 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
    char *b = mmap(p + 8 * MIB, 8 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_FIXED, fd, 0);
    if (a == MAP_FAILED || b == MAP_FAILED) { check(0, "several mappings side by side"); return; }
    memset(a, 1, 8 * MIB);
    for (long at = 0; at < 8 * MIB; at += 4096) b[at]++;
    struct mem with = now();
    munmap(p, 32 * MIB);
    came_and_went("several mappings, gone in one call", before, with, now(), 24, 16);
}

static void moving(void) {
    struct mem before = now();
    char *p = mmap(NULL, 8 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    char *wall = mmap(p == MAP_FAILED ? NULL : p + 8 * MIB, 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED || wall == MAP_FAILED) { check(0, "a mapping that moves"); return; }
    memset(p, 1, 8 * MIB);
    p = mremap(p, 8 * MIB, 40 * MIB, MREMAP_MAYMOVE);
    if (p == MAP_FAILED) { check(0, "mremap to 40 MiB"); return; }
    struct mem with = now();
    munmap(p, 40 * MIB);
    munmap(wall, 4096);
    came_and_went("a mapping that moved", before, with, now(), 40, 8);
}

static void children(const char *self) {
    struct mem here = now();
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        struct mem m = now();
        int ok = m.hwm < here.hwm - 8 * 1024 && m.peak < here.peak - 8 * 1024 && m.hwm >= m.rss;
        char *p = mmap(NULL, 20 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p != MAP_FAILED) memset(p, 1, 20 * MIB);
        _exit(ok ? 0 : 1);
    }
    int st = -1;
    struct rusage u = {0};
    check(pid > 0 && wait4(pid, &st, 0, &u) == pid && st == 0, "a child begins with what it has, not with its parent's most");
    check(u.ru_maxrss >= 20 * 1024 && most(RUSAGE_CHILDREN) >= u.ru_maxrss, "wait4 and RUSAGE_CHILDREN name the most an ended child had");
    pid = fork();
    if (pid == 0) {
        char *p = mmap(NULL, 80 * MIB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) _exit(3);
        memset(p, 1, 80 * MIB);
        execl(self, self, "danach", (char *)NULL);
        _exit(4);
    }
    st = -1;
    check(pid > 0 && waitpid(pid, &st, 0) == pid && st == 0, "execve: VmHWM begins anew, ru_maxrss belongs to the process");
}

struct load { double one, five, fifteen; long run, all, last; };

static int load_now(struct load *l) {
    char b[128];
    int fd = open("/proc/loadavg", O_RDONLY);
    ssize_t n = fd < 0 ? 0 : read(fd, b, sizeof b - 1);
    if (fd >= 0) close(fd);
    b[n > 0 ? n : 0] = 0;
    return sscanf(b, "%lf %lf %lf %ld/%ld %ld", &l->one, &l->five, &l->fifteen, &l->run, &l->all, &l->last) == 6;
}

/* What an average is at least after 5.2 s – one look or two, every five seconds – with `busy` programs computing, had nobody
 * else done anything meanwhile. */
static int rose(double before, double after, double stays, int busy) {
    return after >= before * stays * stays + busy * (1 - stays) - 0.02;
}

static void load(void) {
    enum { BUSY = 4 };
    struct load before = {0}, with = {0}, after = {0};
    struct sysinfo si = {0};
    pid_t pid[BUSY];
    int ok = load_now(&before), same = 0, up = 0;
    for (int i = 0; i < BUSY; i++)
        if ((pid[i] = fork()) == 0)
            for (;;) {}
    for (int i = 1; ok && !up && i <= 120; i++) {
        usleep(100 * 1000);
        ok = sysinfo(&si) == 0 && load_now(&with);
        double said = si.loads[0] / 65536.0;
        same |= said > with.one - 0.02 && said < with.one + 0.02;
        up = i >= 52 && rose(before.one, with.one, 0.92, BUSY) && with.one > 0.2;
    }
    check(ok && up, "/proc/loadavg: four programs that compute raise the load of the last minute");
    check(rose(before.five, with.five, 0.9834, BUSY) && rose(before.fifteen, with.fifteen, 0.9946, BUSY), "and those of five and fifteen minutes, slower");
    check(with.run >= BUSY && with.all > BUSY && with.last >= pid[BUSY - 1], "they are counted, and the number given last is there");
    check(same, "sysinfo says the same");
    for (int i = 0; i < BUSY; i++) kill(pid[i], SIGKILL), waitpid(pid[i], NULL, 0);
    check(load_now(&after) && after.run >= 1 && after.all < with.all, "once they ended they are counted no more");
    printf("       before %.2f %.2f %.2f, with them %.2f %.2f %.2f, %ld/%ld %ld\n", before.one, before.five, before.fifteen, with.one, with.five, with.fifteen, with.run, with.all, with.last);
}

int main(int argc, char **argv) {
    if (argc > 1) {
        struct mem m = now();
        say("after execve", m);
        printf("       ru_maxrss %ld\n", most(RUSAGE_SELF));
        fflush(stdout);
        return m.hwm > 0 && m.hwm < 40 * 1024 && most(RUSAGE_SELF) >= 80 * 1024 ? 0 : 1;
    }
    struct mem m = now();
    check(m.peak >= m.size && m.hwm >= m.rss && m.size >= m.rss && m.rss > 0, "/proc/self/status names VmPeak, VmSize, VmHWM and VmRSS");
    mapping();
    heap();
    int fd = data_file();
    if (fd >= 0) file(fd), several(fd), close(fd);
    unlink("/tmp/spitzentest.dat");
    moving();
    children(argv[0]);
    load();
    printf("SPITZENTEST: %s\n", failures ? "FEHLER" : "ALLES OK");
    return failures != 0;
}
