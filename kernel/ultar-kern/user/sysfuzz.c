// Fuzzing of the whole system call entry (OFFEN-PLAN P4.7): random numbers – assigned ones, unassigned ones up
// to 1023, and arbitrary 64-bit values – with random and edge-case arguments (0, -1, small numbers, a pointer
// into valid memory with random content, the same pointer unaligned or at its end, read-only and unmapped
// memory, the last page below the user half, kernel addresses of the identity map and of the upper half,
// huge lengths).
//   sysfuzz [saat] [durchgänge] [aufrufe] [frei|filter] [laut]
// The caller (root) makes a cell: pid 1 of its own pid namespace, still root, which runs the batches; each
// batch is a child of its own that becomes nobody without rights (so it can neither end the cell nor the
// machine) with stdin/stdout/stderr on /dev/null, optionally under the system call filter profile "app",
// and makes `aufrufe` random calls. A batch that blocks or spins is killed after its deadline; a batch that
// cannot be killed is a fault. clone, fork and vfork run through a trampoline whose child ends at once
// without touching the stack, so their random flags and pointers are fuzzed as well.
// Reproducible: the seed is printed; batch i uses seed*1000003+i; "laut" writes every call (number and
// arguments) to the console before it is made, so the call before a kernel stop is known.
// The kernel must never stop or hang; the parent checks that it answers afterwards.
// Verdict line: "SYSFUZZ: ALLES OK" (with filter: "SYSFUZZ-FILTER: ALLES OK").
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PR_ULTAR_RIGHTS_DROP 0x554c5201
#define PR_ULTAR_SYSCALLS_PROFILE 0x554c5206
#define PROFILE_APP 1
#define DEADLINE_MS 600
#define KILL_MS 3000

static uint64_t rng;
static uint64_t next(void) {
    rng ^= rng << 13;
    rng ^= rng >> 7;
    rng ^= rng << 17;
    return rng;
}

static char *buf;     // 64 KiB of read/write memory with random content (pointers into itself among it)
static char *rdonly;  // one read-only page
static char *hole;    // one page that is not mapped
static int loud = -1; // descriptor of the console for "laut" (a dup the batch keeps)
static volatile long *progress; // shared with the cell: [0] calls of the running batch, [1] calls of all batches

static const long edge[] = {
    0, 1, -1, 2, 3, 4, 7, 8, 16, 64, 255, 4095, 4096, 4097, 65535, 65536, 0x7fffffff, 0x80000000L,
    0xffffffffL, 0x100000000L, 1L << 40, 1L << 62, (long)(~0UL >> 1), (long)(1UL << 63), -4096, -100, -2,
};

static long pointer(void) {
    switch (next() % 12) {
    case 0: return 0;
    case 1: return (long)buf + (long)(next() % 65536);              // inside, maybe unaligned
    case 2: return (long)buf + 65536 - (long)(next() % 16);          // at the end: the call runs past it
    case 3: return (long)rdonly + (long)(next() % 4096);             // read-only (kernel must not write)
    case 4: return (long)hole + (long)(next() % 4096);               // not mapped
    case 5: return 0x7ffffffff000L + (long)(next() % 4096);          // last page of the user half
    case 6: return 0x800000000000L - (long)(next() % 8);             // across the end of the user half
    case 7: return (long)(0x1000 + (next() % 0x40000000UL));         // kernel identity map (low memory)
    case 8: return (long)(0xffff800000000000UL + (next() & 0xffffffffffUL)); // upper half
    case 9: return (long)(0xffffffff80000000UL + (next() % 0x1000000));
    case 10: return (long)buf;
    default: return (long)next();
    }
}

static long arg(void) {
    switch (next() % 8) {
    case 0: case 1: return pointer();
    case 2: case 3: return edge[next() % (sizeof edge / sizeof edge[0])];
    case 4: return (long)(next() % 64);
    case 5: return (long)(next() & 0xffffffff);
    case 6: return (long)next();
    default: return -(long)(next() % 4096);
    }
}

// clone/fork/vfork: the child ends at once, with no stack (it may share the memory or have none usable)
static long trampoline(long nr, long a, long b, long c, long d, long e) {
    long ret;
    register long r10 __asm__("r10") = d;
    register long r8 __asm__("r8") = e;
    __asm__ volatile("syscall\n\t"
                     "test %%rax, %%rax\n\t"
                     "jnz 1f\n\t"
                     "mov $60, %%eax\n\t"
                     "xor %%edi, %%edi\n\t"
                     "syscall\n\t"
                     "1:\n\t"
                     : "=a"(ret)
                     : "a"(nr), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8)
                     : "rcx", "r11", "memory");
    return ret;
}

static void say(const char *s) {
    if (loud >= 0) syscall(SYS_write, loud, s, strlen(s));
}

static void on_signal(int sig) { (void)sig; }

