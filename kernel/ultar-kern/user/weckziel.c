// Waiting per object (docs/architecture/adr-warten-je-objekt.md): an event wakes the threads that wait
// for exactly this object - and nobody is left asleep.
//
//   weckziel [threads] [rounds]   the test; verdict line "WECKZIEL: ALLES OK" or "WECKZIEL: FEHLER ..."
//   weckziel stoerer <hz> <sec>   a source of events nobody waits for: writes and reads its own
//                                 eventfd <hz> times a second (two events each) for <sec> seconds
//
// The test: N threads wait, each for an object of its own - in a blocking read of a pipe, an
// eventfd or a Unix socket, in poll, epoll_wait and select. A writer sends to one thread at a time
// (and then to all at once); checked is that the thread gets its data in time, that nobody else gets
// any, that close/shutdown, epoll_ctl and timerfd_settime from another thread end a wait, that a
// writer blocked on a full pipe goes on when the reader makes room - and, from the kernel's own
// counters in /proc/ultar/gruppen, that the wake-ups are about as many as the messages. A last
// round tells how long a thread waits for its wake-up while the writer goes on computing (no
// call of the writer lets its processor look for the woken thread).
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/timerfd.h>
#include <time.h>
#include <unistd.h>

enum { KINDS = 6, MAX_THREADS = 256, LATE_MS = 500, LIMIT_MS = 5000 };
// The word that ends a waiter (an eventfd takes no larger values than 2^64 - 2).
#define STOP (1ULL << 40)
static const char *KIND[KINDS] = {"read(pipe)", "read(eventfd)", "read(unix)", "poll(pipe)", "epoll(unix)", "select(eventfd)"};

struct waiter {
    int kind, rd, wr, idle, ep;
    atomic_ulong got, sum;
    atomic_int done;
    pthread_t thread;
};
static struct waiter W[MAX_THREADS];
static int failures;

static uint64_t now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static uint64_t now_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000 + t.tv_nsec / 1000;
}

static void nap_us(long us) {
    struct timespec t = {us / 1000000, (us % 1000000) * 1000};
    nanosleep(&t, NULL);
}

static void fail(const char *what, int i) {
    printf("weckziel: FEHLER %s (Faden %d)\n", what, i);
    failures++;
}

// Waits until the waiter's object has data, the way its kind says; 0: the wait failed.
static int wait_ready(struct waiter *w) {
    if (w->kind == 3) {
        struct pollfd p[2] = {{w->rd, POLLIN, 0}, {w->idle, POLLIN, 0}};
        return poll(p, 2, -1) > 0 && (p[0].revents & (POLLIN | POLLHUP));
    }
    if (w->kind == 4) {
        struct epoll_event e;
        return epoll_wait(w->ep, &e, 1, -1) == 1 && e.data.fd == w->rd;
    }
    if (w->kind == 5) {
        fd_set s;
        FD_ZERO(&s);
        FD_SET(w->rd, &s);
        return select(w->rd + 1, &s, NULL, NULL, NULL) == 1;
    }
    return 1; // the read itself blocks
}

static void *waiter_main(void *arg) {
    struct waiter *w = arg;
    for (;;) {
        uint64_t v = 0;
        if (!wait_ready(w))
            break;
        ssize_t n = read(w->rd, &v, 8);
        if (n != 8 || v == STOP)
            break; // end of file or the stop word
        atomic_fetch_add(&w->sum, v);
        atomic_fetch_add(&w->got, 1);
    }
    atomic_store(&w->done, 1);
    return NULL;
}

static int make_waiter(struct waiter *w, int kind) {
    int p[2], q[2];
    w->kind = kind;
    w->idle = w->ep = -1;
    if (kind == 0 || kind == 3) {
        if (pipe(p)) return 0;
        w->rd = p[0], w->wr = p[1];
    } else if (kind == 1 || kind == 5) {
        w->rd = w->wr = eventfd(0, 0);
        if (w->rd < 0) return 0;
    } else {
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, p)) return 0;
        w->rd = p[0], w->wr = p[1];
    }
    if (kind == 3) {
        w->idle = eventfd(0, 0); // a second object in the same poll that never gets data
    }
    if (kind == 4) {
        struct epoll_event e = {.events = EPOLLIN, .data.fd = w->rd};
        w->ep = epoll_create1(0);
        if (pipe(q) || w->ep < 0 || epoll_ctl(w->ep, EPOLL_CTL_ADD, w->rd, &e)) return 0;
        e.data.fd = q[0];
        w->idle = q[1];
        if (epoll_ctl(w->ep, EPOLL_CTL_ADD, q[0], &e)) return 0;
    }
    return pthread_create(&w->thread, NULL, waiter_main, w) == 0;
}

