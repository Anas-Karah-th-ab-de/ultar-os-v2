// Allocation failure injection (OFFEN-PLAN P4.5, kernel/ultar-kern/src/zuteilfehler.rs): the load that runs
// under the kernel console command `zuteilfehler <n> <saat> /bin/zuteiltest [runden] [laut|still] [art|alle] [verzeichnis]`.
// Each round makes the system calls that allocate: mmap (with MAP_POPULATE), fork, posix_spawn (vfork +
// execve), execve of itself with a long argument list, a pipe, a Unix socket pair, UDP and TCP on the
// loopback, a file written and read back, memfd + mmap, a thread, epoll + eventfd, /proc files, getdents,
// readv/writev. Under injection any of them may fail – but only with ENOMEM (or EAGAIN/ENOBUFS where Linux
// names a shortage that way), and whatever succeeds must hold the right data. Nothing may stop the kernel;
// tools/kern-test/zuteilfehler.sh compares the free pages the console reports after runs with and
// without injection (no leak).
// Verdict line: "ZUTEILTEST: ALLES OK" (counts of successes and refusals per kind of call above it).
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

enum { MMAP, FORK, SPAWN, EXEC, PIPE, UNIX, UDP, TCP, DATEI, MEMFD, FADEN, EPOLL, PROCFS, VERZ, IOV, KINDS };
static const char *names[KINDS] = {"mmap", "fork", "spawn", "execve", "pipe", "unix", "udp", "tcp", "datei", "memfd", "faden", "epoll", "proc", "getdents", "readv"};
static int good[KINDS], refused[KINDS], wrong;
static char big[256 * 1024], back[256 * 1024];

// a failed call: ENOMEM is the answer to refused memory; EAGAIN (fork, clone) and ENOBUFS (sockets) name
// the same shortage on Linux. Anything else is a fault of the kernel's error path.
static int failed(int kind, const char *what) {
    int e = errno;
    if (e == ENOMEM || e == EAGAIN || e == ENOBUFS) {
        refused[kind]++;
        return 0;
    }
    if (wrong++ < 20) printf("FEHLER %s: %s gab errno %d (%s) statt ENOMEM\n", names[kind], what, e, strerror(e));
    return -1;
}

static void bad_data(int kind, const char *what) {
    if (wrong++ < 20) printf("FEHLER %s: %s – Daten falsch\n", names[kind], what);
}

