/* weckertest, part 4: the timers a program makes itself (POSIX: timer_create and its relatives). Their signal goes to the
 * process or to one thread and says which timer sent it, with the program's word and how often it expired meanwhile;
 * SIGEV_THREAD of the C library rests on that. `timeout` of today's Ubuntu needs them: without, it ended with 125 and not a
 * word, and started nothing (26.12.2026). */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/signalfd.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define MS 1000000L
static volatile sig_atomic_t rang;
static siginfo_t last;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t came = PTHREAD_COND_INITIALIZER;
static int called;

static void ring(int s, siginfo_t *si, void *u) {
    (void)s, (void)u, last = *si, rang++;
}

static void call(union sigval v) {
    pthread_mutex_lock(&lock), called = v.sival_int, pthread_cond_signal(&came), pthread_mutex_unlock(&lock);
}

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / MS;
}

/* sleeps on after every signal */
static void wait_ms(long n) {
    for (long end = ms() + n; ms() < end;) usleep(2000);
}

/* a timer that sends `sig` with the word `word`; expires after `first` ms, then every `every` ms */
static timer_t timer(int sig, int word, long first, long every) {
    struct sigevent e = {.sigev_notify = SIGEV_SIGNAL, .sigev_signo = sig, .sigev_value.sival_int = word};
    struct itimerspec t = {{0, every * MS}, {0, first * MS}};
    timer_t id = (timer_t)-1;
    if (timer_create(CLOCK_MONOTONIC, &e, &id) != 0 || timer_settime(id, 0, &t, NULL) != 0) return (timer_t)-1;
    return id;
}

static void *taker(void *at) {
    struct timespec two = {2, 0};
    siginfo_t si = {0};
    sigset_t set;
    sigemptyset(&set), sigaddset(&set, SIGUSR2), pthread_sigmask(SIG_BLOCK, &set, NULL);
    *(pid_t *)at = gettid();
    return (void *)(long)(sigtimedwait(&set, &si, &two) == SIGUSR2 && si.si_code == SI_TIMER ? si.si_value.sival_int : -1);
}

static void at_the_handler(void (*check)(const char *, int)) {
    struct itimerspec now, off = {{0, 0}, {0, 0}};
    char t[160];
    long at = ms();
    timer_t id = timer(SIGUSR1, 42, 50, 0);
    while (rang == 0 && ms() < at + 2000) usleep(2000);
    at = ms() - at;
    wait_ms(60);
    check("timer_create: einmal nach 50 ms, der Handler erfährt Zeitgeber und Wort",
          rang == 1 && at >= 50 && last.si_code == SI_TIMER && last.si_value.sival_int == 42 && (timer_t)(long)last.si_timerid == id);
    struct itimerspec again = {{0, 20 * MS}, {0, 20 * MS}};
    rang = 0, timer_settime(id, 0, &again, NULL), wait_ms(300);
    int often = rang, told = timer_gettime(id, &now) == 0 && now.it_interval.tv_nsec == 20 * MS && now.it_value.tv_nsec > 0 && now.it_value.tv_nsec <= 20 * MS;
    timer_settime(id, 0, &off, &now), rang = 0, wait_ms(80);
    snprintf(t, sizeof t, "timer_settime: alle 20 ms (%d-mal in 300 ms), dann aus", often);
    check(t, often >= 5 && often <= 16 && told && now.it_interval.tv_nsec == 20 * MS && rang == 0 && timer_gettime(id, &now) == 0 && now.it_value.tv_nsec == 0);
    struct timespec w;
    clock_gettime(CLOCK_REALTIME, &w);
    struct itimerspec over = {{0, 0}, {w.tv_sec - 5, 0}}, soon = {{0, 0}, {w.tv_sec + 2, 0}};
    timer_t wall;
    struct sigevent e = {.sigev_notify = SIGEV_SIGNAL, .sigev_signo = SIGUSR1};
    int made = timer_create(CLOCK_REALTIME, &e, &wall) == 0;
    timer_settime(wall, TIMER_ABSTIME, &over, NULL), wait_ms(60);
    int first = rang;
    timer_settime(wall, TIMER_ABSTIME, &soon, NULL), timer_gettime(wall, &now);
    check("TIMER_ABSTIME an der Uhr: ein vergangener Augenblick gleich, ein künftiger später",
          made && first == 1 && rang == 1 && now.it_value.tv_sec <= 2 && now.it_value.tv_sec + now.it_value.tv_nsec > 0);
    timer_delete(wall);
    check("timer_delete: danach kennt ihn niemand", timer_delete(id) == 0 && syscall(SYS_timer_settime, id, 0, &again, NULL) == -1 && errno == EINVAL);
}