// The kernel's count of threads woken from poll-like and from blocking waits since the start
// (/proc/ultar/gruppen, line "weckungen <poll> <net> ..."); 0: not this kernel.
static int kernel_wakes(unsigned long *wakes) {
    char line[4096];
    FILE *f = fopen("/proc/ultar/gruppen", "r");
    int ok = 0;
    if (!f) return 0;
    while (fgets(line, sizeof line, f)) {
        unsigned long a, b;
        if (sscanf(line, "weckungen %lu %lu", &a, &b) == 2) {
            *wakes = a + b;
            ok = 1;
        }
    }
    fclose(f);
    return ok;
}

// Waits until waiter `i` took `want` messages; the time it took in ms, or -1 after LIMIT_MS.
static long await(int i, unsigned long want) {
    uint64_t t = now_ms();
    while (atomic_load(&W[i].got) < want) {
        if (now_ms() - t > LIMIT_MS) return -1;
        nap_us(200);
    }
    return (long)(now_ms() - t);
}

static void *filler_main(void *arg) {
    int fd = *(int *)arg;
    static char block[1 << 20];
    return (void *)(long)(write(fd, block, sizeof block) == (ssize_t)sizeof block);
}

static void *epoll_late_main(void *arg) {
    struct epoll_event e;
    return (void *)(long)(epoll_wait(*(int *)arg, &e, 1, 4 * LIMIT_MS) == 1);
}

static void *timer_late_main(void *arg) {
    uint64_t v;
    return (void *)(long)(read(*(int *)arg, &v, 8) == 8);
}

// Runs `f(arg)` in a thread, lets it block, calls `poke()`, and wants the thread back in time.
static void late_case(const char *name, void *(*f)(void *), int *arg, void (*poke)(int), int poke_arg) {
    pthread_t t;
    void *r = NULL;
    uint64_t t0;
    pthread_create(&t, NULL, f, arg);
    nap_us(100000);
    t0 = now_ms();
    poke(poke_arg);
    pthread_join(t, &r);
    long ms = (long)(now_ms() - t0);
    printf("weckziel: %s: %s nach %ld ms\n", name, r ? "geweckt" : "NICHT geweckt", ms);
    if (!r || ms > 2 * LATE_MS) fail(name, -1);
}

static int late_ep, late_ev, late_timer, fill_pipe[2];
static void poke_epoll(int unused) {
    struct epoll_event e = {.events = EPOLLIN, .data.fd = late_ev};
    (void)unused;
    epoll_ctl(late_ep, EPOLL_CTL_ADD, late_ev, &e);
}
static void poke_timer(int unused) {
    struct itimerspec s = {{0, 0}, {0, 20 * 1000000}};
    (void)unused;
    timerfd_settime(late_timer, 0, &s, NULL);
}
static void poke_drain(int unused) {
    static char block[65536];
    size_t left = 1 << 20;
    (void)unused;
    while (left > 0) {
        ssize_t n = read(fill_pipe[0], block, sizeof block);
        if (n <= 0) break;
        left -= (size_t)n;
    }
}

