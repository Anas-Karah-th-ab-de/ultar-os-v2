// fdtest, part 8: record locks – fcntl F_SETLK, F_SETLKW, F_GETLK and their F_OFD_ forms (kernel/ultar-kern/src/
// reclock.rs). `fdtest datei <dir>` runs it as well. Every line is as on Linux (this part passes there unchanged).
//   - of a process: seen by others and not by itself, not inherited by fork, gone when *any* descriptor of the
//     file closes, with the process, and kept over execve,
//   - ranges: cut in the middle, joined, to the end of the file, before the start, from the position and the end,
//   - shared by several, alone by one; a wait ends with the lock and with a signal,
//   - of a description: two opens of one process stand in each other's way, a duplicate does not.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define FILE_NAME "bereiche"

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int ask(int fd, int cmd, int kind, int whence, off_t start, off_t len) {
    struct flock l = {.l_type = kind, .l_whence = whence, .l_start = start, .l_len = len};
    return fcntl(fd, cmd, &l) == 0 ? 0 : errno;
}

static int set(int fd, int kind, off_t start, off_t len) { return ask(fd, F_SETLK, kind, SEEK_SET, start, len); }

// what a process of its own gets for `kind` on these bytes: 0 or the error
static int other(int kind, off_t start, off_t len) {
    pid_t p = fork();
    if (p == 0) {
        int fd = open(FILE_NAME, O_RDWR);
        _exit(fd < 0 ? 99 : set(fd, kind, start, len));
    }
    int st = -1;
    waitpid(p, &st, 0);
    return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

static void on_alarm(int s) { (void)s; }

static void of_a_process(int a) {
    check(set(a, F_WRLCK, 0, 10) == 0 && set(a, F_WRLCK, 0, 10) == 0, "fcntl: a lock, and the same again");
    check(other(F_WRLCK, 5, 1) == EAGAIN && other(F_RDLCK, 9, 1) == EAGAIN && other(F_WRLCK, 10, 5) == 0, "fcntl: another process: refused on these bytes, free behind them");
    int b = open(FILE_NAME, O_RDWR);
    check(set(b, F_WRLCK, 0, 10) == 0 && other(F_WRLCK, 0, 1) == EAGAIN, "fcntl: the same process through another open: its own");
    pid_t me = getpid(), p = fork();
    if (p == 0) {
        struct flock l = {.l_type = F_WRLCK, .l_whence = SEEK_SET, .l_start = 3, .l_len = 0};
        int r = fcntl(a, F_GETLK, &l) == 0 && l.l_type == F_WRLCK && l.l_whence == SEEK_SET && l.l_start == 0 && l.l_len == 10 && l.l_pid == me;
        struct flock f = {.l_type = F_WRLCK, .l_whence = SEEK_SET, .l_start = 10, .l_len = 0};
        r = r && fcntl(a, F_GETLK, &f) == 0 && f.l_type == F_UNLCK && f.l_start == 10;
        // (a child has none of its parent's locks: its close takes nothing away)
        r = r && set(a, F_WRLCK, 0, 1) == EAGAIN && close(a) == 0 && close(b) == 0;
        _exit(r ? 0 : 1);
    }
    int st = -1;
    waitpid(p, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "fcntl: F_GETLK names the holder and its bytes; a child inherits nothing");
    check(other(F_WRLCK, 0, 1) == EAGAIN, "fcntl: kept when a child with copies of the descriptors closed them");
    close(b);
    check(other(F_WRLCK, 0, 10) == 0, "fcntl: gone when the process closes any descriptor of the file");
    set(a, F_WRLCK, 0, 10);
    b = dup(a);
    dup2(STDIN_FILENO, b);
    check(other(F_WRLCK, 0, 10) == 0, "fcntl: gone when dup2 puts another file in the place of one");
    close(b);
}

static void ranges(int a) {
    check(set(a, F_WRLCK, 0, 100) == 0 && set(a, F_UNLCK, 40, 20) == 0, "fcntl: a hole in the middle");
    check(other(F_WRLCK, 40, 20) == 0 && other(F_WRLCK, 39, 1) == EAGAIN && other(F_WRLCK, 60, 1) == EAGAIN, "fcntl: the hole is free, its sides are not");
    check(set(a, F_RDLCK, 0, 40) == 0 && other(F_RDLCK, 0, 40) == 0 && other(F_WRLCK, 0, 1) == EAGAIN && other(F_RDLCK, 60, 1) == EAGAIN, "fcntl: one part shared now, the other not");
    check(set(a, F_UNLCK, 0, 0) == 0 && other(F_WRLCK, 0, 0) == 0, "fcntl: everything free again");
    check(ftruncate(a, 500) == 0 && lseek(a, 200, SEEK_SET) == 200 && ask(a, F_SETLK, F_WRLCK, SEEK_CUR, -10, 5) == 0, "fcntl: from the position");
    check(other(F_WRLCK, 190, 5) == EAGAIN && other(F_WRLCK, 195, 100) == 0 && other(F_WRLCK, 0, 190) == 0, "fcntl: … exactly there");
    check(ask(a, F_SETLK, F_WRLCK, SEEK_END, 0, -100) == 0 && other(F_WRLCK, 399, 1) == 0 && other(F_WRLCK, 400, 1) == EAGAIN && other(F_WRLCK, 500, 0) == 0, "fcntl: the bytes before the end of the file");
    check(set(a, F_WRLCK, 1000, 0) == 0 && other(F_WRLCK, 1L << 40, 1) == EAGAIN, "fcntl: to the end, however long the file gets");
    check(set(a, F_WRLCK, -1, 5) == EINVAL && set(a, F_WRLCK, 5, -6) == EINVAL && ask(a, F_SETLK, F_WRLCK, 7, 0, 1) == EINVAL && set(a, 9, 0, 1) == EINVAL, "fcntl: ranges and kinds that there are not");
    int r = open(FILE_NAME, O_RDONLY), w = open(FILE_NAME, O_WRONLY);
    check(set(r, F_WRLCK, 0, 1) == EBADF && set(r, F_RDLCK, 0, 1) == 0 && set(w, F_RDLCK, 0, 1) == EBADF && set(w, F_WRLCK, 0, 1) == 0 && set(-1, F_WRLCK, 0, 1) == EBADF, "fcntl: alone needs writing, shared needs reading");
    close(r), close(w);
}

static void waiting(int a) {
    set(a, F_WRLCK, 0, 10);
    long t = ms();
    pid_t p = fork();
    if (p == 0) {
        int fd = open(FILE_NAME, O_RDWR);
        int r = ask(fd, F_SETLKW, F_WRLCK, SEEK_SET, 9, 1);
        _exit(r == 0 && ms() - t >= 290 && ms() - t < 1200 ? 0 : 1);
    }
    usleep(300000);
    set(a, F_UNLCK, 0, 0);
    int st = -1;
    waitpid(p, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "fcntl: F_SETLKW waits until the bytes are free, and no longer");
    // the holder is killed: its locks go with it (so does `wineserver -w` wait for the end of Wine's server)
    int ready[2];
    char c;
    if (pipe(ready)) return;
    p = fork();
    if (p == 0) {
        int fd = open(FILE_NAME, O_RDWR);
        if (set(fd, F_WRLCK, 0, 1) || write(ready[1], "x", 1) != 1) _exit(1);
        for (;;) pause();
    }
    int got = read(ready[0], &c, 1) == 1;
    struct sigaction sa = {.sa_handler = on_alarm}, was;
    sigaction(SIGALRM, &sa, &was);
    alarm(1);
    check(got && ask(a, F_SETLKW, F_RDLCK, SEEK_SET, 0, 1) == EINTR, "fcntl: a signal ends the wait");
    sigaction(SIGALRM, &was, NULL);
    pid_t k = fork();
    if (k == 0) usleep(200000), kill(p, SIGKILL), _exit(0);
    t = ms();
    check(ask(a, F_SETLKW, F_WRLCK, SEEK_SET, 0, 1) == 0 && ms() - t >= 150 && ms() - t < 1500, "fcntl: a killed process has none any more");
    waitpid(p, NULL, 0), waitpid(k, NULL, 0);
    set(a, F_UNLCK, 0, 0);
    close(ready[0]), close(ready[1]);
}

static void of_a_description(int a) {
    int b = open(FILE_NAME, O_RDWR), c = dup(a);
    check(ask(a, F_OFD_SETLK, F_WRLCK, SEEK_SET, 0, 10) == 0 && ask(c, F_OFD_SETLK, F_WRLCK, SEEK_SET, 0, 10) == 0, "fcntl: of a description: a duplicate has it too");
    check(ask(b, F_OFD_SETLK, F_WRLCK, SEEK_SET, 5, 1) == EAGAIN && set(b, F_WRLCK, 5, 1) == EAGAIN, "fcntl: … another open of the same process does not");
    struct flock l = {.l_type = F_RDLCK, .l_whence = SEEK_SET};
    check(fcntl(b, F_OFD_GETLK, &l) == 0 && l.l_type == F_WRLCK && l.l_len == 10 && l.l_pid == -1, "fcntl: … no process is named for it");
    struct flock n = {.l_type = F_RDLCK, .l_whence = SEEK_SET, .l_pid = 1};
    check(fcntl(b, F_OFD_SETLK, &n) == -1 && errno == EINVAL, "fcntl: … nor may one be given");
    close(c);
    check(other(F_WRLCK, 0, 1) == EAGAIN, "fcntl: … kept while a descriptor of it is open");
    // the description lives on in a child, and ends with it
    int go[2];
    if (pipe(go)) return;
    int d = open(FILE_NAME, O_RDWR);
    ask(d, F_OFD_SETLK, F_WRLCK, SEEK_SET, 20, 1);
    pid_t p = fork();
    if (p == 0) {
        char x;
        close(go[1]);
        _exit(read(go[0], &x, 1) >= 0 ? 0 : 1);
    }
    close(d), close(go[0]);
    check(other(F_WRLCK, 20, 1) == EAGAIN, "fcntl: … also while only a child has it");
    close(go[1]);
    waitpid(p, NULL, 0);
    check(other(F_WRLCK, 20, 1) == 0, "fcntl: … gone with the last descriptor");
    ask(a, F_OFD_SETLK, F_UNLCK, SEEK_SET, 0, 0);
    close(b);
}

// a program that takes the place of another keeps its locks; `fdtest bereich-nach-exec` answers for it
static void over_exec(int a) {
    pid_t p = fork();
    if (p == 0) {
        int fd = open(FILE_NAME, O_RDWR);
        if (set(fd, F_WRLCK, 0, 1)) _exit(1);
        execl("/proc/self/exe", "fdtest", "bereich-nach-exec", (char *)NULL);
        _exit(2);
    }
    usleep(300000);
    int held = other(F_WRLCK, 0, 1);
    kill(p, SIGKILL);
    waitpid(p, NULL, 0);
    check(held == EAGAIN && set(a, F_WRLCK, 0, 1) == 0, "fcntl: kept over execve");
    set(a, F_UNLCK, 0, 0);
}

void record_locks(void) {
    int a = open(FILE_NAME, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (a < 0) {
        check(0, "fcntl: a file for the locks");
        return;
    }
    of_a_process(a);
    ranges(a);
    set(a, F_UNLCK, 0, 0);
    waiting(a);
    of_a_description(a);
    over_exec(a);
    int m = memfd_create("sperre", 0);
    check(set(m, F_WRLCK, 0, 1) == 0 && set(m, F_RDLCK, 0, 1) == 0, "fcntl: on a file without a name");
    close(m);
    close(a);
    unlink(FILE_NAME);
}
