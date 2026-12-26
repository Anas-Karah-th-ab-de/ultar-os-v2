/* grenztest – resource groups of the Ultar kernel: limits, dynamic protection, no panic without memory.
 * One line per check ("ok" / "FEHLER"); the last line is "GRENZTEST: ALLES OK" when every check passed.
 *   grenztest            everything
 *   grenztest <section>  positiv | stuecke | grenzen | anteile | listen | reste | angriffe | dynamik
 * Runs as a program started by the kernel (group `session`, every right). */
#include "grenztest.h"

int fails;
int lost_lines, lost_errno;
unsigned char block[1 << 20], back[1 << 20];
const char *bin_dir = "/bin";

void say(const char *fmt, ...) {
    char b[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(b, sizeof b, fmt, ap);
    va_end(ap);
    if (n > (int)sizeof b - 1) n = sizeof b - 1;
    if (n > 0 && write(1, b, n) < 0) {
        /* a line that cannot be written is a failure nobody would see: counted apart, so that a cell can say
         * so through its exit status (`cell_status`; HW-8d7b36cb E3: one failure without a FEHLER line) */
        fails++;
        if (!lost_lines++) lost_errno = errno;
    }
}

const char *pf(const char *fmt, ...) {
    static char bufs[4][256];
    static int next;
    char *b = bufs[next++ & 3];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(b, sizeof bufs[0], fmt, ap);
    va_end(ap);
    return b;
}

void check(const char *name, int ok) {
    if (!ok) fails++;
    say("%s %s\n", ok ? "ok    " : "FEHLER", name);
}

void denied(const char *name, long r, int want) {
    int e = errno;
    int ok = r == -1 && e == want;
    if (!ok) fails++;
    say("%s %s -> %s\n", ok ? "ok    " : "FEHLER", name, r == -1 ? strerror(e) : "angenommen");
}

static int slurp(const char *path, char *buf, size_t size) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    size_t n = 0;
    for (;;) {
        ssize_t r = read(fd, buf + n, size - 1 - n);
        if (r <= 0) break;
        n += r;
    }
    close(fd);
    buf[n] = 0;
    return (int)n;
}

long num_at(const char *path) {
    char b[128];
    if (slurp(path, b, sizeof b) < 0) return -1;
    if (!strncmp(b, "max", 3)) return -2;
    return strtol(b, NULL, 10);
}

long keyed_num(const char *path, const char *key) {
    static char b[16384];
    if (slurp(path, b, sizeof b) < 0) return -1;
    size_t k = strlen(key);
    for (char *p = b; (p = strstr(p, key)); p += k) {
        if ((p == b || p[-1] == '\n' || p[-1] == ' ') && p[k] == ' ') return strtol(p + k, NULL, 10);
    }
    return -1;
}

int put_text(const char *path, const char *text) {
    int fd = open(path, O_WRONLY);
    if (fd < 0) return -errno;
    ssize_t r = write(fd, text, strlen(text));
    int e = errno;
    close(fd);
    return r < 0 ? -e : 0;
}

long free_kb(void) {
    return keyed_num("/proc/meminfo", "MemFree:");
}

long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

void nap_ms(long ms) {
    struct timespec t = {ms / 1000, ms % 1000 * 1000000};
    nanosleep(&t, NULL);
}

char *eat(long mb) {
    char *p = mmap(NULL, mb * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) return NULL;
    for (long i = 0; i < mb * MB; i += 4096) p[i] = (char)(i >> 12) | 1;
    return p;
}

int wait_ms(pid_t pid, int *status, long ms) {
    long end = now_ms() + ms;
    for (;;) {
        pid_t r = waitpid(pid, status, WNOHANG);
        if (r == pid) return 1;
        if (r < 0 || now_ms() > end) return 0;
        nap_ms(10);
    }
}

pid_t cell(int (*fn)(long), long arg) {
    pid_t c = syscall(SYS_clone, CLONE_NEWNS | CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) {
        /* the cell counts its own failures: with the parent's count it reported status 1 for a failure that
         * was the parent's (device report HW-5f70e717 E3: "Status 1" and no FEHLER line of the cell) */
        fails = lost_lines = 0;
        int r = fn(arg);
        /* 64 + errno: a check failed and lines were lost - its FEHLER line may be one of them */
        _exit(r == 1 && lost_lines ? (lost_errno & 0x3f) + 64 : r);
    }
    return c;
}

