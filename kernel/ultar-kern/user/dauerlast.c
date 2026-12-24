// dauerlast <minutes> [step seconds] – load on the kernel for a long time while the counters that must not grow are
// watched (tools/kern-test/dauerlast.sh). Workers, all at once, each checks what it does:
//   strom    TCP on the loopback: 1 byte to 300 KB there and back, checked; every 8th round the listener closes with
//            connections nobody accepted (their peers must read ECONNRESET), every 16th a client leaves without reading
//   karte    datagrams through the network card (a DNS question to the leased server; the answer's checksum is
//            checked by the kernel) and TCP to the router's closed port (refused)
//   start    fork, execve of itself, prctl values over fork and execve, a thread's worth of pipes and an eventfd
//   datei    files on a tmpfs: write, rename, read back, delete; shared memory mapped and unmapped
// Every step prints one line: MemAvailable, sockets by state, processes, file descriptors of the workers. Verdict: from
// the end of the warm-up (a tenth of the time, at least two steps) to the end, after the workers stopped:
// "DAUERLAST: ALLES OK" when no worker saw an error and nothing grew.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

struct shared { volatile int stop; volatile unsigned long rounds[4], errors[4]; volatile int fds[4]; };
static struct shared *S;
static int me;
static const char *const NAMES[4] = {"strom", "karte", "start", "datei"};

static double now_s(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

static void bad(const char *what) {
    if (S->errors[me]++ < 5) printf("FEHLER %s: %s (errno %d %s)\n", NAMES[me], what, errno, strerror(errno)), fflush(stdout);
}

static int entries(const char *path) {
    DIR *d = opendir(path);
    int n = 0;
    while (d && readdir(d)) n++;
    if (d) closedir(d);
    return n;
}

static int wait_for(int fd, short what, int ms) { struct pollfd p = {fd, what, 0}; return poll(&p, 1, ms) == 1; }

static int all(int fd, char *b, size_t n, int out) {
    while (n) {
        if (!wait_for(fd, out ? POLLOUT : POLLIN, 20000)) return 0;
        ssize_t k = out ? write(fd, b, n) : read(fd, b, n);
        if (k <= 0) return 0;
        b += k, n -= k;
    }
    return 1;
}

static int listener(struct sockaddr_in *a) {
    socklen_t l = sizeof *a;
    *a = (struct sockaddr_in){.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (bind(s, (void *)a, sizeof *a) || listen(s, 16) || getsockname(s, (void *)a, &l)) { bad("listen"); close(s); return -1; }
    return s;
}

static void strom(unsigned long r) {
    static char out[300 << 10], in[300 << 10];
    struct sockaddr_in a;
    int s = listener(&a), c[4];
    if (s < 0) return;
    if (r % 8 == 7) {
        for (int i = 0; i < 4; i++) if (c[i] = socket(AF_INET, SOCK_STREAM, 0), connect(c[i], (void *)&a, sizeof a)) bad("connect (nobody accepts)");
        close(s);
        for (int i = 0; i < 4; i++) {
            char b;
            if (!wait_for(c[i], POLLIN, 5000) || read(c[i], &b, 1) != -1 || errno != ECONNRESET) bad("no reset after the listener closed");
            close(c[i]);
        }
        return;
    }
    size_t n = 1 + (r * 7919) % sizeof out;
    for (size_t i = 0; i < n; i++) out[i] = (char)(i * 31 + r);
    pid_t k = fork();
    if (k < 0) { bad("fork"); close(s); return; }
    if (k == 0) {
        int p = accept(s, 0, 0);
        if (r % 16 == 9) { if (write(p, out, n < 4096 ? n : 4096) < 0) _exit(1); _exit(0); }
        _exit(p >= 0 && all(p, in, n, 0) && all(p, in, n, 1) ? 0 : 1);
    }
    c[0] = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(c[0], (void *)&a, sizeof a)) bad("connect");
    else if (r % 16 != 9) {
        pid_t w = fork();
        if (w == 0) _exit(all(c[0], out, n, 1) ? 0 : 1);
        int st = 1;
        if (!all(c[0], in, n, 0) || memcmp(in, out, n)) bad("the stream came back different");
        if (waitpid(w, &st, 0) != w || st) bad("the writer failed");
    }
    close(c[0]);
    close(s);
    int st = 1;
    if (waitpid(k, &st, 0) != k || st) bad("the server side failed");
}

static void karte(unsigned long r) {
    unsigned char q[] = "\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x09localhost\x00\x00\x01\x00\x01", b[600];
    struct sockaddr_in d = {.sin_family = AF_INET, .sin_port = htons(53), .sin_addr.s_addr = inet_addr("10.0.2.3")};
    int u = socket(AF_INET, SOCK_DGRAM, 0);
    q[0] = r >> 8, q[1] = r;
    // (no answer is no error: the resolver is the test machine's; a wrong answer would be)
    if (sendto(u, q, sizeof q - 1, 0, (void *)&d, sizeof d) < 0) bad("sendto");
    else if (wait_for(u, POLLIN, 1000) && (recv(u, b, sizeof b, 0) < 12 || b[0] != q[0] || b[1] != q[1])) bad("a wrong answer");
    close(u);
    d = (struct sockaddr_in){.sin_family = AF_INET, .sin_port = htons(9), .sin_addr.s_addr = inet_addr("10.0.2.2")};
    int t = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), e = 0;
    socklen_t l = sizeof e;
    if (connect(t, (void *)&d, sizeof d) == 0 || errno != EINPROGRESS) { if (errno != ECONNREFUSED) bad("connect to a closed port"); }
    else if (wait_for(t, POLLOUT, 3000) && (getsockopt(t, SOL_SOCKET, SO_ERROR, &e, &l), e != ECONNREFUSED)) errno = e, bad("the closed port of the router");
    close(t);
    usleep(50000);
}

