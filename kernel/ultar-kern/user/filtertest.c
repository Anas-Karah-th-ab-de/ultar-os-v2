// System call filter per process (security roadmap S4, kernel/ultar-kern/src/isolation/sysfilter.rs,
// logic in system/core/ultar-sysfilter):
//  1. a process without a filter reads 0 from PR_ULTAR_SYSCALLS_GET,
//  2. the profile "app": mount, umount2, pivot_root, chroot, unshare, setns, ptrace, reboot, the module
//     and kexec calls, bpf, io_uring and numbers nobody assigned (400, 600, 1<<30) are EPERM; what apps
//     need (open/read/write, mmap, clone, getpid, prctl, socket, clock_gettime) still works,
//  3. children inherit it: a forked child, a thread, and the program after execve,
//  4. only narrower: a wider bitmap is EPERM and changes nothing; a narrower one holds (getppid EPERM),
//     taking the bit back is EPERM, applying the profile again keeps the narrower set,
//  5. the parent without a filter is not touched by any of it,
//  6. fuzzing: random numbers (0..1023 and beyond) with random arguments under the filter, as a user
//     without rights in its own pid namespace, in batches killed after a deadline; every number the
//     filter forbids must come back EPERM, and the kernel must stay up,
//  7. the service profiles (plan 5.6): "time" is app and clock_settime, "mount" app and mount/umount2 –
//     nothing else of what app forbids; one over the other only narrows (clock_settime goes, mount stays out).
//  9. prctl: options the kernel does not have are EINVAL (not a silent 0), those it knows keep what was set:
//     name, no_new_privs, dumpable, keepcaps, each as Linux over fork and execve.
// Verdict line: "FILTERTEST: ALLES OK".
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PR_ULTAR_RIGHTS_DROP 0x554c5201
#define PR_ULTAR_SYSCALLS_LIMIT 0x554c5205
#define PR_ULTAR_SYSCALLS_PROFILE 0x554c5206
#define PR_ULTAR_SYSCALLS_GET 0x554c5207
#define PROFILE_APP 1
#define PROFILE_TIME 2
#define PROFILE_MOUNT 3
#define PROFILE_CELL 4
#define PR_ULTAR_SYSCALLS_ARGS 0x554c520f
#define BYTES 64
// batches of the fuzz, each ended after 1 s at the latest (the whole program stays well below the 40 s qtest.py waits)
#define BATCHES 16

static int failures;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    fflush(stdout);
    if (!ok) failures++;
}

static long get_filter(unsigned char *bits) {
    return syscall(SYS_prctl, PR_ULTAR_SYSCALLS_GET, bits, 0, 0, 0);
}

static int bit(const unsigned char *bits, long nr) {
    return nr >= 0 && nr < BYTES * 8 && (bits[nr / 8] >> (nr % 8)) & 1;
}

// the raw call `nr` with zero arguments is refused with EPERM
static int refused(long nr) {
    errno = 0;
    long r = syscall(nr, 0, 0, 0, 0, 0, 0);
    return r == -1 && errno == EPERM;
}

static int refused_args(long nr, long a, long b, long c) {
    errno = 0;
    long r = syscall(nr, a, b, c, 0, 0, 0);
    return r == -1 && errno == EPERM;
}

// the line "Seccomp:" of /proc/self/status (0 without, 2 with a filter); -1 if missing
static int seccomp_line(void) {
    char buf[4096];
    int fd = open("/proc/self/status", O_RDONLY);
    if (fd < 0) return -1;
    ssize_t n = read(fd, buf, sizeof buf - 1);
    close(fd);
    if (n <= 0) return -1;
    buf[n] = 0;
    char *at = strstr(buf, "Seccomp:\t");
    return at ? atoi(at + 9) : -1;
}

// what an app does: a file, memory, a socket, the clock, a thread id, prctl
static int app_calls_work(void) {
    char name[] = "/tmp/filtertest-XXXXXX";
    int fd = mkstemp(name);
    if (fd < 0) return 0;
    int ok = write(fd, "abc", 3) == 3 && lseek(fd, 0, SEEK_SET) == 0;
    char b[4] = {0};
    ok = ok && read(fd, b, 3) == 3 && memcmp(b, "abc", 3) == 0;
    close(fd);
    ok = ok && unlink(name) == 0;
    void *m = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    ok = ok && m != MAP_FAILED && munmap(m, 8192) == 0;
    int sv[2];
    ok = ok && socketpair(AF_UNIX, SOCK_STREAM, 0, sv) == 0;
    if (ok) { close(sv[0]); close(sv[1]); }
    struct timespec ts;
    ok = ok && clock_gettime(CLOCK_MONOTONIC, &ts) == 0;
    ok = ok && syscall(SYS_getpid) > 0 && syscall(SYS_gettid) > 0;
    ok = ok && prctl(PR_SET_NAME, "filtertest", 0, 0, 0) == 0;
    return ok;
}

