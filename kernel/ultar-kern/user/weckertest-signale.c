/* weckertest, part 2: a signal that comes in the very moment in which a waiting thread looks again at what it waits
 * for. The kernel looks at every wait once more after a second; an alarm after one second fell into the same pass: the
 * handler ran, the call was made again and waited on for good instead of ending with EINTR (fdtest on the G1,
 * 25.12.2026). And poll, select and epoll_wait end with EINTR whatever SA_RESTART says, as on Linux. Every case is a
 * process of its own (one alarm per process); they run at the same time.
 * Timed is the wait and nothing else: what a case needs of the file systems is there before its alarm is set, and its parent
 * clears it away. Before, a case also waited for its files, and while the self test wrote its log that looked like a
 * signal that came late or never (KONSOLE-ZU, 25.12.2026); that wait has its own check, `weckertest --dateien`. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { READ, ACCEPT, LOCK, POLL, SELECT, EPOLL, KINDS, CASES = KINDS + 4 };
static const char *NAME[KINDS] = {"read", "accept", "flock", "poll", "select", "epoll_wait"};
/* what a case tells its parent, in memory both see: it is about to wait; how often its handler ran; what the call gave */
struct told {
    volatile int ready, rang, result, error;
    volatile long took;
};
static struct told *mine;
static volatile sig_atomic_t rang;

static void ring(int s) {
    (void)s, rang++;
    if (mine) mine->rang = rang;
}

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static const char *place(char *at, size_t n, int pid) {
    snprintf(at, n, "/tmp/weck-signal-%d", pid);
    return at;
}

/* the call that waits for something that does not come (`late`: a byte comes after 1.5 s); what it gave */
static int wait_in(int kind, int late) {
    char c, at[64];
    int p[2], ep = epoll_create1(0), l = socket(AF_UNIX, SOCK_STREAM, 0), one, two = -1;
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    struct epoll_event e = {.events = EPOLLIN};
    struct pollfd f = {.events = POLLIN};
    fd_set set;
    place(at, sizeof at, getpid());
    if (pipe(p) != 0) return -2;
    if (kind == ACCEPT) strcpy(a.sun_path, at), bind(l, (void *)&a, sizeof a), listen(l, 1);
    if (kind == LOCK) one = open(at, O_RDWR | O_CREAT, 0600), two = open(at, O_RDWR), flock(one, LOCK_EX);
    f.fd = p[0], epoll_ctl(ep, EPOLL_CTL_ADD, p[0], &e);
    FD_ZERO(&set);
    FD_SET(p[0], &set);
    mine->ready = 1;
    long t = ms();
    if (late && fork() == 0) usleep(1500000), _exit(write(p[1], "x", 1) != 1);
    alarm(1);
    int r = kind == READ ? (int)read(p[0], &c, 1) : kind == ACCEPT ? accept(l, NULL, NULL) : kind == LOCK ? flock(two, LOCK_EX)
        : kind == POLL ? poll(&f, 1, -1) : kind == SELECT ? select(p[0] + 1, &set, NULL, NULL, NULL) : epoll_wait(ep, &e, 1, -1);
    mine->error = errno;
    mine->took = ms() - t;
    return mine->result = r;
}

/* 0: ended as it has to */
static int one_case(int kind, int restart) {
    struct sigaction sa = {.sa_handler = ring, .sa_flags = restart ? SA_RESTART : 0};
    sigaction(SIGALRM, &sa, NULL);
    int goes_on = restart && kind == READ;
    int r = wait_in(kind, goes_on);
    long t = mine->took, due = goes_on ? 1500 : 1000;
    return !((goes_on ? r == 1 : r == -1 && mine->error == EINTR) && mine->rang == 1 && t >= due - 10 && t < due + 700);
}

/* the clock of the cases runs from the moment in which all of them are about to wait */
static void all_ready(const struct told *told) {
    int ready = 0;
    for (long end = ms() + 20000; ready < CASES && ms() < end; usleep(5000)) {
        ready = 0;
        for (int i = 0; i < CASES; i++) ready += told[i].ready;
    }
}

