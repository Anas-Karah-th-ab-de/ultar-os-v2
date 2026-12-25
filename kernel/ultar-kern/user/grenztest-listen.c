/* grenztest, section "listen" (OFFEN-PLAN 7.7): what the kernel gathers for one call – the entries of an epoll
 * object for a child, the files of a process, the processes for /proc – belongs to the caller's group and can be
 * refused. In a full group such a call answers ENOMEM (or gives what fits), the program goes on, and the group
 * does not grow past its limit. */
#include "grenztest.h"
#include <sys/epoll.h>
#include <sys/eventfd.h>

#define G CG "/apps/grenz-listen"
#define LIMIT (64 * MB)
#define ENTRIES 20000
/* processes with a long command line, outside the group: what /proc says of them is not copied to list them */
#define TALKERS 24
#define WORDS 100000
#define CALLS 12
/* bytes left in the full group */
#define SMALL (64 << 10)

struct outcome {
    char step[48];           /* the call it is at */
    int entries, full, done; /* epoll entries made; the group was filled; all calls came back */
    int refused, wrong;      /* calls answered with ENOMEM, and with something that is neither that nor right */
    char said[160];          /* the wrong ones */
    int room, after;         /* calls that worked while there was room, and once there was room again */
};
static struct outcome *out;
static struct epoll_event events[ENTRIES];
static struct pollfd polled[ENTRIES];
static int entry[ENTRIES], ep;
static pid_t talker[TALKERS];

/* reads all of `path`; 0, or the error */
static int read_all(const char *path) {
    int fd = open(path, O_RDONLY), e = 0;
    if (fd < 0) return errno;
    ssize_t r;
    while ((r = read(fd, back, 65536)) > 0);
    if (r < 0) e = errno;
    close(fd);
    return e;
}

static int list_dir(const char *path) {
    int fd = open(path, O_RDONLY | O_DIRECTORY), e = 0;
    if (fd < 0) return errno;
    long r;
    while ((r = syscall(SYS_getdents64, fd, back, 65536)) > 0);
    if (r < 0) e = errno;
    close(fd);
    return e;
}

static int child(void) {
    int st = -1;
    pid_t k = fork();
    if (k == 0) _exit(0);
    if (k < 0) return errno;
    return waitpid(k, &st, 0) == k && st == 0 ? 0 : EIO;
}

static int waits(void) {
    int n = epoll_wait(ep, events, ENTRIES, 0);
    return n < 0 ? errno : n > 0 ? 0 : EIO;
}

static int polls(void) {
    int n = poll(polled, ENTRIES, 0);
    return n < 0 ? errno : n == ENTRIES ? 0 : EIO;
}

/* a descriptor far up: the table of the process has to grow */
static int far_up(void) {
    int fd = fcntl(ep, F_DUPFD, 65000);
    if (fd < 0) return errno;
    close(fd);
    return 0;
}

/* every call that gathers something; returns how many worked */
static int calls(void) {
    char stat[64], words[64];
    snprintf(stat, sizeof stat, "/proc/%d/stat", talker[0]);
    snprintf(words, sizeof words, "/proc/%d/cmdline", talker[1]);
    const struct { const char *name; int (*fn)(const char *); const char *path; int (*own)(void); } all[CALLS] = {
        {"fork", NULL, NULL, child}, {"epoll_wait", NULL, NULL, waits}, {"poll", NULL, NULL, polls},
        {"F_DUPFD", NULL, NULL, far_up}, {"/proc", list_dir, "/proc", NULL}, {"/proc/self/fd", list_dir, "/proc/self/fd", NULL},
        {"stat", read_all, stat, NULL}, {"cmdline", read_all, words, NULL}, {"maps", read_all, "/proc/self/maps", NULL},
        {"tcp", read_all, "/proc/net/tcp", NULL}, {"gruppen", read_all, "/proc/ultar/gruppen", NULL},
        {"cgroup.procs", read_all, CG "/session/cgroup.procs", NULL},
    };
    int worked = 0;
    for (int i = 0; i < CALLS; i++) {
        snprintf(out->step, sizeof out->step, "%s", all[i].name);
        int e = all[i].own ? all[i].own() : all[i].fn(all[i].path);
        worked += e == 0;
        out->refused += e == ENOMEM;
        if (e != 0 && e != ENOMEM) {
            out->wrong++;
            size_t n = strlen(out->said);
            snprintf(out->said + n, sizeof out->said - n, " %s: %s;", all[i].name, strerror(e));
        }
    }
    return worked;
}