// the calls the profile "app" forbids, with numbers nobody assigned
static int forbidden_refused(void) {
    long nrs[] = {SYS_mount, SYS_umount2, SYS_pivot_root, SYS_chroot, SYS_unshare, SYS_setns, SYS_ptrace,
                  SYS_init_module, SYS_finit_module, SYS_delete_module, SYS_kexec_load, SYS_bpf,
                  SYS_process_vm_readv, SYS_io_uring_setup, SYS_open_by_handle_at, SYS_settimeofday,
                  SYS_swapon, SYS_iopl, SYS_keyctl, 400, 600};
    int ok = 1;
    for (unsigned i = 0; i < sizeof nrs / sizeof nrs[0]; i++) {
        if (!refused(nrs[i])) {
            printf("FEHLER   Aufruf %ld nicht verweigert (errno %d)\n", nrs[i], errno);
            ok = 0;
        }
    }
    // reboot with the magic numbers: refused before the kernel looks at them
    ok = ok && refused_args(SYS_reboot, 0xfee1dead, 672274793, 0x4321fedc);
    ok = ok && refused(1L << 30) && refused(-1);
    return ok;
}

static void *thread_main(void *arg) {
    (void)arg;
    unsigned char b[BYTES];
    long g = get_filter(b);
    return (void *)(long)(g == 1 && !bit(b, SYS_mount) && refused(SYS_mount) && syscall(SYS_gettid) > 0);
}

// in a child: wait for it and give its exit code (-1 for a signal)
static int child_code(pid_t pid) {
    int st;
    if (waitpid(pid, &st, 0) != pid) return -1;
    return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

// part 2-4 in a child of its own; exit code = failures
static int filtered_child(const char *self) {
    unsigned char b[BYTES], b2[BYTES];
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, 99, 0, 0, 0) == -1 && errno == EINVAL,
          "unbekanntes Profil 99: EINVAL");
    check(get_filter(0) == 0, "vor dem Profil noch ungefiltert");
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_APP, 0, 0, 0) == 0, "Profil app gesetzt");
    check(get_filter(b) == 1 && !bit(b, SYS_mount) && bit(b, SYS_read) && !bit(b, 400), "GET: gefiltert, mount verboten, read erlaubt");
    check(seccomp_line() == 2, "/proc/self/status: Seccomp 2");
    check(forbidden_refused(), "verbotene Aufrufe (mount, ptrace, reboot, Module, unshare, 400, 600, 1<<30): EPERM");
    check(app_calls_work(), "was Apps brauchen geht (Datei, mmap, socketpair, Uhr, getpid, prctl)");
    // 3. inheritance: forked child, thread, execve
    pid_t c = fork();
    if (c == 0) {
        unsigned char k[BYTES];
        _exit(get_filter(k) == 1 && memcmp(k, b, BYTES) == 0 && refused(SYS_mount) && refused(SYS_ptrace) && app_calls_work() ? 0 : 1);
    }
    check(c > 0 && child_code(c) == 0, "Kind (fork) erbt den Filter");
    pthread_t t;
    void *tr = 0;
    check(pthread_create(&t, 0, thread_main, 0) == 0 && pthread_join(t, &tr) == 0 && tr == (void *)1, "Faden erbt den Filter");
    c = fork();
    if (c == 0) {
        execl(self, self, "--nach-exec", (char *)0);
        _exit(3);
    }
    check(c > 0 && child_code(c) == 0, "execve behält den Filter");
    // 4. only narrower
    unsigned char all[BYTES];
    memset(all, 0xff, sizeof all);
    errno = 0;
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_LIMIT, all, 0, 0, 0) == -1 && errno == EPERM, "Erweitern auf alle Nummern: EPERM");
    check(get_filter(b2) == 1 && memcmp(b, b2, BYTES) == 0 && refused(SYS_mount), "nach dem Versuch unverändert");
    unsigned char one_more[BYTES];
    memcpy(one_more, b, BYTES);
    one_more[SYS_mount / 8] |= 1 << (SYS_mount % 8);
    errno = 0;
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_LIMIT, one_more, 0, 0, 0) == -1 && errno == EPERM && refused(SYS_mount),
          "Erweitern um ein Bit (mount): EPERM");
    unsigned char narrower[BYTES];
    memcpy(narrower, b, BYTES);
    narrower[SYS_getppid / 8] &= ~(1 << (SYS_getppid % 8));
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_LIMIT, narrower, 0, 0, 0) == 0 && refused(SYS_getppid) && syscall(SYS_getpid) > 0,
          "Verkleinern (ohne getppid) gilt");
    errno = 0;
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_LIMIT, b, 0, 0, 0) == -1 && errno == EPERM && refused(SYS_getppid),
          "getppid zurückholen: EPERM");
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_APP, 0, 0, 0) == 0 && refused(SYS_getppid),
          "Profil app noch einmal: bleibt so eng");
    errno = 0;
    check(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_LIMIT, (void *)8, 0, 0, 0) == -1 && errno == EFAULT, "falscher Zeiger: EFAULT");
    return failures;
}