static int after_exec(void) {
    char n[17] = "";
    return prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 1 && prctl(PR_GET_NAME, n, 0, 0, 0) == 0 && !strcmp(n, "dauerlast") ? 0 : 1;
}

static void start(unsigned long r) {
    int p[8][2], e = eventfd(0, EFD_NONBLOCK), st = 1;
    uint64_t one = 1;
    if (e < 0 || write(e, &one, 8) != 8 || read(e, &one, 8) != 8 || one != 1) bad("eventfd");
    for (int i = 0; i < 8; i++) if (pipe(p[i])) bad("pipe");
    pid_t k = fork();
    if (k == 0) {
        prctl(PR_SET_NAME, "worker", 0, 0, 0);
        prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
        for (int i = 0; i < 8; i++) if (write(p[i][1], &r, sizeof r) != sizeof r) _exit(1);
        execl("/proc/self/exe", "dauerlast", "nach-exec", (char *)0);
        _exit(2);
    }
    for (int i = 0; i < 8; i++) {
        unsigned long got = 0;
        close(p[i][1]);
        if (read(p[i][0], &got, sizeof got) != sizeof got || got != r) bad("a pipe lost its bytes");
        close(p[i][0]);
    }
    close(e);
    if (k < 0) bad("fork");
    else if (waitpid(k, &st, 0) != k || st) {
        char what[120];
        snprintf(what, sizeof what, "the program after execve ended with status %#x (0x100: prctl values, 0x200: no execve)", st);
        bad(what);
    }
}

static void datei(unsigned long r) {
    static char b[256 << 10], c[256 << 10];
    char f[64], g[64];
    size_t n = 1 + (r * 104729) % sizeof b;
    memset(b, (int)r, n);
    snprintf(f, sizeof f, "/tmp/last-%lu", r % 7), snprintf(g, sizeof g, "/tmp/last-neu");
    int fd = open(f, O_RDWR | O_CREAT | O_TRUNC, 0600);
    int whole = fd >= 0 && write(fd, b, n) == (ssize_t)n;
    if (fd >= 0) close(fd);
    if (!whole || rename(f, g)) { bad("write and rename"); unlink(f); return; }
    fd = open(g, O_RDONLY);
    if (fd < 0 || read(fd, c, sizeof c) != (ssize_t)n || memcmp(b, c, n)) bad("read back");
    if (fd >= 0) close(fd);
    if (unlink(g)) bad("unlink");
    int m = memfd_create("last", 0);
    char *a = m >= 0 && !ftruncate(m, 1 << 20) ? mmap(0, 1 << 20, PROT_READ | PROT_WRITE, MAP_SHARED, m, 0) : MAP_FAILED;
    if (a == MAP_FAILED) bad("shared memory");
    else { memset(a, 1, 1 << 20); munmap(a, 1 << 20); }
    if (m >= 0) close(m);
}

// the kernel's view, one line each: free blocks per size, refused requests, the groups' bytes, the kernel heap
static void kernel_view(void) {
    static const char *const want[] = {"freie-bloecke", "abgelehnt", "notvorrat", "stapeltabellen", "/session ", "/ ", "heap "};
    char b[1024];
    FILE *f = fopen("/proc/ultar/gruppen", "r");
    while (f && fgets(b, sizeof b, f))
        for (unsigned i = 0; i < sizeof want / sizeof *want; i++)
            if (!strncmp(b, want[i], strlen(want[i]))) printf("KERN %s", b);
    if (f) fclose(f);
}