void cell_status(const char *name, int st) {
    if (!WIFEXITED(st) || WEXITSTATUS(st) == 0 || WEXITSTATUS(st) == 255) return;
    int code = WEXITSTATUS(st);
    if (code >= 64 && code < 128)
        check(pf("%s: Zeilen gingen verloren (write: %s) - der Fehler darin ist nicht zu sehen", name, strerror(code - 64)), 0);
    else
        check(pf("%s: darin schlug eine Prüfung fehl (Status %d, FEHLER-Zeilen darüber)", name, code), 0);
}

int grab(int fd, long mb) {
    return mmap(NULL, mb * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0) != MAP_FAILED;
}

long first_piece;
long grab_until_refused(int fd, long limit) {
    long mb = 0, piece = limit;
    while (mb < limit) {
        long cap = first_piece ? first_piece : free_kb() / 1024 / 16;
        if (piece > cap) piece = cap > 0 ? cap : 1;
        if (piece > limit - mb) piece = limit - mb;
        if (grab(fd, piece)) mb += piece;
        else if (piece > 1) piece /= 2;
        else break;
    }
    return mb;
}

int enter_root(const char *small) {
    mkdir("/tmp", 0755);
    int ok = mount("tmpfs", "/tmp", "tmpfs", 0, NULL) == 0;
    ok = ok && mkdir("/tmp/w", 0755) == 0 && mount("tmpfs", "/tmp/w", "tmpfs", 0, NULL) == 0;
    ok = ok && mkdir("/tmp/w/alt", 0755) == 0 && mkdir("/tmp/w/bin", 0755) == 0 && mkdir("/tmp/w/proc", 0755) == 0 && mkdir("/tmp/w/dev", 0755) == 0 && mkdir("/tmp/w/tmp", 0755) == 0;
    ok = ok && mount(bin_dir, "/tmp/w/bin", NULL, MS_BIND | MS_RDONLY, NULL) == 0;
    if (small) ok = ok && mkdir("/tmp/w/klein", 0755) == 0 && mount("tmpfs", "/tmp/w/klein", "tmpfs", 0, small) == 0;
    ok = ok && syscall(SYS_pivot_root, "/tmp/w", "/tmp/w/alt") == 0 && chdir("/") == 0;
    ok = ok && umount2("/alt", MNT_DETACH) == 0;
    ok = ok && mount("proc", "/proc", "proc", 0, NULL) == 0 && mount("dev", "/dev", "devtmpfs", 0, NULL) == 0;
    /* every right, including ones this program does not know yet */
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    return ok && prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0) == 0;
}

long group_mem(const char *group) {
    return num_at(pf(CG "%s/memory.current", group));
}

/* prints the line of `path` that starts with `key` (in brackets, as a note) */
void say_line(const char *path, const char *key) {
    static char t[16384];
    if (slurp(path, t, sizeof t) < 0) return;
    char *l = strstr(t, key), *e = l ? strchr(l, '\n') : NULL;
    if (e) *e = 0;
    if (l) say("       (%s)\n", l);
}

int settled(long base) {
    /* 3 s, and 1 s more per GiB still charged: the tmpfs attack leaves up to 8 GiB on a machine with
     * much memory, freeing them takes longer than in a small test machine (HW-3 E3) */
    long t0 = now_ms(), charged = group_mem("/cells") - base;
    long wait = 3000 + (charged > 0 ? charged >> 30 : 0) * 1000;
    long end = t0 + (wait > 60000 ? 60000 : wait);
    for (;;) {
        long cells = group_mem("/cells"), left = keyed_num("/proc/ultar/gruppen", "reste");
        if (cells == base && left == 0) {
            if (now_ms() - t0 > 1000) say("       (frei nach %ld ms, %ld MiB waren noch belegt)\n", now_ms() - t0, charged >> 20);
            return 1;
        }
        if (now_ms() > end) {
            say("       (cells: %ld statt %ld Bytes, entfernte Gruppen mit Rest: %ld)\n", cells, base, left);
            /* which count holds each of them (OFFEN-PLAN 3.24) */
            say_line("/proc/ultar/gruppen", "reste-liste");
            return 0;
        }
        nap_ms(20);
    }
}

