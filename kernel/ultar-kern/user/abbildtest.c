/* abbildtest – files written through a shared mapping: ftruncate, mmap, write, exit, many times, the way linkers write
 * their output. Whoever comes after reads what was written, never what the file was before.
 *   abbildtest [-r rounds] [directory ...]     (default: 60 rounds, in /tmp and in the working directory)
 * Until 2026-12-25 two processors could store such a file at the same time when its writer ended: one what the mapping
 * held, the other what the descriptor still held (zeros, after ftruncate); the older one stayed now and then.
 * One line per check; the last line is "ABBILDTEST: ALLES OK" when every check passed. Runs on Linux, too. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PAGE 4096L
#define BIG (1024 * PAGE)

static int fails, rounds = 60;
static unsigned char *seen;

static void check(int ok, const char *fmt, ...) {
    va_list ap;
    if (!ok) fails++;
    printf("%s ", ok ? "ok    " : "FEHLER");
    va_start(ap, fmt);
    vprintf(fmt, ap);
    va_end(ap);
    printf("\n");
    fflush(stdout);
}

/* the bytes of page `i` in round `r` (never 0: that is what a page nobody stored shows) */
static unsigned char mark(long i, int r) {
    return (unsigned char)(1 + (i * 7 + r * 13) % 251);
}

static void fill(unsigned char *p, long size, int r) {
    for (long i = 0; i < size / PAGE; i++) memset(p + i * PAGE, mark(i, r), PAGE);
}

/* the first page of `name` that is not of round `r`; -1: all right, -2: another size */
static long wrong(const char *name, long size, int r) {
    struct stat st;
    int fd = open(name, O_RDONLY);
    long bad = -1, got = 0, n;
    if (fd < 0 || fstat(fd, &st) || st.st_size != size) bad = -2;
    while (bad == -1 && got < size && (n = read(fd, seen + got, size - got)) > 0) got += n;
    if (bad == -1 && got != size) bad = got / PAGE;
    for (long i = 0; bad == -1 && i < size / PAGE; i++)
        if (seen[i * PAGE] != mark(i, r) || memcmp(seen + i * PAGE, seen + i * PAGE + 1, PAGE - 1)) bad = i;
    if (fd >= 0) close(fd);
    return bad;
}

enum how { EXIT, CLOSED, UNMAP, LATER };
/* status of a writer whose mapping cannot be made writable later (Ultar says so with EACCES, Linux allows it) */
#define REFUSED 77
static int status;

/* child: writes `name` through a mapping and ends */
static void writer(const char *name, long size, int r, enum how how) {
    int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0600);
    if (fd < 0 || ftruncate(fd, size)) _exit(10);
    unsigned char *p = mmap(NULL, size, how == LATER ? PROT_READ : PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (p == MAP_FAILED) _exit(11);
    if (how == LATER && mprotect(p, size, PROT_READ | PROT_WRITE)) _exit(errno == EACCES ? REFUSED : 12);
    if (how == CLOSED && close(fd)) _exit(13);
    fill(p, size, r);
    if (how == UNMAP && munmap(p, size)) _exit(14);
    _exit(0);
}

static int ended(pid_t c) {
    int st = 0, own = c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st);
    status = own ? WEXITSTATUS(st) : -1;
    return status == 0;
}

/* `beside` children at the same time, each with a file of its own; the parent reads each when it hears of its end */
static void written_and_ended(const char *dir, const char *what, enum how how, long size, int beside) {
    char name[4][256];
    int r = 0, bad_at = -1, whole = 1, there = 0;
    long bad = -1;
    for (int k = 0; k < beside; k++) snprintf(name[k], sizeof name[k], "%s/abbildtest-%d-%d", dir, (int)getpid(), k);
    for (; r < rounds && bad_at < 0 && whole; r++) {
        pid_t c[4];
        for (int k = 0; k < beside; k++)
            if ((c[k] = fork()) == 0) writer(name[k], size, r + k, how);
        for (int k = 0; k < beside; k++) {
            whole = ended(c[k]) && whole;
            if (status == REFUSED) {
                unlink(name[k]);
                printf("       (%s: %s: abgewiesen, uebergangen)\n", dir, what);
                return;
            }
            long w = wrong(name[k], size, r + k);
            if (w != -1 && bad_at < 0) bad = w, bad_at = r, there = w >= 0 ? seen[w * PAGE] : 0;
        }
    }
    for (int k = 0; k < beside; k++) unlink(name[k]);
    if (bad_at < 0) check(whole, "%s: %s: %d-mal %ld KiB, %d nebeneinander", dir, what, r, size / 1024, beside);
    else check(0, "%s: %s: %ld KiB, %d nebeneinander: Runde %d falsch ab Seite %ld (dort %#x)", dir, what, size / 1024, beside, bad_at + 1, bad, there);
}

