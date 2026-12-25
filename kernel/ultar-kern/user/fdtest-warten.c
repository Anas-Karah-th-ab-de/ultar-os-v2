// fdtest, part 9: poll and select look at every descriptor of their list. More than 256 entries (the kernel looked at
// the first 256 only until 2026-12-25 and never told an event of the others), entries with a negative number (passed
// over: programs switch an entry off that way), closed descriptors, a list longer than RLIMIT_NOFILE; select answers
// its three sets each for itself, also for numbers above 1023, and refuses a closed descriptor.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/resource.h>
#include <sys/select.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

#define MANY 900
#define CLOSED_FD 998

static long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void long_list(int ready, int idle) {
    static struct pollfd p[MANY];
    int wrong = 0;
    for (int i = 0; i < MANY; i++) p[i] = (struct pollfd){i == MANY - 1 ? ready : idle, POLLIN, 0x7f};
    int r = poll(p, MANY, 0);
    for (int i = 0; i < MANY; i++) wrong += p[i].revents != (i == MANY - 1 ? POLLIN : 0);
    check(r == 1 && wrong == 0, "poll looks at every one of 900 entries, the last one is ready");
    r = poll(p, MANY, 5000);
    check(r == 1 && p[MANY - 1].revents == POLLIN, "poll with a time limit answers at once for the last of 900");
    struct rlimit old, low;
    getrlimit(RLIMIT_NOFILE, &old);
    low = old;
    low.rlim_cur = MANY - 1;
    r = setrlimit(RLIMIT_NOFILE, &low) ? 0 : poll(p, MANY, 0);
    int e = errno;
    setrlimit(RLIMIT_NOFILE, &old);
    check(r == -1 && e == EINVAL, "poll with more entries than the process may have descriptors: EINVAL");
}

static void switched_off(int ready) {
    struct pollfd p[2] = {{-1, POLLIN, 0x7f}, {ready, POLLIN, 0}};
    check(poll(p, 2, 0) == 1 && p[0].revents == 0 && p[1].revents == POLLIN, "poll passes over an entry with a negative number");
    p[0].revents = 0x7f;
    long t = now_ms();
    int r = poll(p, 1, 100);
    check(r == 0 && p[0].revents == 0 && now_ms() - t >= 90, "and waits for the time limit when there is no other");
    p[0].fd = CLOSED_FD;
    check(poll(p, 2, 0) == 2 && p[0].revents == POLLNVAL, "a closed descriptor is POLLNVAL");
}

static void sets(int ready, int idle) {
    fd_set r, w, x;
    struct timeval none = {0, 0};
    FD_ZERO(&r);
    FD_ZERO(&w);
    FD_ZERO(&x);
    FD_SET(ready, &r);
    FD_SET(idle, &r);
    FD_SET(idle, &w);
    FD_SET(ready, &x);
    int n = select(FD_SETSIZE, &r, &w, &x, &none);
    check(n == 2 && FD_ISSET(ready, &r) && !FD_ISSET(idle, &r) && FD_ISSET(idle, &w), "select tells who can be read and who written");
    check(!FD_ISSET(ready, &x), "select: nothing exceptional is told in the third set");
    int gone = dup(ready);
    close(gone);
    FD_ZERO(&r);
    FD_SET(gone, &r);
    n = select(gone + 1, &r, NULL, NULL, &none);
    check(n == -1 && errno == EBADF, "select with a closed descriptor: EBADF");
    struct rlimit old, high;
    getrlimit(RLIMIT_NOFILE, &old);
    high = old;
    high.rlim_cur = old.rlim_max < 4096 ? old.rlim_max : 4096;
    setrlimit(RLIMIT_NOFILE, &high);
    int far = fcntl(ready, F_DUPFD, 2000);
    unsigned long big[64] = {0};
    if (far >= 0 && far < 4096) big[far / 64] |= 1UL << (far % 64);
    n = syscall(SYS_select, far + 1, big, NULL, NULL, &none);
    check(far >= 2000 && n == 1 && big[far / 64] == 1UL << (far % 64), "select looks at a descriptor above 1023");
    close(far);
    setrlimit(RLIMIT_NOFILE, &old);
}

void waits(void) {
    int ready = eventfd(1, 0), idle = eventfd(0, 0);
    check(ready >= 0 && idle >= 0, "two eventfds, one with something to read");
    long_list(ready, idle);
    switched_off(ready);
    sets(ready, idle);
    close(ready);
    close(idle);
}