// requests for memory the kernel refused since its start (line `abgelehnt`: one number per size); -1: not told
static long refused(void) {
    char b[1024];
    long n = -1;
    FILE *f = fopen("/proc/ultar/gruppen", "r");
    while (f && fgets(b, sizeof b, f))
        if (!strncmp(b, "abgelehnt ", 10)) {
            char *p = b + 10, *e;
            for (n = 0;; p = e) { long v = strtol(p, &e, 10); if (e == p) break; n += v; }
        }
    if (f) fclose(f);
    return n;
}

struct look { long mem; int tcp, closed, waiting, procs, fds; };

static struct look look(void) {
    struct look l = {0};
    char b[256];
    FILE *f = fopen("/proc/meminfo", "r");
    while (f && fgets(b, sizeof b, f)) sscanf(b, "MemAvailable: %ld", &l.mem);
    if (f) fclose(f);
    f = fopen("/proc/net/tcp", "r");
    while (f && fgets(b, sizeof b, f)) {
        unsigned st;
        // (06: a connection both ends are done with; Linux keeps it a minute, this kernel not at all)
        if (sscanf(b, "%*s %*s %*s %x", &st) == 1 && st != 6) l.tcp++, l.closed += st == 7, l.waiting += st == 8;
    }
    if (f) fclose(f);
    DIR *d = opendir("/proc");
    for (struct dirent *e; d && (e = readdir(d));) l.procs += e->d_name[0] >= '0' && e->d_name[0] <= '9';
    if (d) closedir(d);
    for (int i = 0; i < 4; i++) l.fds += S->fds[i];
    return l;
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "nach-exec")) return after_exec();
    double minutes = argc > 1 ? atof(argv[1]) : 30, step = argc > 2 ? atof(argv[2]) : 60;
    static void (*const work[4])(unsigned long) = {strom, karte, start, datei};
    pid_t k[4];
    signal(SIGPIPE, SIG_IGN);
    setvbuf(stdout, 0, _IOLBF, 0);
    S = mmap(0, sizeof *S, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    struct look before = look(), warm = before, running = before, l;
    long refused_before = refused();
    for (me = 0; me < 4; me++)
        if ((k[me] = fork()) == 0) {
            for (unsigned long r = 0; !S->stop; r++) {
                work[me](r);
                S->rounds[me] = r + 1;
                if (r % 16 == 0) S->fds[me] = entries("/proc/self/fd");
            }
            S->fds[me] = entries("/proc/self/fd");
            _exit(0);
        }
    double begin = now_s(), end = begin + minutes * 60, warm_at = begin + (minutes * 6 > 2 * step ? minutes * 6 : 2 * step);
    int warmed = 0;
    printf("DAUERLAST zeit_s frei_kb tcp geschlossen wartend prozesse griffe | runden strom karte start datei\n");
    while (now_s() < end) {
        usleep((useconds_t)(step * 1e6));
        l = look();
        if (!warmed && now_s() >= warm_at) warm = l, warmed = 1;
        printf("DAUERLAST %.0f %ld %d %d %d %d %d | %lu %lu %lu %lu\n", now_s() - begin, l.mem, l.tcp, l.closed, l.waiting, l.procs, l.fds, S->rounds[0], S->rounds[1], S->rounds[2], S->rounds[3]);
        kernel_view();
    }
    running = look();
    S->stop = 1;
    int ended = 0, st;
    for (int i = 0; i < 4; i++) ended += waitpid(k[i], &st, 0) == k[i] && st == 0;
    sleep(12); // connections in their last exchange end within ten seconds
    l = look();
    printf("DAUERLAST ende: frei %ld kB (Anfang %ld, warm %ld), tcp %d (%d), prozesse %d (%d), griffe %d\n", l.mem, before.mem, warm.mem, l.tcp, before.tcp, l.procs, before.procs, l.fds);
    kernel_view();
    unsigned long errors = S->errors[0] + S->errors[1] + S->errors[2] + S->errors[3];
    int ok = 1;
#define NEED(c, what) do { int y = (c); printf("%s %s\n", y ? "ok    " : "FEHLER", what); ok &= y; } while (0)
    NEED(ended == 4 && errors == 0, "every worker ran to the end without an error");
    for (int i = 0; i < 4; i++) if (S->rounds[i] < 10) ok = 0, printf("FEHLER %s: only %lu rounds\n", NAMES[i], S->rounds[i]);
    NEED(warmed && warm.mem - l.mem < 4096, "memory: less than 4 MiB lost since the warm-up");
    NEED(warmed && warm.mem - running.mem < 16384, "memory: less than 16 MiB lost while the workers ran");
    NEED(refused() == refused_before, "the kernel refused no request for memory");
    NEED(l.tcp <= before.tcp && l.waiting <= before.waiting, "no TCP socket is left");
    NEED(l.procs <= before.procs, "no process is left");
    NEED(l.fds <= 4 * 8, "no descriptor piled up in a worker");
    printf("DAUERLAST: %s\n", ok ? "ALLES OK" : "FEHLER");
    return !ok;
}