/* the writer ends, and somebody who is not its parent empties the file at that moment and writes ten bytes: they are
 * all the file holds then */
static void emptied_beside(const char *dir) {
    char name[256], b[64];
    int r = 0, bad_at = -1, whole = 1;
    long size = 0;
    snprintf(name, sizeof name, "%s/abbildtest-%d-leer", dir, (int)getpid());
    for (; r < rounds && bad_at < 0 && whole; r++) {
        int up[2];
        struct stat st;
        if (pipe(up)) break;
        pid_t a = fork();
        if (a == 0) {
            close(up[0]);
            writer(name, BIG, r, EXIT);
        }
        close(up[1]);
        pid_t other = fork();
        if (other == 0) {
            /* (the end of the pipe is the end of the writer) */
            if (read(up[0], b, 1) != 0) _exit(20);
            struct timespec t = {0, (r % 16) * 100000L};
            nanosleep(&t, NULL);
            int fd = open(name, O_WRONLY | O_TRUNC);
            _exit(fd >= 0 && write(fd, "zehn Bytes", 10) == 10 && close(fd) == 0 ? 0 : 21);
        }
        close(up[0]);
        whole = ended(a) && ended(other);
        int fd = open(name, O_RDONLY);
        size = fd >= 0 && fstat(fd, &st) == 0 ? st.st_size : -1;
        if (size != 10 || read(fd, b, sizeof b) != 10 || memcmp(b, "zehn Bytes", 10)) bad_at = r;
        if (fd >= 0) close(fd);
    }
    unlink(name);
    if (bad_at < 0) check(whole && r == rounds, "%s: ein anderer leert die Datei, waehrend der Schreiber endet, und schreibt zehn Bytes: %d-mal nur die", dir, r);
    else check(0, "%s: ein anderer leert die Datei, waehrend der Schreiber endet: Runde %d, danach %ld statt 10 Bytes", dir, bad_at + 1, size);
}

/* The same bytes once more, right after the mapping that wrote them went (a compiler makes the output of before again):
 * they are there. The kernel compares what the mapping left with the file before it stores it; the file emptied since that
 * look and written anew had to be stored all the same (seen once in some thousand rounds, 25.12.2026). */
static void same_again(const char *dir) {
    char name[256];
    int r = 0, some = rounds * 4;
    long bad = -1, size = 2 * PAGE;
    snprintf(name, sizeof name, "%s/abbildtest-%d-gleich", dir, (int)getpid());
    for (; r < some && bad == -1; r++) {
        int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0600);
        if (fd < 0 || ftruncate(fd, size)) break;
        unsigned char *p = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (p == MAP_FAILED || close(fd)) break;
        fill(p, size, r), fill(seen, size, r);
        munmap(p, size);
        /* (a little later in every round, without sleeping: this processor would do the looking then) */
        for (volatile int k = 0; k < (r % 10) * 5000; k++) {}
        fd = open(name, O_TRUNC | O_WRONLY);
        if (fd < 0 || write(fd, seen, size) != size || close(fd)) break;
        bad = wrong(name, size, r);
    }
    unlink(name);
    if (bad == -1) check(r == some, "%s: nach dem Ende der Abbildung geleert und gleich noch einmal geschrieben: %d-mal ganz", dir, r);
    else check(0, "%s: nach dem Ende der Abbildung geleert und gleich noch einmal geschrieben: Runde %d falsch (%ld)", dir, r, bad);
}

/* one writes with write, the other through a mapping, both parts are there at the end */
static void both_ways(const char *dir) {
    char name[256];
    int r = 0, bad_at = -1, whole = 1;
    long half = BIG / 2, bad = -1;
    snprintf(name, sizeof name, "%s/abbildtest-%d-beide", dir, (int)getpid());
    for (; r < rounds && bad_at < 0 && whole; r++) {
        int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0600);
        if (fd < 0 || ftruncate(fd, BIG)) break;
        pid_t a = fork();
        if (a == 0) {
            unsigned char *p = mmap(NULL, BIG, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
            if (p == MAP_FAILED) _exit(30);
            fill(p, half, r);
            _exit(0);
        }
        for (long i = half / PAGE; i < BIG / PAGE; i++) {
            memset(seen, mark(i, r), PAGE);
            whole = pwrite(fd, seen, PAGE, i * PAGE) == PAGE && whole;
        }
        whole = close(fd) == 0 && ended(a) && whole;
        if ((bad = wrong(name, BIG, r)) != -1) bad_at = r;
    }
    unlink(name);
    if (bad_at < 0) check(whole && r == rounds, "%s: die eine Haelfte ueber eine Abbildung, die andere mit write: %d-mal ganz", dir, r);
    else check(0, "%s: die eine Haelfte ueber eine Abbildung, die andere mit write: Runde %d falsch ab Seite %ld", dir, bad_at + 1, bad);
}

