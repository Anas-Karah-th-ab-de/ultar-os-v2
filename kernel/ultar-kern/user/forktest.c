/* forktest – fork shares its pages and copies them at the first write (OFFEN-PLAN 3.16, src/paging/cow.rs).
 *   forktest              every check; the last line is "FORKTEST: ALLES OK" when all passed
 *   forktest messen <MiB> how long the fork of a process with that much memory takes, and the writes after it
 * The checks about what a program sees hold on Linux too (run there to test the test); those about memory
 * groups and the kernel's own counters are left out without /proc/ultar. */
#include "forktest.h"
#include <linux/futex.h>
#include <pthread.h>
#include <sys/resource.h>
#include <sys/stat.h>

static int fehler;

void check(int ok, const char *fmt, ...) {
    char b[300];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(b, sizeof b, fmt, ap);
    va_end(ap);
    printf("%s %s\n", ok ? "ok    " : "FEHLER", b);
    fflush(stdout);
    if (!ok) fehler++;
}

long now_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000L + t.tv_nsec / 1000;
}

static unsigned char muster(long i, int seed) {
    return (unsigned char)(i * 37 + seed * 101 + (i >> 8)) | 1;
}

void fuelle(unsigned char *p, long i, int seed) {
    memset(p + i * SEITE, muster(i, seed), SEITE);
}

int ist(const unsigned char *p, long i, int seed) {
    const unsigned char m = muster(i, seed);
    for (long k = 0; k < SEITE; k++)
        if (p[i * SEITE + k] != m) return 0;
    return 1;
}

unsigned char *feld(long pages, int seed) {
    unsigned char *p = mmap(NULL, pages * SEITE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) {
        perror("mmap");
        exit(2);
    }
    for (long i = 0; i < pages; i++) fuelle(p, i, seed);
    return p;
}

void paar_neu(struct paar *p, int (*fn)(struct paar *, void *), void *arg) {
    int a[2], b[2];
    if (pipe(a) || pipe(b)) {
        perror("pipe");
        exit(2);
    }
    fflush(stdout);
    p->kind = fork();
    if (p->kind < 0) {
        perror("fork");
        exit(2);
    }
    if (p->kind == 0) {
        close(a[1]);
        close(b[0]);
        struct paar me = {0, a[0], b[1]};
        _exit(fn(&me, arg));
    }
    close(a[0]);
    close(b[1]);
    p->in = b[0];
    p->out = a[1];
}

void weiter(struct paar *p) {
    char c = 'w';
    if (write(p->out, &c, 1) != 1) perror("weiter");
}

int dran(struct paar *p) {
    char c;
    return read(p->in, &c, 1) == 1;
}