static void t_mmap(void) {
    size_t len = 1 << 20;
    char *m = mmap(0, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, -1, 0);
    if (m == MAP_FAILED) { failed(MMAP, "mmap 1 MiB populate"); return; }
    // the pages were populated (or come by fault); a fault is never refused by injection
    for (size_t i = 0; i < len; i += 4096) m[i] = (char)i;
    int ok = m[4096] == (char)4096;
    if (munmap(m, len) != 0) { failed(MMAP, "munmap"); return; }
    if (!ok) bad_data(MMAP, "Seite"); else good[MMAP]++;
    // a mapping grown with mremap
    m = mmap(0, 65536, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (m == MAP_FAILED) { failed(MMAP, "mmap 64 KiB"); return; }
    m[0] = 7;
    char *n = mremap(m, 65536, 4 << 20, MREMAP_MAYMOVE);
    if (n == MAP_FAILED) { failed(MMAP, "mremap"); munmap(m, 65536); return; }
    if (n[0] != 7) bad_data(MMAP, "mremap");
    munmap(n, 4 << 20);
}

static void t_fork(void) {
    pid_t c = fork();
    if (c < 0) { failed(FORK, "fork"); return; }
    if (c == 0) {
        // the child allocates as well: its refusals must not stop it
        void *m = mmap(0, 1 << 18, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, -1, 0);
        if (m != MAP_FAILED) munmap(m, 1 << 18);
        _exit(42);
    }
    int st;
    if (waitpid(c, &st, 0) != c) { failed(FORK, "waitpid"); return; }
    if (!WIFEXITED(st) || WEXITSTATUS(st) != 42) {
        // a child the kernel ended for want of memory is honest; any other end is not
        if (WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL) { refused[FORK]++; return; }
        if (wrong++ < 20) printf("FEHLER fork: Kind endete mit Status %#x\n", st);
        return;
    }
    good[FORK]++;
}

static void t_spawn(void) {
    pid_t c;
    char *argv[] = {"hallo", 0};
    int r = posix_spawn(&c, "/bin/hallo", 0, 0, argv, environ);
    if (r != 0) { errno = r; failed(SPAWN, "posix_spawn"); return; }
    int st;
    if (waitpid(c, &st, 0) != c) { failed(SPAWN, "waitpid"); return; }
    // 127: the child's execve failed (it may – for want of memory); a SIGKILL: ended for want of memory
    if (WIFEXITED(st) && WEXITSTATUS(st) == 0) good[SPAWN]++;
    else if ((WIFEXITED(st) && WEXITSTATUS(st) == 127) || (WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL)) refused[SPAWN]++;
    else if (wrong++ < 20) printf("FEHLER spawn: /bin/hallo endete mit Status %#x\n", st);
}

static void t_exec(const char *self) {
    pid_t c = fork();
    if (c < 0) { failed(EXEC, "fork"); return; }
    if (c == 0) {
        // 64 arguments of 1 KiB: the kernel copies 64 KiB into the new stack
        static char arg[1024];
        memset(arg, 'a', sizeof arg - 1);
        char *argv[67];
        argv[0] = (char *)self;
        argv[1] = "--exec";
        for (int i = 2; i < 66; i++) argv[i] = arg;
        argv[66] = 0;
        execve(self, argv, environ);
        _exit(errno == ENOMEM || errno == EAGAIN ? 120 : 121);
    }
    int st;
    if (waitpid(c, &st, 0) != c) { failed(EXEC, "waitpid"); return; }
    if (WIFEXITED(st) && WEXITSTATUS(st) == 66) good[EXEC]++;
    else if ((WIFEXITED(st) && WEXITSTATUS(st) == 120) || (WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL)) refused[EXEC]++;
    else if (wrong++ < 20) printf("FEHLER execve: Status %#x\n", st);
}

// write all of `n` bytes from big (as far as the call takes them) and read them back from `rd`
static void through(int kind, int wr, int rd, size_t n, const char *what) {
    for (size_t i = 0; i < n; i++) big[i] = (char)(i * 7 + n);
    ssize_t w = write(wr, big, n);
    if (w < 0) { failed(kind, what); return; }
    size_t got = 0;
    while (got < (size_t)w) {
        ssize_t r = read(rd, back + got, (size_t)w - got);
        if (r < 0) { failed(kind, "read"); return; }
        if (r == 0) break;
        got += (size_t)r;
    }
    if (got != (size_t)w || memcmp(big, back, got) != 0) bad_data(kind, what);
    else good[kind]++;
}

static void t_pipe(void) {
    int p[2];
    if (pipe2(p, O_NONBLOCK) != 0) { failed(PIPE, "pipe2"); return; }
    through(PIPE, p[1], p[0], 60000, "write 60000");
    close(p[0]); close(p[1]);
}

static void t_unix(void) {
    int s[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, s) != 0) { failed(UNIX, "socketpair"); return; }
    through(UNIX, s[0], s[1], 32768, "send 32 KiB");
    close(s[0]); close(s[1]);
    if (socketpair(AF_UNIX, SOCK_DGRAM, 0, s) != 0) { failed(UNIX, "socketpair dgram"); return; }
    through(UNIX, s[0], s[1], 16384, "dgram 16 KiB");
    close(s[0]); close(s[1]);
}

// wait up to `ms` for data on `fd` (SO_RCVTIMEO is only kept for Unix sockets)
static int readable(int fd, int ms) {
    struct pollfd p = {.fd = fd, .events = POLLIN};
    return poll(&p, 1, ms) == 1;
}

