// fdtest, part 14: splice, tee, vmsplice and sendfile – bytes go from one descriptor to another without the program
// reading and writing them (kernel/ultar-kern/src/syscall/splice.rs). `fdtest datei <dir>` runs it on a disk as well.
// Every line is as on Linux 6.18, where this part passes unchanged; until 2026-12-25 the Ultar kernel knew only
// sendfile, and that not from a large file, a memory object or to a socket of the internet.
//   - file, pipe, Unix socket and TCP in every direction that is allowed, with and without an offset of the program's,
//   - tee leaves the bytes where they are, vmsplice takes them from memory and puts them there,
//   - a call waits for bytes and for room, ends with the writer, with a signal, and without a reader (EPIPE),
//   - what does not fit into the target stays in the pipe: a megabyte arrives whole through three of them,
//   - the errors.
#define _GNU_SOURCE
#include "fdtest.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/sendfile.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

#define NB SPLICE_F_NONBLOCK
#define LARGE (1 << 20)

static char buf[LARGE + 1], big[LARGE];
static int one[2], two[2];

static int refused(long r, int want) { return r == -1 && errno == want; }

// what waits in `fd` is exactly `want`
static int holds(int fd, const char *want) {
    size_t n = strlen(want);
    return read(fd, buf, sizeof buf) == (ssize_t)n && !memcmp(buf, want, n);
}

static int filled(const char *name, const char *text) {
    int fd = open(name, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (fd < 0 || write(fd, text, strlen(text)) != (ssize_t)strlen(text) || lseek(fd, 0, SEEK_SET) != 0) check(0, "splice: a file to try");
    return fd;
}

static void pipes(void) {
    if (pipe(one) || pipe(two)) check(0, "splice: pipes to try");
}

static void no_pipes(void) { close(one[0]), close(one[1]), close(two[0]), close(two[1]); }

static void files_and_pipes(void) {
    int f = filled("quelle", "0123456789"), g = filled("ziel", "");
    pipes();
    check(splice(f, 0, one[1], 0, 4, 0) == 4 && lseek(f, 0, SEEK_CUR) == 4 && holds(one[0], "0123"), "splice: from a file into a pipe, its position moves");
    off64_t at = 7;
    int ok = splice(f, &at, one[1], 0, 100, 0) == 3 && at == 10 && lseek(f, 0, SEEK_CUR) == 4;
    check(ok && splice(f, &at, one[1], 0, 100, 0) == 0, "splice: from an offset of the program's, which moves instead; then the end");
    check(splice(one[0], 0, g, 0, 2, 0) == 2 && lseek(g, 0, SEEK_CUR) == 2, "splice: from a pipe into a file");
    at = 5;
    ok = splice(one[0], 0, g, &at, 100, 0) == 1 && at == 6 && lseek(g, 0, SEEK_CUR) == 2;
    check(ok && pread(g, buf, 100, 0) == 6 && !memcmp(buf, "78\0\0\0" "9", 6), "splice: to an offset behind its end, zeros between");
    ok = write(one[1], "abcdef", 6) == 6 && tee(one[0], two[1], 4, 0) == 4 && tee(one[0], two[1], 100, 0) == 6;
    check(ok && holds(two[0], "abcdabcdef"), "tee: the bytes come to the second pipe and stay in the first");
    ok = splice(one[0], 0, two[1], 0, 2, 0) == 2 && holds(two[0], "ab");
    check(ok && holds(one[0], "cdef"), "splice: from pipe to pipe they go");
    close(f), close(g);
    no_pipes();
    unlink("quelle"), unlink("ziel");
}

static void memory(void) {
    pipes();
    char x[2], y[9];
    struct iovec from[3] = {{"abc", 3}, {NULL, 0}, {"defg", 4}}, to[2] = {{x, 2}, {y, 9}}, all = {big, LARGE};
    int ok = vmsplice(one[1], from, 3, 0) == 7 && vmsplice(one[0], to, 2, 0) == 7;
    check(ok && !memcmp(x, "ab", 2) && !memcmp(y, "cdefg", 5), "vmsplice: from memory into a pipe, and out of it");
    ssize_t n = vmsplice(one[1], &all, 1, 0), rest = 0;
    ok = n > 4096 && n <= 65536 && refused(vmsplice(one[1], from, 1, NB), EAGAIN);
    check(ok && refused(splice(two[0], 0, one[1], 0, 1, NB), EAGAIN), "vmsplice: as much as fits; a full pipe: EAGAIN with SPLICE_F_NONBLOCK");
    while (splice(one[0], 0, two[1], 0, LARGE, NB) > 0) rest += read(two[0], buf, LARGE);
    check(rest == n && refused(vmsplice(one[0], to, 2, NB), EAGAIN), "vmsplice: all of it comes out again; an empty one: EAGAIN");
    no_pipes();
}

// both ends of a TCP connection over the loopback
static int tcp(int s[2]) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof a;
    int l = socket(AF_INET, SOCK_STREAM, 0);
    s[0] = socket(AF_INET, SOCK_STREAM, 0);
    int ok = bind(l, (void *)&a, sizeof a) == 0 && listen(l, 1) == 0 && getsockname(l, (void *)&a, &len) == 0 && connect(s[0], (void *)&a, sizeof a) == 0;
    s[1] = ok ? accept(l, NULL, NULL) : -1;
    close(l);
    return ok && s[1] >= 0;
}

