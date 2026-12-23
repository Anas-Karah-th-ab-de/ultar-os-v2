/* grenztest, section "stuecke" (OFFEN-PLAN K-5): memory a long-running program gives back must come back whole.
 * 1. mmap/munmap again and again leaves no page tables behind while the program lives.
 * 2. Free memory lying in pieces is used up for single pages before large blocks are broken: afterwards the
 *    kernel still finds long runs (kernel stacks of 33 pages, file buffers).
 *    Addresses are used again, too: a program is not limited to one walk through its mmap area (K-7).
 * 3. Threads on several cores map, fill, check and unmap at the same time: a page table given back is never
 *    reached by another core, nothing of a neighbour's mapping changes. */
#include "grenztest.h"
#include <pthread.h>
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

/* the mmap area is 1 to 2 TiB: 8 TiB in turn only work when addresses are used again; what stays mapped stays whole */
static void addresses(void) {
    unsigned long *keep[64];
    int kept = 0, rounds = 0, ok = 1;
    for (; rounds < 128 && ok; rounds++) {
        char *a = mmap(NULL, 64L << 30, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        ok = a != MAP_FAILED;
        if (!ok) break;
        a[0] = 1;
        ok = munmap(a, 64L << 30) == 0;
        if (rounds & 1) {
            unsigned long *k = mmap(NULL, 3 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            if (k == MAP_FAILED) { ok = 0; break; }
            k[0] = k[1535] = 0x5a00UL + kept;
            keep[kept++] = k;
        }
    }
    int whole = 1;
    for (int i = 0; i < kept; i++) whole &= keep[i][0] == 0x5a00UL + i && keep[i][1535] == 0x5a00UL + i && munmap(keep[i], 3 * 4096) == 0;
    check(pf("Stücke: 128-mal 64 GiB Adressen reserviert und zurückgegeben (%d)", rounds), ok && rounds == 128);
    check("Stücke: was dazwischen belegt blieb, ist unverändert", whole && kept == 64);
}

static volatile int threads_stop;
static volatile long threads_rounds;

static void *thread_work(void *arg) {
    unsigned long me = (unsigned long)arg, bad = 0;
    /* 3 MiB: always reaches into tables that the other threads fill or empty at the same time */
    for (unsigned long r = 1; !threads_stop && !bad; r++) {
        size_t len = (1 + (r + me) % 3) * MB;
        unsigned long *a = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (a == MAP_FAILED) return (void *)1;
        for (size_t i = 0; i < len / 8; i += 512 * 7) bad += a[i] != 0, a[i] = me << 56 ^ r << 24 ^ i;
        for (size_t i = 0; i < len / 8; i += 512 * 7) bad += a[i] != (me << 56 ^ r << 24 ^ i);
        bad += munmap(a, len) != 0;
        __sync_fetch_and_add(&threads_rounds, 1);
    }
    return (void *)bad;
}

static void several_cores(void) {
    pthread_t t[4];
    int made = 0;
    unsigned long bad = 0;
    long before = group_mem("/session");
    for (; made < 4; made++) if (pthread_create(&t[made], NULL, thread_work, (void *)(made + 1UL))) break;
    nap_ms(5000);
    threads_stop = 1;
    for (int i = 0; i < made; i++) { void *r = (void *)1; pthread_join(t[i], &r); bad += (unsigned long)r; }
    say("       (%ld Runden, session vorher %ld, jetzt %ld Bytes)\n", threads_rounds, before, group_mem("/session"));
    check("Stücke: vier Fäden belegen und geben gleichzeitig zurück, jeder findet nur sein Muster", made == 4 && bad == 0 && threads_rounds > 100);
    check("Stücke: auch danach keine Seitentabellen übrig", group_mem("/session") - before < 512 * 1024);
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
    /* a child copies this program's touched pages (about 3 MiB): together at most half of what is free, so that
     * only missing long runs can refuse one */
    int started = 0, files = 0, want = (int)(free_kb() / 1024 / 2 / 3);
    want = want > 64 ? 64 : want;
    pid_t kids[64];
    for (int i = 0; up && i < want; i++) {
        kids[i] = fork();
        if (kids[i] == 0) { nap_ms(200); _exit(0); }
        started += kids[i] > 0;
    }
    for (int i = 0; up && i < want; i++) if (kids[i] > 0) waitpid(kids[i], NULL, 0);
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
    check(pf("Stücke: %d Prozesse starten bei zerstückeltem Speicher (%d)", want, started), want >= 8 && started == want);
    check(pf("Stücke: 16 Dateien zu 256 KiB auf /tmp bei zerstückeltem Speicher (%d)", files), files == 16);
    close(ready);
    close(end);
}

void piece_tests(void) {
    say("== Speicher in Stücken\n");
    mkdir("/tmp", 0755);
    page_tables();
    addresses();
    several_cores();
    long_runs();
}