static void t_udp(void) {
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    if (s < 0) { failed(UDP, "socket"); return; }
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(0x7f000001)};
    socklen_t l = sizeof a;
    if (bind(s, (void *)&a, sizeof a) != 0 || getsockname(s, (void *)&a, &l) != 0) { failed(UDP, "bind"); close(s); return; }
    for (int i = 0; i < 8192; i++) big[i] = (char)(i ^ 0x5a);
    if (sendto(s, big, 8192, 0, (void *)&a, sizeof a) != 8192) { failed(UDP, "sendto"); close(s); return; }
    // a datagram may be dropped for want of memory (as on Linux): nothing arrives
    ssize_t r = readable(s, 1000) ? recv(s, back, sizeof back, MSG_DONTWAIT) : (errno = EAGAIN, -1);
    if (r < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK) refused[UDP]++;
        else failed(UDP, "recv");
    } else if (r != 8192 || memcmp(big, back, 8192) != 0) bad_data(UDP, "8 KiB");
    else good[UDP]++;
    close(s);
}

static void t_tcp(void) {
    int l = socket(AF_INET, SOCK_STREAM, 0);
    if (l < 0) { failed(TCP, "socket"); return; }
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(0x7f000001)};
    socklen_t al = sizeof a;
    if (bind(l, (void *)&a, sizeof a) != 0 || listen(l, 4) != 0 || getsockname(l, (void *)&a, &al) != 0) { failed(TCP, "bind/listen"); close(l); return; }
    int c = socket(AF_INET, SOCK_STREAM, 0);
    if (c < 0) { failed(TCP, "socket"); close(l); return; }
    if (connect(c, (void *)&a, sizeof a) != 0) { failed(TCP, "connect"); close(c); close(l); return; }
    int s = readable(l, 3000) ? accept4(l, 0, 0, SOCK_NONBLOCK) : (errno = EAGAIN, -1);
    if (s < 0) { if (errno == EAGAIN) refused[TCP]++; else failed(TCP, "accept"); close(c); close(l); return; }
    for (int i = 0; i < 32768; i++) big[i] = (char)(i * 13);
    ssize_t w = send(c, big, 32768, 0);
    if (w < 0) { failed(TCP, "send"); goto out; }
    size_t got = 0;
    while (got < (size_t)w) {
        // a segment the receiver had no memory for comes again after the sender's retransmission timeout
        if (!readable(s, 20000)) break;
        ssize_t r = recv(s, back + got, (size_t)w - got, MSG_DONTWAIT);
        // no memory for the copy out: the bytes stay in the socket, the next call takes them
        if (r < 0 && errno == ENOMEM) { refused[TCP]++; continue; }
        if (r <= 0) break;
        got += (size_t)r;
    }
    // TCP must deliver what send took, in order, even when segments had to be sent again
    if (got != (size_t)w || memcmp(big, back, got) != 0) {
        if (wrong++ < 20) printf("FEHLER tcp: %zd gesendet, %zu empfangen%s\n", w, got, got == (size_t)w ? " (Daten falsch)" : "");
    } else good[TCP]++;
out:
    close(s); close(c); close(l);
}

// directory of the file step: /tmp, or the one given as fourth word (an ext4 disk: zuteilfehler.sh)
static const char *dir = "/tmp";

// a call that changes a directory, repeated while it is refused memory (a name must not stay behind)
#define AGAIN(call) ({ int r_, n_ = 0; while ((r_ = (call)) != 0 && errno == ENOMEM && n_++ < 200) {} r_; })