// 7. in children of their own; neither clock_settime nor mount is called (the console has every right)
static void service_profiles(void) {
    unsigned char t[BYTES], m[BYTES];
    pid_t c = fork();
    if (c == 0) {
        int ok = syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_TIME, 0, 0, 0) == 0 && get_filter(t) == 1 &&
                 bit(t, SYS_clock_settime) && !bit(t, SYS_settimeofday) && !bit(t, SYS_adjtimex) &&
                 !bit(t, SYS_mount) && refused(SYS_mount) && refused(SYS_settimeofday) && refused(SYS_reboot) &&
                 app_calls_work();
        ok = ok && syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_MOUNT, 0, 0, 0) == 0 && get_filter(t) == 1 &&
             !bit(t, SYS_clock_settime) && !bit(t, SYS_mount) && refused(SYS_clock_settime) && refused(SYS_mount);
        _exit(ok ? 0 : 1);
    }
    check(c > 0 && child_code(c) == 0, "Profil time: app und clock_settime; mount darüber engt nur ein");
    c = fork();
    if (c == 0) {
        int ok = syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_MOUNT, 0, 0, 0) == 0 && get_filter(m) == 1 &&
                 bit(m, SYS_mount) && bit(m, SYS_umount2) && !bit(m, SYS_pivot_root) && !bit(m, SYS_chroot) &&
                 !bit(m, SYS_unshare) && !bit(m, SYS_clock_settime) && refused(SYS_pivot_root) &&
                 refused(SYS_chroot) && refused(SYS_unshare) && refused(SYS_clock_settime) && app_calls_work();
        _exit(ok ? 0 : 1);
    }
    check(c > 0 && child_code(c) == 0, "Profil mount: app und mount/umount2; pivot_root, chroot, unshare, clock_settime EPERM");
}

/* a raw clone(flags | SIGCHLD) that behaves like fork: the child ends at once; 1 = created, 0 = EPERM */
static int clone_with(long flags) {
    errno = 0;
    long r = syscall(SYS_clone, flags | SIGCHLD, 0, 0, 0, 0);
    if (r == 0) _exit(0);
    if (r > 0) {
        waitpid((pid_t)r, 0, 0);
        return 1;
    }
    return errno == EPERM ? 0 : -1;
}

