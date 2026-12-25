// Waiting per object (docs/archiv/architecture/adr-warten-je-objekt.md): an event wakes the threads that wait
// for exactly this object - and nobody is left asleep.
//
//   weckziel [threads] [rounds]   the test; verdict line "WECKZIEL: ALLES OK" or "WECKZIEL: FEHLER ..."
//   weckziel netz [threads] [rounds]  the same with TCP and UDP sockets over the loopback (each thread
//                                 waits for a socket of its own: read, poll, epoll_wait on TCP,
//                                 read on UDP) - a segment for one socket must not wake the others;
//                                 verdict line "WECKZIEL-NETZ: ALLES OK"
//   weckziel leerlauf <sec> [sockets] [hz]  wake-ups per second while <sockets> threads wait in vain
//                                 on TCP connections of their own and one more connection carries
//                                 <hz> messages a second (100; 0: none - the machine at rest)
//   weckziel eingabe <sec> [port [node]]  one thread in read, one in poll on the keyboard node: wake-ups per
//                                 second while nobody types, then one line per key for <sec> seconds
//                                 (tools/kern-test/eingabe-warten.py types and takes the time); port: one
//                                 more sends back each byte that comes from this TCP port of the host; node:
//                                 /dev/input/event1, the PS/2 keyboard, if none is named
//   weckziel ruckfrei <sec>       looks at a socket all the time for <sec> seconds; "WECKZIEL: <ms> ms am laengsten,
//                                 RUCKFREI" is the longest of these looks (stick-wechsel.sh)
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
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/syscall.h>
#include <sys/eventfd.h>
#include <sys/select.h>
#include <sys/wait.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/timerfd.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <time.h>
#include <unistd.h>

enum { KINDS = 6, NET_KINDS = 4, MAX_THREADS = 256, LATE_MS = 500, LIMIT_MS = 5000 };
// The word that ends a waiter (an eventfd takes no larger values than 2^64 - 2).
#define STOP (1ULL << 40)
static const char *KIND[KINDS + NET_KINDS] = {"read(pipe)", "read(eventfd)", "read(unix)", "poll(pipe)", "epoll(unix)", "select(eventfd)",
                                             "read(tcp)", "poll(tcp)", "epoll(tcp)", "read(udp)"};
// Network kinds start here (`weckziel netz`); `net_listener`: the TCP socket their connections come from.
enum { NET = KINDS };
static int net_listener = -1;

