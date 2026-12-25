/* forktest – the ways memory changes that are no plain store of the program: the kernel writing for a system
 * call or a signal, rights, moved and given back ranges, files (forktest.c has the rest). */
#include "forktest.h"
#include <poll.h>
#include <setjmp.h>
#include <sys/epoll.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/utsname.h>

/* ------------------------------------------------------------------ the kernel writes into the page */

static int voll(int fd, const void *b, long n) {
    return write(fd, b, n) == n;
}

/* a pipe with `n` bytes of `c` in it: its reading end */
static int rohr(char c, long n) {
    int p[2];
    char b[SEITE];
    memset(b, c, sizeof b);
    if (pipe(p) || !voll(p[1], b, n)) return -1;
    close(p[1]);
    return p[0];
}

static long a_read(char *s) { int fd = rohr('r', 600); long r = read(fd, s, 600); close(fd); return r == 600 && s[599] == 'r'; }
static long a_readv(char *s) {
    int fd = rohr('v', 1000);
    struct iovec v[2] = {{s, 400}, {s + 2000, 600}};
    long r = readv(fd, v, 2);
    close(fd);
    /* (Ultar reads a pipe once per buffer, the bytes are the same) */
    return r == 1000 && s[399] == 'v' && s[2599] == 'v';
}
static long a_pread(char *s) { int fd = open("/proc/self/exe", O_RDONLY); long r = pread(fd, s, 64, 0); close(fd); return r == 64 && !memcmp(s, "\177ELF", 4); }
static long a_zero(char *s) { int fd = open("/dev/zero", O_RDONLY); long r = read(fd, s, SEITE); close(fd); return r == SEITE && s[SEITE - 1] == 0; }
static long a_recv(char *s) { int p[2]; socketpair(AF_UNIX, SOCK_STREAM, 0, p); long r = voll(p[0], "nachricht", 9) && recv(p[1], s, 100, 0) == 9 && !memcmp(s, "nachricht", 9); close(p[0]); close(p[1]); return r; }
static long a_recvmsg(char *s) {
    int p[2];
    socketpair(AF_UNIX, SOCK_STREAM, 0, p);
    struct iovec v = {s, 100};
    struct msghdr *m = (struct msghdr *)(s + 1024);
    memset(m, 0, sizeof *m);
    m->msg_iov = &v;
    m->msg_iovlen = 1;
    long r = voll(p[0], "gruss", 5) && recvmsg(p[1], m, 0) == 5 && !memcmp(s, "gruss", 5);
    close(p[0]);
    close(p[1]);
    return r;
}
static long a_uhr(char *s) { return syscall(SYS_clock_gettime, CLOCK_MONOTONIC, s) == 0 && ((struct timespec *)s)->tv_nsec < 1000000000L; }
static long a_cwd(char *s) { return syscall(SYS_getcwd, s, 200) > 0 && s[0] == '/'; }
static long a_uname(char *s) { return uname((struct utsname *)s) == 0 && s[0] != 0; }
static long a_pipe(char *s) { int *p = (int *)s; if (pipe(p)) return 0; int g = p[0] > 2 && p[1] > 2; close(p[0]); close(p[1]); return g; }
static long a_stat(char *s) { return fstat(1, (struct stat *)s) == 0 || syscall(SYS_newfstatat, AT_FDCWD, "/", s, 0) == 0; }
static long a_zufall(char *s) { memset(s, 0, 64); int n = 0; if (syscall(SYS_getrandom, s, 64, 0) != 64) return 0; for (int i = 0; i < 64; i++) n += s[i] != 0; return n > 32; }
static long a_poll(char *s) { int fd = rohr('p', 1); struct pollfd *p = (struct pollfd *)s; p->fd = fd; p->events = POLLIN; p->revents = 0; long r = poll(p, 1, 1000) == 1 && p->revents & POLLIN; close(fd); return r; }
static long a_epoll(char *s) {
    int fd = rohr('e', 1), e = epoll_create1(0);
    struct epoll_event an = {.events = EPOLLIN, .data.u64 = 4711};
    epoll_ctl(e, EPOLL_CTL_ADD, fd, &an);
    long r = epoll_wait(e, (struct epoll_event *)s, 4, 1000) == 1 && ((struct epoll_event *)s)->data.u64 == 4711;
    close(fd);
    close(e);
    return r;
}
static long a_wait(char *s) { pid_t c = fork(); if (c == 0) _exit(42); return syscall(SYS_wait4, c, s, 0, s + 512) == c && WEXITSTATUS(*(int *)s) == 42; }
static long a_name(char *s) { int fd = socket(AF_INET, SOCK_STREAM, 0); socklen_t *n = (socklen_t *)(s + 256); *n = 100; long r = getsockname(fd, (struct sockaddr *)s, n) == 0 && *n >= 8; close(fd); return r; }
static long a_maske(char *s) { return syscall(SYS_rt_sigprocmask, SIG_BLOCK, NULL, s, 8) == 0; }
static long a_verweis(char *s) { return readlink("/proc/self/exe", s, 300) > 0 && s[0] == '/'; }
static long a_ordner(char *s) { int fd = open("/", O_RDONLY | O_DIRECTORY); long r = syscall(SYS_getdents64, fd, s, 2048); close(fd); return r > 0; }

