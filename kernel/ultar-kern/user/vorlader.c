// Wine's preloader in small (OFFEN-PLAN 2.22): a program bound to 0x7d400000, as that one is. It and what it starts have
// memory at every address a Windows program insists on – most 64-bit ones without relocations at 0x140000000 –, whatever
// memory the machine itself has there: the kernel gives such a program a view of its own (kernel/ultar-kern/src/paging/
// sicht.rs), and everybody else keeps what they had. Every line passes unchanged on Linux 6.18.
//   vorlader              the checks; last line "VORLADER: ALLES OK"
//   vorlader wo           prints where its stack and a new mapping lie
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif
#define PG 4096UL
#define MB (1UL << 20)
#define RW (PROT_READ | PROT_WRITE)
#define EXE ((char *)0x140000000UL)   // where a 64-bit Windows program is bound to, unless its maker chose otherwise
#define EXE_SIZE (256 * MB)
#define DLL ((char *)0x180000000UL)   // and a library
#define THREADS 4

static int failures;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    if (!ok) failures++;
}

static char *at(char *where, size_t len, int prot, int flags, int fd) {
    return mmap(where, len, prot, flags | MAP_FIXED_NOREPLACE | (fd < 0 ? MAP_ANONYMOUS : 0), fd, 0);
}

// every page: its address and `salt` at both ends
static void fill(char *p, size_t len, uint64_t salt) {
    for (char *e = p + len; p < e; p += PG) *(uint64_t *)p = *(uint64_t *)(p + PG - 8) = (uint64_t)p ^ salt;
}

static int filled(const char *p, size_t len, uint64_t salt) {
    for (const char *e = p + len; p < e; p += PG)
        if (*(uint64_t *)p != ((uint64_t)p ^ salt) || *(uint64_t *)(p + PG - 8) != ((uint64_t)p ^ salt)) return 0;
    return 1;
}

static int slurp(const char *path, char *out, size_t size) {
    int f = open(path, O_RDONLY), n = 0;
    for (ssize_t r; f >= 0 && (r = read(f, out + n, size - 1 - n)) > 0;) n += r;
    if (f >= 0) close(f);
    out[n] = 0;
    return f >= 0;
}

static void view(void) {
    static char t[8192];
    if (!slurp("/proc/ultar/kpti", t, sizeof t)) {
        printf("skip   not the Ultar kernel: no view to look at\n");
        return;
    }
    check(strstr(t, "eigene-sicht bereit") != NULL, "the kernel can give a program a view of its own");
    int ok = strstr(t, "fremde-kernseiten 0\n") && strstr(t, "selbstpruefung ok");
    check(ok, "this program has one, and nothing of the kernel is in it but the entry pages");
    if (!ok) printf("%s", t);
}

