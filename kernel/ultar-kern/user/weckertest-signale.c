/* weckertest, part 2: a signal that comes in the very moment in which a waiting thread looks again at what it waits
 * for. The kernel looks at every wait once more after a second; an alarm after one second fell into the same pass: the
 * handler ran, the call was made again and waited on for good instead of ending with EINTR (fdtest on the G1,
 * 25.12.2026). And poll, select and epoll_wait end with EINTR whatever SA_RESTART says, as on Linux. Every case is a
 * process of its own (one alarm per process); they run at the same time. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/file.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { READ, ACCEPT, LOCK, POLL, SELECT, EPOLL, KINDS };
static const char *NAME[KINDS] = {"read", "accept", "flock", "poll", "select", "epoll_wait"};
static volatile sig_atomic_t rang;

static void ring(int s) { (void)s; rang++; }

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* the call that waits for something that does not come (`restart`: a byte comes after 1.5 s) */
static int wait_in(int kind, int restart) {
    char c, at[64];
    int p[2], ep = epoll_create1(0), l = socket(AF_UNIX, SOCK_STREAM, 0), one, two = -1;
    snprintf(at, sizeof at, "/tmp/weck-signal-%d", (int)getpid());
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    struct epoll_event e = {.events = EPOLLIN};
    struct pollfd f = {.events = POLLIN};
    fd_set set;
    if (pipe(p) != 0) return -2;
    if (kind == ACCEPT) strcpy(a.sun_path, at), bind(l, (void *)&a, sizeof a), listen(l, 1);
    if (kind == LOCK) one = open(at, O_RDWR | O_CREAT, 0600), two = open(at, O_RDWR), flock(one, LOCK_EX);
    if (restart && kind == READ && fork() == 0) usleep(1500000), _exit(write(p[1], "x", 1) != 1);
    f.fd = p[0], epoll_ctl(ep, EPOLL_CTL_ADD, p[0], &e);
    FD_ZERO(&set);
    FD_SET(p[0], &set);
    alarm(1);
    int r = kind == READ ? (int)read(p[0], &c, 1) : kind == ACCEPT ? accept(l, NULL, NULL) : kind == LOCK ? flock(two, LOCK_EX)
        : kind == POLL ? poll(&f, 1, -1) : kind == SELECT ? select(p[0] + 1, &set, NULL, NULL, NULL) : epoll_wait(ep, &e, 1, -1);
    int was = errno;
    unlink(at);
    errno = was;
    return r;
}

/* 0: ended as it has to */
static int one_case(int kind, int restart) {
    struct sigaction sa = {.sa_handler = ring, .sa_flags = restart ? SA_RESTART : 0};
    sigaction(SIGALRM, &sa, NULL);
    int goes_on = restart && kind == READ;
    long t = ms(), due = goes_on ? 1500 : 1000;
    int r = wait_in(kind, restart), e = errno;
    t = ms() - t;
    return !((goes_on ? r == 1 : r == -1 && e == EINTR) && rang == 1 && t >= due - 10 && t < due + 700);
}

void signals_at_look(void (*check)(const char *, int)) {
    enum { CASES = KINDS + 4 };
    static const int AGAIN[4] = {READ, POLL, SELECT, EPOLL};
    pid_t c[CASES];
    char t[160];
    for (int i = 0; i < CASES; i++)
        if ((c[i] = fork()) == 0) _exit(one_case(i < KINDS ? i : AGAIN[i - KINDS], i >= KINDS));
    long end = ms() + 4000;
    for (int i = 0; i < CASES; i++) {
        int st = -1, got;
        while ((got = waitpid(c[i], &st, WNOHANG)) == 0 && ms() < end) usleep(20000);
        if (got == 0) kill(c[i], SIGKILL), waitpid(c[i], NULL, 0);
        int restart = i >= KINDS, kind = restart ? AGAIN[i - KINDS] : i;
        snprintf(t, sizeof t, "Signal nach genau 1 s in %s%s: %s%s", NAME[kind], restart ? " mit SA_RESTART" : "",
                 restart && kind == READ ? "wartet weiter und liest" : "EINTR", got == 0 ? " (hängt)" : "");
        check(t, got == c[i] && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    }
}