static const struct {
    const char *name;
    long (*fn)(char *);
} WEGE[] = {
    {"read", a_read}, {"readv", a_readv}, {"pread", a_pread}, {"read /dev/zero", a_zero}, {"recv", a_recv}, {"recvmsg", a_recvmsg},
    {"clock_gettime", a_uhr}, {"getcwd", a_cwd}, {"uname", a_uname}, {"pipe", a_pipe}, {"stat", a_stat}, {"getrandom", a_zufall},
    {"poll", a_poll}, {"epoll_wait", a_epoll}, {"wait4", a_wait}, {"getsockname", a_name}, {"rt_sigprocmask", a_maske}, {"readlink", a_verweis},
    {"getdents64", a_ordner},
};
#define WEGEZAHL ((long)(sizeof WEGE / sizeof *WEGE))

/* the child goes through all of them on its pages, then watches the parent do the same on others */
static int ruft(struct paar *k, void *arg) {
    unsigned char *p = arg;
    long falsch = 0;
    for (long i = 0; i < WEGEZAHL; i++)
        if (!WEGE[i].fn((char *)p + i * SEITE)) {
            printf("       (%s schlug im Kind fehl: %s)\n", WEGE[i].name, strerror(errno));
            falsch++;
        }
    fflush(stdout);
    weiter(k);
    dran(k);
    for (long i = WEGEZAHL; i < 2 * WEGEZAHL; i++)
        if (!ist(p, i, 20)) {
            printf("       (%s des Elternprozesses stand im Kind)\n", WEGE[i - WEGEZAHL].name);
            falsch++;
        }
    fflush(stdout);
    return falsch ? 1 : 0;
}

void aufrufe(void) {
    unsigned char *p = feld(2 * WEGEZAHL, 20);
    struct paar k;
    paar_neu(&k, ruft, p);
    dran(&k);
    long durch = 0, falsch = 0;
    for (long i = 0; i < WEGEZAHL; i++)
        if (!ist(p, i, 20)) {
            printf("       (%s des Kindes stand im Elternprozess)\n", WEGE[i].name);
            durch++;
        }
    for (long i = 0; i < WEGEZAHL; i++) falsch += !WEGE[i].fn((char *)p + (WEGEZAHL + i) * SEITE);
    weiter(&k);
    check(ende(&k) == 0 && durch == 0 && falsch == 0, "%ld Aufrufe, die in den Speicher schreiben, treffen nur den eigenen (%ld durchgeschlagen, %ld fehlgeschlagen)", WEGEZAHL, durch, falsch);
    munmap(p, 2 * WEGEZAHL * SEITE);
}

/* ------------------------------------------------------------------ signal frames */

static volatile sig_atomic_t gekommen;
static void kommt(int s) {
    volatile char hier[512];
    memset((char *)hier, 0x5c, sizeof hier);
    gekommen += s == SIGUSR1 && hier[511] == 0x5c;
}

static int signal_kind(struct paar *k, void *arg) {
    (void)k;
    (void)arg;
    for (int i = 0; i < 50; i++) raise(SIGUSR1);
    return gekommen == 50 ? 0 : 1;
}

void signale(void) {
    long n = 16;
    unsigned char *p = feld(n, 21);
    stack_t s = {.ss_sp = p, .ss_size = n * SEITE}, alt;
    struct sigaction a = {.sa_handler = kommt, .sa_flags = SA_ONSTACK};
    sigaltstack(&s, &alt);
    sigaction(SIGUSR1, &a, NULL);
    struct paar k;
    paar_neu(&k, signal_kind, NULL);
    int r = ende(&k), gut = 1;
    for (long i = 0; i < n; i++) gut &= ist(p, i, 21);
    check(r == 0 && gut, "50 Signale auf dem Signalstapel des Kindes, der des Elternprozesses bleibt unberuehrt");
    raise(SIGUSR1);
    check(gekommen == 1, "ein Signal des Elternprozesses danach");
    s.ss_flags = SS_DISABLE;
    sigaltstack(&s, NULL);
    munmap(p, n * SEITE);
}

