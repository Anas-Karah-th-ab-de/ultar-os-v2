/* stapeltest: a user stack that runs over its end is caught, nothing beside it is written silently
 * (SECURITY-AUDIT K-09, tools/kern-test/panik-test.sh).
 *
 * 1. Main stack: the growth area is STACK_MAX (8 MiB) below STACK_TOP, with a gap of 1 MiB below it
 *    (vmplace.rs STACK_GAP). A mapping wished for (hint or MAP_FIXED_NOREPLACE) inside the gap is not
 *    placed there; a marker page at the closest allowed place stays untouched while a child recurses
 *    12 MiB deep and dies of SIGSEGV.
 * 2. Thread stack: a 64-KiB stack with a PROT_NONE guard page below it and a marker page below that;
 *    a thread recursing over its end dies of SIGSEGV, the marker stays untouched.
 * 3. A call may name a buffer in a part of the main stack the program never touched (a large array of a
 *    function, `read` as its first use): the kernel puts the pages in place as at an access of the program.
 *    Below the growth area it stays EFAULT.
 * 4. Memory `mmap` gives without the right to write has none: the guard page the C library puts below the stack of
 *    every thread is nothing but that. Until 25.12.2026 such a page became writable at its first use. What a runtime
 *    that makes code (Java, JavaScript, Wine) does with such memory still works: open a piece, write, make it
 *    executable.
 * 5. What `madvise` answers is so: until 25.12.2026 it said yes to everything, and the C library took the guard page
 *    of every thread's stack for closed.
 * Built-in counter-checks (the test would notice a missing protection): the same runs with the marker
 * page put directly below the growth area by MAP_FIXED, and with the guard page left writable – the
 * marker must then be overwritten. A test that cannot see an overwrite proves nothing.
 * Ends with "STAPELTEST: ALLES OK" or "STAPELTEST: FEHLER". */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif

/* the top of the main stack lies elsewhere at every start (ASLR): the end of the [stack] line in /proc/self/maps */
static unsigned long stack_top(void) {
    FILE *f = fopen("/proc/self/maps", "r");
    unsigned long top = 0;
    char line[256];
    while (f && fgets(line, sizeof line, f)) {
        unsigned long a, b;
        if (strstr(line, "[stack]") && sscanf(line, "%lx-%lx", &a, &b) == 2 && b > top) top = b;
    }
    if (f) fclose(f);
    return top;
}
#define STACK_MAX (8UL << 20)
#define STACK_GAP (1UL << 20)
#define PAGE 4096UL
#define MARK 0xa5

static int fails;
static void check(const char *what, int ok) {
    printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    fflush(stdout);
    if (!ok) fails++;
}

/* one 4-KiB frame per level, each of its pages written */
__attribute__((noinline)) static int tief(int n) {
    volatile char b[4096];
    for (int i = 4096 - 512; i >= 0; i -= 512) b[i] = (char)n; /* from the top: the frame that crosses into the next page writes into it before it faults below */
    return n ? tief(n - 1) + b[0] : 0;
}

static int intact(const unsigned char *p, unsigned long len) {
    for (unsigned long i = 0; i < len; i++)
        if (p[i] != MARK) return 0;
    return 1;
}

/* a child that runs its main stack 12 MiB deep; its end: the signal that ended it (0 = it returned) */
static int main_stack_child(void) {
    pid_t c = fork();
    if (c == 0) {
        struct rlimit r = {RLIM_INFINITY, RLIM_INFINITY};
        setrlimit(RLIMIT_STACK, &r); /* the kernel clamps it to STACK_MAX */
        tief(3 * 1024);
        _exit(0);
    }
    int st = 0;
    waitpid(c, &st, 0);
    return WIFSIGNALED(st) ? WTERMSIG(st) : 0;
}