/* Who hears of the writer's end finds the file as it stays: its time of change does not move afterwards. (`make` compares
 * it with the time of what it makes from the file: stored a little later, that would be out of date at once.) */
static void stays(const char *dir) {
    char name[256];
    struct stat then, later;
    int r = 0, whole = 1, moved = 0, some = rounds < 80 ? rounds : 80;
    snprintf(name, sizeof name, "%s/abbildtest-%d-t", dir, (int)getpid());
    for (; r < some && whole && !moved; r++) {
        pid_t c = fork();
        /* (with the file closed before, nothing but the mapping is left to be stored at the end) */
        if (c == 0) writer(name, BIG, r, r % 2 ? CLOSED : EXIT);
        whole = ended(c) && stat(name, &then) == 0;
        usleep(20000);
        whole = whole && stat(name, &later) == 0;
        moved = then.st_mtim.tv_sec != later.st_mtim.tv_sec || then.st_mtim.tv_nsec != later.st_mtim.tv_nsec;
    }
    unlink(name);
    check(whole && !moved, "%s: nach dem Ende des Schreibers bleibt die Aenderungszeit stehen: %d-mal", dir, r);
}

/* a program written through a mapping runs right after its writer ended */
static void run_at_once(const char *dir) {
    char name[256];
    struct stat st;
    int self = open("/proc/self/exe", O_RDONLY), r = 0, code = -1, some = rounds < 20 ? rounds : 20;
    if (self < 0 || fstat(self, &st)) return check(0, "%s: die eigene Programmdatei", dir);
    snprintf(name, sizeof name, "%s/abbildtest-%d-lauf", dir, (int)getpid());
    for (; r < some; r++) {
        unlink(name);
        pid_t c = fork();
        if (c == 0) {
            int fd = open(name, O_CREAT | O_TRUNC | O_RDWR, 0700);
            if (fd < 0 || ftruncate(fd, st.st_size)) _exit(40);
            unsigned char *p = mmap(NULL, st.st_size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
            long got = 0, n;
            while (p != MAP_FAILED && got < st.st_size && (n = pread(self, p + got, st.st_size - got, got)) > 0) got += n;
            _exit(got == st.st_size ? 0 : 41);
        }
        if (!ended(c)) break;
        pid_t run = fork();
        if (run == 0) {
            execl(name, "abbildtest", "-lebt", (char *)0);
            _exit(errno == EACCES || errno == EPERM ? 98 : 99);
        }
        int w = 0;
        if (run < 0 || waitpid(run, &w, 0) != run) break;
        code = WIFEXITED(w) ? WEXITSTATUS(w) : -WTERMSIG(w);
        if (code != 42) break;
    }
    unlink(name);
    close(self);
    if (code == 98) printf("       (%s: Programme duerfen hier nicht laufen, uebergangen)\n", dir);
    else check(r == some, "%s: ein ueber eine Abbildung geschriebenes Programm laeuft sofort danach: %d-mal (zuletzt Status %d)", dir, r, code);
}

int main(int argc, char **argv) {
    static const char *const usual[] = {"/tmp", "."};
    const char *const *dir = usual;
    int n = 2, i = 1;
    if (argc > 1 && !strcmp(argv[1], "-lebt")) return 42;
    if (argc > 2 && !strcmp(argv[1], "-r")) rounds = atoi(argv[2]), i = 3;
    if (i < argc) dir = (const char *const *)argv + i, n = argc - i;
    seen = mmap(NULL, BIG, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (seen == MAP_FAILED) return 2;
    printf("ABBILDTEST: Dateien, die ueber eine Abbildung geschrieben werden (%ld Prozessoren, %d Runden)\n", sysconf(_SC_NPROCESSORS_ONLN), rounds);
    for (int k = 0; k < n; k++) {
        written_and_ended(dir[k], "ftruncate, mmap, schreiben, beenden", EXIT, BIG, 1);
        written_and_ended(dir[k], "ftruncate, mmap, schreiben, beenden", EXIT, 16 * PAGE, 3);
        written_and_ended(dir[k], "dasselbe, die Datei vorher geschlossen", CLOSED, BIG / 4, 2);
        written_and_ended(dir[k], "dasselbe mit munmap", UNMAP, BIG / 4, 2);
        written_and_ended(dir[k], "nur lesend abgebildet, Schreiben mit mprotect erlaubt", LATER, BIG / 4, 1);
        both_ways(dir[k]);
        emptied_beside(dir[k]);
        same_again(dir[k]);
        stays(dir[k]);
        run_at_once(dir[k]);
    }
    printf("ABBILDTEST: %d Fehler\n", fails);
    printf("ABBILDTEST: %s\n", fails == 0 ? "ALLES OK" : "SIEHE OBEN");
    return fails ? 1 : 0;
}