/* ------------------------------------------------------------------ rights */

static sigjmp_buf zurueck;
static void faengt(int s) {
    (void)s;
    siglongjmp(zurueck, 1);
}

/* whether a store at `p` faults */
static int verboten(volatile unsigned char *p) {
    struct sigaction a = {.sa_handler = faengt}, alt;
    sigaction(SIGSEGV, &a, &alt);
    int r = sigsetjmp(zurueck, 1);
    if (!r) *p = 1;
    sigaction(SIGSEGV, &alt, NULL);
    return r;
}

/* mov eax, <n>; ret */
static void schreibe_code(unsigned char *p, int n) {
    unsigned char c[6] = {0xb8, (unsigned char)n, 0, 0, 0, 0xc3};
    memcpy(p, c, sizeof c);
}
static int rufe(unsigned char *p) {
    int (*f)(void);
    memcpy(&f, &p, sizeof f);
    return f();
}

static int rechte_kind(struct paar *k, void *arg) {
    unsigned char *p = arg;
    int r = 0;
    /* page 0: writable, page 1: read-only at the fork, page 2: code */
    if (!verboten(p + SEITE)) r |= 1;
    if (mprotect(p + SEITE, SEITE, PROT_READ | PROT_WRITE) || !ist(p, 1, 22)) r |= 2;
    fuelle(p, 1, 23);
    if (rufe(p + 2 * SEITE) != 42) r |= 4;
    if (mprotect(p + 2 * SEITE, SEITE, PROT_READ | PROT_WRITE)) r |= 8;
    schreibe_code(p + 2 * SEITE, 43);
    if (mprotect(p + 2 * SEITE, SEITE, PROT_READ | PROT_EXEC) || rufe(p + 2 * SEITE) != 43) r |= 8;
    weiter(k);
    dran(k); /* the parent took the right to write from page 0 and gave it back */
    if (!ist(p, 0, 22)) r |= 16;
    fuelle(p, 0, 24);
    weiter(k);
    dran(k);
    if (!ist(p, 0, 24) || !ist(p, 1, 23)) r |= 32;
    return r;
}

void rechte(void) {
    unsigned char *p = feld(3, 22);
    schreibe_code(p + 2 * SEITE, 42);
    mprotect(p + SEITE, SEITE, PROT_READ);
    mprotect(p + 2 * SEITE, SEITE, PROT_READ | PROT_EXEC);
    struct paar k;
    paar_neu(&k, rechte_kind, p);
    dran(&k);
    int gut = ist(p, 1, 22) && verboten(p + SEITE) && rufe(p + 2 * SEITE) == 42;
    gut &= mprotect(p, SEITE, PROT_READ) == 0 && verboten(p) && ist(p, 0, 22);
    gut &= mprotect(p, SEITE, PROT_READ | PROT_WRITE) == 0;
    fuelle(p, 0, 25);
    weiter(&k);
    dran(&k);
    gut &= ist(p, 0, 25);
    fuelle(p, 0, 26);
    weiter(&k);
    int r = ende(&k);
    check(r == 0, "mprotect nach dem fork im Kind: Schreiben und Code aendern (%d)", r);
    check(gut, "mprotect im Elternprozess: nur lesen heisst nur lesen, danach wieder schreiben, keins vom Kind");
    munmap(p, 3 * SEITE);
}

/* ------------------------------------------------------------------ ranges given back, moved, emptied */

/* memory taken and written now gets the frames that were freed just before */
static void wische(void) {
    unsigned char *q = feld(2048, 0);
    munmap(q, 2048 * SEITE);
}

static int gleich(const unsigned char *p, long von, long bis, int seed) {
    for (long i = von; i < bis; i++)
        if (!ist(p, i, seed)) return 0;
    return 1;
}

static int leer(const unsigned char *p, long von, long bis) {
    for (long i = von * SEITE; i < bis * SEITE; i++)
        if (p[i]) return 0;
    return 1;
}

struct bereiche {
    unsigned char *weg, *zieht, *verworfen, *brk;
};