int ende(struct paar *p) {
    int st = 0;
    close(p->out);
    while (waitpid(p->kind, &st, 0) < 0 && errno == EINTR) {}
    close(p->in);
    return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

/* ------------------------------------------------------------------ both directions, nested */

static int daten = 11;
static int nullen[3 * 1024];

struct beide {
    unsigned char *p;
    char *halde;
    int *stapel;
};

static int beide_kind(struct paar *k, void *arg) {
    struct beide *b = arg;
    int gut = 1;
    for (long i = 0; i < 64; i++) gut &= ist(b->p, i, 1);
    gut &= daten == 11 && nullen[2000] == 0 && !strcmp(b->halde, "halde") && b->stapel[500] == 77;
    weiter(k);
    dran(k); /* the parent wrote everything now */
    for (long i = 0; i < 64; i++) gut &= ist(b->p, i, 1);
    gut &= daten == 11 && nullen[2000] == 0 && !strcmp(b->halde, "halde") && b->stapel[500] == 77;
    for (long i = 0; i < 64; i += 2) fuelle(b->p, i, 3);
    daten = 33;
    nullen[2000] = 33;
    strcpy(b->halde, "kind");
    b->stapel[500] = 33;
    weiter(k);
    dran(k);
    for (long i = 0; i < 64; i++) gut &= ist(b->p, i, i % 2 ? 1 : 3);
    return gut && daten == 33 ? 0 : 1;
}

static void getrennt(void) {
    int stapel[1024];
    for (int i = 0; i < 1024; i++) stapel[i] = 77;
    struct beide b = {feld(64, 1), strdup("halde"), stapel};
    struct paar k;
    paar_neu(&k, beide_kind, &b);
    dran(&k);
    for (long i = 0; i < 64; i++) fuelle(b.p, i, 2);
    daten = 22;
    nullen[2000] = 22;
    strcpy(b.halde, "elter");
    stapel[500] = 22;
    weiter(&k);
    dran(&k); /* the child wrote its own */
    int gut = daten == 22 && nullen[2000] == 22 && !strcmp(b.halde, "elter") && stapel[500] == 22;
    for (long i = 0; i < 64; i++) gut &= ist(b.p, i, 2);
    weiter(&k);
    check(ende(&k) == 0, "das Kind sieht, was beim fork galt, und behaelt, was es selbst schrieb");
    check(gut, "der Elternprozess behaelt, was er schrieb (Abbildung, Daten, BSS, Halde, Stapel)");
    munmap(b.p, 64 * SEITE);
    daten = 11;
    nullen[2000] = 0;
}

/* a chain of processes: each changes one page of the memory all of them share, the one before it is gone or not */
static int kette(unsigned char *p, int tiefe, int hoechstens) {
    for (int i = 0; i < tiefe; i++)
        if (!ist(p, i, 40 + i)) return 1;
    for (long i = tiefe; i < hoechstens; i++)
        if (!ist(p, i, 4)) return 2;
    if (tiefe == hoechstens) return 0;
    fuelle(p, tiefe, 40 + tiefe);
    pid_t k = fork();
    if (k == 0) _exit(kette(p, tiefe + 1, hoechstens));
    /* every second one writes while the ones below it still run */
    if (tiefe % 2 && tiefe < hoechstens - 1) fuelle(p, hoechstens - 1, 99);
    int st = 1;
    if (waitpid(k, &st, 0) != k || st != 0) return WIFEXITED(st) ? WEXITSTATUS(st) : 9;
    return ist(p, tiefe, 40 + tiefe) ? 0 : 3;
}

static int verwaist_kind(struct paar *k, void *arg) {
    unsigned char *p = arg;
    /* the grandchild reads after its parent is gone and the grandparent has written */
    if (fork() == 0) {
        dran(k);
        int gut = 1;
        for (long i = 0; i < 32; i++) gut &= ist(p, i, i < 8 ? 6 : 5);
        char c = gut ? 'g' : 's';
        _exit(write(k->out, &c, 1) == 1 ? 0 : 1);
    }
    return 0;
}

static void verschachtelt(void) {
    unsigned char *p = feld(24, 4);
    int r = kette(p, 0, 24);
    check(r == 0, "24 Prozesse tief: jeder aendert eine Seite, jeder sieht genau seinen Stand (%d)", r);
    munmap(p, 24 * SEITE);
    p = feld(32, 5);
    for (long i = 0; i < 8; i++) fuelle(p, i, 6);
    struct paar k;
    paar_neu(&k, verwaist_kind, p);
    int st;
    waitpid(k.kind, &st, 0);
    for (long i = 0; i < 32; i++) fuelle(p, i, 7);
    weiter(&k);
    char c = 0;
    check(read(k.in, &c, 1) == 1 && c == 'g', "der Enkel behaelt den Stand, nachdem das Kind endete und der Elternprozess schrieb");
    close(k.in);
    close(k.out);
    munmap(p, 32 * SEITE);
}

/* ------------------------------------------------------------------ threads on other cores */

#define FAEDEN 3
#define TAKTE 16
static volatile int halt;
static volatile unsigned long *zaehler; /* TAKTE pages; word t of each belongs to thread t */
static unsigned long selbst[FAEDEN];

static void *zaehlt(void *arg) {
    long t = (long)arg;
    unsigned long n = 0;
    while (!halt) {
        for (int s = 0; s < TAKTE; s++) zaehler[s * 512 + t]++;
        n++;
    }
    selbst[t] = n;
    return NULL;
}

static int ruht(void) {
    unsigned long a[TAKTE][FAEDEN];
    for (int s = 0; s < TAKTE; s++)
        for (int t = 0; t < FAEDEN; t++) a[s][t] = zaehler[s * 512 + t];
    long bis = now_us() + 300;
    while (now_us() < bis) {}
    for (int s = 0; s < TAKTE; s++)
        for (int t = 0; t < FAEDEN; t++)
            if (a[s][t] != zaehler[s * 512 + t]) return 0;
    return 1;
}

static void faeden(void) {
    pthread_t f[FAEDEN];
    zaehler = mmap(NULL, TAKTE * SEITE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    halt = 0;
    for (long t = 0; t < FAEDEN; t++) pthread_create(&f[t], NULL, zaehlt, (void *)t);
    int unruhig = 0, schief = 0;
    for (int r = 0; r < 300; r++) {
        pid_t k = fork();
        /* nobody runs in the child but this thread: its memory must stand still */
        if (k == 0) _exit(ruht() ? 0 : 1);
        int st = 0;
        if (waitpid(k, &st, 0) != k || !WIFEXITED(st)) schief++;
        else if (WEXITSTATUS(st)) unruhig++;
    }
    halt = 1;
    int verloren = 0;
    for (int t = 0; t < FAEDEN; t++) pthread_join(f[t], NULL);
    for (int s = 0; s < TAKTE; s++)
        for (int t = 0; t < FAEDEN; t++) verloren += zaehler[s * 512 + t] != selbst[t];
    check(unruhig == 0 && schief == 0, "300 forks neben schreibenden Faeden: das Kind steht still (%d bewegten sich, %d endeten falsch)", unruhig, schief);
    check(verloren == 0, "kein Schreibzugriff der Faeden ging dabei verloren (%d von %d Zaehlern falsch)", verloren, TAKTE * FAEDEN);
    munmap((void *)zaehler, TAKTE * SEITE);
}

/* ------------------------------------------------------------------ futexes */

static int futex(volatile int *w, int op, int v, long ms) {
    struct timespec t = {ms / 1000, ms % 1000 * 1000000};
    return syscall(SYS_futex, w, op, v, op == FUTEX_WAIT ? &t : NULL, NULL, 0);
}

static volatile int *wort;
static volatile int wartet;

static void *wartender(void *arg) {
    (void)arg;
    wartet = 1;
    int r = 0;
    while (*wort == 0 && r == 0) r = futex(wort, FUTEX_WAIT, 0, 3000);
    return (void *)(long)(*wort == 1 && r == 0);
}

static void *endet_bald(void *arg) {
    usleep(100000);
    return arg;
}

static int schlaeft_kind(struct paar *k, void *arg) {
    (void)arg;
    dran(k);
    return 0;
}

static int pingpong(volatile int *w, int ich, int runden) {
    int zu_spaet = 0;
    for (int i = 0; i < runden; i++) {
        while (*w != ich) {
            int v = *w;
            if (v != ich && futex(w, FUTEX_WAIT, v, 2000) && errno == ETIMEDOUT && *w == ich) zu_spaet++;
        }
        *w = !ich;
        futex(w, FUTEX_WAKE, 1, 0);
    }
    return zu_spaet;
}

static void futexe(void) {
    pthread_t f;
    void *gut = NULL;
    struct paar k;
    wort = (int *)feld(1, 0);
    *wort = 0;
    pthread_create(&f, NULL, wartender, NULL);
    while (!wartet) usleep(1000);
    usleep(50000);
    paar_neu(&k, schlaeft_kind, NULL); /* the word's page is shared now */
    *wort = 1;                         /* ... and here it became another one */
    futex(wort, FUTEX_WAKE, 1, 0);
    pthread_join(f, &gut);
    check(gut != NULL, "ein Faden, der vor dem fork zu warten begann, wird danach geweckt");
    weiter(&k);
    ende(&k);
    pthread_create(&f, NULL, endet_bald, NULL);
    paar_neu(&k, schlaeft_kind, NULL);
    alarm(20); /* the kernel clears the thread's number in a page shared with the child */
    pthread_join(f, NULL);
    alarm(0);
    check(1, "pthread_join nach einem fork");
    weiter(&k);
    ende(&k);
    volatile int *geteilt = mmap(NULL, SEITE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    pid_t p = fork();
    if (p == 0) {
        int s = pingpong(geteilt, 1, 20000);
        _exit(s > 250 ? 250 : s);
    }
    int spaet = pingpong(geteilt, 0, 20000), st = 0;
    waitpid(p, &st, 0);
    check(spaet == 0 && st == 0, "20000 Wechsel ueber ein geteiltes Wort zweier Prozesse, kein Wecken verloren (%d, %d)", spaet, WEXITSTATUS(st));
    munmap((void *)geteilt, SEITE);
}

/* ------------------------------------------------------------------ many holders, memory, pressure */

static long zahl(const char *pfad, const char *wort_) {
    char z[256];
    long v = -1;
    FILE *f = fopen(pfad, "r");
    size_t n = strlen(wort_);
    while (f && fgets(z, sizeof z, f)) {
        if (!strncmp(z, wort_, n)) {
            v = strtol(z + n, NULL, 10);
            break;
        }
    }
    if (f) fclose(f);
    return v;
}

static long frei_kb(void) {
    return zahl("/proc/meminfo", "MemFree:");
}

/* more processes than the kernel counts for one page (255 besides the first) */
static void viele(void) {
    enum { N = 300 };
    unsigned char *p = feld(4, 8);
    pid_t k[N];
    int los[2], da = 0, falsch = 0;
    if (pipe(los)) exit(2);
    for (int i = 0; i < N; i++) {
        k[i] = fork();
        if (k[i] == 0) {
            char c;
            close(los[1]);
            int gut = 1;
            for (int s = 0; s < 4; s++) gut &= ist(p, s, 8);
            fuelle(p, i % 4, i + 10);
            if (read(los[0], &c, 1) != 0) gut = 0; /* until every child wrote */
            for (int s = 0; s < 4; s++) gut &= ist(p, s, s == i % 4 ? i + 10 : 8);
            _exit(gut ? 0 : 1);
        }
        da += k[i] > 0;
    }
    int gut = 1;
    for (int s = 0; s < 4; s++) gut &= ist(p, s, 8);
    close(los[0]);
    close(los[1]);
    for (int i = 0; i < N; i++) {
        int st = 1;
        if (k[i] > 0 && (waitpid(k[i], &st, 0) != k[i] || st)) falsch++;
    }
    check(da == N && gut && falsch == 0, "%d Prozesse zugleich ueber denselben Seiten (%d gestartet, %d falsch)", N, da, falsch);
    munmap(p, 4 * SEITE);
}

static int schreibt_teil(struct paar *k, void *arg) {
    volatile char *p = arg;
    weiter(k);
    dran(k);
    for (long i = 0; i < 25 * MB; i += SEITE) p[i] = 1;
    weiter(k);
    dran(k);
    return 0;
}

static void speicher(void) {
    long vorher = frei_kb();
    char *p = mmap(NULL, 100 * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(p, 5, 100 * MB);
    long voll = frei_kb();
    struct paar k;
    paar_neu(&k, schreibt_teil, p);
    dran(&k);
    long geteilt = frei_kb();
    weiter(&k);
    dran(&k);
    long teil = frei_kb();
    weiter(&k);
    ende(&k);
    long danach = frei_kb();
    printf("       (frei: vorher %ld, 100 MiB belegt %ld, nach fork %ld, Kind schrieb 25 MiB %ld, danach %ld KiB)\n", vorher, voll, geteilt, teil, danach);
    if (access("/proc/ultar/gruppen", R_OK) == 0) {
        check(voll - geteilt < 6 * 1024, "fork eines Prozesses mit 100 MiB kostet %ld KiB", voll - geteilt);
        check(geteilt - teil > 24 * 1024 && geteilt - teil < 30 * 1024, "25 MiB geschrieben kosten 25 MiB (%ld KiB)", geteilt - teil);
        check(voll - danach < 2 * 1024, "nach dem Ende des Kindes ist alles wieder da (%ld KiB fehlen)", voll - danach);
    }
    munmap(p, 100 * MB);
    /* more than half of the free memory: a copy of it would not fit */
    long mb = frei_kb() / 1024 * 6 / 10;
    if (mb > 2048) mb = 2048;
    p = mmap(NULL, mb * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (long i = 0; i < mb * MB; i += SEITE) p[i] = (char)(i >> 12);
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        int gut = 1;
        for (long i = 0; i < mb * MB; i += 997 * SEITE) gut &= p[i] == (char)(i >> 12);
        p[0] = 99;
        _exit(gut ? 0 : 1);
    }
    int st = 1;
    struct rusage u = {0};
    int e = errno;
    if (c > 0) wait4(c, &st, 0, &u);
    check(c > 0 && st == 0 && p[0] == 0, "fork eines Prozesses, der 60 %% des freien Speichers haelt (%ld MiB): %s", mb, c < 0 ? strerror(e) : "geht");
    check(c < 0 || u.ru_maxrss >= mb * 1024, "ru_maxrss des Kindes zaehlt die geteilten Seiten (%ld KiB)", u.ru_maxrss);
    munmap(p, mb * MB);
}

#define GRUPPE "/sys/fs/cgroup/apps/forktest"

static int setze(const char *datei, const char *wert) {
    int fd = open(datei, O_WRONLY);
    int r = fd >= 0 && write(fd, wert, strlen(wert)) == (ssize_t)strlen(wert);
    if (fd >= 0) close(fd);
    return r;
}

/* in the full group: a page for the bytes of a pipe cannot be had, and the bytes are still there afterwards */
static int rohr_bleibt(unsigned char *p) {
    int a[2], null = open("/dev/zero", O_RDONLY);
    char b[100];
    memset(b, 'd', sizeof b);
    if (pipe2(a, O_NONBLOCK) || write(a[1], b, sizeof b) != sizeof b) return 1;
    long n = 0, ziel = 14 * 256 - 1;
    while (n < ziel && read(null, p + n * SEITE, SEITE) == SEITE) n++;
    long r = read(a[0], p + ziel * SEITE, sizeof b);
    int e = errno;
    munmap(p, 64 * SEITE);
    long s = read(a[0], p + ziel * SEITE, sizeof b);
    return n < ziel && r == -1 && e == ENOMEM && s == sizeof b && p[ziel * SEITE + 99] == 'd' ? 0 : 1;
}

/* in a group of 24 MiB with 14 MiB in use: the copy of all of it does not fit */
static int druck_kind(struct paar *k, void *arg) {
    (void)arg;
    if (!setze(GRUPPE "/cgroup.procs", "0")) return 20;
    unsigned char *p = feld(14 * 256, 9);
    if (!setze(GRUPPE "/memory.max", "24M")) return 21;
    int st = 0, r = 0;
    for (int runde = 0; runde < 3; runde++) {
        pid_t c = fork();
        if (c == 0) {
            for (long i = 0; i < 14 * 256; i++) fuelle(p, i, 10);
            _exit(0);
        }
        if (waitpid(c, &st, 0) != c || !WIFSIGNALED(st) || WTERMSIG(st) != 9) r |= 1; /* ended for its memory */
        c = fork();
        if (c == 0) {
            /* the same through the kernel's own writes: what fits (a short count), then an error, not an end */
            int fd = open("/dev/zero", O_RDONLY);
            long da = 0, n = 0;
            while (da < 14 * MB && (n = read(fd, p + da, MB)) > 0) da += n;
            _exit(da < 14 * MB && n == -1 && errno == ENOMEM ? 0 : 1);
        }
        if (waitpid(c, &st, 0) != c || st != 0) r |= 2;
        c = fork();
        if (c == 0) _exit(rohr_bleibt(p));
        if (waitpid(c, &st, 0) != c || st != 0) r |= 8;
        for (long i = 0; i < 14 * 256; i++)
            if (!ist(p, i, 9)) r |= 4;
    }
    weiter(k);
    return r;
}

static void druck(void) {
    if (access("/proc/ultar/gruppen", R_OK)) return;
    mkdir(GRUPPE, 0755);
    struct paar k;
    paar_neu(&k, druck_kind, NULL);
    dran(&k);
    int r = ende(&k);
    check(r >= 0 && !(r & 1), "ein Kind, dessen Kopien nicht in die Gruppe passen, endet mit Signal 9 (%d)", r);
    check(r >= 0 && !(r & 2), "schreibt der Kern fuer das Kind, meldet der Aufruf ENOMEM (%d)", r);
    check(r >= 0 && !(r & 8), "ein Rohr verliert nichts, wenn der Leser keine Seite bekommt (%d)", r);
    check(r >= 0 && !(r & 4), "der Elternprozess in der vollen Gruppe behaelt seine Daten (%d)", r);
    check(zahl(GRUPPE "/memory.current", "") == 0, "die Gruppe haelt danach nichts mehr (%ld)", zahl(GRUPPE "/memory.current", ""));
    check(rmdir(GRUPPE) == 0, "die Gruppe laesst sich entfernen");
}

/* a process outlives the group whose pages it shares: they stay counted there until it lets go of them */
static int umzug_kind(struct paar *k, void *arg) {
    if (!setze(GRUPPE "/cgroup.procs", "0")) return 20;
    unsigned char *p = feld(256, 12);
    pid_t c = fork();
    if (c == 0) {
        if (!setze("/sys/fs/cgroup/session/cgroup.procs", "0")) _exit(22);
        weiter(k);
        dran(k);
        int gut = 1;
        for (long i = 0; i < 256; i++) gut &= ist(p, i, 12);
        *(volatile int *)arg = gut;
        _exit(0);
    }
    return 0;
}

static void umzug(void) {
    if (access("/proc/ultar/gruppen", R_OK)) return;
    long vorher = zahl("/proc/ultar/gruppen", "reste "); /* (what the start of the machine left) */
    mkdir(GRUPPE, 0755);
    volatile int *gut = mmap(NULL, SEITE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    struct paar k;
    paar_neu(&k, umzug_kind, (void *)gut);
    dran(&k);
    int st;
    waitpid(k.kind, &st, 0);
    long rest = zahl(GRUPPE "/memory.current", "");
    check(rest >= 1 << 20, "geteilte Seiten bleiben bei der Gruppe, die sie belegt hat (%ld Bytes)", rest);
    check(rmdir(GRUPPE) == 0, "sie laesst sich trotzdem entfernen");
    weiter(&k);
    for (int i = 0; i < 100 && !*gut; i++) usleep(20000);
    usleep(50000);
    check(*gut, "der letzte Prozess liest sie danach richtig");
    long nachher = zahl("/proc/ultar/gruppen", "reste ");
    check(nachher <= vorher, "nach seinem Ende bleibt von der Gruppe nichts (%ld, vorher %ld)", nachher, vorher);
    close(k.in);
    close(k.out);
    munmap((void *)gut, SEITE);
}

/* ------------------------------------------------------------------ time */

static int haelt(struct paar *k, void *arg) {
    (void)arg;
    weiter(k);
    dran(k);
    return 0;
}

static void messen(long mb) {
    char *p = mmap(NULL, mb * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) exit(2);
    long t0 = now_us();
    for (long i = 0; i < mb * MB; i += SEITE) p[i] = 1;
    long belegen = now_us() - t0;
    long gabel = 0, ganz = 0;
    for (int r = 0; r < 5; r++) {
        t0 = now_us();
        pid_t c = fork();
        if (c == 0) _exit(0);
        long t1 = now_us();
        if (c < 0) {
            printf("FORKTEST-MESSUNG: %ld MiB: fork: %s (frei %ld MiB)\n", mb, strerror(errno), frei_kb() >> 10);
            return;
        }
        waitpid(c, NULL, 0);
        long t2 = now_us();
        if (r == 0 || t1 - t0 < gabel) gabel = t1 - t0;
        if (r == 0 || t2 - t0 < ganz) ganz = t2 - t0;
    }
    t0 = now_us();
    for (long i = 0; i < mb * MB; i += SEITE) p[i] = 2;
    long allein = now_us() - t0;
    struct paar k;
    paar_neu(&k, haelt, NULL);
    dran(&k);
    long teil = mb < 100 ? mb : 100;
    t0 = now_us();
    for (long i = 0; i < teil * MB; i += SEITE) p[i] = 3;
    long kopie = now_us() - t0;
    weiter(&k);
    ende(&k);
    long s = mb * 256;
    printf("FORKTEST-MESSUNG: %ld MiB: fork %ld us, mit Ende des Kindes %ld us; je Seite: erstes Belegen %ld ns, Schreiben nach dem Ende des Kindes %ld ns, mit Kopie %ld ns\n", mb, gabel, ganz,
           belegen * 1000 / s, allein * 1000 / s, kopie * 1000 / (teil * 256));
}

int main(int argc, char **argv) {
    if (argc > 2 && !strcmp(argv[1], "messen")) {
        messen(atol(argv[2]));
        return 0;
    }
    if (argc > 1 && !strcmp(argv[1], "nichts")) return 7;
    long fehl = zahl("/proc/ultar/gruppen", "notvorrat"), frei = frei_kb();
    getrennt();
    verschachtelt();
    aufrufe();
    signale();
    rechte();
    abbildungen();
    dateien();
    futexe();
    faeden();
    viele();
    speicher();
    druck();
    umzug();
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        execl("/proc/self/exe", "forktest", "nichts", (char *)NULL);
        _exit(1);
    }
    int st = 0;
    waitpid(c, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 7, "fork und execve");
    if (fehl >= 0) {
        long jetzt = frei_kb();
        for (int i = 0; i < 50 && frei - jetzt > 4096; i++) {
            usleep(100000);
            jetzt = frei_kb();
        }
        check(frei - jetzt <= 4096, "am Ende fehlt kein Speicher (vorher %ld, jetzt %ld KiB)", frei, jetzt);
        char z[400];
        FILE *f = fopen("/proc/ultar/gruppen", "r");
        while (f && fgets(z, sizeof z, f)) {
            if (!strncmp(z, "notvorrat", 9)) check(strstr(z, "fehlfreigaben 0\n") != NULL, "keine Seite zweimal freigegeben (%.*s)", (int)strcspn(z, "\n"), z);
            if (!strncmp(z, "fork-seiten", 11)) printf("       (%.*s)\n", (int)strcspn(z, "\n"), z);
        }
        if (f) fclose(f);
    }
    if (fehler) printf("FORKTEST: %d FEHLER\n", fehler);
    else printf("FORKTEST: ALLES OK\n");
    return fehler ? 1 : 0;
}
