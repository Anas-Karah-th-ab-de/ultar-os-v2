/* grenztest, section "stuecke" (OFFEN-PLAN K-5): memory a long-running program gives back must come back whole.
 * 1. mmap/munmap again and again leaves no page tables behind while the program lives.
 * 2. Free memory lying in pieces is used up for single pages before large blocks are broken: afterwards the
 *    kernel still finds long runs (kernel stacks of 33 pages, file buffers). */
#include "grenztest.h"
#include <sys/eventfd.h>

#define PAGES_PER_HOLE 32

/* maps, touches and unmaps 1 MiB `rounds` times: anonymous and shared memory in turn */
static int churn(int rounds) {
    int m = memfd_create("stuecke", 0);
    if (m < 0 || ftruncate(m, MB)) return 0;
    int ok = 1;
    for (int i = 0; i < rounds && ok; i++) {
        char *a = mmap(NULL, MB, PROT_READ | PROT_WRITE, i & 1 ? MAP_SHARED : MAP_PRIVATE | MAP_ANONYMOUS, i & 1 ? m : -1, 0);
        ok = a != MAP_FAILED;
        if (ok) a[0] = 1, a[MB - 1] = 1, ok = munmap(a, MB) == 0;
    }
    close(m);
    return ok;
}

/* a mapping that grows by moving (mremap) leaves its old places */
static int moves(int rounds) {
    int ok = 1;
    for (int i = 0; i < rounds && ok; i++) {
        char *a = mmap(NULL, 2 * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        char *stop = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        ok = a != MAP_FAILED && stop != MAP_FAILED;
        if (!ok) break;
        a[0] = 7, a[2 * MB - 1] = 9;
        char *b = mremap(a, 2 * MB, 4 * MB, MREMAP_MAYMOVE);
        ok = b != MAP_FAILED && b[0] == 7 && b[2 * MB - 1] == 9 && munmap(b, 4 * MB) == 0 && munmap(stop, 4096) == 0;
    }
    return ok;
}

static void page_tables(void) {
    churn(16);
    long before = group_mem("/session");
    int ok = churn(4096);
    long after = group_mem("/session");
    say("       (4096-mal 1 MiB belegt und zurückgegeben: session vorher %ld, jetzt %ld Bytes)\n", before, after);
    check("Stücke: mmap/munmap hinterlässt keine Seitentabellen", ok && after - before < 256 * 1024);
    before = group_mem("/session");
    ok = moves(1024);
    after = group_mem("/session");
    say("       (1024-mal mit mremap verschoben: session vorher %ld, jetzt %ld Bytes)\n", before, after);
    check("Stücke: mremap hinterlässt keine Seitentabellen, Inhalt stimmt", ok && after - before < 256 * 1024);
}

/* takes 60 % of the free memory, gives all but every 32nd page back, then takes half of the free memory as
 * single pages; says so and holds it until told to end */
static void hold(int ready, int end) {
    long mb = free_kb() / 1024 * 6 / 10, n = mb * MB / 4096;
    char *p = eat(mb);
    uint64_t v = 1;
    if (!p) _exit(1);
    for (long i = 0; i + PAGES_PER_HOLE <= n; i += PAGES_PER_HOLE)
        if (madvise(p + (i + 1) * 4096, (PAGES_PER_HOLE - 1) * 4096, MADV_DONTNEED)) _exit(2);
    if (!eat(free_kb() / 1024 / 2)) _exit(3);
    if (write(ready, &v, 8) != 8 || read(end, &v, 8) != 8) _exit(4);
    _exit(0);
}

static void long_runs(void) {
    int ready = eventfd(0, 0), end = eventfd(0, 0), st = -1;
    uint64_t v = 1;
    pid_t c = fork();
    if (c == 0) hold(ready, end);
    struct pollfd w = {ready, POLLIN, 0};
    int up = c > 0 && poll(&w, 1, 60000) == 1;
    say_line("/proc/ultar/gruppen", "freie-bloecke");
    say("       (frei %ld KiB)\n", free_kb());
    int started = 0, files = 0;
    pid_t kids[64];
    for (int i = 0; up && i < 64; i++) {
        kids[i] = fork();
        if (kids[i] == 0) { nap_ms(200); _exit(0); }
        started += kids[i] > 0;
    }
    for (int i = 0; up && i < 64; i++) if (kids[i] > 0) waitpid(kids[i], NULL, 0);
    memset(block, 5, sizeof block);
    for (int i = 0; up && i < 16; i++) {
        int fd = open(pf("/tmp/stueck%d", i), O_CREAT | O_TRUNC | O_WRONLY, 0600);
        files += fd >= 0 && write(fd, block, 256 << 10) == 256 << 10;
        if (fd >= 0) close(fd);
    }
    for (int i = 0; i < 16; i++) unlink(pf("/tmp/stueck%d", i));
    say_line("/proc/ultar/gruppen", "abgelehnt");
    if (write(end, &v, 8) != 8) say("       (eventfd: %s)\n", strerror(errno));
    int done = c > 0 && wait_ms(c, &st, 20000);
    if (c > 0 && !done) kill(c, SIGKILL), waitpid(c, &st, 0);
    check("Stücke: Belegung aufgebaut und beendet", up && done && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    check(pf("Stücke: 64 Prozesse starten bei zerstückeltem Speicher (%d)", started), started == 64);
    check(pf("Stücke: 16 Dateien zu 256 KiB auf /tmp bei zerstückeltem Speicher (%d)", files), files == 16);
    close(ready);
    close(end);
}

void piece_tests(void) {
    say("== Speicher in Stücken\n");
    mkdir("/tmp", 0755);
    page_tables();
    long_runs();
}
