/* schutztest: mprotect of the Ultar kernel – page rights change for mapped and reserved pages, a copy
 * of a file below a noexec mount never becomes executable. Processor protection: SMEP and SMAP must be on,
 * a deliberate violation of each is caught by the kernel (schutzprobe.rs), and no kernel page is writable
 * and executable at once (w+x-seiten 0 in /proc/ultar/sicherheit). A JIT's code heap: the own memfd becomes
 * executable read-only, never writable and executable at once, never another process's (OFFEN-PLAN 3.22). */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <sched.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fails;

static void check(const char *name, int ok) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", name);
    if (!ok) fails++;
}

/* runs fn in a child: 0 when it ended normally, else the signal that ended it */
static int in_child(void (*fn)(void *), void *arg) {
    pid_t c = fork();
    if (c == 0) {
        fn(arg);
        _exit(0);
    }
    int st = 0;
    waitpid(c, &st, 0);
    return WIFSIGNALED(st) ? WTERMSIG(st) : 0;
}

#define PR_ULTAR_RIGHTS_DROP 0x554c5201

/* ---- Prozessor-Schutz: die Übersicht /proc/ultar/cpu-schutz nennt jede Maßnahme mit Zustand */
static void cpu_schutz(void) {
    static const char *namen[] = {"smep", "smap", "umip", "nx", "wp", "kpti", "spectre-v2-kern", "bhi", "ibpb",
                                  "rsb-fuellen", "stibp", "swapgs-lfence", "verw-mds", "ssbd", "gds", "amd-retbleed-srso"};
    char buf[4096];
    int fd = open("/proc/ultar/cpu-schutz", O_RDONLY);
    ssize_t n = fd >= 0 ? read(fd, buf, sizeof buf - 1) : -1;
    if (fd >= 0) close(fd);
    check("/proc/ultar/cpu-schutz lesbar", n > 0);
    if (n <= 0) return;
    buf[n] = 0;
    fputs(buf, stdout);
    int alle = 1;
    for (unsigned i = 0; i < sizeof namen / sizeof *namen; i++) {
        char such[40];
        snprintf(such, sizeof such, "\n%s ", namen[i]);
        char *z = strstr(buf, such);
        if (z) z++;
        const char *rest = z ? z + strlen(namen[i]) : NULL;
        while (rest && *rest == ' ') rest++;
        if (!rest || !(strncmp(rest, "an ", 3) == 0 || strncmp(rest, "nicht noetig ", 13) == 0 || strncmp(rest, "aus ", 4) == 0 ||
                       strncmp(rest, "UNGESCHUETZT ", 13) == 0 || strncmp(rest, "UNGEKLAERT ", 11) == 0)) {
            printf("       fehlt oder ohne Zustand: %s\n", namen[i]);
            alle = 0;
        }
    }
    check("cpu-schutz: jede Maßnahme mit Zustand", alle);
    check("cpu-schutz: Zahl der Lücken", strstr(buf, "luecken ") != NULL);
    check("cpu-schutz: wp und nx an", strstr(buf, "wp                 an") && strstr(buf, "nx                 an"));
    /* SMEP und SMAP sind Pflicht (Plan 3.4, K-06): die Kern-CI startet QEMU mit -cpu max,+smep,+smap */
    check("cpu-schutz: smep an (Pflicht)", strstr(buf, "\nsmep               an ") != NULL);
    check("cpu-schutz: smap an (Pflicht)", strstr(buf, "\nsmap               an ") != NULL);
}

/* ---- W^X ohne Ausnahmen (Plan 3.3, K-04): der Kern durchläuft die Seitentabellen (eigene, KPTI-Vorlage,
   dieser Adressraum und seine Benutzer-Sicht) und zählt Kernseiten, die zugleich beschreibbar und ausführbar sind */
static void wx_zaehlen(void) {
    char buf[4096];
    int fd = open("/proc/ultar/sicherheit", O_RDONLY);
    ssize_t n = fd >= 0 ? read(fd, buf, sizeof buf - 1) : -1;
    if (fd >= 0) close(fd);
    check("/proc/ultar/sicherheit lesbar", n > 0);
    if (n <= 0) return;
    buf[n] = 0;
    char *z = strstr(buf, "w+x-seiten ");
    char *ende = z ? strchr(z, '\n') : NULL;
    if (z) printf("       %.*s\n", ende ? (int)(ende - z) : 80, z);
    check("w^x: 0 Seiten beschreibbar und ausfuehrbar, keine ausfuehrbare Seite ausserhalb des Kernabbilds",
          strstr(buf, "w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;") != NULL);
    check("w^x: Selbstpruefung ok", strstr(buf, "pruefung ok)") != NULL);
}