static void sockets(void) {
    int f = filled("quelle", "0123456789"), u[2], t[2];
    pipes();
    int ok = socketpair(AF_UNIX, SOCK_STREAM, 0, u) == 0 && tcp(t);
    check(ok && write(one[1], "hin", 3) == 3 && splice(one[0], 0, u[0], 0, 100, 0) == 3 && holds(u[1], "hin"), "splice: from a pipe into a Unix socket");
    check(ok && write(u[1], "her", 3) == 3 && splice(u[0], 0, one[1], 0, 100, 0) == 3 && holds(one[0], "her"), "splice: and back");
    check(ok && refused(splice(u[0], 0, one[1], 0, 100, NB), EAGAIN), "splice: nothing has come: EAGAIN with SPLICE_F_NONBLOCK");
    check(ok && write(one[1], "hin", 3) == 3 && splice(one[0], 0, t[0], 0, 100, 0) == 3 && holds(t[1], "hin"), "splice: from a pipe into a TCP connection");
    check(ok && write(t[1], "her", 3) == 3 && splice(t[0], 0, one[1], 0, 100, 0) == 3 && holds(one[0], "her"), "splice: and back");
    off_t at = 6;
    check(ok && sendfile(t[0], f, NULL, 4) == 4 && holds(t[1], "0123"), "sendfile: a file into a TCP connection, as web servers send them");
    check(ok && sendfile(u[0], f, &at, 100) == 4 && at == 10 && lseek(f, 0, SEEK_CUR) == 4 && holds(u[1], "6789"), "sendfile: from an offset into a Unix socket");
    ok = ok && shutdown(t[1], SHUT_WR) == 0;
    check(ok && splice(t[0], 0, one[1], 0, 100, 0) == 0, "splice: the other side has ended: 0");
    close(u[1]);
    check(splice(u[0], 0, one[1], 0, 100, 0) == 0, "splice: so has the Unix socket");
    close(f), close(u[0]), close(t[0]), close(t[1]);
    no_pipes();
    unlink("quelle");
}

static void objects(void) {
    int m = memfd_create("probe", 0), z = open("/dev/zero", O_RDONLY), n = open("/dev/null", O_WRONLY);
    pipes();
    int ok = write(m, "speicher", 8) == 8 && lseek(m, 0, SEEK_SET) == 0;
    check(ok && sendfile(one[1], m, NULL, 5) == 5 && splice(m, 0, one[1], 0, 100, 0) == 3 && holds(one[0], "speicher"), "sendfile, splice: from a memory object");
    ok = write(one[1], "neu", 3) == 3 && lseek(m, 1, SEEK_SET) == 1 && splice(one[0], 0, m, 0, 100, 0) == 3;
    check(ok && pread(m, buf, 100, 0) == 8 && !memcmp(buf, "sneucher", 8), "splice: into one");
    check(splice(z, 0, one[1], 0, 3, 0) == 3 && splice(one[0], 0, n, 0, 100, 0) == 3 && refused(splice(one[0], 0, n, 0, 100, NB), EAGAIN), "splice: from /dev/zero to /dev/null");
    close(m), close(z), close(n);
    no_pipes();
}

