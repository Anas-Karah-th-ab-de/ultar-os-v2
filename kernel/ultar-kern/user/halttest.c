/* Stopping a process and letting it go on (N-168), as Linux does it; every line holds on Linux, too:
 *  1. SIGSTOP stops all threads of a program that computes, before its parent hears of it; `T` in /proc; SIGCONT lets
 *     them go on; the parent hears of each once (WUNTRACED, WCONTINUED). SIGKILL ends a stopped one, SIGTERM waits.
 *  2. out of a wait: a read, a sleep and a poll go on afterwards, epoll_wait ends with EINTR (signal(7)).
 *  3. SIGTSTP, SIGTTIN, SIGTTOU: stop, unless ignored or handled; blocked they wait; SIGCONT takes them away and the other
 *     way round; a group nobody could let go on is stopped by SIGSTOP only, and gets SIGHUP and SIGCONT when it becomes one.
 *  4. what the parent hears: SIGCHLD with CLD_STOPPED and CLD_CONTINUED, not with SA_NOCLDSTOP; waitid; a wait that asks
 *     for the end only sleeps on.
 *  5. groups: a wait for one group; no group reaches into another session; the terminal: ^Z, a read and a change from the
 *     background, and a shell with `bg` and `fg` (halttest-terminal.c).
 *  6. on the Ultar kernel only, stricter than Linux: who joins a group ends and stops nobody there (as with `kill`).
 * Prints "HALTTEST: ALLES OK" when everything holds. */
#define _GNU_SOURCE
#include "halttest.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int failures;
void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    fflush(stdout);
    if (!ok) failures++;
}

long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

void nap_ms(long ms) {
    struct timespec t = {ms / 1000, ms % 1000 * 1000000};
    while (nanosleep(&t, &t) != 0 && errno == EINTR) {}
}

char state_of(pid_t pid) {
    char path[64], line[512];
    snprintf(path, sizeof path, "/proc/%d/stat", pid);
    FILE *f = fopen(path, "r");
    if (!f) return '?';
    char *r = fgets(line, sizeof line, f);
    fclose(f);
    char *end = r ? strrchr(line, ')') : NULL;
    return end ? end[2] : '?';
}

int news(pid_t pid, int flags, long ms) {
    int st = 0;
    for (long end = now_ms() + ms;; nap_ms(2)) {
        if (waitpid(pid, &st, flags | WNOHANG) == pid) return st;
        if (now_ms() >= end) return -1;
    }
}

int stopped(int st, int sig) {
    return st != -1 && WIFSTOPPED(st) && WSTOPSIG(st) == sig;
}

static int goes_on(int st) {
    return st != -1 && WIFCONTINUED(st);
}

static int ended_by(int st, int sig) {
    return st != -1 && WIFSIGNALED(st) && WTERMSIG(st) == sig;
}

/* What parent and child both see. */
static volatile struct {
    unsigned long count[4];
    int ready, stage, handled;
    long took;
} *shared;

static void await(volatile int *word, int value) {
    for (long end = now_ms() + 5000; *word < value && now_ms() < end;) nap_ms(1);
}

static void handler(int sig) {
    (void)sig;
    shared->handled++;
}

static void catch(int sig, void (*how)(int)) {
    struct sigaction a = {.sa_handler = how};
    sigaction(sig, &a, NULL);
}

static sigset_t only(int sig) {
    sigset_t s;
    sigemptyset(&s);
    sigaddset(&s, sig);
    return s;
}

/* A child in a group of its own (a parent in another group of its session: signals of a terminal stop it). */
static pid_t start(void (*body)(void)) {
    memset((void *)shared, 0, sizeof *shared);
    pid_t pid = fork();
    if (pid == 0) {
        setpgid(0, 0);
        body();
        _exit(0);
    }
    setpgid(pid, pid);
    await(&shared->ready, 1);
    return pid;
}

static void done(pid_t pid) {
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
}

/* ---------------------------------------------------------------- 1. a program that computes */

static void *counts(void *at) {
    for (volatile unsigned long *n = at;; ++*n) {}
    return NULL;
}