/* ---- SMAP/SMEP-Verstöße mit Absicht (Plan 3.4): der Kern liest eine Benutzerseite ohne stac bzw. springt in
   eine ausführbare Benutzerseite. Mit Schutz fängt er den Seitenfehler, meldet ihn und läuft weiter (Ergebnis 1);
   ohne SMAP gelingt das Lesen (0), ohne SMEP verweigert er den Sprung (ENODEV) – beides rot. */
static void call(void *p);
static void write_to(void *p);
#define PR_ULTAR_PROBE_SMAP 0x554c5220
#define PR_ULTAR_PROBE_SMEP 0x554c5221
static void smap_smep(void) {
    char *p = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check("Probe: Seite angelegt", p != MAP_FAILED);
    if (p == MAP_FAILED) return;
    p[0] = (char)0xc3; /* ret */
    errno = 0;
    long r = syscall(SYS_prctl, PR_ULTAR_PROBE_SMAP, (unsigned long)p, 0, 0, 0);
    printf("       smap-probe: %ld (errno %d)\n", r, r < 0 ? errno : 0);
    check("SMAP: Kern liest Benutzerseite ohne stac -> Seitenfehler gefangen und gemeldet", r == 1);
    errno = 0;
    r = syscall(SYS_prctl, PR_ULTAR_PROBE_SMEP, (unsigned long)p, 0, 0, 0);
    check("SMEP-Probe auf nicht ausfuehrbare Seite -> EFAULT (kein NX-Fehler als SMEP gezaehlt)", r == -1 && errno == EFAULT);
    check("Probe: mprotect(RX), Benutzer fuehrt aus", mprotect(p, 4096, PROT_READ | PROT_EXEC) == 0 && in_child(call, p) == 0);
    errno = 0;
    r = syscall(SYS_prctl, PR_ULTAR_PROBE_SMEP, (unsigned long)p, 0, 0, 0);
    printf("       smep-probe: %ld (errno %d)\n", r, r < 0 ? errno : 0);
    check("SMEP: Kern springt in Benutzerseite -> Seitenfehler gefangen und gemeldet", r == 1);
    munmap(p, 4096);
    errno = 0;
    r = syscall(SYS_prctl, PR_ULTAR_PROBE_SMAP, (unsigned long)p, 0, 0, 0);
    check("Probe auf nicht abgebildete Seite -> EFAULT", r == -1 && errno == EFAULT);
    check("System laeuft nach den Verstoessen weiter (Kind laeuft und endet)", getpid() > 0 && in_child(write_to, &(char){0}) == 0);
}

/* ---- KPTI: /proc/ultar/kpti prüft die Benutzer-Sicht dieses Prozesses (kpti.rs). Ist KPTI an,
   bildet sie keine Kernseite außerhalb des Kern-Anteils ab (Eintrittscode, IDT/GDT/TSS, Stapel und
   Daten je Kern), und Kerncode, Kern-Tabelle, Halde, Kernstapel und die eigene Kern-Tabelle sind
   dort nicht abgebildet, in der Kern-Sicht aber schon. Dazu die grobe Dauer eines Systemaufrufs. */
