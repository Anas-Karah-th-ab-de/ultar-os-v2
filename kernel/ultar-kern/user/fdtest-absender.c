// fdtest, part 7: SO_PASSCRED. A Unix socket that asked for it gets with every recvmsg who sent the
// bytes (SCM_CREDENTIALS): the process id and real ids the kernel notes, or what the sender attached
// and may claim; bytes of two processes never arrive together; without room for it the message says so
// (MSG_CTRUNC); a listener's setting holds for the connections it takes; an answer of the kernel on a
// netlink socket comes from process 0.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

struct got {
    ssize_t n;
    char data[4096];
    int flags, fds;
    int known; // credentials came along
    struct ucred who;
};

static struct got receive(int fd, size_t room) {
    struct got g = {0};
    union { char b[256]; struct cmsghdr al; } ctl;
    struct iovec io = {.iov_base = g.data, .iov_len = sizeof g.data};
    struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = ctl.b, .msg_controllen = room};
    g.n = recvmsg(fd, &m, 0);
    g.flags = m.msg_flags;
    if (g.n < 0) return g;
    for (struct cmsghdr *c = CMSG_FIRSTHDR(&m); c; c = CMSG_NXTHDR(&m, c)) {
        if (c->cmsg_level != SOL_SOCKET) continue;
        if (c->cmsg_type == SCM_CREDENTIALS && c->cmsg_len == CMSG_LEN(sizeof g.who)) {
            memcpy(&g.who, CMSG_DATA(c), sizeof g.who);
            g.known = 1;
        }
        if (c->cmsg_type == SCM_RIGHTS) {
            int f;
            memcpy(&f, CMSG_DATA(c), sizeof f);
            close(f);
            g.fds++;
        }
    }
    return g;
}

static int from(const struct got *g, pid_t pid, const char *text) {
    return g->n == (ssize_t)strlen(text) && !memcmp(g->data, text, (size_t)g->n) && g->known && g->who.pid == pid
        && g->who.uid == getuid() && g->who.gid == getgid();
}

static int ask(int fd) {
    int on = 1, v = 0;
    socklen_t l = sizeof v;
    return setsockopt(fd, SOL_SOCKET, SO_PASSCRED, &on, sizeof on) == 0
        && getsockopt(fd, SOL_SOCKET, SO_PASSCRED, &v, &l) == 0 && v == 1;
}

// one control message of `len` bytes, and the byte "k"
static ssize_t send_with(int fd, int type, const void *what, size_t len) {
    union { char b[64]; struct cmsghdr al; } ctl;
    memset(&ctl, 0, sizeof ctl);
    struct iovec io = {.iov_base = "k", .iov_len = 1};
    struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = ctl.b, .msg_controllen = CMSG_SPACE(len)};
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = type;
    c->cmsg_len = CMSG_LEN(len);
    memcpy(CMSG_DATA(c), what, len);
    return sendmsg(fd, &m, 0);
}

static pid_t child_writes(int fd, const char *text) {
    pid_t c = fork();
    if (c == 0) _exit(write(fd, text, strlen(text)) == (ssize_t)strlen(text) ? 0 : 1);
    int st = -1;
    waitpid(c, &st, 0);
    return st == 0 ? c : -1;
}

static void pair(void) {
    int s[2];
    check(socketpair(AF_UNIX, SOCK_STREAM, 0, s) == 0, "credentials: a pair");
    check(write(s[0], "a", 1) == 1, "credentials: a byte before anyone asks");
    struct got g = receive(s[1], 256);
    check(g.n == 1 && !g.known, "credentials: who does not ask gets none");
    check(ask(s[1]), "credentials: SO_PASSCRED is set and read back");
    pid_t c = child_writes(s[0], "kind");
    check(c > 0 && write(s[0], "ich", 3) == 3, "credentials: a child writes, then the parent");
    g = receive(s[1], 256);
    check(from(&g, c, "kind"), "credentials: the child's bytes alone, with its process id");
    g = receive(s[1], 256);
    check(from(&g, getpid(), "ich"), "credentials: the parent's bytes with its own");
    int one = s[0];
    check(send_with(s[0], SCM_RIGHTS, &one, sizeof one) == 1, "credentials: a descriptor is sent");
    g = receive(s[1], 256);
    check(from(&g, getpid(), "k") && g.fds == 1, "credentials: they come with the descriptor");
    struct ucred own = {getpid(), getuid(), getgid()};
    check(send_with(s[0], SCM_CREDENTIALS, &own, sizeof own) == 1, "credentials: the sender attaches its own");
    g = receive(s[1], 256);
    check(from(&g, getpid(), "k"), "credentials: those arrive");
    check(write(s[0], "b", 1) == 1, "credentials: one more byte");
    g = receive(s[1], 0);
    check(g.n == 1 && !g.known && (g.flags & MSG_CTRUNC), "credentials: no room for them is told");
    close(s[0]);
    close(s[1]);
}

static void taken_connection(void) {
    struct sockaddr_un a = {.sun_family = AF_UNIX, .sun_path = "absender"};
    int l = socket(AF_UNIX, SOCK_STREAM, 0), c = socket(AF_UNIX, SOCK_STREAM, 0);
    check(ask(l) && ask(c), "credentials: asked for before there is a connection");
    check(bind(l, (void *)&a, sizeof a) == 0 && listen(l, 1) == 0 && connect(c, (void *)&a, sizeof a) == 0, "credentials: connected");
    int t = accept(l, NULL, NULL);
    check(t >= 0 && write(c, "hin", 3) == 3 && write(t, "her", 3) == 3, "credentials: both ends write");
    struct got g = receive(t, 256);
    check(from(&g, getpid(), "hin"), "credentials: the end the listener gave has them");
    g = receive(c, 256);
    check(from(&g, getpid(), "her"), "credentials: the end that connected has them");
    close(t);
    close(c);
    close(l);
    unlink("absender");
}

static void of_the_kernel(void) {
    int s = socket(AF_NETLINK, SOCK_RAW, NETLINK_ROUTE);
    struct { struct nlmsghdr h; struct rtgenmsg g; } q = {
        {sizeof q, RTM_GETLINK, NLM_F_REQUEST | NLM_F_DUMP, 1, 0}, {AF_UNSPEC}};
    check(s >= 0 && ask(s), "credentials: asked for on a netlink socket");
    struct got g = {0};
    if (send(s, &q, sizeof q, 0) == (ssize_t)sizeof q) g = receive(s, 256);
    check(g.n > 0 && g.known && g.who.pid == 0 && g.who.uid == 0, "credentials: the answer is the kernel's");
    close(s);
}

void senders(void) {
    pair();
    taken_connection();
    of_the_kernel();
}