static void batch(uint64_t seed, int calls, int filtered) {
    rng = seed * 0x9e3779b97f4a7c15ULL + 1;
    if (!rng) rng = 1;
    setsid();
    // no rights: the batch can neither end the cell (root) nor reach the machine
    if (setgid(65534) != 0 || setuid(65534) != 0) _exit(90);
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    if (filtered && syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_APP, 0, 0, 0) != 0) _exit(91);
    // a call that blocks is interrupted by the cell with SIGUSR1 (EINTR), so a batch gets through its calls
    // instead of waiting for its deadline (until a random call changes that signal's disposition or mask)
    struct sigaction sa = {0};
    sa.sa_handler = on_signal;
    sigaction(SIGUSR1, &sa, 0);
    for (int i = 0; i < 65536 / 8; i++) {
        uint64_t w = next();
        ((uint64_t *)buf)[i] = w % 4 == 0 ? (uint64_t)buf + (w >> 8) % 65536 : w % 4 == 1 ? (w >> 32) % 128 : w;
    }
    for (int i = 0; i < calls; i++) {
        long nr;
        switch (next() % 16) {
        case 0: nr = (long)next(); break;                 // anything
        case 1: nr = (long)(next() % 1024); break;        // unassigned ones among them
        case 2: nr = -(long)(next() % 4) - 1; break;      // negative
        default: nr = (long)(next() % 460); break;         // the assigned range
        }
        long a[6];
        for (int k = 0; k < 6; k++) a[k] = arg();
        progress[0] = i + 1;
        __atomic_add_fetch(&progress[1], 1, __ATOMIC_RELAXED);
        // calls that would end this batch: rare, so a batch makes its calls
        if ((nr == SYS_exit || nr == SYS_exit_group || nr == SYS_rt_sigreturn) && next() % 8) continue;
        // pause-like waits only end by the deadline: rare as well
        if ((nr == SYS_pause || nr == SYS_rt_sigsuspend) && next() % 8) continue;
        if (loud >= 0) {
            char line[200];
            snprintf(line, sizeof line, "[sysfuzz %llu/%d] %ld(%#lx, %#lx, %#lx, %#lx, %#lx, %#lx)\n", (unsigned long long)seed, i, nr,
                     a[0], a[1], a[2], a[3], a[4], a[5]);
            say(line);
        }
        if (nr == SYS_clone || nr == SYS_fork || nr == SYS_vfork || nr == SYS_clone3) {
            trampoline(nr, a[0], a[1], a[2], a[3], a[4]);
            // reap what was made (a child that ended at once)
            while (waitpid(-1, 0, WNOHANG | __WALL) > 0) {}
        } else {
            syscall(nr, a[0], a[1], a[2], a[3], a[4], a[5]);
        }
    }
    _exit(0);
}

// under allocation failure injection (zuteilfehler.sh runs this program too) the fuzzer's own memory and
// processes may be refused: it asks again
static void *map_again(size_t len) {
    for (int i = 0; i < 1000; i++) {
        void *m = mmap(0, len, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
        if (m != MAP_FAILED || errno != ENOMEM) return m;
    }
    return MAP_FAILED;
}

static pid_t fork_again(void) {
    for (int i = 0; i < 1000; i++) {
        pid_t c = fork();
        if (c >= 0 || (errno != ENOMEM && errno != EAGAIN)) return c;
    }
    return -1;
}

static long ms_since(struct timespec *t) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (now.tv_sec - t->tv_sec) * 1000 + (now.tv_nsec - t->tv_nsec) / 1000000;
}