/* the ext4 metadata cache (at most 4 MiB, each block with its 16-byte heap header) is the kernel's since its
 * blocks are no longer charged to the reader (HW-9 E3), and it fills while the tests read files on a machine
 * with an ext4 root: not memory the kernel kept by mistake */
static long ext4_cache(void) {
    long n = keyed_num("/proc/ultar/ext4", "eintraege"), bytes = keyed_num("/proc/ultar/ext4", "bytes");
    return n < 0 || bytes < 0 ? 0 : bytes + 16 * n;
}

/* likewise the checked blocks of a verified system partition (at most 8192, and 512 of its hash tree): the kernel's
 * since 2026-12-25, before they stayed with the group of whoever read them first */
static long verity_cache(void) {
    long data = keyed_num("/proc/ultar/verity", "datenspeicher_bloecke"), hashes = keyed_num("/proc/ultar/verity", "hashbloecke_gelesen");
    return data < 0 || hashes < 0 ? 0 : (data + (hashes < 512 ? hashes : 512)) * (4096 + 16);
}

/* bytes charged to the kernel itself: everything minus the four branches */
static long kernel_own(void) {
    return group_mem("") - group_mem("/system") - group_mem("/session") - group_mem("/apps") - group_mem("/cells") - ext4_cache() - verity_cache();
}

/* a branch at the end: empty if it was empty, else (the apps of an installed system) about as before */
static int as_before(long before, long now) {
    return before == 0 ? now == 0 : now <= before + 65536;
}

int normal_program_runs(void) {
    pid_t c = fork();
    if (c == 0) {
        int nul = open("/dev/null", O_WRONLY);
        if (nul >= 0) dup2(nul, 1);
        execl(pf("%s/hallo-glibc", bin_dir), "hallo-glibc", (char *)NULL);
        _exit(127);
    }
    int st = -1;
    return c > 0 && wait_ms(c, &st, 30000) && WIFEXITED(st) && WEXITSTATUS(st) == 0;
}

/* ------------------------------------------------------------------ normal work is not disturbed */

static void memory_in_bulk(void) {
    long before = free_kb();
    long mb = before * 40 / 100 / 1024;
    if (mb > 512) mb = 512;
    long t0 = now_ms();
    char *p = eat(mb);
    int ok = p != NULL;
    for (long i = 0; ok && i < mb * MB; i += 997 * 4096) ok = p[i] == (char)((char)(i >> 12) | 1);
    long held = free_kb();
    if (p) munmap(p, mb * MB);
    long after = free_kb();
    say("       (%ld MiB belegt und geprüft in %ld ms; frei vorher %ld, belegt %ld, danach %ld KiB)\n", mb, now_ms() - t0, before, held, after);
    check("Normal: grosser Speicherblock belegt, geprüft, freigegeben", ok && mb >= 64);
    check("Normal: belegter Speicher fehlte im freien Speicher und ist danach wieder frei", before - held >= mb * 1024 * 9 / 10 && after >= before - 4096);
}

static void many_processes(void) {
    int ok = 1;
    for (int i = 0; i < 200 && ok; i++) {
        pid_t c = fork();
        if (c == 0) _exit(i & 0x7f);
        int st = -1;
        ok = c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == (i & 0x7f);
    }
    check("Normal: 200 kurzlebige Prozesse nacheinander", ok);
    for (int round = 0; round < 3 && ok; round++) {
        pid_t kids[40];
        for (int i = 0; i < 40; i++) {
            kids[i] = fork();
            if (kids[i] == 0) {
                char *p = eat(1);
                _exit(p ? 7 : 1);
            }
            ok = ok && kids[i] > 0;
        }
        for (int i = 0; i < 40; i++) {
            int st = -1;
            ok = waitpid(kids[i], &st, 0) == kids[i] && WIFEXITED(st) && WEXITSTATUS(st) == 7 && ok;
        }
    }
    check("Normal: 3 × 40 Prozesse gleichzeitig, jeder belegt 1 MiB", ok);
}

/* a reader child counts what arrives on `fd` and reports the byte count on `report`
 * (the content is checked by content_survives) */
static void reader(int fd, int report) {
    static unsigned char buf[65536];
    unsigned long sum[2] = {0, 0};
    ssize_t r;
    while ((r = read(fd, buf, sizeof buf)) > 0) sum[0] += r;
    _exit(write(report, sum, sizeof sum) == sizeof sum ? 0 : 1);
}