void signals_at_look(void (*check)(const char *, int)) {
    static const int AGAIN[4] = {READ, POLL, SELECT, EPOLL};
    pid_t c[CASES];
    char t[240], at[64];
    struct told *told = mmap(NULL, CASES * sizeof *told, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if (told == MAP_FAILED) return check("Signal nach genau 1 s: gemeinsamer Speicher für die Fälle", 0);
    for (int i = 0; i < CASES; i++) {
        mine = &told[i];
        if ((c[i] = fork()) == 0) _exit(one_case(i < KINDS ? i : AGAIN[i - KINDS], i >= KINDS));
    }
    all_ready(told);
    long end = ms() + 4000;
    for (int i = 0; i < CASES; i++) {
        int st = -1, got;
        while ((got = waitpid(c[i], &st, WNOHANG)) == 0 && ms() < end) usleep(20000);
        if (got == 0) kill(c[i], SIGKILL), waitpid(c[i], NULL, 0);
        int restart = i >= KINDS, kind = restart ? AGAIN[i - KINDS] : i, good = got == c[i] && WIFEXITED(st) && WEXITSTATUS(st) == 0;
        int n = snprintf(t, sizeof t, "Signal nach genau 1 s in %s%s: %s", NAME[kind], restart ? " mit SA_RESTART" : "",
                         restart && kind == READ ? "wartet weiter und liest" : "EINTR");
        if (!good)
            snprintf(t + n, sizeof t - n, " (%s; bereit %d, Signal %d-mal, Ergebnis %d, errno %d nach %ld ms)", got == 0 ? "hängt" : "falsch",
                     told[i].ready, told[i].rang, told[i].result, told[i].error, told[i].took);
        check(t, good);
        unlink(place(at, sizeof at, c[i]));
    }
    mine = NULL;
    munmap(told, CASES * sizeof *told);
}

static void *catcher(void *set) {
    int s = 0;
    return (void *)(long)(sigwait(set, &s) == 0 ? s : -1);
}

/* blocks a signal that the others let through, then takes it */
static void *own_signal(void *ready) {
    sigset_t set;
    sigemptyset(&set), sigaddset(&set, SIGUSR2);
    pthread_sigmask(SIG_BLOCK, &set, NULL);
    pthread_barrier_wait(ready);
    return catcher(&set);
}

/* A thread takes the signals it blocks itself (sigwait and its relatives): ART, the runtime of Android apps, keeps one
 * for it and ended at its start with "sigwait failed" (OFFEN-PLAN 3.1, 25.12.2026). */
void signals_taken(void (*check)(const char *, int)) {
    struct timespec now = {0, 0}, tenth = {0, 100000000}, bad = {0, 1000000000};
    struct sigaction sa = {.sa_handler = ring, .sa_flags = SA_RESTART};
    sigset_t set, old;
    siginfo_t si = {0};
    pthread_t t;
    void *got = NULL;
    sigemptyset(&set), sigaddset(&set, SIGQUIT), sigaddset(&set, SIGUSR1);
    pthread_sigmask(SIG_BLOCK, &set, &old);
    kill(getpid(), SIGUSR1);
    check("sigwaitinfo: ein Signal, das schon wartet", sigwaitinfo(&set, &si) == SIGUSR1 && si.si_signo == SIGUSR1);
    check("sigtimedwait ohne Wartezeit: keins da", sigtimedwait(&set, NULL, &now) == -1 && errno == EAGAIN);
    long at = ms();
    int r = sigtimedwait(&set, NULL, &tenth), e = errno;
    at = ms() - at;
    check("sigtimedwait: nach 100 ms EAGAIN", r == -1 && e == EAGAIN && at >= 95 && at < 1000);
    r = sigtimedwait(&set, NULL, &bad) == -1 && errno == EINVAL;
    check("sigtimedwait: falsche Zeit und Maskenlänge sind EINVAL",
          r && syscall(SYS_rt_sigtimedwait, &set, NULL, &now, 4) == -1 && errno == EINVAL);
    pid_t c = fork();
    if (c == 0) usleep(300000), _exit(kill(getppid(), SIGQUIT) != 0);
    check("sigwaitinfo: wartet auf das Signal eines anderen Prozesses", sigwaitinfo(&set, &si) == SIGQUIT);
    waitpid(c, NULL, 0);
    pthread_create(&t, NULL, catcher, &set);
    usleep(200000);
    kill(getpid(), SIGQUIT);
    pthread_join(t, &got);
    check("sigwait in einem Faden: das Signal an den Prozess", (long)got == SIGQUIT);
    pthread_barrier_t ready;
    pthread_barrier_init(&ready, NULL, 2);
    pthread_create(&t, NULL, own_signal, &ready);
    pthread_barrier_wait(&ready);
    pthread_kill(t, SIGUSR2);
    pthread_join(t, &got);
    check("sigwait: ein Signal an den Faden, der es sperrt; die anderen lassen es durch", (long)got == SIGUSR2);
    sigaction(SIGALRM, &sa, NULL);
    rang = 0;
    alarm(1);
    r = sigwaitinfo(&set, NULL), e = errno;
    check("sigwaitinfo: ein Handler beendet das Warten, auch mit SA_RESTART", r == -1 && e == EINTR && rang == 1);
    alarm(0);
    /* (what still waits after a failure must not end the test) */
    signal(SIGQUIT, SIG_IGN), signal(SIGUSR1, SIG_IGN);
    pthread_sigmask(SIG_SETMASK, &old, NULL);
}
