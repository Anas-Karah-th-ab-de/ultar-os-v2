/* Threads of one program that want into the kernel while a sibling is at work there (paging/mark.rs, OFFEN-PLAN 3.29): one of
 * them works in the kernel for an address space at a time, and who waits for longer than a moment gives its processor up and makes
 * its call when it is its turn. Under the load of threads that make one long call after the other:
 *  1. every call happens exactly once: what the others write into pipes of their own comes out in order, complete, under a
 *     shower of signals, too, and pages they map, fill and let go hold what they wrote;
 *  2. nobody waits for ever: the longest round of any of them stays short, however eager the long callers are;
 *  3. a thread that only computes is not held up by them either;
 *  4. the program can end at any moment: by exit_group of one thread, by a signal from outside, by execve of one thread; its
 *     memory and its threads go with it, and a child of fork and of vfork + execve works as ever.
 * Prints "MARKTEST: ALLES OK" when everything holds. `marktest <sec>`: parts 1 to 3 for so long (5); `marktest ende <n>`: the
 * program of part 4, ends with n. */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <x86intrin.h>

#define LONG 2        // threads that make long calls
#define PIPES 4       // threads with a pipe each
#define MAPPERS 2     // threads that map, fill and let go
#define ROUND_MS 2000 // no round of the others may take longer (on a busy host one long call takes 0.1 s)
static int failures;
static volatile int go, over; // all of them begin at once, and end
static volatile long heard;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok  " : "FEHLER", what);
    if (!ok) failures++;
}

static long now_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000 + t.tv_nsec / 1000;
}

struct worker {
    pthread_t thread;
    volatile long rounds, longest, wrong;
};

static void wait_for_go(void) {
    while (!go) usleep(1000);
}

static void took(struct worker *w, long since) {
    long us = now_us() - since;
    if (us > w->longest) w->longest = us;
    w->rounds++;
}

// one call of some milliseconds after the other: a MiB of random numbers each (fewer when a signal comes)
static void *long_calls(void *arg) {
    struct worker *w = arg;
    static __thread char numbers[1 << 20];
    wait_for_go();
    while (!over) {
        long since = now_us();
        if (getrandom(numbers, sizeof numbers, 0) <= 0 && errno != EINTR) w->wrong++;
        took(w, since);
    }
    return 0;
}

// numbers through a pipe: one that a call left out or made twice shows at once
static void *through_pipe(void *arg) {
    struct worker *w = arg;
    int p[2];
    if (pipe(p)) return w->wrong++, (void *)0;
    wait_for_go();
    for (uint64_t sent = 1; !over; sent++) {
        long since = now_us();
        uint64_t got = 0;
        ssize_t n;
        while ((n = write(p[1], &sent, sizeof sent)) < 0 && errno == EINTR) {}
        if (n != sizeof sent) w->wrong++;
        while ((n = read(p[0], &got, sizeof got)) < 0 && errno == EINTR) {}
        if (n != sizeof got || got != sent) w->wrong++;
        took(w, since);
    }
    close(p[0]), close(p[1]);
    return 0;
}