/* send `mb` MiB through `out` to a reader on `in` with blocking writes of `chunk` bytes */
static int transfer(int in, int out, long mb, size_t chunk) {
    int rep[2];
    if (pipe(rep)) return 0;
    for (size_t i = 0; i < sizeof block; i++) block[i] = (unsigned char)(i * 31 + (i >> 9));
    pid_t c = fork();
    if (c == 0) {
        close(out);
        reader(in, rep[1]);
    }
    close(in);
    unsigned long want[2] = {0, 0}, got[2] = {0, 0};
    int ok = 1;
    for (long sent = 0; sent < mb * MB && ok; sent += chunk) {
        ok = write(out, block, chunk) == (ssize_t)chunk;
        want[0] += chunk;
    }
    close(out);
    int st = -1;
    ok = ok && read(rep[0], got, sizeof got) == sizeof got && waitpid(c, &st, 0) == c && st == 0;
    close(rep[0]);
    close(rep[1]);
    return ok && got[0] == want[0];
}

/* content check: a pattern goes through a pipe in odd-sized pieces and must come back unchanged */
static int content_survives(void) {
    int p[2];
    if (pipe(p)) return 0;
    pid_t c = fork();
    if (c == 0) {
        close(p[0]);
        unsigned char b[7001];
        unsigned v = 0;
        for (int k = 0; k < 300; k++) {
            for (size_t i = 0; i < sizeof b; i++) b[i] = (unsigned char)(v++ * 7 + 3);
            if (write(p[1], b, sizeof b) != sizeof b) _exit(1);
        }
        _exit(0);
    }
    close(p[1]);
    unsigned char b[4099];
    unsigned v = 0;
    long total = 0;
    int ok = 1;
    ssize_t r;
    while ((r = read(p[0], b, sizeof b)) > 0) {
        for (ssize_t i = 0; i < r; i++) ok = ok && b[i] == (unsigned char)(v++ * 7 + 3);
        total += r;
    }
    close(p[0]);
    int st = -1;
    waitpid(c, &st, 0);
    return ok && st == 0 && total == 300L * 7001;
}

static void pipe_rules(void) {
    int p[2];
    check("Rohr: anlegen, Grösse 64 KiB", pipe2(p, O_NONBLOCK) == 0 && fcntl(p[1], F_GETPIPE_SZ) == 65536);
    long n = 0;
    ssize_t r;
    while ((r = write(p[1], block, 4096)) > 0) n += r;
    check("Rohr: ohne Leser nimmt es genau 64 KiB, dann EAGAIN", n == 65536 && r == -1 && errno == EAGAIN);
    struct pollfd pfd = {.fd = p[1], .events = POLLOUT};
    check("Rohr: voll -> nicht schreibbereit", poll(&pfd, 1, 0) == 0);
    check("Rohr: 100 Bytes gelesen -> 200 Bytes passen nicht (unteilbar bis 4096)", read(p[0], block, 100) == 100 && write(p[1], block, 200) == -1 && errno == EAGAIN);
    check("Rohr: 4 KiB gelesen -> wieder schreibbereit, 4096 Bytes passen", read(p[0], block, 4096) == 4096 && poll(&pfd, 1, 0) == 1 && write(p[1], block, 4096) == 4096);
    check("Rohr: grosser Schreibversuch nimmt nur den Rest (kurzes Ergebnis)", read(p[0], block, 30000) == 30000 && write(p[1], block, sizeof block) == 30000 + 100);
    close(p[0]);
    close(p[1]);
    check("Rohr: F_SETPIPE_SZ 1 MiB, füllt sich bis 1 MiB", pipe2(p, O_NONBLOCK) == 0 && fcntl(p[1], F_SETPIPE_SZ, 1 << 20) == 1 << 20 && write(p[1], block, sizeof block) == sizeof block && write(p[1], block, 1) == -1);
    check("Rohr: verkleinern unter den Inhalt -> EBUSY", fcntl(p[1], F_SETPIPE_SZ, 4096) == -1 && errno == EBUSY);
    check("Rohr: Höchstgrösse lesbar (/proc/sys/fs/pipe-max-size = 1 MiB)", num_at("/proc/sys/fs/pipe-max-size") == 1 << 20);
    close(p[0]);
    close(p[1]);
    check("Normal: 300 × 7001 Bytes in ungeraden Stücken kommen unverändert an", content_survives());
    check("Normal: 24 MiB durch ein Rohr mit Leser (1-MiB-Schreibaufrufe, blockierend)", pipe(p) == 0 && transfer(p[0], p[1], 24, 1 << 20));
    int sv[2];
    check("Normal: 8 MiB durch ein Unix-Socketpaar mit Leser", socketpair(AF_UNIX, SOCK_STREAM, 0, sv) == 0 && transfer(sv[0], sv[1], 8, 256 << 10));
}