static void t_file(int round) {
    char name[256];
    snprintf(name, sizeof name, "%s/zuteiltest-%d-%d", dir, getpid(), round);
    int fd = open(name, O_RDWR | O_CREAT | O_TRUNC, 0600);
    if (fd < 0) { failed(DATEI, "open O_CREAT"); return; }
    // 256 KiB in /tmp; on a disk a small file, so that most refusable requests are the directory's reads
    size_t len = strcmp(dir, "/tmp") == 0 ? sizeof big : 1000, chunk = len < 65536 ? len : 65536;
    for (size_t i = 0; i < len; i++) big[i] = (char)(i * 3 + round);
    size_t put = 0;
    while (put < len) {
        ssize_t w = write(fd, big + put, chunk);
        if (w < 0) { failed(DATEI, "write 64 KiB"); break; }
        put += (size_t)w;
    }
    if (lseek(fd, 0, SEEK_SET) != 0) { failed(DATEI, "lseek"); close(fd); unlink(name); return; }
    size_t got = 0;
    while (got < put) {
        ssize_t r = read(fd, back + got, put - got);
        if (r < 0) { failed(DATEI, "read"); break; }
        if (r == 0) break;
        got += (size_t)r;
    }
    if (got == put && memcmp(big, back, put) == 0) good[DATEI]++;
    else if (got == put) bad_data(DATEI, "zurückgelesen");
    close(fd);
    // a directory made, renamed and removed in the same directory (each changes its entries)
    char sub[300], moved[300];
    snprintf(sub, sizeof sub, "%s.d", name);
    snprintf(moved, sizeof moved, "%s.e", name);
    if (mkdir(sub, 0700) != 0) failed(DATEI, "mkdir");
    else if (rename(sub, moved) != 0) { failed(DATEI, "rename"); AGAIN(rmdir(sub)); }
    else if (AGAIN(rmdir(moved)) != 0) failed(DATEI, "rmdir");
    if (AGAIN(unlink(name)) != 0) failed(DATEI, "unlink");
}