static int stoerer(long hz, long sec) {
    int fd = eventfd(0, 0);
    uint64_t one = 1, v, end = now_ms() + (uint64_t)sec * 1000, n = 0;
    if (fd < 0 || hz <= 0) return 1;
    while (now_ms() < end) {
        if (write(fd, &one, 8) != 8 || read(fd, &v, 8) != 8) return 1;
        n++;
        nap_us(1000000 / hz);
    }
    printf("weckziel: stoerer fertig, %lu Durchgaenge (je 2 Ereignisse)\n", (unsigned long)n);
    return 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc >= 4 && !strcmp(argv[1], "stoerer"))
        return stoerer(atol(argv[2]), atol(argv[3]));
    int n = argc > 1 ? atoi(argv[1]) : 48, rounds = argc > 2 ? atoi(argv[2]) : 300;
    if (n < KINDS || n > MAX_THREADS || rounds < 1) {
        printf("WECKZIEL: FEHLER Aufruf: weckziel [Faeden %d..%d] [Runden]\n", KINDS, MAX_THREADS);
        return 2;
    }
    for (int i = 0; i < n; i++) {
        if (!make_waiter(&W[i], i % KINDS)) {
            printf("WECKZIEL: FEHLER Faden %d (%s) nicht angelegt: %s\n", i, KIND[i % KINDS], strerror(errno));
            return 1;
        }
    }
    nap_us(300000); // everybody blocks
    unsigned long wakes0 = 0, wakes1 = 0, sent[MAX_THREADS] = {0}, sums[MAX_THREADS] = {0};
    int counted = kernel_wakes(&wakes0);
    long worst = 0, late = 0;
    unsigned seed = 12345;
    // 1. one message at a time, to one thread
    for (int r = 1; r <= rounds; r++) {
        seed = seed * 1103515245u + 12345u;
        int i = (int)((seed >> 8) % (unsigned)n);
        uint64_t v = (uint64_t)r;
        if (write(W[i].wr, &v, 8) != 8) {
            fail("write", i);
            break;
        }
        sent[i]++, sums[i] += v;
        long ms = await(i, sent[i]);
        if (ms < 0) {
            fail("haengt: Nachricht nicht angekommen", i);
            break;
        }
        if (ms > worst) worst = ms;
        if (ms > LATE_MS) late++;
    }
    if (counted) kernel_wakes(&wakes1);
    unsigned long single = wakes1 - wakes0;
    // 2. all at once, several times
    for (int b = 0; b < 5 && !failures; b++) {
        for (int i = 0; i < n; i++) {
            uint64_t v = 1000000 + (uint64_t)b;
            if (write(W[i].wr, &v, 8) != 8) fail("write (alle)", i);
            sent[i]++, sums[i] += v;
        }
        for (int i = 0; i < n; i++) {
            long ms = await(i, sent[i]);
            if (ms < 0) fail("haengt nach Sammelsendung", i);
            else if (ms > worst) worst = ms;
        }
    }
    // 2b. the writer goes on computing after each message: how long until the thread has it
    uint64_t busy_sum = 0, busy_max = 0;
    int busy_rounds = 100;
    for (int r = 0; r < busy_rounds && !failures; r++) {
        int i = r % n;
        uint64_t v = 2000000 + (uint64_t)r, t0 = now_us(), dt = 0;
        if (write(W[i].wr, &v, 8) != 8) fail("write (rechnend)", i);
        sent[i]++, sums[i] += v;
        // (no system call while it waits: one would hold the address space's place in the kernel
        // that the woken thread of this very process needs to be resumed)
        for (uint64_t spins = 0; atomic_load(&W[i].got) < sent[i] && spins < 4000000000ull; spins++) __builtin_ia32_pause();
        dt = now_us() - t0;
        if (atomic_load(&W[i].got) < sent[i]) fail("haengt (Schreiber rechnet weiter)", i);
        busy_sum += dt;
        if (dt > busy_max) busy_max = dt;
        nap_us(2000);
    }
    printf("weckziel: Schreiber rechnet weiter: Nachricht beim Faden nach %lu us im Mittel, laengstens %lu us\n", (unsigned long)(busy_sum / busy_rounds), (unsigned long)busy_max);
    for (int i = 0; i < n; i++) {
        if (atomic_load(&W[i].got) != sent[i] || atomic_load(&W[i].sum) != sums[i]) fail("falsche Daten oder Anzahl", i);
    }
    printf("weckziel: %d Faeden, %d Einzelnachrichten, laengste Wartezeit %ld ms, verspaetet (> %d ms) %ld\n", n, rounds, worst, LATE_MS, late);
    if (late) fail("zu spaet geweckt (Nachschau statt Ereignis)", -1);
    if (counted) {
        // every message wakes its thread once (twice for poll kinds that then read); a kernel that
        // wakes everybody shows about `n` wake-ups per message
        printf("weckziel: Kern-Weckungen fuer %d Nachrichten: %lu (%.1f je Nachricht)\n", rounds, single, (double)single / rounds);
        if (single > (unsigned long)rounds * 4 + 200) fail("zu viele unnoetige Weckungen", -1);
    } else {
        printf("weckziel: /proc/ultar/gruppen nicht lesbar - Weckungen nicht gezaehlt\n");
    }
    // 3. waits that end by another thread's call on a different descriptor
    late_ep = epoll_create1(0), late_ev = eventfd(1, 0), late_timer = timerfd_create(CLOCK_MONOTONIC, 0);
    late_case("epoll_ctl ADD waehrend epoll_wait", epoll_late_main, &late_ep, poke_epoll, 0);
    late_case("timerfd_settime waehrend read", timer_late_main, &late_timer, poke_timer, 0);
    if (pipe(fill_pipe) == 0) late_case("Schreiber an vollem Rohr", filler_main, &fill_pipe[1], poke_drain, 0);
    // 4. the end: half by a stop word, half by closing the writing end (shutdown for sockets)
    for (int i = 0; i < n; i++) {
        uint64_t stop = STOP;
        int k = W[i].kind;
        if (i % 2 == 0 || k == 1 || k == 5) {
            if (write(W[i].wr, &stop, 8) != 8) fail("write (Ende)", i);
        } else if (k == 2 || k == 4) {
            shutdown(W[i].wr, SHUT_RDWR);
        } else {
            close(W[i].wr);
        }
    }
    uint64_t t = now_ms();
    for (int i = 0; i < n; i++) {
        while (!atomic_load(&W[i].done) && now_ms() - t < LIMIT_MS) nap_us(500);
        if (!atomic_load(&W[i].done)) {
            printf("weckziel: Art %s\n", KIND[W[i].kind]);
            fail("haengt am Ende (Stoppwort/close/shutdown)", i);
        } else {
            pthread_join(W[i].thread, NULL);
        }
    }
    printf("weckziel: Ende aller Faeden nach %lu ms\n", (unsigned long)(now_ms() - t));
    printf(failures ? "WECKZIEL: FEHLER %d\n" : "WECKZIEL: ALLES OK\n", failures);
    return failures != 0;
}