static int kpti_an;
static void kpti_lesen(const char *wann) {
    char buf[4096];
    int fd = open("/proc/ultar/kpti", O_RDONLY);
    ssize_t n = fd >= 0 ? read(fd, buf, sizeof buf - 1) : -1;
    if (fd >= 0) close(fd);
    check("/proc/ultar/kpti lesbar", n > 0);
    if (n <= 0) return;
    buf[n] = 0;
    printf("[%s]\n%s", wann, buf);
    kpti_an = strncmp(buf, "kpti an\n", 8) == 0;
    if (!kpti_an) {
        check("kpti aus: nicht noetig (kein Meltdown, kein Schalter)", strstr(buf, "noetig nein") != NULL);
        return;
    }
    check("kpti: Benutzer-Sicht ohne fremde Kernseiten", strstr(buf, "fremde-kernseiten 0\n") != NULL);
    static const char *nicht[] = {"kern-code", "kern-tabelle", "kern-halde", "kernstapel", "adressraum-tabelle"};
    for (unsigned i = 0; i < sizeof nicht / sizeof *nicht; i++) {
        char such[80], name[80];
        snprintf(such, sizeof such, "probe %s ", nicht[i]);
        char *z = strstr(buf, such);
        snprintf(name, sizeof name, "kpti: %s in der Benutzer-Sicht nicht abgebildet, in der Kern-Sicht schon", nicht[i]);
        char *ende = z ? strchr(z, '\n') : NULL;
        char *treffer = z ? strstr(z, "benutzer-sicht nicht-abgebildet kern-sicht abgebildet") : NULL;
        check(name, treffer && ende && treffer < ende);
    }
    check("kpti: Eintrittscode und -stapel in der Benutzer-Sicht abgebildet",
          strstr(buf, "probe eintritt-code") && strstr(buf, "probe eintrittsstapel") && strstr(buf, "selbstpruefung ok\n"));
}

static void *kpti_faden(void *a) {
    (void)a;
    for (int i = 0; i < 20000; i++) syscall(SYS_getppid);
    return NULL;
}