// 8. profile cell (launcher, foreign) and the argument rules of app (OFFEN-PLAN 7.13, SEC-7)
static void cell_profile_and_args(void) {
    unsigned char z[BYTES];
    pid_t c = fork();
    if (c == 0) {
        int ok = syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_CELL, 0, 0, 0) == 0 && get_filter(z) == 1 &&
                 bit(z, SYS_unshare) && bit(z, SYS_pivot_root) && bit(z, SYS_mount) && bit(z, SYS_umount2) &&
                 !bit(z, SYS_setns) && !bit(z, SYS_chroot) && !bit(z, SYS_clock_settime) && refused(SYS_setns) &&
                 refused(SYS_chroot) && app_calls_work();
        if (!ok) _exit(1);
        /* without the argument rules a namespace flag goes through clone (the console holds the right mount) */
        if (clone_with(CLONE_NEWNET) != 1) _exit(2);
        if (syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 0, 0, 0, 0) != 0) _exit(3);
        if (syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_APP, 0, 0, 0) != 0 ||
            syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 1, 0, 0, 0) != 0 ||
            syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 0, 0, 0, 0) != 1) _exit(4);
        if (clone_with(CLONE_NEWNET) != 0 || clone_with(CLONE_NEWNS) != 0 || clone_with(CLONE_NEWUSER) != 0) _exit(5);
        if (clone_with(0) != 1) _exit(6);
        char ch = 'x';
        if (!refused_args(SYS_ioctl, 0, 0x5412, (long)&ch)) _exit(7);
        if (!refused_args(SYS_socket, 17, 3, 0) || !refused_args(SYS_socket, 16, 3, 16) || !refused_args(SYS_socket, 16, 3, 15)) _exit(8);
        long s1 = syscall(SYS_socket, 16, 3, 0), s2 = syscall(SYS_socket, 2, 2, 0), s3 = syscall(SYS_socket, 1, 1, 0);
        if (s1 < 0 || s2 < 0 || s3 < 0) _exit(9);
        if (!refused_args(SYS_prctl, 0x554c5208, 0, 0) || !refused_args(SYS_prctl, 0x554c5220, 0, 0) || !refused_args(SYS_prctl, 35, 0, 0)) _exit(10);
        if (syscall(SYS_prctl, PR_SET_NAME, (long)"arg", 0, 0, 0) != 0) _exit(11);
        /* never switched off, inherited */
        if (syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 2, 0, 0, 0) != -1) _exit(12);
        pid_t k = fork();
        if (k == 0) _exit(syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 0, 0, 0, 0) == 1 && clone_with(CLONE_NEWPID) == 0 ? 0 : 1);
        if (k < 0 || child_code(k) != 0) _exit(13);
        _exit(0);
    }
    int code = c > 0 ? child_code(c) : -1;
    if (code) printf("       cell_profile_and_args: %d\n", code);
    check(code == 0, "Profil cell (unshare, pivot_root, mount, umount2; kein setns/chroot); Argumentregeln von app: clone ohne Namensraum, kein TIOCSTI, Sockel nur Unix/IP/Netlink-Route, keine Fenster-prctl, vererbt, nie aus");
}

static uint64_t rng;
static uint64_t next(void) {
    rng ^= rng << 13;
    rng ^= rng >> 7;
    rng ^= rng << 17;
    return rng;
}

static long arg(void *buf) {
    switch (next() % 6) {
    case 0: return 0;
    case 1: return (long)(next() % 64);
    case 2: return -1;
    case 3: return (long)buf + (long)(next() % 256);
    case 4: return (long)next();
    default: return (long)(next() & 0xffffffff);
    }
}

// numbers the filter forbids that did not come back EPERM, counted at once in memory shared with the
// cell (a batch a signal ends still counts what it saw)
static volatile int *shared_wrong;

// one batch of random calls; exit code = numbers the filter forbids that did not come back EPERM
static void fuzz_batch(int seed, const unsigned char *bits) {
    static char buf[4096];
    rng = 0x9e3779b97f4a7c15ULL ^ (uint64_t)seed * 0x100000001b3ULL;
    int wrong = 0;
    for (int i = 0; i < 250; i++) {
        long nr = (long)(next() % 1024);
        if (next() % 16 == 0) nr = (long)next();
        // calls that end or replace this batch, or make processes: not useful here
        if (nr == SYS_rt_sigreturn || nr == SYS_exit || nr == SYS_exit_group || nr == SYS_execve ||
            nr == SYS_execveat || nr == SYS_fork || nr == SYS_vfork || nr == SYS_clone || nr == SYS_clone3)
            continue;
        errno = 0;
        long r = syscall(nr, arg(buf), arg(buf), arg(buf), arg(buf), arg(buf), arg(buf));
        if (!bit(bits, nr) && !(r == -1 && errno == EPERM)) {
            if (wrong < 5) printf("FEHLER   Fuzz: Aufruf %ld gab %ld/%d statt EPERM\n", nr, r, errno);
            wrong++;
            __atomic_add_fetch(shared_wrong, 1, __ATOMIC_SEQ_CST);
        }
    }
    _exit(wrong > 100 ? 100 : wrong);
}