struct waiter {
    int kind, rd, wr, idle, ep;
    atomic_ulong got, sum;
    atomic_int done, tid;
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
    if (w->kind == 3 || w->kind == NET + 1) {
        struct pollfd p[2] = {{w->rd, POLLIN, 0}, {w->idle, POLLIN, 0}};
        return poll(p, 2, -1) > 0 && (p[0].revents & (POLLIN | POLLHUP));
    }
    if (w->kind == 4 || w->kind == NET + 2) {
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
    atomic_store(&w->tid, (int)syscall(SYS_gettid));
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

// A UDP socket bound to a port of its own on the loopback; its address in `a`.
static int udp_bound(struct sockaddr_in *a) {
    socklen_t l = sizeof *a;
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    memset(a, 0, sizeof *a);
    a->sin_family = AF_INET;
    a->sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (s < 0 || bind(s, (struct sockaddr *)a, sizeof *a) || getsockname(s, (struct sockaddr *)a, &l)) return -1;
    return s;
}

// The two ends of a socket for a network waiter: `rd` the thread reads, `wr` the writer sends on.
static int make_net(struct waiter *w, int kind) {
    struct sockaddr_in a;
    socklen_t l = sizeof a;
    if (kind == NET + 3) {
        w->rd = udp_bound(&a);
        w->wr = socket(AF_INET, SOCK_DGRAM, 0);
        return w->rd >= 0 && w->wr >= 0 && connect(w->wr, (struct sockaddr *)&a, sizeof a) == 0;
    }
    if (getsockname(net_listener, (struct sockaddr *)&a, &l)) return 0;
    w->wr = socket(AF_INET, SOCK_STREAM, 0);
    if (w->wr < 0 || connect(w->wr, (struct sockaddr *)&a, sizeof a)) return 0;
    w->rd = accept(net_listener, NULL, NULL);
    if (w->rd < 0) return 0;
    if (kind == NET + 1) {
        struct sockaddr_in b;
        w->idle = udp_bound(&b); // a second socket in the same poll that never gets data
        return w->idle >= 0;
    }
    return 1;
}

static int make_waiter(struct waiter *w, int kind) {
    int p[2], q[2];
    w->kind = kind;
    w->idle = w->ep = -1;
    if (kind >= NET) {
        if (!make_net(w, kind)) return 0;
        if (kind == NET + 2) {
            struct epoll_event e = {.events = EPOLLIN, .data.fd = w->rd};
            w->ep = epoll_create1(0);
            if (w->ep < 0 || epoll_ctl(w->ep, EPOLL_CTL_ADD, w->rd, &e)) return 0;
        }
        return pthread_create(&w->thread, NULL, waiter_main, w) == 0;
    }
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

// For a writer whose reader hangs: one line from each of the kernel's views of the scheduler –
// the time of all cores (/proc/stat: busy, idle in ticks), its counters (/proc/ultar/zeitplan,
// first line) and the reader thread's state (/proc/<tid>/stat, third field).
static void sched_view(char *out, size_t cap, int i) {
    char path[64], buf[512];
    const char *files[3] = {"/proc/stat", "/proc/ultar/zeitplan", path};
    snprintf(path, sizeof path, "/proc/%d/stat", atomic_load(&W[i].tid));
    size_t at = 0;
    out[0] = 0;
    for (int k = 0; k < 3 && at + 2 < cap; k++) {
        FILE *f = fopen(files[k], "r");
        if (!f || !fgets(buf, sizeof buf, f)) buf[0] = 0;
        if (f) fclose(f);
        buf[strcspn(buf, "\n")] = 0;
        at += (size_t)snprintf(out + at, cap - at, "%s[%s]", k ? " " : "", buf);
        if (at >= cap) at = cap - 1;
    }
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

// A signal wakes the process it is for: SIG_PROCS processes wait in poll on a signalfd each (as every service
// of the system does), one of them gets signals and answers each through a pipe.
#define SIG_PROCS 24
#define SIG_ROUNDS 200
static void signal_child(int out) {
    sigset_t m;
    sigemptyset(&m);
    sigaddset(&m, SIGUSR1);
    struct pollfd p = {.fd = signalfd(-1, &m, 0), .events = POLLIN};
    struct signalfd_siginfo si;
    char c = 'b';
    if (p.fd < 0 || write(out, &c, 1) != 1) _exit(1);
    while (poll(&p, 1, -1) == 1 && read(p.fd, &si, sizeof si) == sizeof si)
        if (write(out, &c, 1) != 1) break;
    _exit(1);
}

static void signal_case(void) {
    sigset_t m, old;
    pid_t kid[SIG_PROCS];
    int answer[2];
    char c;
    unsigned long before = 0, after = 0;
    int sent = 0, made = 0;
    uint64_t t0 = now_ms();
    sigemptyset(&m);
    sigaddset(&m, SIGUSR1);
    sigprocmask(SIG_BLOCK, &m, &old);
    if (pipe(answer)) return fail("pipe (Signale)", -1);
    for (; made < SIG_PROCS; made++) {
        fflush(stdout);
        kid[made] = fork();
        if (kid[made] == 0) signal_child(answer[1]);
        if (kid[made] < 0 || read(answer[0], &c, 1) != 1) break;
    }
    nap_us(200000);
    int counted = kernel_wakes(&before);
    struct pollfd p = {.fd = answer[0], .events = POLLIN};
    while (made == SIG_PROCS && sent < SIG_ROUNDS && kill(kid[0], SIGUSR1) == 0 && poll(&p, 1, LIMIT_MS) == 1 && read(answer[0], &c, 1) == 1) sent++;
    if (counted) kernel_wakes(&after);
    for (int i = 0; i < made; i++) kill(kid[i], SIGKILL), waitpid(kid[i], NULL, 0);
    close(answer[0]), close(answer[1]);
    sigprocmask(SIG_SETMASK, &old, NULL);
    printf("weckziel: %d Signale an einen von %d Prozessen mit signalfd: %lu Weckungen, %lu ms\n", sent, made, after - before, (unsigned long)(now_ms() - t0));
    if (sent < SIG_ROUNDS) fail("Signal nicht angekommen", -1);
    if (counted && after - before > SIG_ROUNDS * 6 + 200) fail("ein Signal weckt auch andere Prozesse", -1);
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

// The kernel's wake-up line of /proc/ultar/gruppen ("weckungen ..."), for a before/after look.
static void wake_line(char *out, size_t len) {
    char line[4096];
    FILE *f = fopen("/proc/ultar/gruppen", "r");
    snprintf(out, len, "-\n");
    if (!f) return;
    while (fgets(line, sizeof line, f))
        if (!strncmp(line, "weckungen ", 10)) snprintf(out, len, "%s", line);
    fclose(f);
}

// `weckziel leerlauf`: how many threads the kernel wakes per second while `idle` threads wait on TCP
// connections that never get data and one more connection gets `hz` messages a second.
static int leerlauf(long sec, int idle, long hz) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    char l0[4096], l1[4096];
    unsigned long w0 = 0, w1 = 0;
    if (idle < 0 || idle + 1 > MAX_THREADS || sec <= 0 || hz < 0) return 2;
    net_listener = socket(AF_INET, SOCK_STREAM, 0);
    if (net_listener < 0 || bind(net_listener, (struct sockaddr *)&a, sizeof a) || listen(net_listener, 64)) return 1;
    for (int i = 0; i <= idle; i++) {
        if (!make_waiter(&W[i], NET)) {
            printf("weckziel: leerlauf: Socket %d nicht angelegt: %s\n", i, strerror(errno));
            return 1;
        }
    }
    nap_us(300000);
    wake_line(l0, sizeof l0);
    int counted = kernel_wakes(&w0);
    uint64_t end = now_ms() + (uint64_t)sec * 1000, msgs = 0;
    while (now_ms() < end) {
        uint64_t v = 1;
        if (hz == 0) {
            nap_us(100000);
            continue;
        }
        if (write(W[idle].wr, &v, 8) != 8) return 1;
        msgs++;
        nap_us(1000000 / hz);
    }
    if (counted) kernel_wakes(&w1);
    wake_line(l1, sizeof l1);
    printf("weckziel: leerlauf vorher: %s", l0);
    printf("weckziel: leerlauf nachher: %s", l1);
    printf("weckziel: leerlauf %ld s, %d wartende Sockets, %lu Nachrichten: %lu Weckungen/s (%.1f je Nachricht)\n", sec, idle,
           (unsigned long)msgs, (w1 - w0) / (unsigned long)sec, msgs ? (double)(w1 - w0) / msgs : 0.0);
    return 0;
}

// `weckziel eingabe`: a reader waiting for the keyboard sleeps until a key comes (OFFEN-PLAN 3.10)
static const char *keyboard = "/dev/input/event1";
static void *key_main(void *arg) {
    int polls = arg != NULL, fd = open(keyboard, O_RDONLY | (polls ? O_NONBLOCK : 0));
    struct { uint64_t sec, usec; uint16_t type, code; int32_t value; } e[16];
    if (fd < 0) fail("Tastatur nicht offen", -1);
    while (fd >= 0) {
        struct pollfd p = {.fd = fd, .events = POLLIN};
        if (polls && poll(&p, 1, -1) != 1) continue;
        ssize_t n = read(fd, e, sizeof e);
        for (int i = 0; n > 0 && i < (int)(n / (ssize_t)sizeof *e); i++)
            if (e[i].type == 1 && e[i].value == 1) printf("%s-TASTE %d\n", polls ? "POLL" : "READ", e[i].code);
    }
    return NULL;
}

// a byte of the host (QEMU's address for it: 10.0.2.2) goes back at once
static void *echo_main(void *port) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons((uint16_t)(uintptr_t)port), .sin_addr.s_addr = htonl(0x0a000202)};
    int s = -1, open = 0;
    for (int i = 0; i < 40 && !open; i++) {
        if (s >= 0) close(s), nap_us(500000);
        s = socket(AF_INET, SOCK_STREAM, 0);
        open = s >= 0 && connect(s, (struct sockaddr *)&a, sizeof a) == 0;
    }
    if (!open) fail("the host does not answer", -1);
    for (char b; open && read(s, &b, 1) == 1 && write(s, &b, 1) == 1;) {}
    return NULL;
}

static int eingabe(long sec, long port) {
    pthread_t t[3];
    unsigned long w0 = 0, w1 = 0;
    for (long i = 0; i < 2; i++) pthread_create(&t[i], NULL, key_main, (void *)i);
    if (port) pthread_create(&t[2], NULL, echo_main, (void *)port);
    nap_us(500000);
    int counted = kernel_wakes(&w0);
    nap_us(5000000);
    counted = counted && kernel_wakes(&w1);
    printf("WECKZIEL-EINGABE: %s, in Ruhe %lu Weckungen/s\n", counted && !failures ? "bereit" : "FEHLER", (w1 - w0) / 5);
    nap_us(sec * 1000000);
    printf("WECKZIEL-EINGABE: ENDE\n");
    return failures;
}

// `weckziel ruckfrei`: nobody who looks at a socket does the kernel's long work, e.g. the set-up of a device (OFFEN-PLAN 4.23)
static int ruckfrei(long sec) {
    struct epoll_event e = {.events = EPOLLIN};
    int ep = epoll_create1(0);
    epoll_ctl(ep, EPOLL_CTL_ADD, socket(AF_INET, SOCK_DGRAM, 0), &e);
    long worst = 0, t = now_ms(), end = t + sec * 1000;
    while (t < end) {
        epoll_wait(ep, &e, 1, 0);
        long after = now_ms();
        if (after - t > worst) worst = after - t;
        t = after;
    }
    printf("WECKZIEL: %ld ms am laengsten, RUCKFREI\n", worst);
    return 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc >= 3 && !strcmp(argv[1], "ruckfrei")) _exit(ruckfrei(atol(argv[2])));
    if (argc >= 3 && !strcmp(argv[1], "leerlauf"))
        _exit(leerlauf(atol(argv[2]), argc > 3 ? atoi(argv[3]) : 48, argc > 4 ? atol(argv[4]) : 100));
    if (argc >= 5 && !strcmp(argv[1], "eingabe")) keyboard = argv[4];
    if (argc >= 3 && !strcmp(argv[1], "eingabe")) _exit(eingabe(atol(argv[2]), argc > 3 ? atol(argv[3]) : 0));
    if (argc >= 4 && !strcmp(argv[1], "stoerer"))
        return stoerer(atol(argv[2]), atol(argv[3]));
    // `netz`: the waiters wait for sockets of the network stack instead
    int net = argc > 1 && !strcmp(argv[1], "netz");
    if (net) argv++, argc--;
    int n = argc > 1 ? atoi(argv[1]) : 48, rounds = argc > 2 ? atoi(argv[2]) : 300;
    int first = net ? NET : 0, kinds = net ? NET_KINDS : KINDS;
    if (n < kinds || n > MAX_THREADS || rounds < 1) {
        printf("WECKZIEL: FEHLER Aufruf: weckziel [netz] [Faeden %d..%d] [Runden]\n", kinds, MAX_THREADS);
        return 2;
    }
    if (net) {
        struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
        net_listener = socket(AF_INET, SOCK_STREAM, 0);
        if (net_listener < 0 || bind(net_listener, (struct sockaddr *)&a, sizeof a) || listen(net_listener, 64)) {
            printf("WECKZIEL: FEHLER lauschender TCP-Socket: %s\n", strerror(errno));
            return 1;
        }
    }
    for (int i = 0; i < n; i++) {
        if (!make_waiter(&W[i], first + i % kinds)) {
            printf("WECKZIEL: FEHLER Faden %d (%s) nicht angelegt: %s\n", i, KIND[first + i % kinds], strerror(errno));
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
        static char before[1600], after[1600];
        sched_view(before, sizeof before, i);
        uint64_t v = 2000000 + (uint64_t)r, t0 = now_us(), dt = 0;
        if (write(W[i].wr, &v, 8) != 8) fail("write (rechnend)", i);
        sent[i]++, sums[i] += v;
        // (no system call while it waits: one would hold the address space's place in the kernel
        // that the woken thread of this very process needs to be resumed)
        for (uint64_t spins = 0; atomic_load(&W[i].got) < sent[i] && spins < 4000000000ull; spins++) __builtin_ia32_pause();
        dt = now_us() - t0;
        if (atomic_load(&W[i].got) < sent[i]) {
            fail("haengt (Schreiber rechnet weiter)", i);
            // what the scheduler did meanwhile, and whether the message arrives once the writer
            // goes into the kernel itself (CI 13.12.2026: 46 s under KVM, never under TCG)
            sched_view(after, sizeof after, i);
            printf("weckziel: vorher %s\nweckziel: danach %s\n", before, after);
            nap_us(100000);
            sched_view(after, sizeof after, i);
            printf("weckziel: nach 100 ms Schlaf des Schreibers: %s; %s\n", atomic_load(&W[i].got) < sent[i] ? "Nachricht weiter nicht da" : "Nachricht da", after);
            fflush(stdout);
        }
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
    if (!net) signal_case();
    // 4. the end: half by a stop word, half by closing the writing end (shutdown for sockets)
    for (int i = 0; i < n; i++) {
        uint64_t stop = STOP;
        int k = W[i].kind;
        if (i % 2 == 0 || k == 1 || k == 5 || k == NET + 3) {
            if (write(W[i].wr, &stop, 8) != 8) fail("write (Ende)", i);
        } else if (k == 2 || k == 4 || k >= NET) {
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
    // (the network run has a verdict line of its own: ci.sh wants both)
    printf(failures ? "%s: FEHLER %d\n" : "%s: ALLES OK\n", net ? "WECKZIEL-NETZ" : "WECKZIEL", failures);
    return failures != 0;
}