/* child in the group: many epoll entries, then (nearly) no page left, then every call that gathers something */
static int full_group(void) {
    static char *mine[512];
    static size_t len[512];
    struct rlimit r;
    /* (this program itself, wherever it lies: on the device /bin has none of the test programs) */
    int n = 0, fd = open("/proc/self/exe", O_RDONLY);
    if (put_text(G "/cgroup.procs", "0") != 0 || getrlimit(RLIMIT_NOFILE, &r)) return 40;
    r.rlim_cur = r.rlim_max;
    setrlimit(RLIMIT_NOFILE, &r);
    ep = epoll_create1(0);
    for (; n < ENTRIES; n++) {
        struct epoll_event ev = {.events = EPOLLIN, .data.u32 = (uint32_t)n};
        entry[n] = eventfd(1, 0);
        if (entry[n] < 0 || epoll_ctl(ep, EPOLL_CTL_ADD, entry[n], &ev)) break;
        polled[n] = (struct pollfd){entry[n], POLLIN, 0};
    }
    out->entries = n;
    memset(events, 1, sizeof events);
    memset(back, 1, sizeof back);
    /* the calls once with room: the pages of the program itself are in place afterwards */
    out->room = calls();
    out->refused = 0;
    int got = 0;
    /* room for the small objects a call leaves behind (an open file): those are never refused - a program whose
     * group they carry over its limit is ended, as ever. None of the lists fits in there. Set aside before the
     * group is filled: giving back the last pieces of the filling left up to 512 KiB, whatever the rest was made of
     * (2 of 12 calls refused, CI run 51762113224). */
    char *aside = mmap(NULL, SMALL, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (aside == MAP_FAILED) return 41;
    memset(aside, 1, SMALL); /* (a page counts from the first touch) */
    for (size_t size = MB; size >= 4096; size /= 2)
        while (got < 512 && (mine[got] = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_POPULATE, fd, 0)) != MAP_FAILED) len[got++] = size;
    out->full = got > 0 && got < 512 && errno == ENOMEM;
    munmap(aside, SMALL);
    calls();
    out->done = 1;
    for (int i = 0; i < got; i++) munmap(mine[i], len[i]);
    out->after = calls();
    /* every 64th call leaves a sample that /proc/ultar/gruppen shows: nothing of it may stay in this group */
    for (int i = 0; i < 64; i++) epoll_wait(ep, events, 1, 0);
    return 0;
}

void list_tests(void) {
    say("== Was der Kern für einen Aufruf sammelt, ist ablehnbar\n");
    out = mmap(NULL, sizeof *out, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    char *words = malloc(WORDS);
    if (out == MAP_FAILED || !words) return check("Listen: Vorbereitung", 0);
    memset(words, 'w', WORDS - 1);
    words[WORDS - 1] = 0;
    int up = mkdir(G, 0755) == 0 && put_text(G "/memory.max", "64M") == 0;
    for (int i = 0; i < TALKERS; i++) {
        talker[i] = fork();
        if (talker[i] == 0) {
            execl("/proc/self/exe", "grenztest", "warte", words, (char *)0);
            _exit(1);
        }
        up = up && talker[i] > 0;
    }
    /* each of them runs its new program: only that has the long command line */
    long end = now_ms() + 20000;
    for (int i = 0; i < TALKERS && up; i++) {
        long n = 0;
        while (n < WORDS && now_ms() < end) {
            int fd = open(pf("/proc/%d/cmdline", talker[i]), O_RDONLY);
            ssize_t r = 0;
            for (n = 0; fd >= 0 && (r = read(fd, back, sizeof back)) > 0;) n += r;
            if (fd >= 0) close(fd);
            if (n < WORDS) nap_ms(5);
        }
        up = n >= WORDS;
    }
    check("Listen: Gruppe mit 64 MiB, daneben 24 Programme mit 100 KB langer Befehlszeile", up);
    int st = -1;
    pid_t c = fork();
    if (c == 0) _exit(full_group());
    int back_in_time = c > 0 && wait_ms(c, &st, 60000);
    if (c > 0 && !back_in_time) kill(c, SIGKILL), waitpid(c, &st, 0);
    long over = num_at(G "/memory.peak") - LIMIT;
    say("       (epoll mit %d Einträgen; volle Gruppe: %d von %d Aufrufen mit ENOMEM abgelehnt; höchster Stand %+ld KiB zur Grenze)\n", out->entries, out->refused, CALLS, over / 1024);
    check("Listen: ein epoll-Objekt mit 20000 Einträgen, die Gruppe bis zur letzten Seite gefüllt", out->entries == ENTRIES && out->full);
    if (st != 0) say("       (Status %#x beim Aufruf %s)\n", st, out->step);
    check("Listen: kein Aufruf beendet das Programm", back_in_time && WIFEXITED(st) && WEXITSTATUS(st) == 0 && out->done);
    check(pf("Listen: jeder Aufruf geht oder antwortet ENOMEM%s", out->said), out->wrong == 0 && out->refused >= 4);
    check("Listen: die Gruppe wächst dabei nicht über ihre Grenze", over <= 64 * 1024 && keyed_num(G "/memory.events", "oom_kill") == 0);
    check(pf("Listen: mit Platz gehen alle, vorher (%d) und nachher (%d)", out->room, out->after), out->room == CALLS && out->after == CALLS);
    for (int i = 0; i < TALKERS; i++) if (talker[i] > 0) kill(talker[i], SIGKILL), waitpid(talker[i], NULL, 0);
    check("Listen: Gruppe leer und entfernt", num_at(G "/memory.current") == 0 && rmdir(G) == 0);
    munmap(out, sizeof *out);
    free(words);
}