static void kpti(void) {
    kpti_lesen("vor");
    /* mehr Benutzerseiten, Fäden und ein Kind: die Sicht bleibt sauber */
    size_t len = 64 << 20;
    char *p = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (size_t o = 0; p != MAP_FAILED && o < len; o += 4096) p[o] = 1;
    /* MAP_32BIT: in einem niedrigen Fenster (unter 2 GiB): dort mischt eine Tabelle Kern- und Benutzereinträge,
       die Benutzer-Sicht hat davon einen eigenen Schatten (paging.rs `leaf`) */
    char *lo = mmap(NULL, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_32BIT, -1, 0);
    check("kpti: mmap im niedrigen Fenster", lo != MAP_FAILED && (unsigned long)lo < 0x80000000UL);
    if (lo != MAP_FAILED) memset(lo, 2, 1 << 20);
    pthread_t t[2];
    for (int i = 0; i < 2; i++) pthread_create(&t[i], NULL, kpti_faden, NULL);
    for (int i = 0; i < 2; i++) pthread_join(t[i], NULL);
    pid_t c = fork();
    if (c == 0) {
        int ok = lo == MAP_FAILED || (lo[100] == 2 && (lo[200] = 3) == 3);
        _exit(ok ? 0 : 1);
    }
    int st = -1;
    check("kpti: fork, Kind liest und schreibt im niedrigen Fenster", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    if (lo != MAP_FAILED) check("kpti: Elternseite nach fork unverändert", lo[200] == 2);
    if (p != MAP_FAILED) check("kpti: munmap", munmap(p, len) == 0);
    if (lo != MAP_FAILED) munmap(lo, 1 << 20);
    kpti_lesen("nach mmap, Faeden, fork, munmap");
    /* Dauer eines Systemaufrufs (getppid), grob */
    struct timespec a, b;
    long runden = 200000;
    clock_gettime(CLOCK_MONOTONIC, &a);
    for (long i = 0; i < runden; i++) syscall(SYS_getppid);
    clock_gettime(CLOCK_MONOTONIC, &b);
    long ns = (b.tv_sec - a.tv_sec) * 1000000000L + (b.tv_nsec - a.tv_nsec);
    printf("SYSCALL-LATENZ: %ld ns je getppid (kpti %s, %ld Runden)\n", ns / runden, kpti_an ? "an" : "aus", runden);
}

/* ---- Grenzen (setrlimit/prlimit): jede in einem Kind, das danach endet */
static int kind(void (*fn)(void)) {
    pid_t c = fork();
    if (c == 0) {
        fn();
        _exit(0);
    }
    int st = 0;
    waitpid(c, &st, 0);
    return WIFSIGNALED(st) ? 1000 + WTERMSIG(st) : WEXITSTATUS(st);
}

static void g_nofile(void) {
    struct rlimit r = {16, 32};
    if (setrlimit(RLIMIT_NOFILE, &r) != 0) _exit(1);
    struct rlimit g;
    if (getrlimit(RLIMIT_NOFILE, &g) != 0 || g.rlim_cur != 16 || g.rlim_max != 32) _exit(2);
    int last = -1;
    for (int i = 0; i < 40; i++) {
        int d = dup(0);
        if (d < 0) break;
        last = d;
    }
    if (last < 0 || last > 15 || errno != EMFILE) _exit(3);
    errno = 0;
    if (dup2(0, 20) != -1 || errno != EBADF) _exit(4);
    errno = 0;
    if (fcntl(0, F_DUPFD, 20) != -1 || errno != EINVAL) _exit(5);
    r.rlim_cur = 64;
    errno = 0;
    if (setrlimit(RLIMIT_NOFILE, &r) != -1 || errno != EINVAL) _exit(6); /* weich über hart */
    /* ohne MANAGE_GROUPS: senken geht, heben nicht */
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    r.rlim_cur = 16, r.rlim_max = 24;
    if (setrlimit(RLIMIT_NOFILE, &r) != 0) _exit(7);
    r.rlim_max = 32;
    errno = 0;
    if (setrlimit(RLIMIT_NOFILE, &r) != -1 || errno != EPERM) _exit(8);
}

static void g_as(void) {
    struct rlimit r = {64u << 20, 64u << 20};
    /* der Adressraum dieses kleinen Programms ist weit unter 64 MiB */
    if (setrlimit(RLIMIT_AS, &r) != 0) _exit(1);
    void *a = mmap(NULL, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (a == MAP_FAILED) _exit(2);
    errno = 0;
    void *b = mmap(NULL, 128u << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (b != MAP_FAILED || errno != ENOMEM) _exit(3);
    if (sbrk(128 << 20) != (void *)-1) _exit(4);
}

static void g_nproc(void) {
    /* als gewöhnlicher Benutzer ohne Rechte: ein Faden (dieser) zählt, mehr als einer ist nicht erlaubt */
    if (setgid(4711) != 0 || setuid(4711) != 0) _exit(1);
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0); /* MANAGE_GROUPS nähme von der Grenze aus */
    struct rlimit r = {1, 2};
    if (setrlimit(RLIMIT_NPROC, &r) != 0) _exit(2);
    errno = 0;
    pid_t c = fork();
    if (c == 0) _exit(0);
    if (c > 0) {
        waitpid(c, NULL, 0);
        _exit(3);
    }
    if (errno != EAGAIN) _exit(4);
    /* der weiche Wert darf bis zum harten steigen (ohne Recht) */
    r.rlim_cur = 2;
    if (setrlimit(RLIMIT_NPROC, &r) != 0) _exit(5);
    c = fork();
    if (c == 0) _exit(0);
    if (c < 0 || waitpid(c, NULL, 0) != c) _exit(6);
}

static void g_cpu(void) {
    struct rlimit r = {1, 3};
    if (setrlimit(RLIMIT_CPU, &r) != 0) _exit(1);
    for (volatile unsigned long i = 0;; i++) {
    }
}

static volatile int xcpu;
static void bei_xcpu(int s) { (void)s, xcpu++; }
static void g_cpu_hart(void) {
    signal(SIGXCPU, bei_xcpu);
    struct rlimit r = {1, 2};
    if (setrlimit(RLIMIT_CPU, &r) != 0) _exit(1);
    for (volatile unsigned long i = 0;; i++) {
    }
}

static void g_fsize(void) {
    signal(SIGXFSZ, SIG_IGN);
    struct rlimit r = {1000, 1000};
    if (setrlimit(RLIMIT_FSIZE, &r) != 0) _exit(1);
    int fd = open("/tmp/schutztest-fsize", O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) _exit(2);
    static char b[1500];
    ssize_t n = write(fd, b, sizeof b);
    errno = 0;
    ssize_t m = write(fd, b, 10);
    int e = errno;
    close(fd);
    unlink("/tmp/schutztest-fsize");
    if (n != 1000) _exit(3);
    if (m != -1 || e != EFBIG) _exit(4);
}

static int tief(int n) {
    volatile char b[4096];
    b[0] = (char)n;
    return n ? tief(n - 1) + b[0] : 0;
}
static void g_stack_klein(void) {
    struct rlimit r = {512 << 10, RLIM_INFINITY};
    if (setrlimit(RLIMIT_STACK, &r) != 0) _exit(1);
    tief(400); /* 1,6 MiB */
}
static void g_stack_normal(void) { tief(400); }

static void g_prlimit_fremd(void) {
    /* ein Kind wartet; der Vater senkt dessen Grenze, das Kind liest sie */
    int p[2];
    if (pipe(p) != 0) _exit(1);
    pid_t c = fork();
    if (c == 0) {
        char x;
        if (read(p[0], &x, 1) != 1) _exit(5);
        struct rlimit g;
        getrlimit(RLIMIT_NOFILE, &g);
        _exit(g.rlim_cur == 20 && g.rlim_max == 30 ? 0 : 1);
    }
    struct rlimit r = {20, 30}, alt;
    int ok = prlimit(c, RLIMIT_NOFILE, &r, &alt) == 0 && alt.rlim_max >= 30;
    ok = write(p[1], "x", 1) == 1 && ok;
    int st = -1;
    waitpid(c, &st, 0);
    if (!ok) _exit(2);
    if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) _exit(3);
    errno = 0;
    if (prlimit(999999, RLIMIT_NOFILE, NULL, &alt) != -1 || errno != ESRCH) _exit(4);
}

static void grenzen(void) {
    struct rlimit g;
    check("getrlimit(NOFILE): weich <= hart", getrlimit(RLIMIT_NOFILE, &g) == 0 && g.rlim_cur <= g.rlim_max && g.rlim_cur > 0);
    errno = 0;
    check("getrlimit(99) -> EINVAL", getrlimit(99, &g) == -1 && errno == EINVAL);
    check("RLIMIT_NOFILE: EMFILE an der Grenze, dup2/F_DUPFD darüber, heben nur mit Recht", kind(g_nofile) == 0);
    check("RLIMIT_AS: mmap und brk über der Grenze -> ENOMEM", kind(g_as) == 0);
    int k = kind(g_nproc);
    if (k) printf("       g_nproc: %d\n", k);
    check("RLIMIT_NPROC: fork über der Grenze -> EAGAIN", k == 0);
    check("RLIMIT_CPU: weich -> SIGXCPU", kind(g_cpu) == 1000 + SIGXCPU);
    check("RLIMIT_CPU: hart -> SIGKILL", kind(g_cpu_hart) == 1000 + SIGKILL);
    check("RLIMIT_FSIZE: gekürzt, darüber EFBIG", kind(g_fsize) == 0);
    check("RLIMIT_STACK: 512 KiB, 1,6 MiB tief -> SIGSEGV", kind(g_stack_klein) == 1000 + SIGSEGV);
    check("RLIMIT_STACK: Voreinstellung 8 MiB trägt 1,6 MiB", kind(g_stack_normal) == 0);
    check("prlimit: Grenze eines anderen Prozesses setzen, ESRCH ohne Prozess", kind(g_prlimit_fremd) == 0);
}

static void write_to(void *p) { *(volatile char *)p = 1; }
static void call(void *p) { ((void (*)(void))p)(); }

/* a thread that writes the page again and again (on another core when there is one) */
static void *writer(void *p) {
    for (volatile unsigned i = 0;; i++) *(volatile unsigned *)p = i;
    return NULL;
}

/* the main thread takes the right away while the writer runs: the writer must fault at once
 * (TLB shootdown), not go on through the translation its core cached */
static void shootdown(void *unused) {
    (void)unused;
    unsigned *p = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    pthread_t t;
    if (p == MAP_FAILED || pthread_create(&t, NULL, writer, p) != 0) _exit(2);
    unsigned before = 0;
    while ((before = *p) < 1000) sched_yield();
    mprotect(p, 4096, PROT_READ);
    /* the writer is on another core: no switch of address space flushes its TLB */
    for (long i = 0; i < 2000000000L; i++) __asm__ volatile("pause");
    _exit(0);
}

/* sendmsg with SCM_CREDENTIALS (pid, uid, gid); the result or -errno */
static int send_creds(int fd, pid_t pid, uid_t uid, gid_t gid) {
    char byte = 'x';
    struct iovec io = {&byte, 1};
    union { struct cmsghdr h; char b[CMSG_SPACE(sizeof(struct ucred))]; } c;
    memset(&c, 0, sizeof c);
    struct msghdr m = {0};
    m.msg_iov = &io, m.msg_iovlen = 1, m.msg_control = c.b, m.msg_controllen = sizeof c.b;
    struct cmsghdr *h = CMSG_FIRSTHDR(&m);
    h->cmsg_level = SOL_SOCKET, h->cmsg_type = SCM_CREDENTIALS, h->cmsg_len = CMSG_LEN(sizeof(struct ucred));
    struct ucred u = {pid, uid, gid};
    memcpy(CMSG_DATA(h), &u, sizeof u);
    return sendmsg(fd, &m, 0) == 1 ? 0 : -errno;
}

/* without the right SET_ID only the own credentials may be claimed */
static void claim_creds(void *unused) {
    (void)unused;
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0 || prctl(0x554c5201, 0x100UL, 0, 0, 0) != 0) _exit(2);
    int own = send_creds(sv[0], getpid(), getuid(), getgid());
    int other_uid = send_creds(sv[0], getpid(), getuid() + 1234, getgid());
    int other_pid = send_creds(sv[0], getpid() + 1, getuid(), getgid());
    _exit(own == 0 && other_uid == -EPERM && other_pid == -EPERM ? 0 : 1);
}