static int bereiche_kind(struct paar *k, void *arg) {
    struct bereiche *b = arg;
    int r = 0;
    /* what the parent does first, seen from here */
    dran(k);
    if (!gleich(b->weg, 0, 64, 30)) r |= 1;
    if (!gleich(b->zieht, 0, 64, 31)) r |= 2;
    if (!gleich(b->verworfen, 0, 64, 32)) r |= 4;
    if (!gleich(b->brk, 0, 64, 33)) r |= 8;
    /* and the same from this side */
    munmap(b->weg + 32 * SEITE, 32 * SEITE);
    unsigned char *neu = mremap(b->zieht, 64 * SEITE, 128 * SEITE, MREMAP_MAYMOVE);
    if (neu == MAP_FAILED || !gleich(neu, 0, 64, 31) || !leer(neu, 64, 128)) r |= 16;
    for (long i = 0; i < 128; i++) fuelle(neu, i, 34);
    madvise(b->verworfen + 32 * SEITE, 32 * SEITE, MADV_DONTNEED);
    if (!gleich(b->verworfen, 0, 32, 32) || !leer(b->verworfen, 32, 64)) r |= 32;
    if (sbrk(-32 * SEITE) == (void *)-1 || sbrk(32 * SEITE) == (void *)-1 || !gleich(b->brk, 0, 32, 33) || !leer(b->brk, 32, 64)) r |= 64;
    wische();
    if (!gleich(b->weg, 0, 32, 30) || !gleich(neu, 0, 128, 34)) r |= 128;
    weiter(k);
    dran(k);
    return r;
}