static void errors(void) {
    int f = filled("quelle", "0123456789"), wo = open("quelle", O_WRONLY), ap = open("quelle", O_WRONLY | O_APPEND), d = open(".", O_RDONLY), n = open("/dev/null", O_RDONLY), u[2];
    off64_t at = 0;
    pipes();
    int ok = socketpair(AF_UNIX, SOCK_STREAM, 0, u) == 0 && write(one[1], "xyz", 3) == 3;
    check(ok && splice(999, 0, 999, 0, 0, 99) == 0 && refused(splice(one[0], 0, two[1], 0, 1, 99), EINVAL), "splice: no length: 0; unknown flags: EINVAL");
    check(refused(splice(one[0], &at, two[1], 0, 1, 0), ESPIPE) && refused(splice(one[0], 0, two[1], &at, 1, 0), ESPIPE) && refused(splice(f, 0, two[1], &at, 1, 0), ESPIPE), "splice: an offset for a pipe: ESPIPE");
    check(refused(splice(f, 0, wo, 0, 1, 0), EINVAL) && refused(splice(one[0], 0, one[1], 0, 1, 0), EINVAL), "splice: without a pipe, or a pipe into itself: EINVAL");
    check(refused(splice(one[1], 0, two[1], 0, 1, 0), EBADF) && refused(splice(one[0], 0, two[0], 0, 1, 0), EBADF) && refused(splice(wo, 0, two[1], 0, 1, 0), EBADF) && refused(splice(999, 0, two[1], 0, 1, 0), EBADF), "splice: the wrong end, or a closed one: EBADF");
    check(refused(splice(one[0], 0, ap, 0, 1, 0), EINVAL) && refused(splice(d, 0, two[1], 0, 1, 0), EINVAL) && refused(splice(n, 0, two[1], 0, 1, 0), EINVAL) && refused(splice(u[0], &at, two[1], 0, 1, 0), EINVAL), "splice: into a file opened with O_APPEND, from a folder, an offset for a socket: EINVAL");
    check(refused(splice(f, (off64_t *)16, two[1], 0, 1, 0), EFAULT) && refused(splice(one[0], 0, wo, (off64_t *)16, 1, 0), EFAULT) && holds(one[0], "xyz"), "splice: a bad pointer: EFAULT, and nothing is lost");
    check(refused(tee(f, two[1], 1, 0), EINVAL) && refused(tee(one[0], one[1], 1, 0), EINVAL) && refused(tee(one[1], two[1], 1, 0), EBADF) && tee(one[0], two[1], 0, NB) == 0 && refused(tee(one[0], two[1], 1, NB), EAGAIN), "tee: only from one pipe to another");
    struct iovec bad = {(void *)16, 5}, good = {buf, 1};
    check(refused(vmsplice(one[1], &bad, 1, 0), EFAULT) && refused(vmsplice(f, &good, 1, 0), EBADF) && refused(vmsplice(one[1], &good, 1, 64), EINVAL) && vmsplice(one[1], &good, 0, 0) == 0, "vmsplice: a bad pointer, no pipe, unknown flags");
    check(refused(sendfile(one[1], two[0], NULL, 1), EINVAL) && refused(sendfile(f, wo, NULL, 1), EBADF) && refused(sendfile(d, f, NULL, 1), EBADF), "sendfile: not from a pipe, not from a file that is only written, not into a folder");
    close(f), close(wo), close(ap), close(d), close(n), close(u[0]), close(u[1]);
    no_pipes();
    unlink("quelle");
}

static volatile sig_atomic_t hit;
static void on_signal(int s) { hit = s; }

// in a child: `act` 60 ms from now
static pid_t soon(void (*act)(void)) {
    pid_t c = fork();
    if (c == 0) {
        usleep(60 * 1000);
        act();
        _exit(0);
    }
    return c;
}

static void write_five(void) { _exit(write(one[1], "spaet", 5) != 5); }
static void read_all(void) { _exit(read(two[0], buf, 65536) != 65536); }