// pid 1 of its own pid namespace, as nobody without rights, under the profile "app"
static int fuzz_cell(void) {
    if (setgid(65534) != 0 || setuid(65534) != 0) return 90;
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    if (syscall(SYS_prctl, PR_ULTAR_SYSCALLS_PROFILE, PROFILE_APP, 0, 0, 0) != 0) return 91;
    unsigned char bits[BYTES];
    if (get_filter(bits) != 1) return 92;
    shared_wrong = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if (shared_wrong == MAP_FAILED) return 93;
    int wrong = 0, done = 0, killed = 0;
    for (int batch = 0; batch < BATCHES; batch++) {
        pid_t c = fork();
        if (c == 0) fuzz_batch(batch + 1, bits);
        if (c < 0) continue;
        // deadline: a batch that blocks or spins is ended
        int st = 0;
        struct timespec start, now;
        clock_gettime(CLOCK_MONOTONIC, &start);
        for (;;) {
            pid_t w = waitpid(c, &st, WNOHANG);
            if (w == c) break;
            clock_gettime(CLOCK_MONOTONIC, &now);
            if ((now.tv_sec - start.tv_sec) * 1000 + (now.tv_nsec - start.tv_nsec) / 1000000 >= 1000) {
                kill(c, SIGKILL);
                waitpid(c, &st, 0);
                break;
            }
            usleep(20000);
        }
        if (WIFEXITED(st)) {
            done++;
        } else {
            killed++;
        }
        // whatever the batches left behind in this namespace
        while (waitpid(-1, 0, WNOHANG) > 0) {}
    }
    wrong = *shared_wrong;
    printf("ok     Fuzz: %d Durchgänge à 250 Aufrufe, ", BATCHES); printf("%d zu Ende, %d beendet (Signal/Frist), %d falsch\n", done, killed, wrong);
    fflush(stdout);
    return wrong ? 1 : 0;
}

// 9. what `execve` leaves of the values below: only no_new_privs
static int prctl_after_exec(void) {
    char n[17] = "";
    return prctl(PR_GET_NAME, n, 0, 0, 0) == 0 && !strcmp(n, "filtertest") && prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 1 &&
           prctl(PR_GET_DUMPABLE, 0, 0, 0, 0) == 1 && prctl(PR_GET_KEEPCAPS, 0, 0, 0, 0) == 0;
}

static int einval(int option, unsigned long a, unsigned long b, unsigned long c) {
    errno = 0;
    return syscall(SYS_prctl, option, a, b, c, 0) == -1 && errno == EINVAL;
}