static void taken(void (*check)(const char *, int)) {
    struct timespec none = {0, 0};
    siginfo_t si = {0};
    sigset_t set, old;
    char t[160];
    sigemptyset(&set), sigaddset(&set, SIGUSR1), pthread_sigmask(SIG_BLOCK, &set, &old);
    timer_t id = timer(SIGUSR1, 1, 10, 10);
    wait_ms(120);
    int r = sigwaitinfo(&set, &si), missed = timer_getoverrun(id);
    snprintf(t, sizeof t, "gesperrt: ein Signal, das die übrigen zählt (%d)", si.si_overrun);
    check(t, r == SIGUSR1 && si.si_code == SI_TIMER && si.si_overrun >= 5 && si.si_overrun == missed);
    timer_delete(id);
    while (sigtimedwait(&set, NULL, &none) > 0) {}
    timer_t a = timer(SIGUSR1, 1, 5, 0), b = timer(SIGUSR1, 2, 5, 0);
    wait_ms(60);
    int sum = 0, n = 0;
    while (sigtimedwait(&set, &si, &none) == SIGUSR1) sum += si.si_value.sival_int, n++;
    check("zwei Zeitgeber mit demselben Signal: beide kommen an", n == 2 && sum == 3);
    int fd = signalfd(-1, &set, SFD_NONBLOCK);
    struct signalfd_siginfo f = {0};
    timer_delete(a), timer_delete(b), a = timer(SIGUSR1, 9, 5, 0), wait_ms(60);
    check("signalfd nennt Zeitgeber und Wort", read(fd, &f, sizeof f) == sizeof f && f.ssi_signo == SIGUSR1 && f.ssi_code == SI_TIMER && f.ssi_int == 9);
    timer_delete(a), close(fd);
    pthread_sigmask(SIG_SETMASK, &old, NULL);
}

static void at_threads(void (*check)(const char *, int)) {
    struct sigevent e = {.sigev_notify = SIGEV_THREAD, .sigev_notify_function = call, .sigev_value.sival_int = 7};
    struct itimerspec soon = {{0, 0}, {0, 20 * MS}};
    struct timespec end;
    timer_t id;
    clock_gettime(CLOCK_REALTIME, &end), end.tv_sec += 3;
    int made = timer_create(CLOCK_MONOTONIC, &e, &id) == 0 && timer_settime(id, 0, &soon, NULL) == 0;
    pthread_mutex_lock(&lock);
    while (made && called == 0 && pthread_cond_timedwait(&came, &lock, &end) == 0) {}
    pthread_mutex_unlock(&lock);
    check("SIGEV_THREAD: die C-Bibliothek ruft die Funktion mit ihrem Wort", made && called == 7);
    if (made) timer_delete(id);
    pthread_t t;
    pid_t tid = 0;
    void *got = NULL;
    pthread_create(&t, NULL, taker, &tid);
    while (*(volatile pid_t *)&tid == 0) usleep(1000);
    struct sigevent one = {.sigev_notify = SIGEV_THREAD_ID, .sigev_signo = SIGUSR2, .sigev_value.sival_int = 5};
    one._sigev_un._tid = tid;
    made = timer_create(CLOCK_MONOTONIC, &one, &id) == 0 && timer_settime(id, 0, &soon, NULL) == 0;
    pthread_join(t, &got);
    check("SIGEV_THREAD_ID: das Signal kommt zu genau diesem Faden", made && (long)got == 5);
    if (made) timer_delete(id);
    one._sigev_un._tid = getppid();
    check("SIGEV_THREAD_ID: kein fremder Faden", timer_create(CLOCK_MONOTONIC, &one, &id) == -1 && errno == EINVAL);
}

/* `self`: this program, `--sleep N` lets it sleep */
void timers(void (*check)(const char *, int), const char *self) {
    struct sigaction sa = {.sa_sigaction = ring, .sa_flags = SA_SIGINFO | SA_RESTART}, old;
    struct itimerspec t = {{0, 0}, {0, 300 * MS}}, bad = {{0, 0}, {0, 1000 * MS}}, now;
    struct sigevent none = {.sigev_notify = SIGEV_SIGNAL, .sigev_signo = 0}, odd = {.sigev_notify = 77, .sigev_signo = SIGUSR1};
    int id = -1, st = -1;
    sigaction(SIGUSR1, &sa, &old);
    at_the_handler(check), taken(check), at_threads(check);
    int made = syscall(SYS_timer_create, CLOCK_MONOTONIC, NULL, &id) == 0 && syscall(SYS_timer_settime, id, 0, &t, NULL) == 0;
    pid_t c = fork();
    if (c == 0) _exit(!(syscall(SYS_timer_gettime, id, &now) == -1 && errno == EINVAL));
    waitpid(c, &st, 0);
    check("ein Kind erbt keinen Zeitgeber", made && st == 0);
    syscall(SYS_timer_delete, id);
    if ((c = fork()) == 0) {
        /* (the timer must still run when the new program begins: over a slow disk that took more than 300 ms, 26.12.2026) */
        struct itimerspec late = {{0, 0}, {5, 0}};
        if (syscall(SYS_timer_create, CLOCK_MONOTONIC, NULL, &id) != 0 || syscall(SYS_timer_settime, id, 0, &late, NULL) != 0) _exit(2);
        execl(self, "weckertest", "--sleep", "6", (char *)NULL), _exit(3);
    }
    waitpid(c, &st, 0);
    check("execve: ein neues Programm hat keinen Zeitgeber des alten", st == 0);
    made = syscall(SYS_timer_create, CLOCK_MONOTONIC, NULL, &id) == 0;
    check("falsche Angaben sind EINVAL", made && syscall(SYS_timer_settime, id, 0, &bad, NULL) == -1 && errno == EINVAL
          && syscall(SYS_timer_settime, 99, 0, &t, NULL) == -1 && errno == EINVAL && syscall(SYS_timer_create, CLOCK_MONOTONIC, &none, &id) == -1
          && errno == EINVAL && syscall(SYS_timer_create, CLOCK_MONOTONIC, &odd, &id) == -1 && errno == EINVAL);
    syscall(SYS_timer_delete, id);
    sigaction(SIGUSR1, &old, NULL);
}