static void waiting(void) {
    struct sigaction sa = {.sa_handler = on_signal}, old_alarm, old_pipe;
    struct rlimit r, none = {0, 0};
    int f = filled("quelle", "0123456789");
    pipes();
    sigaction(SIGALRM, &sa, &old_alarm), sigaction(SIGPIPE, &sa, &old_pipe);
    alarm(10);
    pid_t c = soon(write_five);
    int ok = splice(one[0], 0, two[1], 0, 100, 0) == 5 && holds(two[0], "spaet");
    check(waitpid(c, NULL, 0) == c && ok, "splice: waits for bytes");
    ok = write(two[1], big, 65536) == 65536 && write(one[1], "mehr", 4) == 4;
    c = soon(read_all);
    ok = ok && splice(one[0], 0, two[1], 0, 100, 0) == 4 && holds(two[0], "mehr");
    check(waitpid(c, NULL, 0) == c && ok, "splice: and for room");
    hit = 0, alarm(1);
    ok = refused(splice(one[0], 0, f, 0, 100, 0), EINTR) && hit == SIGALRM;
    check(ok, "splice: a signal ends the wait (EINTR)");
    getrlimit(RLIMIT_FSIZE, &r);
    none.rlim_max = r.rlim_max, none.rlim_cur = 4;
    signal(SIGXFSZ, SIG_IGN);
    ok = write(one[1], "zuviel", 6) == 6 && setrlimit(RLIMIT_FSIZE, &none) == 0;
    long part = splice(one[0], 0, f, 0, 100, 0), then = splice(one[0], 0, f, 0, 100, 0);
    int e = errno;
    setrlimit(RLIMIT_FSIZE, &r), signal(SIGXFSZ, SIG_DFL);
    check(ok && part == 4 && then == -1 && e == EFBIG && holds(one[0], "el"), "splice: a file at its limit: a short count, then EFBIG; the rest stays in the pipe");
    close(one[1]);
    check(splice(one[0], 0, two[1], 0, 100, 0) == 0 && tee(one[0], two[1], 100, 0) == 0, "splice, tee: nobody writes any more: 0");
    close(two[0]);
    lseek(f, 0, SEEK_SET), hit = 0;
    check(refused(splice(f, 0, two[1], 0, 100, 0), EPIPE) && hit == SIGPIPE, "splice: nobody reads: EPIPE and SIGPIPE");
    sigaction(SIGALRM, &old_alarm, NULL), sigaction(SIGPIPE, &old_pipe, NULL);
    close(one[0]), close(two[1]), close(f);
    unlink("quelle");
}

// file -> pipe -> TCP -> pipe -> file, each step a process of its own: a megabyte, larger than any of the buffers
static void a_megabyte(void) {
    int t[2] = {-1, -1}, st, bad = 0;
    for (int i = 0; i < LARGE; i++) big[i] = (char)(i * 31 + (i >> 9));
    int f = open("quelle", O_RDWR | O_CREAT | O_TRUNC, 0644), g = open("ziel", O_RDWR | O_CREAT | O_TRUNC, 0644);
    pipes();
    int ok = write(f, big, LARGE) == LARGE && lseek(f, 0, SEEK_SET) == 0 && tcp(t);
    int step[4][2] = {{f, one[1]}, {one[0], t[0]}, {t[1], two[1]}, {two[0], g}};
    int ends[] = {one[0], one[1], two[0], two[1], t[0], t[1]};
    for (int k = 0; ok && k < 4; k++) {
        if (fork() != 0) continue;
        for (int i = 0; i < 6; i++)
            if (ends[i] != step[k][0] && ends[i] != step[k][1]) close(ends[i]);
        alarm(60);
        ssize_t n;
        while ((n = splice(step[k][0], 0, step[k][1], 0, 200000, SPLICE_F_MORE)) > 0) {}
        _exit(n != 0);
    }
    for (int i = 0; i < 6; i++) close(ends[i]);
    while (wait(&st) > 0) bad += !WIFEXITED(st) || WEXITSTATUS(st) != 0;
    ok = ok && pread(g, buf, sizeof buf, 0) == LARGE && !memcmp(buf, big, LARGE);
    check(ok && bad == 0, "splice: a megabyte from file to file over two pipes and TCP, whole and in order");
    close(f), close(g);
    unlink("quelle"), unlink("ziel");
}

// `dir`: a folder on the file system to be tried
void passed_on(const char *dir) {
    char own[256], back[256];
    if (!getcwd(back, sizeof back)) back[0] = 0;
    snprintf(own, sizeof own, "%s/weiter-%d", dir, (int)getpid());
    if (mkdir(own, 0755) != 0 || chdir(own) != 0) {
        check(0, "splice: a folder of its own");
        return;
    }
    files_and_pipes();
    memory();
    sockets();
    objects();
    errors();
    waiting();
    a_megabyte();
    check(chdir(back) == 0 && rmdir(own) == 0, "splice: nothing is left behind");
}