static void prctl_options(char *self) {
    // PR_SET_SECCOMP, PR_GET_SECCOMP, PR_SET_SECUREBITS, PR_SET_TIMERSLACK, PR_SET_CHILD_SUBREAPER, PR_CAP_AMBIENT,
    // PR_SET_SYSCALL_USER_DISPATCH, PR_SET_MDWE, PR_SET_VMA, PR_SET_PTRACER, PR_GET_AUXV, one nobody assigned
    int unknown[][2] = {{22, 2}, {21, 0}, {28, 0x2f}, {29, 1}, {36, 1}, {47, 4}, {59, 1}, {65, 1}, {0x53564d41, 0}, {0x59616d61, 1}, {0x41555856, 0}, {9999, 0}};
    int left = 0;
    for (unsigned i = 0; i < sizeof unknown / sizeof *unknown; i++)
        if (!einval(unknown[i][0], unknown[i][1], 0, 0)) printf("       prctl %#x: kein EINVAL\n", unknown[i][0]), left++;
    check(left == 0, "prctl: unbekannte Optionen sind EINVAL");
    check(einval(PR_SET_NO_NEW_PRIVS, 0, 0, 0) && einval(PR_SET_NO_NEW_PRIVS, 1, 1, 0) && einval(PR_SET_DUMPABLE, 2, 0, 0) &&
          einval(PR_CAPBSET_READ, 41, 0, 0), "prctl: falsche Argumente bekannter Optionen sind EINVAL");
    pid_t c = fork();
    if (c == 0) {
        char n[17];
        memset(n, 'x', sizeof n);
        // a name of its own, at the very end of a mapping
        char *m = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        munmap(m + 4096, 4096);
        memcpy(m + 4092, "abc", 4);
        if (prctl(PR_GET_NAME, n, 0, 0, 0) || strcmp(n, "filtertest")) _exit(2);
        if (prctl(PR_SET_NAME, m + 4092, 0, 0, 0) || prctl(PR_GET_NAME, n, 0, 0, 0) || strcmp(n, "abc")) _exit(3);
        if (prctl(PR_SET_NAME, "a name that is too long", 0, 0, 0) || prctl(PR_GET_NAME, n, 0, 0, 0) || strcmp(n, "a name that is ")) _exit(4);
        if (syscall(SYS_prctl, PR_SET_NAME, m + 4096, 0, 0, 0) != -1 || errno != EFAULT) _exit(5);
        FILE *f = fopen("/proc/self/comm", "r");
        if (!f || !fgets(n, sizeof n, f) || strcmp(n, "a name that is \n")) _exit(6);
        fclose(f);
        if (prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) != 0 || prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) || prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) != 1) _exit(7);
        if (prctl(PR_GET_DUMPABLE, 0, 0, 0, 0) != 1 || prctl(PR_SET_DUMPABLE, 0, 0, 0, 0) || prctl(PR_GET_DUMPABLE, 0, 0, 0, 0) != 0) _exit(8);
        if (prctl(PR_SET_KEEPCAPS, 1, 0, 0, 0) || prctl(PR_GET_KEEPCAPS, 0, 0, 0, 0) != 1) _exit(9);
        pid_t k = fork();
        if (k == 0) _exit(prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 1 && prctl(PR_GET_DUMPABLE, 0, 0, 0, 0) == 0 && prctl(PR_GET_KEEPCAPS, 0, 0, 0, 0) == 1 &&
                          prctl(PR_GET_NAME, n, 0, 0, 0) == 0 && !strcmp(n, "a name that is ") ? 0 : 1);
        if (k < 0 || child_code(k) != 0) _exit(10);
        execl(self, self, "--prctl-nach-exec", (char *)0);
        _exit(11);
    }
    int code = c > 0 ? child_code(c) : -1;
    if (code) printf("       prctl_options: %d\n", code);
    check(code == 0, "prctl: Name, no_new_privs, dumpable, keepcaps gesetzt, gelesen, vererbt; nach execve bleibt nur no_new_privs");
    check(prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 0, "prctl: Eltern unberührt");
}

int main(int argc, char **argv) {
    unsigned char b[BYTES];
    setvbuf(stdout, 0, _IOLBF, 0);
    if (argc > 1 && strcmp(argv[1], "--nach-exec") == 0) {
        return get_filter(b) == 1 && !bit(b, SYS_mount) && refused(SYS_mount) && refused(SYS_reboot) && app_calls_work() ? 0 : 1;
    }
    if (argc > 1 && strcmp(argv[1], "--prctl-nach-exec") == 0) return prctl_after_exec() ? 0 : 1;
    // 1. without a filter
    check(get_filter(b) == 0 && seccomp_line() == 0, "ohne Filter: GET 0, /proc/self/status: Seccomp 0");
    // 2-4 in a child
    pid_t c = fork();
    if (c == 0) _exit(filtered_child(argv[0]) ? 1 : 0);
    check(c > 0 && child_code(c) == 0, "Profil app, Vererbung, nur Verkleinern (Kind)");
    // 5. the parent is untouched
    check(get_filter(b) == 0 && syscall(SYS_getppid) >= 0, "Eltern ohne Filter, getppid geht");
    // 7. the service profiles
    service_profiles();
    check(get_filter(b) == 0, "Eltern nach den Dienstprofilen weiter ohne Filter");
    // 8. profile cell and the argument rules
    cell_profile_and_args();
    check(get_filter(b) == 0 && syscall(SYS_prctl, PR_ULTAR_SYSCALLS_ARGS, 0, 0, 0, 0) == 0, "Eltern ohne Filter und ohne Argumentregeln");
    // 9. the options of Linux
    prctl_options(argv[0]);
    // 6. fuzzing in a pid namespace of its own
    if (unshare(CLONE_NEWPID) != 0) {
        check(0, "unshare(CLONE_NEWPID) für den Fuzz");
    } else {
        c = fork();
        if (c == 0) _exit(fuzz_cell());
        int code = c > 0 ? child_code(c) : -1;
        check(code == 0, "Fuzz unter dem Filter: verbotene Nummern immer EPERM");
    }
    // the kernel is still there and answers
    check(syscall(SYS_getpid) > 0 && app_calls_work(), "Kern läuft nach dem Fuzz weiter");
    printf("FILTERTEST: %s\n", failures ? "FEHLER" : "ALLES OK");
    return failures ? 1 : 0;
}
