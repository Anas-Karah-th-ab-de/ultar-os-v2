// fdtest, part 10: descriptors that were sent (SCM_RIGHTS) and that nobody takes any more are closed when their
// connection ends, when a plain read takes the bytes they travel with, or when the receiver has no room for them.
// Also a socket that carries another one, that one the next, 3000 deep: until 2026-12-25 the kernel closed them one
// inside the other, ran over its stack and stopped the machine – any program could do that. Linux allows so many on
// their way only to root (ETOOMANYREFS): there the chain is as long as it lets it be.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#define DEEP 3000

static int send_fd(int over, int fd) {
    char c = 'x';
    struct iovec io = {&c, 1};
    union {
        char b[CMSG_SPACE(sizeof(int))];
        struct cmsghdr h;
    } u;
    memset(&u, 0, sizeof u);
    struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = u.b, .msg_controllen = sizeof u.b};
    struct cmsghdr *h = CMSG_FIRSTHDR(&m);
    h->cmsg_level = SOL_SOCKET;
    h->cmsg_type = SCM_RIGHTS;
    h->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(h), &fd, sizeof fd);
    return sendmsg(over, &m, MSG_NOSIGNAL) == 1 ? 0 : -errno;
}

// whether every writing end of the pipe with the reading end `r` is closed, at the latest after `ms`
static int ended(int r, int ms) {
    struct pollfd p = {r, POLLIN, 0};
    char c;
    return poll(&p, 1, ms) == 1 && read(r, &c, 1) == 0;
}

// sockets, each on its way in the one before, the innermost carries `last`; the outermost, or -1
static int chain(int last, int *depth, int *why) {
    int first[2], next[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, first) != 0) return -1;
    int over = first[1];
    for (*depth = 1, *why = 0; *depth < DEEP; ++*depth) {
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, next) != 0) break;
        *why = send_fd(over, next[0]);
        close(next[0]);
        if (*why != 0) {
            close(next[1]);
            break;
        }
        close(over);
        over = next[1];
    }
    if (send_fd(over, last) != 0) *depth = 0;
    close(over);
    return first[0];
}

static void nested(void) {
    char what[128];
    int p[2], depth = 0, why = 0;
    if (pipe(p) != 0) return check(0, "a pipe for the chain");
    int first = chain(p[1], &depth, &why);
    close(p[1]);
    snprintf(what, sizeof what, "sockets on their way in each other, %d deep", depth);
    check(first >= 0 && depth > 1 && (depth == DEEP || why == -ETOOMANYREFS), what);
    check(!ended(p[0], 0), "the pipe the innermost carries is open as long as they travel");
    close(first);
    check(ended(p[0], 0), "the outermost is closed: all of them are, when close returns");
    close(p[0]);
}

// a process ends with such a chain, in the middle of nothing (SIGKILL)
static void nested_at_the_end(void) {
    int p[2], up[2], depth = 0, why = 0, st = 0;
    char c;
    if (pipe(p) != 0 || pipe(up) != 0) return check(0, "pipes for the process with the chain");
    pid_t kid = fork();
    if (kid == 0) {
        int first = chain(p[1], &depth, &why);
        if (first < 0 || depth < 2 || write(up[1], "x", 1) != 1) _exit(1);
        for (;;) pause();
    }
    close(p[1]);
    close(up[1]);
    check(kid > 0 && read(up[0], &c, 1) == 1, "a process with such a chain");
    kill(kid, SIGKILL);
    check(waitpid(kid, &st, 0) == kid && WIFSIGNALED(st), "it is ended");
    check(ended(p[0], 5000), "its chain is closed with it");
    close(p[0]);
    close(up[0]);
}

// what is sent and not received: with a plain read, without room for it, with the connection
static void not_received(void) {
    static const char *const how[] = {"a plain read", "a recvmsg without room for it", "the end of the connection"};
    for (int i = 0; i < 3; i++) {
        int s[2], p[2];
        char c, what[96];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, s) != 0 || pipe(p) != 0) return check(0, "a pair and a pipe");
        int sent = send_fd(s[1], p[1]);
        close(p[1]);
        struct iovec io = {&c, 1};
        struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1};
        int open_before = !ended(p[0], 0);
        int ok = i == 0   ? read(s[0], &c, 1) == 1
                 : i == 1 ? recvmsg(s[0], &m, 0) == 1 && m.msg_flags & MSG_CTRUNC
                          : close(s[0]) == 0;
        snprintf(what, sizeof what, "a descriptor on its way is closed by %s", how[i]);
        check(sent == 0 && open_before && ok && ended(p[0], 0), what);
        if (i < 2) close(s[0]);
        close(s[1]);
        close(p[0]);
    }
}

// a connection nobody accepted: what was sent into it goes with the listener
static void never_accepted(void) {
    struct sockaddr_un at = {.sun_family = AF_UNIX, .sun_path = "unterwegs.s"};
    int p[2], l = socket(AF_UNIX, SOCK_STREAM, 0), c = socket(AF_UNIX, SOCK_STREAM, 0);
    unlink(at.sun_path);
    int ok = l >= 0 && c >= 0 && pipe(p) == 0 && bind(l, (void *)&at, sizeof at) == 0 && listen(l, 4) == 0;
    if (!ok || connect(c, (void *)&at, sizeof at) != 0) return check(0, "a connection nobody accepts");
    ok = send_fd(c, p[1]) == 0;
    close(p[1]);
    ok = ok && !ended(p[0], 0);
    close(l);
    check(ok && ended(p[0], 0), "a descriptor sent into a connection nobody accepted is closed with the listener");
    close(c);
    close(p[0]);
    unlink(at.sun_path);
}

// the last descriptor of a written file is one on its way
static void written_file(void) {
    int s[2];
    char b[8] = {0};
    int w = open("unterwegs", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (w < 0 || socketpair(AF_UNIX, SOCK_STREAM, 0, s) != 0) return check(0, "a file and a pair");
    int ok = send_fd(s[1], w) == 0 && write(w, "inhalt", 6) == 6;
    close(w);
    close(s[1]);
    close(s[0]);
    int r = open("unterwegs", O_RDONLY);
    ok = ok && r >= 0 && read(r, b, sizeof b) == 6 && !memcmp(b, "inhalt", 6);
    check(ok, "a file closed on its way keeps what was written");
    if (r >= 0) close(r);
    unlink("unterwegs");
}

void unterwegs(void) {
    nested();
    nested_at_the_end();
    not_received();
    never_accepted();
    written_file();
}