static void four_threads(void) {
    pthread_t t;
    for (int i = 1; i < 4; i++) pthread_create(&t, NULL, counts, (void *)&shared->count[i]);
    shared->ready = 1;
    counts((void *)&shared->count[0]);
}

/* How many of the four counters move within `ms`; does not wait longer than until all have. */
static int moving(long ms) {
    unsigned long before[4];
    int n = 0;
    for (int i = 0; i < 4; i++) before[i] = shared->count[i];
    for (long end = now_ms() + ms; n < 4 && now_ms() < end;) {
        nap_ms(20);
        n = 0;
        for (int i = 0; i < 4; i++) n += shared->count[i] != before[i];
    }
    return n;
}

static void computing(void) {
    pid_t pid = start(four_threads);
    check(moving(5000) == 4, "four threads compute");
    kill(pid, SIGSTOP);
    int st = news(pid, WUNTRACED, 3000);
    check(stopped(st, SIGSTOP), "SIGSTOP: the parent hears of it (WUNTRACED)");
    check(moving(200) == 0, "none of the threads computes on");
    check(state_of(pid) == 'T', "/proc says T");
    check(news(pid, WUNTRACED, 0) == -1, "it is said once");
    kill(pid, SIGCONT);
    check(goes_on(news(pid, WUNTRACED | WCONTINUED, 3000)), "SIGCONT: the parent hears of it (WCONTINUED)");
    check(moving(5000) == 4, "all four compute on");
    check(strchr("RS", state_of(pid)) != NULL, "/proc says so");
    kill(pid, SIGCONT);
    check(news(pid, WCONTINUED, 50) == -1, "SIGCONT for a program that runs is no news");
    kill(pid, SIGSTOP);
    news(pid, WUNTRACED, 3000);
    kill(pid, SIGTERM);
    check(news(pid, 0, 200) == -1 && state_of(pid) == 'T', "SIGTERM waits while it is stopped");
    kill(pid, SIGCONT);
    check(ended_by(news(pid, 0, 3000), SIGTERM), "and ends it when it goes on");
    pid = start(four_threads);
    kill(pid, SIGSTOP);
    news(pid, WUNTRACED, 3000);
    kill(pid, SIGKILL);
    check(ended_by(news(pid, WUNTRACED, 3000), SIGKILL), "SIGKILL ends it while it is stopped");
}

/* ---------------------------------------------------------------- 2. out of a wait */

static int way[2];

static void reads(void) {
    char c = 0;
    shared->ready = 1;
    shared->handled = read(way[0], &c, 1) == 1 && c == 'x' ? 1 : -errno;
    shared->stage = 1;
    pause();
}

static void sleeps(void) {
    struct timespec t = {0, 300 * 1000000};
    long from = now_ms();
    shared->ready = 1;
    shared->handled = nanosleep(&t, NULL) == 0 ? 1 : -errno;
    shared->took = now_ms() - from;
    shared->stage = 1;
    pause();
}

static void polls(void) {
    struct pollfd p = {.fd = way[0], .events = POLLIN};
    shared->ready = 1;
    shared->handled = poll(&p, 1, -1) == 1 ? 1 : -errno;
    shared->stage = 1;
    pause();
}

static void epolls(void) {
    struct epoll_event e = {.events = EPOLLIN};
    int ep = epoll_create1(0);
    epoll_ctl(ep, EPOLL_CTL_ADD, way[0], &e);
    shared->ready = 1;
    shared->handled = epoll_wait(ep, &e, 1, -1) == 1 ? 1 : -errno;
    shared->stage = 1;
    pause();
}

/* Stops the waiting child for a while, puts a byte into its pipe in between (`feed`), and lets it go on. */
static pid_t halted(void (*body)(void), int feed) {
    char c;
    fcntl(way[0], F_SETFL, O_NONBLOCK);
    while (read(way[0], &c, 1) == 1) {}
    fcntl(way[0], F_SETFL, 0);
    pid_t pid = start(body);
    nap_ms(50);
    kill(pid, SIGSTOP);
    int st = news(pid, WUNTRACED, 3000);
    if (!stopped(st, SIGSTOP)) check(0, "a waiting program stops");
    if (feed && write(way[1], "x", 1) != 1) check(0, "write");
    nap_ms(400);
    if (shared->stage != 0) check(0, "a stopped program does not go on, whatever comes");
    kill(pid, SIGCONT);
    return pid;
}

