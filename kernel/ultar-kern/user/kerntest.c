/* Prüfprogramm für den Ultar-Kern: Fäden (pthread, futex), Signale, TCP/UDP über 127.0.0.1. */
#include <arpa/inet.h>
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static long counter;
static volatile int got_usr1, got_chld;

static void *work(void *arg) {
    for (int i = 0; i < 100000; i++) { pthread_mutex_lock(&m); counter++; pthread_mutex_unlock(&m); }
    return arg;
}
static void on_usr1(int s) { (void)s; got_usr1++; }
static void on_chld(int s) { (void)s; got_chld++; }

static void *server(void *arg) {
    int ls = *(int *)arg;
    int c = accept(ls, 0, 0);
    char b[64] = {0};
    int n = read(c, b, sizeof b - 1);
    if (n > 0 && !strcmp(b, "ping")) write(c, "pong", 4);
    close(c);
    return 0;
}

int main(void) {
    int ok = 1;
    pthread_t t[4];
    for (long i = 0; i < 4; i++) pthread_create(&t[i], 0, work, (void *)i);
    for (int i = 0; i < 4; i++) pthread_join(t[i], 0);
    printf("Fäden: 4 × 100000 = %ld %s\n", counter, counter == 400000 ? "OK" : "FEHLER");
    ok &= counter == 400000;

    struct sigaction sa = {0};
    sa.sa_handler = on_usr1; sigaction(SIGUSR1, &sa, 0);
    sa.sa_handler = on_chld; sigaction(SIGCHLD, &sa, 0);
    kill(getpid(), SIGUSR1);
    pid_t c = fork();
    if (c == 0) _exit(3);
    int st; while (waitpid(c, &st, 0) < 0) {}
    printf("Signale: SIGUSR1 %d, SIGCHLD %d, Kind-Status %d %s\n", got_usr1, got_chld, WEXITSTATUS(st), got_usr1 == 1 && got_chld >= 1 && WEXITSTATUS(st) == 3 ? "OK" : "FEHLER");
    ok &= got_usr1 == 1 && WEXITSTATUS(st) == 3;

    int ls = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(7777), .sin_addr.s_addr = htonl(0x7f000001)};
    int one = 1; setsockopt(ls, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    if (bind(ls, (void *)&a, sizeof a) || listen(ls, 4)) { perror("bind/listen"); return 1; }
    pthread_t st_t; pthread_create(&st_t, 0, server, &ls);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(s, (void *)&a, sizeof a)) { perror("connect"); return 1; }
    write(s, "ping", 4);
    char b[16] = {0};
    int n = read(s, b, sizeof b - 1);
    pthread_join(st_t, 0);
    printf("TCP 127.0.0.1:7777: gesendet ping, erhalten %s %s\n", n > 0 ? b : "-", !strcmp(b, "pong") ? "OK" : "FEHLER");
    ok &= !strcmp(b, "pong");

    int u1 = socket(AF_INET, SOCK_DGRAM, 0), u2 = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in ua = {.sin_family = AF_INET, .sin_port = htons(7778), .sin_addr.s_addr = htonl(0x7f000001)};
    bind(u1, (void *)&ua, sizeof ua);
    sendto(u2, "udp-hallo", 9, 0, (void *)&ua, sizeof ua);
    char ub[32] = {0};
    n = recv(u1, ub, sizeof ub - 1, 0);
    printf("UDP 127.0.0.1:7778: %s %s\n", ub, !strcmp(ub, "udp-hallo") ? "OK" : "FEHLER");
    ok &= !strcmp(ub, "udp-hallo");
    // setsockopt: a wish is taken, what a program relies on and the kernel does not do is refused (7.33, K-4):
    // told "done" for TCP_ULP a program would send its TLS records in the clear
    errno = 0;
    int o1 = setsockopt(u2, SOL_SOCKET, SO_SNDBUF, &one, sizeof one) == 0 && setsockopt(ls, IPPROTO_TCP, 1 /* TCP_NODELAY */, &one, sizeof one) == 0;
    int o2 = setsockopt(ls, IPPROTO_TCP, 31 /* TCP_ULP */, "tls", 3) < 0 && errno == ENOPROTOOPT;
    int o3 = setsockopt(u2, SOL_SOCKET, SO_BINDTODEVICE, "lo", 3) < 0 && errno == ENOPROTOOPT;
    int o4 = setsockopt(u2, SOL_SOCKET, 9999, &one, sizeof one) < 0 && errno == ENOPROTOOPT;
    int fz = open("/dev/zero", O_RDONLY);
    int o5 = setsockopt(fz, SOL_SOCKET, SO_SNDBUF, &one, sizeof one) < 0 && errno == ENOTSOCK;
    close(fz);
    int o6 = setsockopt(999, SOL_SOCKET, SO_SNDBUF, &one, sizeof one) < 0 && errno == EBADF;
    printf("setsockopt: Wünsche angenommen, Unbekanntes abgelehnt %s", o1 && o2 && o3 && o4 && o5 && o6 ? "OK" : "FEHLER");
    if (!(o1 && o2 && o3 && o4 && o5 && o6)) printf(" (%d%d%d%d%d%d)", o1, o2, o3, o4, o5, o6);
    printf("\n");
    ok &= o1 && o2 && o3 && o4 && o5 && o6;
    // Unix-Sockets: Fristen wirken (der Bus setzt beide). Ein Schreiben in einen vollen Socket endet nach der
    // Frist mit EAGAIN oder dem, was ging; ein Leser, der Platz macht, lässt es weiterlaufen; gelesen werden sie auch
    {
        struct timeval fr = {0, 200000}, gel = {0};
        socklen_t gl = sizeof gel;
        static char gross[1 << 20];
        struct sigaction pipe_alt, pipe_weg = {0};
        pipe_weg.sa_handler = SIG_IGN; sigaction(SIGPIPE, &pipe_weg, &pipe_alt);
        int sv[2], w1 = 0, w2 = 0, w3 = 0, w4 = 0, w5 = 0, w6 = 0, w7 = 0, w8 = 0, w9 = 0;
        if (!socketpair(AF_UNIX, SOCK_STREAM, 0, sv)) {
            w1 = !setsockopt(sv[0], SOL_SOCKET, SO_SNDTIMEO, &fr, sizeof fr) && !setsockopt(sv[0], SOL_SOCKET, SO_RCVTIMEO, &fr, sizeof fr)
                && !getsockopt(sv[0], SOL_SOCKET, SO_SNDTIMEO, &gel, &gl) && gel.tv_sec == 0 && gel.tv_usec == 200000;
            struct timespec z0, z1, z2, z3;
            clock_gettime(CLOCK_MONOTONIC, &z0);
            ssize_t k = write(sv[0], gross, sizeof gross); // mehr als hineinpasst: der Teil, nach der Frist
            clock_gettime(CLOCK_MONOTONIC, &z1);
            errno = 0;
            ssize_t v = write(sv[0], gross, 4096); // voll: EAGAIN nach der Frist
            int ve = errno;
            clock_gettime(CLOCK_MONOTONIC, &z2);
            struct iovec io = {gross, 4096};
            struct msghdr mh = {.msg_iov = &io, .msg_iovlen = 1};
            errno = 0;
            ssize_t sm = sendmsg(sv[0], &mh, 0); // derselbe Weg über sendmsg
            int se = errno;
            clock_gettime(CLOCK_MONOTONIC, &z3);
#define MS(a, b) ((b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000)
            w2 = k > 0 && k < (ssize_t)sizeof gross && MS(z0, z1) >= 190 && MS(z0, z1) < 5000;
            w3 = v < 0 && ve == EAGAIN && MS(z1, z2) >= 190 && MS(z1, z2) < 5000;
            w4 = sm < 0 && se == EAGAIN && MS(z2, z3) >= 190 && MS(z2, z3) < 5000;
            errno = 0;
            struct timeval nie = {0, 0};
            setsockopt(sv[0], SOL_SOCKET, SO_SNDTIMEO, &nie, sizeof nie);
            w5 = send(sv[0], gross, 4096, MSG_DONTWAIT) < 0 && errno == EAGAIN; // ohne Frist, aber ohne Warten
            struct timeval lang = {20, 0};
            setsockopt(sv[0], SOL_SOCKET, SO_SNDTIMEO, &lang, sizeof lang);
            pid_t kind = fork();
            if (kind == 0) { // liest langsam alles: das Schreiben läuft weiter und wird ganz
                static char lb[65536];
                size_t da = 0;
                close(sv[0]);
                usleep(100000);
                for (ssize_t r; (r = read(sv[1], lb, sizeof lb)) > 0;) da += r;
                _exit(da == (size_t)k + sizeof gross ? 0 : 1);
            }
            close(sv[1]);
            ssize_t ganz = write(sv[0], gross, sizeof gross);
            close(sv[0]);
            int ks = -1;
            while (waitpid(kind, &ks, 0) < 0 && errno == EINTR) {}
            w6 = ganz == (ssize_t)sizeof gross && WIFEXITED(ks) && WEXITSTATUS(ks) == 0;
        }
        // vor dem Verbinden gesetzt gelten sie für die Verbindung (GStreamer-Senke, C-Programme); accept hat eine
        struct sockaddr_un un = {.sun_family = AF_UNIX, .sun_path = "\0kerntest-frist"};
        int ul = socket(AF_UNIX, SOCK_STREAM, 0), uc = socket(AF_UNIX, SOCK_STREAM, 0);
        w7 = !setsockopt(uc, SOL_SOCKET, SO_SNDTIMEO, &fr, sizeof fr) && !setsockopt(uc, SOL_SOCKET, SO_RCVTIMEO, &fr, sizeof fr)
            && !setsockopt(ul, SOL_SOCKET, SO_RCVTIMEO, &fr, sizeof fr) && !bind(ul, (void *)&un, sizeof un) && !listen(ul, 2);
        if (w7) {
            char eins;
            errno = 0;
            w8 = accept(ul, 0, 0) < 0 && errno == EAGAIN;
            errno = 0;
            w9 = !connect(uc, (void *)&un, sizeof un) && read(uc, &eins, 1) < 0 && errno == EAGAIN
                && write(uc, gross, sizeof gross) < (ssize_t)sizeof gross;
        }
        close(ul);
        close(uc);
        // Ereignis-Socket der Geräte und Route-Socket: libudev und iproute setzen dies
        int nu = socket(AF_NETLINK, SOCK_RAW, 15), nr = socket(AF_NETLINK, SOCK_RAW, 0);
        int w10 = nu >= 0 && nr >= 0;
        for (int i = 0; w10 && i < 2; i++) {
            int nf = i ? nr : nu;
            char eins[64];
            w10 = !setsockopt(nf, SOL_SOCKET, SO_PASSCRED, &one, sizeof one) && !setsockopt(nf, SOL_SOCKET, SO_RCVBUF, &one, sizeof one)
                && !setsockopt(nf, SOL_SOCKET, SO_RCVTIMEO, &fr, sizeof fr) && !setsockopt(nf, SOL_SOCKET, SO_SNDTIMEO, &fr, sizeof fr);
            errno = 0;
            w10 = w10 && (i == 0 || (recv(nf, eins, sizeof eins, 0) < 0 && errno == EAGAIN));
        }
        close(nu);
        close(nr);
        sigaction(SIGPIPE, &pipe_alt, 0);
        int alle = w1 && w2 && w3 && w4 && w5 && w6 && w7 && w8 && w9 && w10;
        printf("Unix-Fristen: SO_SNDTIMEO/SO_RCVTIMEO wirken %s", alle ? "OK" : "FEHLER");
        if (!alle) printf(" (%d%d%d%d%d%d%d%d%d%d)", w1, w2, w3, w4, w5, w6, w7, w8, w9, w10);
        printf("\n");
        ok &= alle;
    }
    // Terminal: TCGETS and TCGETS2 (`struct termios2`, asked by glibc 2.42+) read the same flags,
    // TCSETS2 switches the echo off (a password prompt), and what was read restores it (echo, line mode)
    unsigned char t1[36] = {0}, t2[44] = {0}, t3[36] = {0}, t4[36] = {0};
    int g1 = ioctl(0, 0x5401, t1), g2 = ioctl(0, 0x802c542a, t2);
    unsigned lf1 = 0, lf2 = 0, lf3 = 0, quiet[11];
    memcpy(&lf1, t1 + 12, 4);
    memcpy(&lf2, t2 + 12, 4);
    memcpy(quiet, t2, sizeof quiet);
    quiet[3] &= ~8u; /* c_lflag: ECHO off */
    int s2 = ioctl(0, 0x402c542b, quiet);
    ioctl(0, 0x5401, t3);
    memcpy(&lf3, t3 + 12, 4);
    ioctl(0, 0x402c542b, t2);
    unsigned lf4 = 0;
    ioctl(0, 0x5401, t4);
    memcpy(&lf4, t4 + 12, 4);
    int tty_ok = g1 == 0 && g2 == 0 && lf1 == lf2 && (lf1 & 10) == 10 && s2 == 0 && !(lf3 & 8) && lf4 == lf1;
    printf("Terminal: TCGETS2/TCSETS2, Echo aus und wieder an %s", tty_ok ? "OK" : "FEHLER");
    if (!tty_ok) printf(" (get %d/%d, lflag %x/%x, set %d, aus %x, wieder %x)", g1, g2, lf1, lf2, s2, lf3, lf4);
    printf("\n");
    ok &= tty_ok;
    // madvise(MADV_DONTNEED) of anonymous memory: zeros on the next access (JavaScriptCore's
    // allocator relies on it), a private copy of a file keeps its content; MADV_FREE is accepted
    // (Linux may keep the old bytes until memory runs short, so its content is not checked)
    size_t mlen = 64 * 4096;
    unsigned char *mp = mmap(0, mlen, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(mp, 0xab, mlen);
    int md = madvise(mp + 4096, 8 * 4096, MADV_DONTNEED);
    int zero = 1, kept = mp[0] == 0xab && mp[9 * 4096] == 0xab;
    for (size_t i = 4096; i < 9 * 4096; i++) zero &= mp[i] == 0;
    memset(mp, 0xcd, mlen);
    int mf = madvise(mp, mlen, 8 /* MADV_FREE */);
    munmap(mp, mlen);
    char fpath[] = "/tmp/kerntest-madvise-XXXXXX";
    int fd = mkstemp(fpath), file_kept = fd < 0; /* without a writable /tmp only the anonymous part */
    if (fd >= 0) {
        if (write(fd, "datei", 5) != 5) file_kept = -1;
        char *fm = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0);
        if (fm != MAP_FAILED) {
            madvise(fm, 4096, MADV_DONTNEED);
            file_kept = file_kept == 0 && !memcmp(fm, "datei", 5);
            munmap(fm, 4096);
        }
        close(fd);
        unlink(fpath);
    }
    int madv_ok = md == 0 && mf == 0 && zero && kept && file_kept == 1;
    printf("madvise: DONTNEED gibt Nullen, Nachbarn und Dateikopie bleiben %s\n", madv_ok ? "OK" : "FEHLER");
    ok &= madv_ok;
    // stat: a file keeps its time while nobody writes it (a watcher must not see a change every
    // look), and a new write makes it newer
    char tpath[] = "/tmp/kerntest-zeit-XXXXXX";
    int tf = mkstemp(tpath), times_ok = tf < 0;
    if (tf >= 0) {
        if (write(tf, "a", 1) == 1) {
            close(tf);
            struct stat s1, s2, s3;
            stat(tpath, &s1);
            sleep(2);
            stat(tpath, &s2);
            FILE *again = fopen(tpath, "w");
            if (again) { fputs("bb", again); fclose(again); }
            stat(tpath, &s3);
            times_ok = s1.st_mtime == s2.st_mtime && s1.st_ctime == s2.st_ctime && s3.st_mtime >= s2.st_mtime + 2;
            if (!times_ok) printf("(mtime %ld %ld %ld) ", (long)s1.st_mtime, (long)s2.st_mtime, (long)s3.st_mtime);
        } else {
            close(tf);
        }
        unlink(tpath);
    }
    printf("stat: Zeit bleibt ohne Schreiben gleich, neues Schreiben macht sie neuer %s\n", times_ok ? "OK" : "FEHLER");
    ok &= times_ok;
    // F_GETLK on a region nobody locked answers F_UNLCK (SQLite's WAL mode waits otherwise)
    char lpath[] = "/tmp/kerntest-lock-XXXXXX";
    int lf = mkstemp(lpath), lock_ok = lf < 0;
    if (lf >= 0) {
        struct flock fl = {.l_type = F_WRLCK, .l_whence = SEEK_SET, .l_start = 120, .l_len = 1};
        lock_ok = fcntl(lf, F_GETLK, &fl) == 0 && fl.l_type == F_UNLCK;
        close(lf);
        unlink(lpath);
    }
    printf("fcntl: F_GETLK ohne Halter meldet F_UNLCK %s\n", lock_ok ? "OK" : "FEHLER");
    ok &= lock_ok;
    // execve: one argument of 8 KiB reaches the program (HW-13: over 4096 bytes gave EFAULT, so
    // `sh -c "<script of 5 KiB>"` did not run); one over 128 KiB is refused with E2BIG, not EFAULT
    size_t big = 8192, huge = 129 * 1024;
    char *arg = malloc(huge + 1);
    int exec_ok = 0, too_big = 0;
    if (arg) {
        memset(arg, 'x', huge);
        memcpy(arg, "exit 0;", 7);
        arg[big] = 0;
        pid_t c = fork();
        if (c == 0) { execl("/bin/sh", "sh", "-c", arg, (char *)0); _exit(100 + errno % 100); }
        int st = -1;
        if (c > 0) while (waitpid(c, &st, 0) < 0 && errno == EINTR) {}
        exec_ok = c > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0;
        if (!exec_ok) printf("(8 KiB: status %d) ", st);
        arg[big] = 'x';
        arg[huge] = 0;
        c = fork();
        if (c == 0) { execl("/bin/sh", "sh", "-c", arg, (char *)0); _exit(errno == E2BIG ? 7 : 100 + errno % 100); }
        st = -1;
        if (c > 0) while (waitpid(c, &st, 0) < 0 && errno == EINTR) {}
        too_big = c > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 7;
        if (!too_big) printf("(129 KiB: status %d) ", st);
        free(arg);
    }
    printf("execve: Argument mit 8 KiB kommt an, ueber 128 KiB E2BIG %s\n", exec_ok && too_big ? "OK" : "FEHLER");
    ok &= exec_ok && too_big;
    printf("Ergebnis: %s\n", ok ? "ALLES OK" : "FEHLER");
    return !ok;
}