// pid 1 of the cell, root: runs the batches one after the other; exit code = batches that could not be ended
static int cell(uint64_t seed, int batches, int calls, int filtered) {
    int done = 0, signalled = 0, deadline = 0, stuck = 0, unborn = 0;
    for (int b = 0; b < batches; b++) {
        uint64_t s = seed * 1000003ULL + (uint64_t)b;
        progress[0] = 0;
        pid_t c = fork_again();
        if (c == 0) {
            int nul = open("/dev/null", O_RDWR);
            if (loud >= 0) loud = fcntl(1, F_DUPFD, 200);
            if (nul >= 0) { dup2(nul, 0); dup2(nul, 1); dup2(nul, 2); }
            batch(s, calls, filtered);
        }
        if (c < 0 && (errno == ENOMEM || errno == EAGAIN)) { unborn++; continue; } // refused memory (zuteilfehler)
        if (c < 0) { printf("FEHLER  fork des Durchgangs %d: errno %d\n", b, errno); stuck++; continue; }
        struct timespec t0;
        clock_gettime(CLOCK_MONOTONIC, &t0);
        int st = 0, killed = 0;
        long seen = -1;
        for (;;) {
            pid_t w = waitpid(c, &st, WNOHANG);
            if (w == c) break;
            // no progress since the last look: the batch waits in a call – interrupt it
            if (!killed && progress[0] == seen) kill(c, SIGUSR1);
            seen = progress[0];
            if (!killed && ms_since(&t0) >= DEADLINE_MS) { kill(c, SIGKILL); killed = 1; clock_gettime(CLOCK_MONOTONIC, &t0); }
            else if (killed && ms_since(&t0) >= KILL_MS) {
                printf("FEHLER  Durchgang %d (Saat %llu) lässt sich nicht beenden\n", b, (unsigned long long)s);
                stuck++;
                break;
            }
            usleep(killed ? 5000 : 10000);
        }
        if (killed) deadline++;
        else if (WIFEXITED(st) && progress[0] == 0 && (WEXITSTATUS(st) == 90 || WEXITSTATUS(st) == 91)) {
            printf("FEHLER  Durchgang %d (Saat %llu) kam nicht zum Fuzz (Code %d)\n", b, (unsigned long long)s, WEXITSTATUS(st));
            stuck++;
        } else if (WIFEXITED(st)) done++;
        else signalled++;
        // children of the batch that outlived it (pid 1 takes them)
        while (waitpid(-1, 0, WNOHANG | __WALL) > 0) {}
    }
    printf("ok     %d Durchgänge à %d Aufrufe%s: %ld Aufrufe gemacht; %d zu Ende, %d durch Signal, %d nach der Frist beendet, %d nicht beendbar%s\n",
           batches, calls, filtered ? " (Profil app)" : "", progress[1], done, signalled, deadline, stuck, unborn ? " (einige ohne Speicher nicht gestartet)" : "");
    fflush(stdout);
    return stuck ? 1 : 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, 0, _IOLBF, 0);
    uint64_t seed = argc > 1 ? strtoull(argv[1], 0, 0) : 0;
    if (!seed) {
        struct timespec t;
        clock_gettime(CLOCK_REALTIME, &t);
        seed = (uint64_t)t.tv_nsec ^ (uint64_t)t.tv_sec << 20;
    }
    int batches = argc > 2 ? atoi(argv[2]) : 100;
    int calls = argc > 3 ? atoi(argv[3]) : 500;
    int filtered = argc > 4 && strcmp(argv[4], "filter") == 0;
    if (argc > 5 && strcmp(argv[5], "laut") == 0) loud = 1;
    const char *mark = filtered ? "SYSFUZZ-FILTER" : "SYSFUZZ";
    printf("info   Saat %llu (wiederholen: sysfuzz %llu %d %d %s laut)\n", (unsigned long long)seed, (unsigned long long)seed, batches, calls,
           filtered ? "filter" : "frei");
    buf = map_again(65536 + 8192);
    if (buf == MAP_FAILED) { printf("%s: FEHLER (mmap)\n", mark); return 1; }
    progress = map_again(4096);
    if (progress == MAP_FAILED) { printf("%s: FEHLER (mmap)\n", mark); return 1; }
    rdonly = buf + 65536;
    hole = rdonly + 4096;
    mprotect(rdonly, 4096, PROT_READ);
    munmap(hole, 4096);
    // a runner makes the pid namespace (after unshare a process can make only the one child that becomes its
    // pid 1), so this process stays where it was and can check the kernel afterwards
    pid_t c = fork_again();
    if (c == 0) {
        if (unshare(CLONE_NEWPID) != 0) { printf("FEHLER unshare(CLONE_NEWPID): errno %d\n", errno); _exit(2); }
        pid_t z = fork_again();
        if (z < 0) _exit(3);
        if (z == 0) _exit(cell(seed, batches, calls, filtered));
        int zs = 0;
        _exit(waitpid(z, &zs, 0) == z && WIFEXITED(zs) ? WEXITSTATUS(zs) : 4);
    }
    int st = 0, fail = 0;
    if (c < 0 || waitpid(c, &st, 0) != c) { printf("FEHLER Zelle nicht gestartet/abgewartet\n"); fail = 1; }
    else if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) { printf("FEHLER Zelle endete mit Status %#x\n", st); fail = 1; }
    // the kernel still answers: a file, memory, a child
    int fd = open("/proc/self/status", O_RDONLY);
    char b[256];
    int alive = fd >= 0 && read(fd, b, sizeof b) > 0;
    if (fd >= 0) close(fd);
    void *m = map_again(1 << 20);
    alive = alive && m != MAP_FAILED && munmap(m, 1 << 20) == 0;
    pid_t k = fork_again();
    if (k == 0) _exit(7);
    alive = alive && k > 0 && waitpid(k, &st, 0) == k && WIFEXITED(st) && WEXITSTATUS(st) == 7;
    printf("%s Kern antwortet nach dem Fuzz (Datei, mmap, fork)\n", alive ? "ok    " : "FEHLER");
    printf("%s: %s\n", mark, fail || !alive ? "FEHLER" : "ALLES OK");
    return fail || !alive ? 1 : 0;
}