void abbildungen(void) {
    struct bereiche b = {feld(64, 30), feld(64, 31), feld(64, 32), NULL};
    /* the break: whole pages of its own above what malloc has */
    sbrk((SEITE - (long)sbrk(0) % SEITE) % SEITE);
    b.brk = sbrk(64 * SEITE);
    for (long i = 0; i < 64; i++) fuelle(b.brk, i, 33);
    struct paar k;
    paar_neu(&k, bereiche_kind, &b);
    munmap(b.weg, 32 * SEITE);
    unsigned char *ziel = mmap(NULL, 256 * SEITE, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    unsigned char *neu = mremap(b.zieht, 64 * SEITE, 64 * SEITE, MREMAP_MAYMOVE | MREMAP_FIXED, ziel + 64 * SEITE);
    int gut = neu == ziel + 64 * SEITE && gleich(neu, 0, 64, 31);
    for (long i = 0; i < 32; i++) fuelle(neu, i, 35);
    madvise(b.verworfen, 32 * SEITE, MADV_DONTNEED);
    gut &= leer(b.verworfen, 0, 32) && gleich(b.verworfen, 32, 64, 32);
    sbrk(-16 * SEITE);
    sbrk(16 * SEITE);
    gut &= gleich(b.brk, 0, 48, 33) && leer(b.brk, 48, 64);
    wische();
    weiter(&k);
    dran(&k); /* the child did the same on its side and wrote over what it freed */
    gut &= gleich(b.weg, 32, 64, 30) && gleich(neu, 0, 32, 35) && gleich(neu, 32, 64, 31) && leer(b.verworfen, 0, 32) && gleich(b.verworfen, 32, 64, 32) && gleich(b.brk, 0, 48, 33);
    weiter(&k);
    int r = ende(&k);
    check(r == 0, "munmap, mremap, madvise und brk nach dem fork, Seite des Kindes (%d)", r);
    check(gut, "dasselbe im Elternprozess: jeder gibt nur seine Seiten her");
    sbrk(-64 * SEITE);
    munmap(b.weg + 32 * SEITE, 32 * SEITE);
    munmap(ziel, 256 * SEITE);
    munmap(b.verworfen, 64 * SEITE);
}

/* ------------------------------------------------------------------ files and shared memory */

#define DATEI "/tmp/forktest.dat"
#define LANG 32L
#define GROSS 1024L /* pages a child writes into a file (4 MiB) */

struct karten {
    unsigned char *privat, *lesend, *geteilt, *namenlos;
};

static int karten_kind(struct paar *k, void *arg) {
    struct karten *m = arg;
    int r = 0;
    fuelle(m->privat, 0, 51);
    if (mprotect(m->lesend, LANG * SEITE, PROT_READ | PROT_WRITE)) r |= 1;
    fuelle(m->lesend, 1, 52);
    fuelle(m->geteilt, 2, 53);
    msync(m->geteilt, LANG * SEITE, MS_SYNC);
    fuelle(m->namenlos, 3, 54);
    weiter(k);
    dran(k);
    if (!ist(m->privat, 0, 51) || !ist(m->privat, 4, 50)) r |= 2;
    if (!ist(m->lesend, 1, 52) || !ist(m->lesend, 4, 50)) r |= 4;
    if (!ist(m->geteilt, 5, 55)) r |= 8;
    if (!ist(m->namenlos, 6, 56)) r |= 16;
    return r;
}

/* A child writes a file through a shared mapping and ends; who opens the file right after that reads what it
 * wrote (25.12.2026: with two processors the old bytes came, read while the mapping was being stored). The
 * first page that is not the child's, -1: none. */
static long nach_dem_ende(const char *name, int runde) {
    pid_t c = fork();
    if (c == 0) {
        int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0600);
        if (fd < 0 || ftruncate(fd, GROSS * SEITE)) _exit(1);
        unsigned char *p = mmap(NULL, GROSS * SEITE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (p == MAP_FAILED) _exit(1);
        for (long i = 0; i < GROSS; i++) fuelle(p, i, runde);
        _exit(0);
    }
    int st = 0;
    if (waitpid(c, &st, 0) != c || st != 0) return 0;
    int fd = open(name, O_RDONLY);
    unsigned char *q = mmap(NULL, GROSS * SEITE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    long i = 0;
    while (fd >= 0 && i < GROSS && read(fd, q + i * SEITE, SEITE) == SEITE && ist(q, i, runde)) i++;
    munmap(q, GROSS * SEITE);
    close(fd);
    return i == GROSS ? -1 : i;
}

static void kind_schreibt_und_endet(void) {
    static const char *const orte[] = {"/tmp/forktest-geteilt", "forktest-geteilt"};
    for (int k = 0; k < 2; k++) {
        long seite = -1;
        int runde = 0;
        while (runde < 10 && seite < 0) seite = nach_dem_ende(orte[k], 60 + runde++);
        unlink(orte[k]);
        check(seite < 0, "%s: ein Kind schreibt %ld KiB ueber eine geteilte Abbildung und endet, danach steht alles in der Datei (%d Runden, falsch ab Seite %ld)",
              orte[k], GROSS * SEITE / 1024, runde, seite);
    }
}

void dateien(void) {
    kind_schreibt_und_endet();
    unsigned char *q = feld(LANG, 50), b[SEITE];
    int fd = open(DATEI, O_CREAT | O_TRUNC | O_RDWR, 0600);
    check(fd >= 0 && voll(fd, q, LANG * SEITE), "Datei angelegt");
    struct karten m;
    m.privat = mmap(NULL, LANG * SEITE, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0);
    m.lesend = mmap(NULL, LANG * SEITE, PROT_READ, MAP_PRIVATE, fd, 0);
    m.geteilt = mmap(NULL, LANG * SEITE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    m.namenlos = mmap(NULL, LANG * SEITE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if (m.privat == MAP_FAILED || m.lesend == MAP_FAILED || m.geteilt == MAP_FAILED || m.namenlos == MAP_FAILED) {
        check(0, "Abbildungen der Datei: %s", strerror(errno));
        return;
    }
    /* (a private page not touched before the fork may show the file's new bytes on Linux: touched now) */
    volatile unsigned char x = 0;
    for (long i = 0; i < LANG; i++) x += m.privat[i * SEITE] + m.lesend[i * SEITE];
    struct paar k;
    paar_neu(&k, karten_kind, &m);
    dran(&k);
    int privat = ist(m.privat, 0, 50) && ist(m.lesend, 1, 50);
    int geteilt = ist(m.geteilt, 2, 53) && ist(m.namenlos, 3, 54);
    int datei = pread(fd, b, SEITE, 0) == SEITE && !memcmp(b, q, SEITE) && pread(fd, b, SEITE, 2 * SEITE) == SEITE && ist(b, 0, 0) == 0 && !memcmp(b, m.geteilt + 2 * SEITE, SEITE);
    fuelle(m.privat, 4, 57);
    fuelle(m.geteilt, 5, 55);
    fuelle(m.namenlos, 6, 56);
    weiter(&k);
    int r = ende(&k);
    check(privat && r >= 0 && !(r & 7), "private Dateiabbildungen: was eine Seite schreibt, sieht die andere nicht (%d)", r);
    check(geteilt && r >= 0 && !(r & 24), "geteilte Abbildungen bleiben geteilt (Datei und ohne Datei, %d)", r);
    check(datei, "in der Datei steht nur, was ueber die geteilte Abbildung kam");
    munmap(m.privat, LANG * SEITE);
    munmap(m.lesend, LANG * SEITE);
    munmap(m.geteilt, LANG * SEITE);
    munmap(m.namenlos, LANG * SEITE);
    munmap(q, LANG * SEITE);
    close(fd);
    unlink(DATEI);
}