static void t_memfd(void) {
    int fd = memfd_create("zuteiltest", MFD_ALLOW_SEALING);
    if (fd < 0) { failed(MEMFD, "memfd_create"); return; }
    if (ftruncate(fd, 1 << 20) != 0) { failed(MEMFD, "ftruncate 1 MiB"); close(fd); return; }
    char *m = mmap(0, 1 << 20, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (m == MAP_FAILED) { failed(MEMFD, "mmap shared"); close(fd); return; }
    m[12345] = 99;
    char c = 0;
    if (pread(fd, &c, 1, 12345) != 1) failed(MEMFD, "pread");
    else if (c != 99) bad_data(MEMFD, "geteilte Seite");
    else good[MEMFD]++;
    munmap(m, 1 << 20);
    close(fd);
}

static void *thread_main(void *a) {
    void *m = mmap(0, 1 << 16, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (m != MAP_FAILED) munmap(m, 1 << 16);
    return a;
}

static void t_thread(void) {
    pthread_t t;
    int r = pthread_create(&t, 0, thread_main, (void *)7);
    if (r != 0) { errno = r; failed(FADEN, "pthread_create"); return; }
    void *v = 0;
    if (pthread_join(t, &v) != 0 || v != (void *)7) bad_data(FADEN, "join");
    else good[FADEN]++;
}

static void t_epoll(void) {
    int ep = epoll_create1(EPOLL_CLOEXEC);
    if (ep < 0) { failed(EPOLL, "epoll_create1"); return; }
    int ev = eventfd(0, EFD_NONBLOCK);
    if (ev < 0) { failed(EPOLL, "eventfd"); close(ep); return; }
    struct epoll_event e = {.events = EPOLLIN, .data.u32 = 5}, out[64];
    if (epoll_ctl(ep, EPOLL_CTL_ADD, ev, &e) != 0) { failed(EPOLL, "epoll_ctl"); goto out; }
    uint64_t one = 1;
    if (write(ev, &one, 8) != 8) { failed(EPOLL, "eventfd write"); goto out; }
    int n = epoll_wait(ep, out, 64, 0);
    if (n < 0) failed(EPOLL, "epoll_wait");
    else if (n != 1 || out[0].data.u32 != 5) bad_data(EPOLL, "epoll_wait");
    else good[EPOLL]++;
out:
    close(ev); close(ep);
}

static void t_proc(void) {
    const char *files[] = {"/proc/self/status", "/proc/self/maps", "/proc/meminfo"};
    for (int i = 0; i < 3; i++) {
        int fd = open(files[i], O_RDONLY);
        if (fd < 0) { failed(PROCFS, files[i]); continue; }
        ssize_t r = read(fd, back, 65536);
        if (r < 0) failed(PROCFS, files[i]);
        else if (r == 0) bad_data(PROCFS, files[i]);
        else good[PROCFS]++;
        close(fd);
    }
}

static void t_dir(void) {
    int fd = open("/bin", O_RDONLY | O_DIRECTORY);
    if (fd < 0) { failed(VERZ, "open /bin"); return; }
    long r = syscall(SYS_getdents64, fd, back, 65536);
    if (r < 0) failed(VERZ, "getdents64");
    else if (r == 0) bad_data(VERZ, "leer");
    else good[VERZ]++;
    close(fd);
}

static void t_iov(void) {
    int p[2];
    if (pipe2(p, O_NONBLOCK) != 0) { failed(IOV, "pipe2"); return; }
    struct iovec v[16];
    for (int i = 0; i < 16; i++) { v[i].iov_base = big + i * 3000; v[i].iov_len = 3000; }
    for (int i = 0; i < 48000; i++) big[i] = (char)(i % 251);
    ssize_t w = writev(p[1], v, 16);
    if (w < 0) { failed(IOV, "writev"); goto out; }
    for (int i = 0; i < 16; i++) v[i].iov_base = back + i * 3000;
    ssize_t r = readv(p[0], v, 16);
    if (r < 0) failed(IOV, "readv");
    else if (r != w || memcmp(big, back, (size_t)r) != 0) bad_data(IOV, "readv");
    else good[IOV]++;
out:
    close(p[0]); close(p[1]);
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "--exec") == 0) return argc == 66 && strlen(argv[65]) == 1023 ? 66 : 65;
    setvbuf(stdout, 0, _IOLBF, 0);
    int rounds = argc > 1 ? atoi(argv[1]) : 20;
    // "laut": name every step before it runs (which call hangs)
    int loud = argc > 2 && strcmp(argv[2], "laut") == 0;
    // a third word: only this kind of call (e.g. "tcp"), to look at one alone
    const char *only = argc > 3 && strcmp(argv[3], "alle") != 0 ? argv[3] : 0;
    if (argc > 4) dir = argv[4];
    for (int r = 0; r < rounds; r++) {
#define RUN(kind, call) do { if (only && strcmp(only, names[kind]) != 0) break; if (loud) printf("laut   Runde %d: %s\n", r, names[kind]); call; } while (0)
        RUN(MMAP, t_mmap()); RUN(FORK, t_fork()); RUN(SPAWN, t_spawn()); RUN(EXEC, t_exec(argv[0])); RUN(PIPE, t_pipe());
        RUN(UNIX, t_unix()); RUN(UDP, t_udp()); RUN(TCP, t_tcp()); RUN(DATEI, t_file(r)); RUN(MEMFD, t_memfd());
        RUN(FADEN, t_thread()); RUN(EPOLL, t_epoll()); RUN(PROCFS, t_proc()); RUN(VERZ, t_dir()); RUN(IOV, t_iov());
    }
    int ok_all = 0, no_all = 0;
    for (int k = 0; k < KINDS; k++) {
        printf("info   %-8s %3d gelungen, %3d verweigert\n", names[k], good[k], refused[k]);
        ok_all += good[k];
        no_all += refused[k];
    }
    printf("info   %d Runden: %d gelungen, %d verweigert (ENOMEM/EAGAIN/ENOBUFS), %d falsch\n", rounds, ok_all, no_all, wrong);
    printf("ZUTEILTEST: %s\n", wrong ? "FEHLER" : "ALLES OK");
    return wrong ? 1 : 0;
}