static void waiting(void) {
    if (pipe(way) != 0) return check(0, "pipe");
    pid_t pid = halted(reads, 1);
    await(&shared->stage, 1);
    check(shared->handled == 1, "a read goes on afterwards and has what came meanwhile");
    done(pid);
    pid = halted(sleeps, 0);
    await(&shared->stage, 1);
    check(shared->handled == 1 && shared->took >= 400, "a sleep is over when the program goes on, not interrupted");
    done(pid);
    pid = halted(polls, 0);
    nap_ms(100);
    check(shared->stage == 0, "a poll waits on");
    if (write(way[1], "x", 1) != 1) check(0, "write");
    await(&shared->stage, 1);
    check(shared->handled == 1, "and ends with what comes");
    done(pid);
    pid = halted(epolls, 0);
    await(&shared->stage, 1);
    check(shared->handled == -EINTR, "epoll_wait ends with EINTR");
    done(pid);
}

/* ---------------------------------------------------------------- 3. the signals */

static void waits_for_end(void) {
    shared->ready = 1;
    for (;;) pause();
}

static void ignores(void) {
    catch(SIGTSTP, SIG_IGN);
    waits_for_end();
}

static void handles(void) {
    catch(SIGTSTP, handler);
    waits_for_end();
}

/* Blocks SIGTSTP until the parent says so (stage 1), and does so again (stage 3). */
static void blocks(void) {
    sigset_t s = only(SIGTSTP);
    for (int stage = 1; stage < 4; stage += 2) {
        sigprocmask(SIG_BLOCK, &s, NULL);
        shared->ready = stage;
        await(&shared->stage, stage);
        sigprocmask(SIG_UNBLOCK, &s, NULL);
        shared->handled++;
    }
    waits_for_end();
}

/* Blocks SIGCONT with a handler until stage 1. */
static void blocks_cont(void) {
    sigset_t s = only(SIGCONT);
    catch(SIGCONT, handler);
    sigprocmask(SIG_BLOCK, &s, NULL);
    shared->ready = 1;
    await(&shared->stage, 1);
    sigprocmask(SIG_UNBLOCK, &s, NULL);
    shared->stage = 2;
    pause();
}

static void stops_itself(void) {
    catch(SIGCONT, handler);
    catch(SIGUSR1, handler);
    shared->ready = 1;
    raise(SIGSTOP);
    shared->stage = 1;
    for (;;) pause();
}

static void leads_a_session(void) {
    /* (the leader of a group can lead no session: its child does) */
    if (fork() == 0) {
        setsid();
        shared->took = getpid();
        waits_for_end();
    }
    for (;;) pause();
}