int main(void) {
    printf("SCHUTZTEST: mprotect\n");
    long pg = 4096;
    char *a = mmap(NULL, 2 * pg, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check("anonyme Seiten RW", a != MAP_FAILED);
    a[0] = 0x5a;
    check("mprotect(PROT_READ)", mprotect(a, 2 * pg, PROT_READ) == 0);
    check("lesen geht weiter", a[0] == 0x5a);
    check("schreiben -> SIGSEGV (belegte Seite)", in_child(write_to, a) == SIGSEGV);
    check("schreiben -> SIGSEGV (noch leere Seite)", in_child(write_to, a + pg) == SIGSEGV);
    check("mprotect(RW) zurück, schreiben geht", mprotect(a, 2 * pg, PROT_READ | PROT_WRITE) == 0 && in_child(write_to, a + pg) == 0);
    a[100] = (char)0xc3; /* ret */
    check("Code in RW-Seite ausführen -> SIGSEGV", in_child(call, a + 100) == SIGSEGV);
    check("mprotect(RX), ausführen geht", mprotect(a, pg, PROT_READ | PROT_EXEC) == 0 && in_child(call, a + 100) == 0);
    check("RX: schreiben -> SIGSEGV", in_child(write_to, a) == SIGSEGV);
    errno = 0;
    check("unbekannte Bits -> EINVAL", mprotect(a, pg, 0x1000) == -1 && errno == EINVAL);
    check("schiefe Adresse -> EINVAL", mprotect(a + 1, pg, PROT_READ) == -1 && errno == EINVAL);
    check("PROT_NONE: schreiben -> SIGSEGV", mprotect(a, 2 * pg, PROT_NONE) == 0 && in_child(write_to, a + pg) == SIGSEGV);
    munmap(a, 2 * pg);
    /* a copy of a file below a noexec mount (needs the right MOUNT: the test runs as root on the image) */
    /* own mount namespace: in the initial one the Ultar kernel accepts mount without effect */
    int ok = unshare(CLONE_NEWNS) == 0 && (mkdir("/tmp/nx", 0755) == 0 || errno == EEXIST);
    ok = ok && mount("tmpfs", "/tmp/nx", "tmpfs", MS_NOEXEC, NULL) == 0;
    int fd = ok ? open("/tmp/nx/f", O_RDWR | O_CREAT | O_TRUNC, 0755) : -1;
    char ret = (char)0xc3;
    ok = fd >= 0 && write(fd, &ret, 1) == 1;
    char *f = ok ? mmap(NULL, pg, PROT_READ, MAP_PRIVATE, fd, 0) : MAP_FAILED;
    if (f == MAP_FAILED) {
        printf("       (noexec-Teil übersprungen: kein eigener Namensraum)\n");
    } else {
        errno = 0;
        check("noexec-Datei: mprotect(PROT_EXEC) -> EACCES", mprotect(f, pg, PROT_READ | PROT_EXEC) == -1 && errno == EACCES);
        pid_t c = fork();
        if (c == 0) _exit(mprotect(f, pg, PROT_READ | PROT_EXEC) == -1 && errno == EACCES ? 0 : 1);
        int st = -1;
        check("noexec-Datei: auch die Kopie im Kind (fork)", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    }
    if (fd >= 0) close(fd);
    {
        /* a JIT's code heap (OFFEN-PLAN 3.22, syscall.rs sys_mprotect): the process's own memfd, written
           through a writable view, mapped read-only and made executable – never writable and executable
           at once, never the object of another process (here: the child that inherited it) */
        int m = (int)syscall(SYS_memfd_create, "jit", 0);
        int ok = m >= 0 && ftruncate(m, pg) == 0;
        char *wv = ok ? mmap(NULL, pg, PROT_READ | PROT_WRITE, MAP_SHARED, m, 0) : MAP_FAILED;
        char *xv = ok ? mmap(NULL, pg, PROT_READ, MAP_SHARED, m, 0) : MAP_FAILED;
        ok = wv != MAP_FAILED && xv != MAP_FAILED;
        if (ok) wv[0] = (char)0xc3; /* ret */
        check("JIT: eigenes memfd, lesend abgebildet -> mprotect(RX)", ok && mprotect(xv, pg, PROT_READ | PROT_EXEC) == 0);
        check("JIT: der dort geschriebene Code läuft", ok && in_child(call, xv) == 0);
        errno = 0;
        check("JIT: nie schreibbar und ausführbar zugleich (EACCES)", ok && mprotect(xv, pg, PROT_READ | PROT_WRITE | PROT_EXEC) == -1 && errno == EACCES);
        pid_t c = ok ? fork() : -1;
        if (c == 0) {
            char *cv = mmap(NULL, pg, PROT_READ, MAP_SHARED, m, 0);
            _exit(cv != MAP_FAILED && mprotect(cv, pg, PROT_READ | PROT_EXEC) == -1 && errno == EACCES ? 0 : 1);
        }
        int st = -1;
        check("JIT: das memfd eines anderen Prozesses wird nicht ausführbar (EACCES)", c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
        if (m >= 0) close(m);
    }
    check("Faden auf anderem Kern schreibt -> mprotect trifft ihn sofort (SIGSEGV)", in_child(shootdown, NULL) == SIGSEGV);
    {
        pid_t c = fork();
        if (c == 0) claim_creds(NULL);
        int st = -1;
        check("SCM_CREDENTIALS: nur die eigenen ohne SET_ID (sonst EPERM)", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    }
    errno = 0;
    check("clone(CLONE_THREAD) ohne CLONE_VM -> EINVAL", syscall(SYS_clone, 0x10000 | 0x800 | SIGCHLD, 0, 0, 0, 0) == -1 && errno == EINVAL);
    {
        /* random numbers only from the seeded kernel DRBG (zufall.rs): getrandom with and without
           GRND_NONBLOCK, unknown flags, /dev/urandom; two reads never agree */
        unsigned char r1[64], r2[64], r3[64], z[64];
        memset(z, 0, sizeof z);
        check("getrandom(64, 0) -> 64 Bytes", syscall(SYS_getrandom, r1, sizeof r1, 0) == 64 && memcmp(r1, z, 64) != 0);
        check("getrandom(GRND_NONBLOCK) -> 64 Bytes (gesaet)", syscall(SYS_getrandom, r2, sizeof r2, 1) == 64 && memcmp(r1, r2, 64) != 0);
        errno = 0;
        check("getrandom(unbekannte Flags) -> EINVAL", syscall(SYS_getrandom, r3, sizeof r3, 0x100) == -1 && errno == EINVAL);
        errno = 0;
        check("getrandom(GRND_RANDOM|GRND_INSECURE) -> EINVAL", syscall(SYS_getrandom, r3, sizeof r3, 6) == -1 && errno == EINVAL);
        int u = open("/dev/urandom", O_RDONLY);
        check("/dev/urandom liefert, anders als getrandom", u >= 0 && read(u, r3, sizeof r3) == 64 && memcmp(r3, r1, 64) != 0 && memcmp(r3, r2, 64) != 0);
        if (u >= 0) close(u);
    }
    cpu_schutz();
    wx_zaehlen();
    smap_smep();
    kpti();
    grenzen();
    printf("SCHUTZTEST: %d Fehler\n", fails);
    printf(fails ? "SCHUTZTEST: FEHLER\n" : "SCHUTZTEST: ALLES OK\n");
    return fails != 0;
}