static void places(void) {
    check((uintptr_t)&failures >> 24 == 0x7d, "bound to 0x7d400000, and runs there");
    char *shared = at((char *)0x7ffe0000UL, PG, RW, MAP_PRIVATE, -1);
    check(shared == (char *)0x7ffe0000UL && (*shared = 1), "0x7ffe0000: the page every Windows program shares with the system");
    check(at(EXE, EXE_SIZE, RW, MAP_PRIVATE, -1) == EXE, "0x140000000: 256 MiB");
    check(at(DLL, 64 * MB, RW, MAP_PRIVATE, -1) == DLL, "0x180000000: 64 MiB");
    check(at(EXE + PG, PG, RW, MAP_PRIVATE, -1) == MAP_FAILED && errno == EEXIST, "a place that is taken: EEXIST");
    char *first = (char *)0x100000000UL, *last = (char *)0xffffffff000UL;
    check(at(first, PG, RW, MAP_PRIVATE, -1) == first && at(last, PG, RW, MAP_PRIVATE, -1) == last && (*first = 1) && (*last = 2) && *first == 1, "the first page above 4 GiB and the last below 16 TiB");
    munmap(first, PG), munmap(last, PG);
    char *wish = mmap((char *)0x200000000UL, 3 * PG, RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check(wish == (char *)0x200000000UL && munmap(wish, 3 * PG) == 0, "a mere wish for such an address is heard");
    char *any = mmap(NULL, PG, RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check((uintptr_t)any >> 40, "who wishes for nothing gets a place far above, as before");
    munmap(any, PG);
}

static sigjmp_buf back;
static void *volatile fault_at;
static volatile int fault_code;
static volatile int on_that_stack;

static void on_fault(int sig, siginfo_t *si, void *uc) {
    int here;
    (void)sig, (void)uc;
    fault_at = si->si_addr;
    fault_code = si->si_code;
    on_that_stack = (char *)&here >= DLL && (char *)&here < DLL + 64 * MB;
    siglongjmp(back, 1);
}

// the access faulted there with this code, and the handler ran on the stack above 4 GiB
static int faults(char *p, int write, int code) {
    fault_at = NULL, on_that_stack = 0;
    if (sigsetjmp(back, 1) == 0) {
        if (write) *(volatile char *)p = 1;
        else (void)*(volatile char *)p;
        return 0;
    }
    return fault_at == p && fault_code == code && on_that_stack;
}

static void used(void) {
    fill(EXE, EXE_SIZE, 1);
    fill(DLL, 64 * MB, 2);
    check(filled(EXE, EXE_SIZE, 1) && filled(DLL, 64 * MB, 2), "every page keeps what was written into it");
    static const unsigned char code[] = {0xb8, 42, 0, 0, 0, 0xc3}; // mov eax, 42; ret
    memcpy(EXE + PG, code, sizeof code);
    int ok = mprotect(EXE + PG, PG, PROT_READ | PROT_EXEC) == 0;
    check(ok && ((int (*)(void))(EXE + PG))() == 42, "code runs there");
    stack_t alt = {.ss_sp = DLL + 32 * MB, .ss_size = 65536};
    struct sigaction sa = {.sa_sigaction = on_fault, .sa_flags = SA_SIGINFO | SA_ONSTACK}, old;
    ok = sigaltstack(&alt, NULL) == 0 && sigaction(SIGSEGV, &sa, &old) == 0;
    check(ok && faults(EXE + PG, 1, SEGV_ACCERR), "writing over it: a fault with its address, handled on a stack that lies there, too");
    check(faults(EXE + EXE_SIZE, 0, SEGV_MAPERR), "behind the program there is nothing");
    sigaction(SIGSEGV, &old, NULL);
    mprotect(EXE + PG, PG, RW);
    fill(EXE + PG, PG, 1);
}

// system calls read and write memory there; files are mapped there, as Wine does it with a program's parts
static void calls_and_files(void) {
    int p[2], ok = pipe(p) == 0;
    ok = ok && write(p[1], EXE + 3 * PG - 100, 5000) == 5000 && read(p[0], DLL + 5 * PG - 700, 5000) == 5000;
    check(ok && !memcmp(EXE + 3 * PG - 100, DLL + 5 * PG - 700, 5000), "write and read, from there to there");
    close(p[0]), close(p[1]);
    char name[64], b[8] = "";
    snprintf(name, sizeof name, "/tmp/vorlader-%d", (int)getpid());
    int f = open(name, O_RDWR | O_CREAT | O_TRUNC, 0600);
    char *one = (char *)0x160000000UL, *both = (char *)0x161000000UL;
    ok = write(f, EXE, 8 * PG) == (ssize_t)(8 * PG) && at(one, 8 * PG, RW, MAP_PRIVATE, f) == one && at(both, 8 * PG, RW, MAP_SHARED, f) == both;
    check(ok && !memcmp(one, EXE, 8 * PG) && !memcmp(both, EXE, 8 * PG), "a file, mapped there for itself and shared");
    memcpy(one + 2 * PG, "eigenes", 8), memcpy(both + 3 * PG, "geteilt", 8);
    ok = pread(f, b, 8, 3 * PG) == 8 && !strcmp(b, "geteilt") && !memcmp(one + 3 * PG, both + 3 * PG, 8);
    ok = ok && pread(f, b, 8, 2 * PG) == 8 && strcmp(b, "eigenes") != 0;
    check(ok, "what is written shared is in the file, the rest is not");
    munmap(one, 8 * PG), munmap(both, 8 * PG);
    close(f), unlink(name);
    static char maps[1 << 16];
    check(slurp("/proc/self/maps", maps, sizeof maps) && strstr(maps, "\n140000000-150000000 rw-p"), "/proc/self/maps names it");
}

static int wait_for(pid_t c) {
    int st = -1;
    return waitpid(c, &st, 0) == c && WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

static void children(void) {
    pid_t c = fork();
    if (c == 0) {
        int ok = filled(EXE, EXE_SIZE, 1);
        fill(EXE, EXE_SIZE / 2, 7);
        _exit(ok && filled(EXE, EXE_SIZE / 2, 7) && filled(EXE + EXE_SIZE / 2, EXE_SIZE / 2, 1) ? 0 : 1);
    }
    check(c > 0 && wait_for(c) == 0, "a child has it all and changes its own");
    check(filled(EXE, EXE_SIZE, 1), "the parent's stays");
    int seen[4][2] = {{0}}, n = 0, p[2];
    for (; n < 4; n++) {
        char line[64] = "", *e = line;
        if (pipe(p) != 0) break;
        if ((c = fork()) == 0) {
            dup2(p[1], 1);
            execl("/proc/self/exe", "vorlader", "wo", (char *)NULL);
            _exit(127);
        }
        close(p[1]);
        for (ssize_t r; e < line + 60 && (r = read(p[0], e, line + 60 - e)) > 0;) e += r;
        close(p[0]);
        if (wait_for(c) != 0 || sscanf(line, "%x %x", &seen[n][0], &seen[n][1]) != 2) break;
    }
    int same = n < 4;
    for (int i = 0; i < n; i++)
        for (int j = 0; j < i; j++) same |= seen[i][0] == seen[j][0] || seen[i][1] == seen[j][1];
    check(!same, "four starts: stack and mappings at four places each");
}

static volatile int wrong;

// maps, writes, gives back and maps again, at places of its own
static void *worker(void *arg) {
    char *mine = (char *)0x300000000UL + (uintptr_t)arg * (1UL << 30);
    for (int i = 0; i < 400; i++) {
        size_t len = (1 + i % 7) * 16 * PG;
        if (at(mine, len, RW, MAP_PRIVATE, -1) != mine) return wrong++, NULL;
        for (size_t o = 0; o < len; o += PG)
            if (mine[o]) wrong++;
        fill(mine, len, i);
        if (!filled(mine, len, i) || munmap(mine, len) != 0) wrong++;
    }
    return NULL;
}

static void threads(void) {
    pthread_t t[THREADS];
    for (uintptr_t i = 0; i < THREADS; i++) pthread_create(&t[i], NULL, worker, (void *)i);
    for (int i = 0; i < THREADS; i++) pthread_join(t[i], NULL);
    check(wrong == 0, "four threads map and give back at once: always their own pages, always empty at first");
}

// While another program holds memory: on a machine with memory at these very addresses its pages lie there, too
static void beside_others(void) {
    static char t[4096];
    char mb[16], b;
    char *m = slurp("/proc/meminfo", t, sizeof t) ? strstr(t, "MemAvailable:") : NULL;
    long there = m ? strtol(m + 13, NULL, 10) >> 10 : 0, most = there - 900;
    int say[2], go[2];
    if (most < 64 || pipe(say) || pipe(go)) {
        printf("skip   no memory for another program beside this one\n");
        return;
    }
    snprintf(mb, sizeof mb, "%ld", most > 6000 ? 6000 : most);
    pid_t c = fork();
    if (c == 0) {
        dup2(go[0], 0), dup2(say[1], 1);
        execl("/bin/winetest", "winetest", "halte", mb, (char *)NULL);
        execl("./winetest", "winetest", "halte", mb, (char *)NULL);
        _exit(127);
    }
    close(say[1]);
    int ok = read(say[0], &b, 1) == 1;
    char *more = (char *)0x1c0000000UL;
    ok = ok && at(more, 512 * MB, RW, MAP_PRIVATE, -1) == more;
    if (ok) fill(more, 512 * MB, 9);
    ok = ok && filled(more, 512 * MB, 9) && filled(EXE, EXE_SIZE, 1) && munmap(more, 512 * MB) == 0;
    ok = write(go[1], "g", 1) == 1 && ok;
    char what[128];
    snprintf(what, sizeof what, "beside a program that holds %s MiB: neither finds the other's bytes in its memory", mb);
    check(wait_for(c) == 0 && ok, what);
    close(say[0]), close(go[0]), close(go[1]);
}

static void price(void) {
    struct timespec a, b;
    clock_gettime(CLOCK_MONOTONIC, &a);
    for (int i = 0; i < 100000; i++) getppid();
    clock_gettime(CLOCK_MONOTONIC, &b);
    printf("       a system call: %ld ns\n", ((b.tv_sec - a.tv_sec) * 1000000000L + b.tv_nsec - a.tv_nsec) / 100000);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc > 1 && !strcmp(argv[1], "wo")) {
        char *any = mmap(NULL, PG, RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        return printf("%x %x\n", (unsigned)((uintptr_t)&any >> 12), (unsigned)((uintptr_t)any >> 12)) < 0;
    }
    view();
    places();
    used();
    calls_and_files();
    children();
    threads();
    beside_others();
    check(filled(EXE, EXE_SIZE, 1), "and at the end all is as it was");
    price();
    if (failures) printf("VORLADER: %d FEHLER\n", failures);
    else printf("VORLADER: ALLES OK\n");
    return failures != 0;
}