static void signals(void) {
    static const struct { int sig; const char *what; } KIND[] = {{SIGTSTP, "SIGTSTP stops"}, {SIGTTIN, "SIGTTIN stops"}, {SIGTTOU, "SIGTTOU stops"}};
    for (int i = 0; i < 3; i++) {
        pid_t pid = start(waits_for_end);
        kill(pid, KIND[i].sig);
        check(stopped(news(pid, WUNTRACED, 3000), KIND[i].sig), KIND[i].what);
        done(pid);
    }
    pid_t pid = start(ignores);
    kill(pid, SIGTSTP);
    check(news(pid, WUNTRACED, 100) == -1 && state_of(pid) == 'S', "SIGTSTP ignored: it does not stop");
    done(pid);
    pid = start(handles);
    kill(pid, SIGTSTP);
    check(news(pid, WUNTRACED, 100) == -1 && shared->handled == 1, "SIGTSTP handled: the handler runs, it does not stop");
    done(pid);

    pid = start(blocks);
    kill(pid, SIGTSTP);
    check(news(pid, WUNTRACED, 100) == -1, "SIGTSTP blocked: it waits");
    kill(pid, SIGCONT);
    shared->stage = 1;
    check(news(pid, WUNTRACED, 100) == -1 && shared->handled == 1, "SIGCONT takes the waiting SIGTSTP away");
    await(&shared->ready, 3);
    kill(pid, SIGTSTP);
    shared->stage = 3;
    check(stopped(news(pid, WUNTRACED, 3000), SIGTSTP) && shared->handled == 1, "unblocked it stops where it is");
    kill(pid, SIGCONT);
    await(&shared->handled, 2);
    check(shared->handled == 2, "and goes on from there");
    done(pid);

    pid = start(blocks_cont);
    kill(pid, SIGCONT);
    kill(pid, SIGSTOP);
    check(stopped(news(pid, WUNTRACED, 3000), SIGSTOP), "a program that blocks SIGCONT stops");
    shared->stage = 1;
    nap_ms(50);
    check(shared->stage == 1, "SIGSTOP takes a waiting SIGCONT away");
    kill(pid, SIGCONT);
    await(&shared->stage, 2);
    check(shared->stage == 2 && shared->handled == 1, "SIGCONT lets it go on though it is blocked; its handler ran once");
    done(pid);

    pid = start(stops_itself);
    check(stopped(news(pid, WUNTRACED, 3000), SIGSTOP) && shared->stage == 0, "raise(SIGSTOP) returns only afterwards");
    kill(pid, SIGUSR1);
    nap_ms(100);
    check(shared->handled == 0, "a handler waits until the program goes on");
    kill(pid, SIGCONT);
    await(&shared->stage, 1);
    check(shared->handled == 2 && shared->stage == 1, "then it runs, and the one of SIGCONT");
    done(pid);

    pid = start(leads_a_session);
    pid_t leader = shared->took;
    kill(leader, SIGTSTP);
    nap_ms(100);
    check(state_of(leader) == 'S', "nobody could let it go on: SIGTSTP does not stop it");
    kill(leader, SIGSTOP);
    nap_ms(100);
    check(state_of(leader) == 'T', "SIGSTOP does");
    kill(leader, SIGKILL);
    done(pid);
}

/* ---------------------------------------------------------------- 3b. a shell that ends with a stopped job */

static void told(int sig) {
    if (sig == SIGHUP) shared->count[0]++;
    if (sig == SIGCONT) shared->count[1]++;
}

static void orphans(void) {
    memset((void *)shared, 0, sizeof *shared);
    pid_t shell = fork();
    if (shell == 0) {
        setsid();
        pid_t job = fork();
        if (job == 0) {
            setpgid(0, 0);
            catch(SIGHUP, told);
            catch(SIGCONT, told);
            shared->ready = 1;
            while (shared->count[0] == 0 || shared->count[1] == 0) pause();
            shared->stage = 1;
            _exit(0);
        }
        await(&shared->ready, 1);
        kill(job, SIGSTOP);
        _exit(stopped(news(job, WUNTRACED, 3000), SIGSTOP) ? 0 : 1);
    }
    check(news(shell, 0, 5000) == 0, "a shell ends, its job is stopped");
    await(&shared->stage, 1);
    check(shared->stage == 1, "the job gets SIGHUP and SIGCONT");
}

/* ---------------------------------------------------------------- 4. what the parent hears */

static volatile siginfo_t heard;
static volatile int calls;

static void child_news(int sig, siginfo_t *si, void *ctx) {
    (void)sig, (void)ctx;
    memcpy((void *)&heard, si, sizeof heard);
    calls++;
}

static int says(pid_t pid, int code, int status) {
    for (long end = now_ms() + 3000; calls == 0 && now_ms() < end;) nap_ms(1);
    int ok = calls == 1 && heard.si_code == code && heard.si_pid == pid && heard.si_status == status;
    calls = 0;
    return ok;
}