static void main_stack(void) {
    unsigned long top = stack_top();
    check("/proc/self/maps nennt den Stapel", top != 0);
    unsigned long area = top - STACK_MAX;
    unsigned long hint = area - PAGE;
    /* a wish right below the growth area is not granted */
    void *h = mmap((void *)hint, PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check("mmap-Wunsch direkt unter dem Stapelbereich wird woanders platziert", h != MAP_FAILED && (unsigned long)h != hint);
    if (h != MAP_FAILED) munmap(h, PAGE);
    errno = 0;
    void *nr = mmap((void *)hint, PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    check("MAP_FIXED_NOREPLACE in der Lücke unter dem Stapelbereich -> EEXIST", nr == MAP_FAILED && errno == EEXIST);
    if (nr != MAP_FAILED) munmap(nr, PAGE);

    /* the marker at the closest allowed place, shared with the child */
    unsigned long at = area - STACK_GAP - PAGE;
    unsigned char *m = mmap((void *)at, PAGE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    check("Markierseite unter der Lücke angelegt", m == (void *)at);
    if (m != (void *)at) return;
    memset(m, MARK, PAGE);
    int sig = main_stack_child();
    check("Hauptstapel 12 MiB tief -> SIGSEGV", sig == SIGSEGV);
    check("Hauptstapel: Markierseite unter der Lücke unberührt", intact(m, PAGE));
    munmap(m, PAGE);

    /* counter-check: MAP_FIXED puts the marker right below the growth area – the stack runs into it */
    m = mmap((void *)hint, PAGE, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
    if (m != (void *)hint) {
        check("Gegenprobe: Markierseite mit MAP_FIXED direkt unter dem Stapelbereich", 0);
        return;
    }
    memset(m, MARK, PAGE);
    sig = main_stack_child();
    check("Gegenprobe ohne Lücke: der Stapel überschreibt die Markierseite (Test sieht das)", sig == SIGSEGV && !intact(m, PAGE));
    munmap(m, PAGE);
}

static void *thread_deep(void *arg) {
    (void)arg;
    tief(64);
    return NULL;
}

/* [marker][guard][stack 64 KiB], shared; a child runs a thread on the stack. The child's end signal. */
static int thread_child(unsigned char *region, int guard) {
    if (guard && mprotect(region + PAGE, PAGE, PROT_NONE) != 0) return -1;
    pid_t c = fork();
    if (c == 0) {
        pthread_attr_t a;
        pthread_attr_init(&a);
        pthread_attr_setstack(&a, region + 2 * PAGE, 64 * 1024);
        pthread_t t;
        if (pthread_create(&t, &a, thread_deep, NULL) != 0) _exit(3);
        pthread_join(t, NULL);
        _exit(0);
    }
    int st = 0;
    waitpid(c, &st, 0);
    return WIFSIGNALED(st) ? WTERMSIG(st) : 0;
}

static void thread_stack(void) {
    unsigned long len = 2 * PAGE + 64 * 1024;
    unsigned char *r = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    check("Bereich für den Fadenstapel", r != MAP_FAILED);
    if (r == MAP_FAILED) return;
    memset(r, MARK, PAGE);
    int sig = thread_child(r, 1);
    check("Fadenstapel über die Schutzseite -> SIGSEGV", sig == SIGSEGV);
    check("Fadenstapel: Markierseite unter der Schutzseite unberührt", intact(r, PAGE));
    munmap(r, len);
    /* counter-check: a fresh region whose guard page stays writable (filled like the marker) – the
     * thread's stack runs on into it */
    r = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if (r == MAP_FAILED) {
        check("Gegenprobe: Bereich für den Fadenstapel", 0);
        return;
    }
    memset(r, MARK, 2 * PAGE);
    thread_child(r, 0);
    check("Gegenprobe ohne Schutzseite: der Bereich unter dem Stapel wird überschrieben (Test sieht das)", !intact(r, 2 * PAGE));
    munmap(r, len);
}

/* pages of the main stack, `mb` MiB below this frame, that nobody but the kernel has touched so far */
static void kernel_first(const char *who, long mb) {
    char *deep = (char *)__builtin_frame_address(0) - (mb << 20), text[] = "vom Kern", zero[16] = "x", none[16] = "", what[160];
    int p[2];
    ssize_t r = pipe(p) == 0 && write(p[1], text, sizeof text) == sizeof text ? read(p[0], deep, sizeof text) : -2;
    snprintf(what, sizeof what, "%s: read in einen nie berührten Teil des Hauptstapels (%zd)", who, r);
    check(what, r == sizeof text && !memcmp(deep, text, sizeof text));
    r = write(p[1], deep - (1 << 20), sizeof zero);
    snprintf(what, sizeof what, "%s: write aus einem nie berührten Teil gibt Nullen (%zd)", who, r);
    check(what, r == sizeof zero && read(p[0], zero, sizeof zero) == sizeof zero && !memcmp(zero, none, sizeof zero));
    errno = 0;
    r = write(p[1], "y", 1) == 1 ? read(p[0], (char *)(stack_top() - STACK_MAX - PAGE), 1) : -2;
    snprintf(what, sizeof what, "%s: read unter den Stapelbereich -> EFAULT", who);
    check(what, r == -1 && errno == EFAULT);
    close(p[0]);
    close(p[1]);
}

static void kernel_stack_pages(void) {
    kernel_first("Kern zuerst", 2);
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        kernel_first("Kern zuerst, im Kind", 5);
        _exit(fails ? 1 : 0);
    }
    int st = 0;
    check("Kern zuerst: Kind lief durch", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
}

/* writes the byte below its own stack: the last one of the guard page the C library made */
static void *below_my_stack(void *arg) {
    pthread_attr_t a;
    void *low = arg;
    size_t size = 0;
    int known = pthread_getattr_np(pthread_self(), &a) == 0 && pthread_attr_getstack(&a, &low, &size) == 0;
    if (known) *((volatile char *)low - 1) = 1;
    return NULL;
}

/* the signal that ends a child which writes one byte: at `p`, or below the stack of a thread it starts (0: none did) */
static int writer(volatile void *p) {
    pid_t c = fork();
    if (c == 0) {
        pthread_t t;
        if (p) *(volatile char *)p = 1;
        else if (pthread_create(&t, NULL, below_my_stack, NULL) || pthread_join(t, NULL)) _exit(3);
        _exit(0);
    }
    int st = 0;
    waitpid(c, &st, 0);
    return WIFSIGNALED(st) ? WTERMSIG(st) : 0;
}

static void never_writable(void) {
    volatile char *none = mmap(NULL, PAGE, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    volatile char *read_only = mmap(NULL, PAGE, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check("mmap ohne Rechte und nur zum Lesen: schreiben -> SIGSEGV", writer(none) == SIGSEGV && writer(read_only) == SIGSEGV);
    int zero = *read_only == 0 && mprotect((void *)read_only, PAGE, PROT_READ | PROT_WRITE) == 0;
    check("mmap nur zum Lesen: Nullen; nach mprotect geht Schreiben", zero && writer(read_only) == 0);
    check("Schutzseite, die die C-Bibliothek unter jeden Fadenstapel legt: schreiben -> SIGSEGV", writer(NULL) == SIGSEGV);
}

/* `madvise` with `advice` for the page at `p`: 1 done, 0 refused as unknown, -1 anything else */
static int advised(volatile void *p, int advice) {
    if (madvise((void *)p, PAGE, advice) == 0) return 1;
    return errno == EINVAL ? 0 : -1;
}

/* What `madvise` says it did is so. The C library (from glibc 2.42 on) asks it for the guard page below every thread's
 * stack, and libraries with random numbers for a page a child finds empty; refused, both take their other way. */
static void advice(void) {
    volatile char *p = mmap(NULL, 2 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check("madvise mit einem Rat, den es nicht gibt: EINVAL", advised(p, -1) == 0);
    p[0] = p[PAGE] = 7;
    int guard = advised(p, 102 /* MADV_GUARD_INSTALL */);
    check("madvise MADV_GUARD_INSTALL: die Seite ist gesperrt, oder EINVAL", guard == 0 || (guard == 1 && writer(p) == SIGSEGV));
    int wipe = advised(p + PAGE, 18 /* MADV_WIPEONFORK */), st = 0;
    pid_t c = fork();
    if (c == 0) _exit(p[PAGE] == 0 ? 0 : 1);
    int empty = waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0;
    check("madvise MADV_WIPEONFORK: das Kind findet die Seite leer, oder EINVAL", wipe == 0 || (wipe == 1 && empty));
}

/* sets the rights of two pages at `code` and calls what is there; -1: the rights were refused */
static int call(unsigned char *code) {
    return mprotect(code, 2 * PAGE, PROT_READ | PROT_EXEC) == 0 ? ((int (*)(void))code)() : -1;
}

/* a large reservation without any right, of which pieces are opened: how a runtime takes memory for the code it makes */
static void made_code(void) {
    static const unsigned char gives_42[] = {0xb8, 42, 0, 0, 0, 0xc3}; /* mov eax, 42; ret */
    unsigned char *heap = mmap(NULL, 64UL << 20, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    unsigned char *code = heap + 16 * PAGE;
    int open = heap != MAP_FAILED && mprotect(code, 2 * PAGE, PROT_READ | PROT_WRITE) == 0;
    if (open) memcpy(code, gives_42, sizeof gives_42);
    check("Reservierung ohne Rechte: ein Stück beschreibbar, dann ausführbar, der Code läuft", open && call(code) == 42);
    int shut = open && writer(code) == SIGSEGV && writer(code + PAGE) == SIGSEGV;
    check("sie ist danach nicht beschreibbar, und neben dem Stück war sie es nie",
          shut && writer(code - 1) == SIGSEGV && writer(code + 2 * PAGE) == SIGSEGV);
    open = open && mprotect(code, 2 * PAGE, PROT_READ | PROT_WRITE) == 0;
    if (open) code[1] = 43;
    check("wieder beschreibbar, geändert, wieder ausführbar", open && call(code) == 43);
    if (heap != MAP_FAILED) munmap(heap, 64UL << 20);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    kernel_stack_pages();
    main_stack();
    thread_stack();
    never_writable();
    advice();
    made_code();
    printf("STAPELTEST: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails ? 1 : 0;
}