// pages that come at the first touch, hold what was written, and are gone afterwards
static void *mapper(void *arg) {
    struct worker *w = arg;
    enum { PAGES = 48 };
    wait_for_go();
    for (uint64_t mark = (uintptr_t)w; !over; mark += 0x9e3779b97f4a7c15ull) {
        long since = now_us();
        uint64_t *m = mmap(0, PAGES * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (m == MAP_FAILED) return w->wrong++, (void *)0;
        for (int i = 0; i < PAGES; i++) w->wrong += m[i * 512 + 7] != 0, m[i * 512 + 7] = mark + i;
        for (int i = 0; i < PAGES; i++) w->wrong += m[i * 512 + 7] != mark + i;
        if (munmap(m, PAGES * 4096)) w->wrong++;
        took(w, since);
    }
    return 0;
}

// it asks nobody, not even for the time: its longest pause in ticks of the time stamp counter
static void *computer(void *arg) {
    struct worker *w = arg;
    wait_for_go();
    for (uint64_t last = __rdtsc(); !over; w->rounds++) {
        uint64_t now = __rdtsc();
        if ((long)(now - last) > w->longest) w->longest = now - last;
        last = now;
    }
    return 0;
}

static void on_signal(int sig) { (void)sig, heard++; }

static long sum(struct worker *w, int n, int what) {
    long all = 0;
    for (int i = 0; i < n; i++) {
        long v = what == 0 ? w[i].rounds : what == 1 ? w[i].wrong : w[i].longest;
        all = what == 2 ? (v > all ? v : all) : all + v;
    }
    return all;
}

static int least(struct worker *w, int n, long rounds) {
    for (int i = 0; i < n; i++) if (w[i].rounds < rounds) return 0;
    return 1;
}

static void together(int seconds) {
    static struct worker calls[LONG], pipes[PIPES], maps[MAPPERS], sums;
    struct itimerval every = {{0, 2000}, {0, 2000}}, off = {{0, 0}, {0, 0}};
    pthread_create(&sums.thread, 0, computer, &sums);
    for (int i = 0; i < LONG; i++) pthread_create(&calls[i].thread, 0, long_calls, &calls[i]);
    for (int i = 0; i < PIPES; i++) pthread_create(&pipes[i].thread, 0, through_pipe, &pipes[i]);
    for (int i = 0; i < MAPPERS; i++) pthread_create(&maps[i].thread, 0, mapper, &maps[i]);
    struct sigaction act = {.sa_handler = on_signal};
    sigaction(SIGALRM, &act, 0);
    setitimer(ITIMER_REAL, &every, 0);
    uint64_t ticks = __rdtsc();
    long begin = now_us(), end = begin + seconds * 1000000L;
    go = 1;
    while (now_us() < end) usleep(100000);
    setitimer(ITIMER_REAL, &off, 0);
    over = 1;
    for (int i = 0; i < LONG; i++) pthread_join(calls[i].thread, 0);
    for (int i = 0; i < PIPES; i++) pthread_join(pipes[i].thread, 0);
    for (int i = 0; i < MAPPERS; i++) pthread_join(maps[i].thread, 0);
    pthread_join(sums.thread, 0);
    long pause = sums.longest / (long)((__rdtsc() - ticks) / (uint64_t)(now_us() - begin));
    printf("     lange Rufe %ld (laengster %ld us); Rohre %ld Runden (%ld us); Seiten %ld Runden (%ld us); Signale %ld; Pause beim Rechnen %ld us\n",
           sum(calls, LONG, 0), sum(calls, LONG, 2), sum(pipes, PIPES, 0), sum(pipes, PIPES, 2), sum(maps, MAPPERS, 0), sum(maps, MAPPERS, 2),
           heard, pause);
    check(sum(calls, LONG, 2) > 1000 && sum(calls, LONG, 0) > 10 * seconds, "ein Faden nach dem anderen ist fuer Millisekunden im Kern");
    check(sum(pipes, PIPES, 1) == 0, "jeder Ruf der anderen geschieht genau einmal, auch unter Signalen");
    check(sum(maps, MAPPERS, 1) == 0, "ihre Seiten halten, was sie schreiben");
    check(sum(calls, LONG, 1) == 0 && heard > 2 * seconds, "Signale kommen an, und kein Ruf scheitert");
    // (a round of a mapper is 50 times into the kernel: with one of them for each long call it makes about one a second)
    check(least(pipes, PIPES, 5 * seconds) && least(maps, MAPPERS, 2 * seconds), "alle kommen voran");
    check(sum(pipes, PIPES, 2) < ROUND_MS * 1000 && sum(maps, MAPPERS, 2) < ROUND_MS * 1000, "keiner wartet lange");
    check(sums.rounds > 0 && pause < ROUND_MS * 1000, "ein Faden, der nur rechnet, auch nicht");
}

// the same load in a child; what happens to it says `how`
static _Noreturn void child(const char *how, const char *self) {
    static struct worker w[LONG + PIPES + MAPPERS];
    for (int i = 0; i < LONG + PIPES + MAPPERS; i++)
        pthread_create(&w[i].thread, 0, i < LONG ? long_calls : i < LONG + PIPES ? through_pipe : mapper, &w[i]);
    usleep(30000);
    if (*how == 'x') execl(self, self, "ende", "5", (char *)0);
    if (*how == 'g') syscall(SYS_exit_group, 7);
    for (;;) pause();
}

static int ends_as(const char *how, const char *self) {
    int st = 0;
    long since = now_us();
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) child(how, self);
    if (*how == 'k') usleep(60000), kill(c, SIGKILL);
    if (waitpid(c, &st, 0) != c) return 0;
    if (now_us() - since > 5000000) printf("     (%s: %ld ms)\n", how, (now_us() - since) / 1000);
    if (*how == 'k') return WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL;
    return WIFEXITED(st) && WEXITSTATUS(st) == (*how == 'x' ? 5 : 7);
}

static void endings(const char *self) {
    int left = 0, killed = 0, replaced = 0;
    volatile int born = 0;
    enum { TIMES = 8 };
    for (int i = 0; i < TIMES; i++) left += ends_as("gruppe", self), killed += ends_as("kill", self), replaced += ends_as("x-exec", self);
    check(left == TIMES, "ein Faden beendet das Programm, waehrend die anderen im Kern sind oder darauf warten");
    check(killed == TIMES, "SIGKILL von aussen ebenso");
    check(replaced == TIMES, "execve eines Fadens ebenso: das neue Programm laeuft allein");
    // children while the siblings are at it
    struct worker w[LONG + PIPES] = {0};
    over = 0;
    for (int i = 0; i < LONG + PIPES; i++) pthread_create(&w[i].thread, 0, i < LONG ? long_calls : through_pipe, &w[i]);
    for (int i = 0; i < TIMES; i++) {
        int a = 0, b = 0;
        pid_t c = fork();
        if (c == 0) _exit(3);
        born += waitpid(c, &a, 0) == c && WIFEXITED(a) && WEXITSTATUS(a) == 3;
        c = vfork();
        if (c == 0) execl(self, self, "ende", "4", (char *)0), _exit(127);
        born += waitpid(c, &b, 0) == c && WIFEXITED(b) && WEXITSTATUS(b) == 4;
    }
    over = 1;
    for (int i = 0; i < LONG + PIPES; i++) pthread_join(w[i].thread, 0);
    check(born == 2 * TIMES && sum(w, LONG + PIPES, 1) == 0, "fork und vfork mit execve gehen daneben wie immer");
}

int main(int argc, char **argv) {
    if (argc == 3 && strcmp(argv[1], "ende") == 0) return atoi(argv[2]);
    char self[256];
    setvbuf(stdout, NULL, _IONBF, 0);
    snprintf(self, sizeof self, "%s%s", strchr(argv[0], '/') ? "" : "/bin/", argv[0]);
    together(argc == 2 ? atoi(argv[1]) : 5);
    endings(self);
    printf(failures ? "MARKTEST: FEHLER (%d)\n" : "MARKTEST: ALLES OK\n", failures);
    return failures != 0;
}