static void parent(void) {
    struct sigaction a = {.sa_sigaction = child_news, .sa_flags = SA_SIGINFO | SA_RESTART}, old;
    pid_t pid = start(waits_for_end);
    sigaction(SIGCHLD, &a, &old);
    kill(pid, SIGSTOP);
    check(says(pid, CLD_STOPPED, SIGSTOP), "SIGCHLD: CLD_STOPPED, which child, by which signal");
    siginfo_t si;
    memset(&si, 0, sizeof si);
    int r = waitid(P_PID, pid, &si, WSTOPPED | WNOWAIT);
    check(r == 0 && si.si_code == CLD_STOPPED && si.si_pid == pid && si.si_status == SIGSTOP, "waitid with WSTOPPED");
    memset(&si, 0, sizeof si);
    check(waitid(P_ALL, 0, &si, WSTOPPED | WEXITED | WNOHANG) == 0 && si.si_pid == pid, "again after WNOWAIT");
    memset(&si, 0, sizeof si);
    check(waitid(P_ALL, 0, &si, WSTOPPED | WEXITED | WNOHANG) == 0 && si.si_pid == 0, "then no more");
    kill(pid, SIGCONT);
    check(says(pid, CLD_CONTINUED, SIGCONT), "SIGCHLD: CLD_CONTINUED");
    check(waitid(P_PID, pid, &si, WCONTINUED) == 0 && si.si_code == CLD_CONTINUED && si.si_status == SIGCONT, "waitid with WCONTINUED");

    a.sa_flags |= SA_NOCLDSTOP;
    sigaction(SIGCHLD, &a, NULL);
    kill(pid, SIGSTOP);
    check(stopped(news(pid, WUNTRACED, 3000), SIGSTOP) && calls == 0, "SA_NOCLDSTOP: no signal, wait has it all the same");
    kill(pid, SIGKILL);
    check(says(pid, CLD_KILLED, SIGKILL), "its end is told");
    waitpid(pid, NULL, 0);
    sigaction(SIGCHLD, &old, NULL);

    /* a helper stops the child, lets it go on and ends it, while this process waits for the end only */
    pid = start(waits_for_end);
    pid_t helper = fork();
    if (helper == 0) {
        static const int DO[] = {SIGSTOP, SIGCONT, SIGKILL};
        for (int i = 0; i < 3; i++) nap_ms(100), kill(pid, DO[i]);
        _exit(0);
    }
    long from = now_ms();
    int st = 0;
    check(waitpid(pid, &st, 0) == pid && ended_by(st, SIGKILL) && now_ms() - from >= 280, "a wait for the end is not ended by a stop");
    waitpid(helper, NULL, 0);
    /* and one that asks for a stop is */
    pid = start(waits_for_end);
    helper = fork();
    if (helper == 0) nap_ms(100), kill(pid, SIGSTOP), _exit(0);
    memset(&si, 0, sizeof si);
    check(waitid(P_PID, pid, &si, WSTOPPED) == 0 && si.si_status == SIGSTOP, "one that sleeps for a stop is woken by it");
    waitpid(helper, NULL, 0);
    done(pid);
}

/* ---------------------------------------------------------------- 5. groups */

static void ends(void) {
    shared->ready = 1;
}

static void groups(void) {
    pid_t ended = start(ends), other = start(waits_for_end);
    siginfo_t si;
    int st = 0;
    waitid(P_PID, ended, &si, WEXITED | WNOWAIT);
    check(waitpid(-other, &st, WNOHANG) == 0, "waitpid for a group: a child in another one has ended, that is not meant");
    kill(other, SIGSTOP);
    check(waitpid(-other, &st, WUNTRACED) == other && stopped(st, SIGSTOP), "one in the group stopped, that is");
    check(waitpid(-ended, &st, 0) == ended && st == 0, "the other one is still to be waited for");
    pid_t leader = fork();
    if (leader == 0) {
        setsid();
        shared->stage = 1;
        for (;;) pause();
    }
    await(&shared->stage, 1);
    pid_t joins = fork();
    if (joins == 0) _exit(setpgid(0, leader) == -1 && errno == EPERM && setpgid(0, other) == 0 ? 0 : 1);
    check(waitpid(joins, &st, 0) == joins && st == 0, "nobody joins a group of another session; one of its own it does");
    done(leader);
    done(other);
}