static int file_ok(const char *path, long mb, int seed) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return 0;
    int ok = 1;
    for (long i = 0; i < mb && ok; i++) {
        memset(block, seed + (int)i, sizeof block);
        ok = write(fd, block, sizeof block) == sizeof block;
    }
    ok = close(fd) == 0 && ok;
    fd = open(path, O_RDONLY);
    for (long i = 0; i < mb && ok; i++) {
        memset(block, seed + (int)i, sizeof block);
        ok = read(fd, back, sizeof back) == sizeof back && !memcmp(block, back, sizeof block);
    }
    if (fd >= 0) close(fd);
    return ok;
}

/* cell: a tmpfs with a quota of 4 MiB and one with the default quota */
static int tmpfs_cell(long unused) {
    (void)unused;
    mkdir("/tmp", 0755);
    check("tmpfs: size=abc wird abgelehnt", mount("tmpfs", "/tmp", "tmpfs", 0, "size=abc") == -1 && errno == EINVAL);
    check("tmpfs: einhängen mit size=4m", mount("tmpfs", "/tmp", "tmpfs", 0, "mode=755,size=4m") == 0);
    check("tmpfs: 3 MiB innerhalb des Kontingents, Inhalt stimmt", file_ok("/tmp/a", 3, 11));
    int fd = open("/tmp/b", O_WRONLY | O_CREAT, 0644);
    ssize_t r1 = write(fd, block, sizeof block - 65536), r2 = write(fd, block, sizeof block);
    int e = errno;
    check("tmpfs: über das Kontingent hinaus -> ENOSPC beim Schreiben", r1 == (ssize_t)sizeof block - 65536 && r2 == -1 && e == ENOSPC);
    close(fd);
    check("tmpfs: nach dem Löschen ist wieder Platz", unlink("/tmp/a") == 0 && unlink("/tmp/b") == 0 && file_ok("/tmp/c", 3, 42));
    int made = 0;
    while (made < 100000 && mkdir(pf("/tmp/d%d", made), 0755) == 0) made++;
    e = errno;
    say("       (%d leere Verzeichnisse passten noch hinein)\n", made);
    check("tmpfs: auch leere Einträge zählen -> ENOSPC", made > 100 && made < 100000 && e == ENOSPC);
    check("tmpfs: Verknüpfung in vollem Baum -> ENOSPC", symlink("ziel", "/tmp/link") == -1 && errno == ENOSPC);
    int ok = umount("/tmp") == 0 && mount("tmpfs", "/tmp", "tmpfs", 0, NULL) == 0;
    for (int i = 0; i < 16 && ok; i++) ok = file_ok(pf("/tmp/f%d", i), 1, i);
    check("tmpfs: Standard-Kontingent – 16 Dateien zu 1 MiB, Inhalt stimmt", ok);
    return fails ? 1 : 0;
}

void positive_tests(void) {
    say("== Normale Arbeit wird nicht gestört\n");
    /* created here, by the host: a directory a cell creates in the host's tree would stay charged to it */
    mkdir("/tmp", 0755);
    long cells = group_mem("/cells");
    memory_in_bulk();
    many_processes();
    pipe_rules();
    int st = -1;
    pid_t c = cell(tmpfs_cell, 0);
    check("tmpfs: Zelle mit zwei tmpfs lief durch", c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st));
    cell_status("tmpfs", st);
    mkdir("/tmp", 0755);
    check("Normal: 4 MiB in der RAM-Schicht des Wirts (/tmp), Inhalt stimmt, gelöscht", file_ok("/tmp/grenz-wirt", 4, 5) && unlink("/tmp/grenz-wirt") == 0);
    check("Abrechnung: nach der Zelle ist `cells` wieder beim alten Stand, kein Rest", settled(cells));
}