/* ---------------------------------------------------------------- 6. who is not meant (Ultar only) */

/* Its parent ends at once: nobody could let it go on, and SIGHUP would end it. */
static void alone(void) {
    if (fork() != 0) _exit(0);
    setpgid(0, 0);
    shared->took = getpid();
    shared->ready = 1;
    await(&shared->stage, 9);
}

/* Joins the group of `alone`, leaves a stopped child there and ends. */
static pid_t strange;
static void joins_and_ends(void) {
    setpgid(0, strange);
    pid_t pid = fork();
    if (pid == 0) raise(SIGSTOP), _exit(0);
    int st = news(pid, WUNTRACED, 3000);
    setpgid(0, 0);
    _exit(stopped(st, SIGSTOP) ? 0 : 1);
}

/* Leaves the group of who leads the session on the terminal `s` and stands in the foreground there; its child stays in that
 * group and reads from there. */
static void leaves_and_reads(int s) {
    pid_t pid = fork();
    if (pid == 0) {
        char c;
        await(&shared->stage, 1);
        _exit(read(s, &c, 1) == 1 ? 3 : 4);
    }
    signal(SIGTTOU, SIG_IGN);
    setpgid(0, 0);
    if (tcsetpgrp(s, getpid()) == 0) shared->stage = 1;
    int st = news(pid, WUNTRACED, 3000);
    kill(pid, SIGKILL);
    _exit(stopped(st, SIGTTIN) ? 0 : 5);
}

static void leads(void) {
    int m = posix_openpt(O_RDWR | O_NOCTTY), st = -1;
    if (m < 0 || grantpt(m) != 0 || unlockpt(m) != 0) _exit(2);
    int s = open(ptsname(m), O_RDWR | O_NOCTTY);
    if (setsid() < 0 || ioctl(s, TIOCSCTTY, 0) != 0) _exit(6);
    pid_t pid = fork();
    if (pid == 0) leaves_and_reads(s);
    _exit(waitpid(pid, &st, 0) == pid && st == 0 ? 0 : 7);
}

static void neighbours(void) {
    int st = 0;
    memset((void *)shared, 0, sizeof *shared);
    if (fork() == 0) alone(), _exit(0);
    await(&shared->ready, 1);
    strange = shared->took;
    pid_t pid = fork();
    if (pid == 0) joins_and_ends();
    check(waitpid(pid, &st, 0) == pid && st == 0, "one joins a group, leaves a stopped child there and ends");
    nap_ms(100);
    check(strchr("RS", state_of(strange)) != NULL, "whom it did not start gets no SIGHUP by that");
    shared->stage = 9;
    while (waitpid(-1, &st, WNOHANG) > 0) {}
    memset((void *)shared, 0, sizeof *shared);
    pid = fork();
    if (pid == 0) leads();
    st = news(pid, WUNTRACED, 8000);
    check(st == 0, "one reads from the background: it is stopped, who started it long ago and leads its group is not");
    if (st != 0) kill(pid, SIGKILL);
}

static void too_long(int sig) {
    static const char TEXT[] = "HALTTEST: FEHLER, haengt nach der letzten Zeile\n";
    (void)sig, (void)!write(1, TEXT, sizeof TEXT - 1);
    _exit(1);
}

int main(void) {
    /* children of PID 1 are stopped by SIGSTOP only, and the first program on the test console is PID 1: its child tests */
    pid_t test = getpid() == 1 ? fork() : 0;
    int st = 0;
    if (test != 0) return waitpid(test, &st, 0) == test && st == 0 ? 0 : 1;
    catch(SIGALRM, too_long);
    alarm(120);
    shared = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    computing();
    waiting();
    signals();
    orphans();
    parent();
    groups();
    terminal_checks();
    shell_checks();
    if (access("/proc/ultar", F_OK) == 0) neighbours();
    if (failures) printf("HALTTEST: %d FEHLER\n", failures);
    else printf("HALTTEST: ALLES OK\n");
    return failures != 0;
}