int main(int argc, char **argv) {
    const char *only = argc > 1 ? argv[1] : "";
    if (!strcmp(only, "warte")) for (;;) pause(); /* list_tests */
    if (!strcmp(only, "gleich")) return 0; /* refused_calls */
    if (access("/bin/hallo-glibc", F_OK) != 0) bin_dir = "/boot/efi/bin";
    long kernel_before = kernel_own(), free_before = free_kb(), tables_before = keyed_num("/proc/ultar/gruppen", "stapeltabellen");
    long bad_before = keyed_num("/proc/ultar/gruppen", "fehlfreigaben"), apps_before = group_mem("/apps"), cells_before = group_mem("/cells");
    say("GRENZTEST: Gruppen, Grenzen, Speichermangel (frei %ld KiB)\n", free_before);
    int ready = (unsigned long)prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0) == R_ALL && num_at(CG "/memory.current") > 0 && num_at(CG "/session/pids.current") >= 1;
    check("Vorbereitung: alle Rechte, Gruppenbaum lesbar", ready);
    /* Outside its environment (all rights, started in `session`, as the kernel tests start it) the attacks run
     * in another group: on the installed G1 (HW-13 part 2, 21.12.2026, started by the check script of the
     * laboratory kernel in `system`) they took the services' memory and left the machine without logd, network
     * and SSH until the cold restart. Stop before any attack instead. */
    if (!ready) {
        say("GRENZTEST: ABBRUCH - nicht in der vorgesehenen Umgebung (alle Rechte, Gruppe session); keine Angriffe gestartet\n");
        return 2;
    }
    if (!*only || !strcmp(only, "positiv")) positive_tests();
    if (!*only || !strcmp(only, "stuecke")) piece_tests();
    if (!*only || !strcmp(only, "grenzen")) limit_tests();
    if (!*only || !strcmp(only, "anteile")) share_tests();
    if (!*only || !strcmp(only, "listen")) list_tests();
    if (!*only || !strcmp(only, "reste")) rest_tests();
    if (!*only || !strcmp(only, "angriffe")) attack_tests();
    if (!*only || !strcmp(only, "dynamik")) dynamic_tests();
    long bad = keyed_num("/proc/ultar/gruppen", "fehlfreigaben"), emergency = keyed_num("/proc/ultar/gruppen", "benutzt");
    say("       (Notvorrat benutzt: %ld, vom Kern beendet: %ld)\n", emergency, keyed_num("/proc/ultar/gruppen", "beendet"));
    if (bad != 0) {
        /* counted since the start of the kernel: before this program (bad_before) or during it; the
         * kernel names the callers of the first four (HW-7 D1) */
        say("       (Fehlfreigaben vor diesem Test %ld, jetzt %ld)\n", bad_before, bad);
        say_line("/proc/ultar/gruppen", "fehlfreigaben-orte");
    }
    check("Kern: keine fehlerhafte Freigabe im Seitenverwalter", bad == 0);
    /* what the kernel keeps for itself (root minus the four branches; this program is in `session`):
     * the tests – thousands of processes, files, pipes, cells – must not have left anything there */
    long kernel_after = kernel_own(), apps = group_mem("/apps"), cells = group_mem("/cells");
    say("       (Stapel-Seitentabellen: vorher %ld, jetzt %ld)\n", tables_before, keyed_num("/proc/ultar/gruppen", "stapeltabellen"));
    say("       (Kern selbst: vorher %ld, jetzt %ld Bytes; apps %ld, %ld; cells %ld, %ld; frei vorher %ld, jetzt %ld KiB)\n", kernel_before, kernel_after, apps_before, apps, cells_before, cells, free_before, free_kb());
    if (kernel_after > kernel_before + 65536) {
        /* what the kernel kept: the process table (last number: room in entries, 8 bytes each) and
         * the heap (HW-8 E3: 128 KiB = room for 16384 entries after two floods) */
        say_line("/proc/ultar/gruppen", "prozesstabelle");
        say_line("/proc/ultar/gruppen", "heap ");
    }
    check("Abrechnung: der Kern selbst hält am Ende nicht mehr als am Anfang (± 64 KiB), apps und cells sind leer oder wie zuvor", kernel_after <= kernel_before + 65536 && as_before(apps_before, apps) && as_before(cells_before, cells));
    say("GRENZTEST: %d Fehler\n", fails);
    say("GRENZTEST: %s\n", fails == 0 ? "ALLES OK" : "SIEHE OBEN");
    return fails ? 1 : 0;
}
