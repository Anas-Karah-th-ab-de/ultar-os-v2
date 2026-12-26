// Descriptors keep what they were opened for, `*at` calls need a directory, a network namespace
// lists only its own interfaces. Every check gives the same answer on Linux and on the Ultar kernel:
//  1. access mode: a descriptor opened write-only cannot be read (read, pread, readv, sendfile as the
//     source: EBADF; mmap: EACCES), one opened read-only cannot be written; dup, F_SETFL and a
//     descriptor received over SCM_RIGHTS keep the mode; opening /proc/self/fd/N again asks the
//     file's permissions; pipes, sockets, eventfd and device nodes work as before; stat by name
//     shows what an open descriptor has written; O_CREAT|O_EXCL on a symbolic link is EEXIST,
//  2. a relative path against a descriptor that is no directory is ENOTDIR, against a number that is
//     not open EBADF, for openat, fstatat, unlinkat, mkdirat, renameat, linkat, symlinkat, readlinkat,
//     faccessat, fchownat, fchmodat and utimensat; nothing is touched in the working directory,
//  3. in a new network namespace /proc/net/dev and the route socket (links, addresses, routes) show
//     the loopback only,
//  4. /proc/net/tcp lists both ends of a loopback TCP connection as established (01), with the
//     addresses as Linux prints them and the user id of their owner (the browser's gate,
//     ultar-hal-system tcp_peers); a new network namespace does not list them,
//  5. Unix socket pairs as WebKit's processes use them: SOCK_SEQPACKET keeps message boundaries (also
//     with a descriptor sent along), getsockname and getpeername name AF_UNIX, SO_TYPE/SO_DOMAIN/SO_PROTOCOL answer.
//  6. a written file whose descriptor dup2 replaces or execve closes (close-on-exec) is stored, as at
//     close (the kernel lets it go after the process table is released, OFFEN-PLAN 3.9 (d)).
//  7. SO_PASSCRED (fdtest-absender.c); 8. a descriptor, a mapping, a lock stand for the file (fdtest-datei.c,
//     record locks: fdtest-bereich.c),
//  9. poll and select look at every descriptor of their list (fdtest-warten.c), 10. what was sent and is never
// received is closed (fdtest-unterwegs.c), 11. every open of /proc has its own bytes (fdtest-gemacht.c), 12. the times
// of files and folders (fdtest-zeit.c), 13. on a disk: whose files `close` does not wait for (fdtest-spaet.c), 14. inotify
// (fdtest-beobachten.c), 15. splice, tee, vmsplice, sendfile (fdtest-weiterreichen.c).
// Verdict line: "FDTEST: ALLES OK".
#define _GNU_SOURCE
#include "fdtest.h"
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/in.h>
#include <fcntl.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>
#include <net/if_arp.h>
#include <poll.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/sendfile.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#define SECRET "geheim\n"
#define CLOSED_FD 999
#define OTHER_USER 4242
// Ultar: drop rights (the right FILE_ADMIN passes every file check, whatever the user); unknown to Linux
#define PR_ULTAR_RIGHTS_DROP 0x554c5201

int failures;

void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    if (!ok) failures++;
}

int failed(void) { return failures; }

// the call returned `r` and must have failed with exactly `want`
static void fails(long r, int want, const char *who, const char *what) {
    int e = errno;
    if (r == -1 && e == want) {
        printf("ok     %s: %s -> %s\n", who, what, strerror(e));
        return;
    }
    printf("FEHLER %s: %s gave %s, expected %s\n", who, what, r == -1 ? strerror(e) : "success", strerror(want));
    failures++;
}

static void put_file(const char *name, const char *text, mode_t mode) {
    int fd = open(name, O_WRONLY | O_CREAT | O_TRUNC, mode);
    int ok = fd >= 0 && write(fd, text, strlen(text)) == (ssize_t)strlen(text) && fchmod(fd, mode) == 0;
    if (!ok) check(0, "a test file is written");
    if (fd >= 0) close(fd);
}

static int exists(const char *name) {
    struct stat st;
    return lstat(name, &st) == 0;
}

static void map_fails(int fd, int prot, int flags, const char *who, const char *what) {
    void *m = mmap(NULL, 4096, prot, flags, fd, 0);
    fails(m == MAP_FAILED ? -1 : 0, EACCES, who, what);
    if (m != MAP_FAILED) munmap(m, 4096);
}

// every way of reading through `fd` is refused
static void no_read(int fd, int sink, const char *who) {
    char b[16];
    struct iovec v = {b, sizeof b};
    fails(read(fd, b, sizeof b), EBADF, who, "read");
    fails(pread(fd, b, sizeof b, 0), EBADF, who, "pread");
    fails(readv(fd, &v, 1), EBADF, who, "readv");
    fails(sendfile(sink, fd, NULL, sizeof b), EBADF, who, "sendfile as the source");
    map_fails(fd, PROT_READ, MAP_PRIVATE, who, "mmap PROT_READ private");
    map_fails(fd, PROT_READ | PROT_WRITE, MAP_SHARED, who, "mmap read+write shared");
}

// sends `fd` over a Unix socket pair to this process and returns the received descriptor
static int pass_fd(int fd) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) return -1;
    char byte = 'x', ctl[CMSG_SPACE(sizeof(int))];
    struct iovec v = {&byte, 1};
    struct msghdr m = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = ctl, .msg_controllen = sizeof ctl};
    memset(ctl, 0, sizeof ctl);
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(c), &fd, sizeof(int));
    int got = -1;
    if (sendmsg(sv[0], &m, 0) == 1) {
        memset(ctl, 0, sizeof ctl);
        m.msg_controllen = sizeof ctl;
        if (recvmsg(sv[1], &m, 0) == 1 && (c = CMSG_FIRSTHDR(&m)) != NULL && c->cmsg_type == SCM_RIGHTS) memcpy(&got, CMSG_DATA(c), sizeof(int));
    }
    close(sv[0]);
    close(sv[1]);
    return got;
}

static void write_only(int sink) {
    put_file("secret", SECRET, 0600);
    int fd = open("secret", O_WRONLY | O_APPEND);
    check(fd >= 0, "open O_WRONLY|O_APPEND");
    no_read(fd, sink, "write-only append");
    check(write(fd, "neu\n", 4) == 4, "write-only append: write works");
    check((fcntl(fd, F_GETFL) & O_ACCMODE) == O_WRONLY, "write-only append: F_GETFL says O_WRONLY");
    check(fcntl(fd, F_SETFL, O_APPEND | O_NONBLOCK) == 0 && (fcntl(fd, F_GETFL) & O_ACCMODE) == O_WRONLY, "F_SETFL keeps the access mode");
    no_read(fd, sink, "after F_SETFL");
    int copy = dup(fd);
    no_read(copy, sink, "dup of write-only");
    close(copy);
    int passed = pass_fd(fd);
    check(passed >= 0, "a write-only descriptor is passed over SCM_RIGHTS");
    no_read(passed, sink, "received over SCM_RIGHTS");
    check(write(passed, "da\n", 3) == 3, "received over SCM_RIGHTS: write works");
    close(passed);
    close(fd);
    fd = open("secret", O_WRONLY);
    no_read(fd, sink, "write-only");
    close(fd);
    char b[32] = {0};
    fd = open("secret", O_RDONLY);
    check(read(fd, b, sizeof b - 1) == 14 && strcmp(b, SECRET "neu\nda\n") == 0, "the file holds what was written");
    close(fd);
}

static void read_only(int sink) {
    const char *who = "read-only";
    char b[16] = {0};
    struct iovec v = {b, sizeof b};
    int fd = open("secret", O_RDONLY);
    check(read(fd, b, 7) == 7 && memcmp(b, SECRET, 7) == 0, "read-only: read works");
    check(pread(fd, b, 3, 1) == 3 && memcmp(b, "ehe", 3) == 0, "read-only: pread works");
    check(readv(fd, &v, 1) == 7, "read-only: readv works");
    void *m = mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, fd, 0);
    check(m != MAP_FAILED && memcmp(m, SECRET, 7) == 0, "read-only: mmap PROT_READ works");
    if (m != MAP_FAILED) munmap(m, 4096);
    check(lseek(fd, 0, SEEK_SET) == 0 && sendfile(sink, fd, NULL, 7) == 7, "read-only: sendfile as the source works");
    fails(write(fd, "x", 1), EBADF, who, "write");
    fails(pwrite(fd, "x", 1, 0), EBADF, who, "pwrite");
    v.iov_len = 1;
    fails(writev(fd, &v, 1), EBADF, who, "writev");
    int src = open("secret", O_RDONLY);
    fails(sendfile(fd, src, NULL, 4), EBADF, who, "sendfile as the target");
    close(src);
    check(ftruncate(fd, 0) == -1 && (errno == EINVAL || errno == EBADF), "read-only: ftruncate is refused");
    map_fails(fd, PROT_READ | PROT_WRITE, MAP_SHARED, who, "mmap read+write shared");
    close(fd);
    fd = open("fresh", O_RDONLY | O_CREAT, 0644);
    check(fd >= 0 && exists("fresh"), "O_RDONLY|O_CREAT makes the file");
    fails(write(fd, "x", 1), EBADF, "O_RDONLY|O_CREAT", "write");
    close(fd);
}

static void read_write(void) {
    char b[8] = {0};
    int fd = open("both", O_RDWR | O_CREAT | O_TRUNC, 0644);
    struct stat st;
    check(write(fd, "abcd", 4) == 4 && pread(fd, b, 4, 0) == 4 && memcmp(b, "abcd", 4) == 0, "O_RDWR: write and read work");
    check(stat("both", &st) == 0 && st.st_size == 4, "stat by name shows what an open descriptor has written");
    char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    check(m != MAP_FAILED && m[1] == 'b', "O_RDWR: mmap read+write shared works");
    if (m != MAP_FAILED) munmap(m, 4096);
    close(fd);
}

// descriptors that are no files work as before
static void other_kinds(void) {
    char b[8] = {0};
    int p[2], sv[2];
    check(pipe(p) == 0 && write(p[1], "rohr", 4) == 4 && read(p[0], b, 4) == 4 && memcmp(b, "rohr", 4) == 0, "pipe: write end to read end");
    close(p[0]);
    close(p[1]);
    check(socketpair(AF_UNIX, SOCK_STREAM, 0, sv) == 0 && write(sv[0], "hin", 3) == 3 && read(sv[1], b, 3) == 3 && write(sv[1], "her", 3) == 3 && read(sv[0], b, 3) == 3, "socket pair: both directions");
    close(sv[0]);
    close(sv[1]);
    unsigned long long n = 5;
    int ev = eventfd(0, 0);
    check(ev >= 0 && write(ev, &n, 8) == 8 && read(ev, &n, 8) == 8 && n == 5, "eventfd: write and read");
    close(ev);
    int fd = open("/dev/null", O_WRONLY);
    check(fd >= 0 && write(fd, "x", 1) == 1, "/dev/null write-only: write works");
    close(fd);
    fd = open("/dev/null", O_RDWR);
    check(fd >= 0 && write(fd, "x", 1) == 1 && read(fd, b, 1) == 0, "/dev/null read+write: both work");
    close(fd);
    fd = open("/dev/zero", O_RDONLY);
    b[0] = 'x';
    check(fd >= 0 && read(fd, b, 4) == 4 && b[0] == 0, "/dev/zero read-only: read works");
    close(fd);
}

enum { REOPEN_SECRET = 1, REOPEN_PUBLIC = 2, OPEN_SECRET = 4 };

// another user holds write-only descriptors: opening them again through /proc/self/fd asks the
// file's permissions, so the secret stays unreadable and the public file opens
static void reopen_as_other_user(void) {
    put_file("public", "offen\n", 0644);
    int secret = open("secret", O_WRONLY), public = open("public", O_WRONLY);
    pid_t pid = fork();
    if (pid == 0) {
        char path[64], b[8];
        if (setresgid(OTHER_USER, OTHER_USER, OTHER_USER) != 0 || setresuid(OTHER_USER, OTHER_USER, OTHER_USER) != 0) _exit(100);
        prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
        // Linux hides /proc/self of a process that changed its user unless it is dumpable again
        prctl(PR_SET_DUMPABLE, 1, 0, 0, 0);
        int result = 0;
        snprintf(path, sizeof path, "/proc/self/fd/%d", secret);
        if (open(path, O_RDONLY) == -1 && errno == EACCES) result |= REOPEN_SECRET;
        snprintf(path, sizeof path, "/proc/self/fd/%d", public);
        int fd = open(path, O_RDONLY);
        if (fd >= 0 && read(fd, b, 6) == 6 && memcmp(b, "offen\n", 6) == 0) result |= REOPEN_PUBLIC;
        if (open("secret", O_RDONLY) == -1 && errno == EACCES) result |= OPEN_SECRET;
        _exit(result);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    int result = WIFEXITED(st) ? WEXITSTATUS(st) : 0;
    check(result != 100, "the child becomes another user");
    check(result & OPEN_SECRET, "another user: open of the secret by name -> Permission denied");
    check(result & REOPEN_SECRET, "another user: /proc/self/fd/N of the write-only secret, read-only -> Permission denied");
    check(result & REOPEN_PUBLIC, "another user: /proc/self/fd/N of a readable file opens and reads");
    close(secret);
    close(public);
}

enum { LINK_MADE = 1, LINK_EXCL = 2, LINK_NOFOLLOW = 4 };

// a name taken by a symbolic link: making it anew is EEXIST, opening it without following ELOOP.
// The link lives in a tmpfs of a mount namespace of its own (the Ultar kernel makes links there).
static void taken_by_a_link(const char *dir) {
    pid_t pid = fork();
    if (pid == 0) {
        char at[128];
        int result = 0;
        snprintf(at, sizeof at, "%s/t", dir);
        if (unshare(CLONE_NEWNS) != 0) _exit(100);
        // Linux: keep the mount out of the namespace this one was copied from
        mount(NULL, "/", NULL, MS_REC | MS_PRIVATE, NULL);
        if (mkdir(at, 0755) == 0 && mount("tmpfs", at, "tmpfs", 0, NULL) == 0 && symlink("/nowhere", "t/link") == 0) result |= LINK_MADE;
        if (open("t/link", O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0600) == -1 && errno == EEXIST) result |= LINK_EXCL;
        if (open("t/link", O_RDONLY | O_NOFOLLOW) == -1 && errno == ELOOP) result |= LINK_NOFOLLOW;
        _exit(result);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    int result = WIFEXITED(st) ? WEXITSTATUS(st) : 0;
    check(result != 100 && (result & LINK_MADE), "a symbolic link in a tmpfs of an own mount namespace");
    check(result & LINK_EXCL, "O_CREAT|O_EXCL|O_NOFOLLOW on a symbolic link -> File exists");
    check(result & LINK_NOFOLLOW, "O_NOFOLLOW on a symbolic link -> Too many levels of symbolic links");
    rmdir("t");
}

// every *at call with a relative path against `base`, which is no directory: all fail with `want`
static void at_calls_fail(int base, int dir, int want, const char *who) {
    char b[64];
    struct stat st;
    fails(openat(base, "..", O_RDONLY), want, who, "openat ..");
    fails(openat(base, "x", O_RDONLY), want, who, "openat x");
    fails(openat(base, "made", O_WRONLY | O_CREAT, 0644), want, who, "openat O_CREAT");
    fails(fstatat(base, "x", &st, 0), want, who, "fstatat");
    fails(unlinkat(base, "x", 0), want, who, "unlinkat");
    fails(unlinkat(base, "d", AT_REMOVEDIR), want, who, "unlinkat AT_REMOVEDIR");
    fails(mkdirat(base, "new", 0755), want, who, "mkdirat");
    fails(renameat(base, "x", dir, "y"), want, who, "renameat (old)");
    fails(renameat(dir, "x", base, "y"), want, who, "renameat (new)");
    fails(linkat(base, "x", dir, "l", 0), want, who, "linkat (old)");
    fails(linkat(dir, "x", base, "l", 0), want, who, "linkat (new)");
    fails(symlinkat("x", base, "s"), want, who, "symlinkat");
    fails(readlinkat(base, "x", b, sizeof b), want, who, "readlinkat");
    fails(faccessat(base, "x", F_OK, 0), want, who, "faccessat");
    fails(fchownat(base, "x", 0, 0, 0), want, who, "fchownat");
    fails(fchmodat(base, "x", 0600, 0), want, who, "fchmodat");
    fails(utimensat(base, "x", NULL, 0), want, who, "utimensat");
    check(exists("x") && exists("d") && !exists("made") && !exists("new") && !exists("y") && !exists("l") && !exists("s"), "nothing in the working directory was touched");
}

static void at_calls(void) {
    struct stat st;
    put_file("x", "x\n", 0644);
    check(mkdir("d", 0755) == 0, "mkdir d");
    int file = open("x", O_RDONLY), dir = open(".", O_RDONLY | O_DIRECTORY);
    check(file >= 0 && dir >= 0, "a file and a directory are open");
    at_calls_fail(file, dir, ENOTDIR, "file as directory");
    at_calls_fail(CLOSED_FD, dir, EBADF, "closed number");
    at_calls_fail(-5, dir, EBADF, "negative number");
    int fd = openat(file, "/tmp", O_RDONLY | O_DIRECTORY);
    check(fd >= 0, "openat: an absolute path ignores the descriptor");
    close(fd);
    check(fstatat(file, "", &st, AT_EMPTY_PATH) == 0 && S_ISREG(st.st_mode), "fstatat AT_EMPTY_PATH on a file works");
    fd = openat(dir, "x", O_RDONLY);
    check(fd >= 0, "openat against a directory works");
    close(fd);
    fd = openat(AT_FDCWD, "x", O_RDONLY);
    check(fd >= 0, "openat AT_FDCWD works");
    close(fd);
    check(fstatat(dir, "x", &st, 0) == 0, "fstatat against a directory works");
    check(mkdirat(dir, "new", 0755) == 0 && unlinkat(dir, "new", AT_REMOVEDIR) == 0, "mkdirat and unlinkat AT_REMOVEDIR against a directory work");
    check(renameat(dir, "x", dir, "y") == 0 && renameat(dir, "y", dir, "x") == 0, "renameat against a directory works");
    check(faccessat(dir, "x", F_OK, 0) == 0, "faccessat against a directory works");
    check(fchmodat(dir, "x", 0600, 0) == 0 && fchownat(dir, "x", 0, 0, 0) == 0, "fchmodat and fchownat against a directory work");
    check(utimensat(dir, "x", NULL, 0) == 0, "utimensat against a directory works");
    put_file("gone", "", 0644);
    check(unlinkat(dir, "gone", 0) == 0 && !exists("gone"), "unlinkat against a directory works");
    close(file);
    close(dir);
}

// interfaces /proc/net/dev lists: how many, and how many of them are not "lo" (-1: unreadable)
static int listed_interfaces(int *not_loopback) {
    char text[8192], *save = NULL;
    int fd = open("/proc/net/dev", O_RDONLY);
    ssize_t n = fd >= 0 ? read(fd, text, sizeof text - 1) : -1;
    if (fd >= 0) close(fd);
    if (n <= 0) return -1;
    text[n] = 0;
    int line = 0, count = 0;
    *not_loopback = 0;
    for (char *l = strtok_r(text, "\n", &save); l; l = strtok_r(NULL, "\n", &save)) {
        char *colon = strchr(l, ':');
        if (++line <= 2 || !colon) continue;  // two header lines
        *colon = 0;
        while (*l == ' ') l++;
        count++;
        if (strcmp(l, "lo") != 0) *not_loopback += 1;
    }
    return line >= 2 ? count : -1;
}

// what a dump of the route socket holds
struct dump {
    int loopback_index, links, other_links, other_addrs, routes, done;
};

static void count_message(const struct nlmsghdr *h, struct dump *d) {
    if (h->nlmsg_type == RTM_NEWLINK) {
        const struct ifinfomsg *i = NLMSG_DATA(h);
        d->links++;
        if (i->ifi_type == ARPHRD_LOOPBACK)
            d->loopback_index = i->ifi_index;
        else
            d->other_links++;
    } else if (h->nlmsg_type == RTM_NEWADDR) {
        const struct ifaddrmsg *a = NLMSG_DATA(h);
        if ((int)a->ifa_index != d->loopback_index) d->other_addrs++;
    } else if (h->nlmsg_type == RTM_NEWROUTE) {
        d->routes++;
    } else if (h->nlmsg_type == NLMSG_DONE) {
        d->done = 1;
    }
}

// one dump request (`RTM_GETLINK`, `RTM_GETADDR`, `RTM_GETROUTE`) counted into `d`; 0 when it ended
static int route_dump(int type, struct dump *d) {
    struct {
        struct nlmsghdr h;
        struct rtgenmsg g;
    } req = {.h = {.nlmsg_len = NLMSG_LENGTH(sizeof(struct rtgenmsg)), .nlmsg_type = type, .nlmsg_flags = NLM_F_REQUEST | NLM_F_DUMP, .nlmsg_seq = 1}, .g = {.rtgen_family = AF_INET}};
    static char buf[65536];
    int s = socket(AF_NETLINK, SOCK_RAW, NETLINK_ROUTE);
    if (s < 0 || send(s, &req, req.h.nlmsg_len, 0) != (ssize_t)req.h.nlmsg_len) return -1;
    d->done = 0;
    while (!d->done) {
        struct pollfd p = {.fd = s, .events = POLLIN};
        if (poll(&p, 1, 3000) != 1) break;
        ssize_t n = recv(s, buf, sizeof buf, 0);
        if (n <= 0) break;
        for (struct nlmsghdr *h = (struct nlmsghdr *)buf; NLMSG_OK(h, n); h = NLMSG_NEXT(h, n)) count_message(h, d);
    }
    close(s);
    return d->done ? 0 : -1;
}

enum { NS_OWN = 1, NS_PROC = 2, NS_LINKS = 4, NS_ADDRS = 8, NS_ROUTES = 16 };

static void network_namespace(void) {
    int foreign = 0;
    struct dump host = {0};
    check(listed_interfaces(&foreign) >= 0, "host: /proc/net/dev is readable");
    check(route_dump(RTM_GETLINK, &host) == 0 && host.loopback_index > 0, "host: the route socket lists the loopback");
    pid_t pid = fork();
    if (pid == 0) {
        int result = 0, other = 0;
        struct dump d = {0};
        if (unshare(CLONE_NEWNET) == 0) result |= NS_OWN;
        int count = listed_interfaces(&other);
        printf("       namespace: /proc/net/dev lists %d interface(s), %d not the loopback\n", count, other);
        if (count == 1 && other == 0) result |= NS_PROC;
        if (route_dump(RTM_GETLINK, &d) == 0 && d.links == 1 && d.other_links == 0) result |= NS_LINKS;
        if (route_dump(RTM_GETADDR, &d) == 0 && d.other_addrs == 0) result |= NS_ADDRS;
        if (route_dump(RTM_GETROUTE, &d) == 0 && d.routes == 0) result |= NS_ROUTES;
        _exit(result);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    int result = WIFEXITED(st) ? WEXITSTATUS(st) : 0;
    check(result & NS_OWN, "unshare(CLONE_NEWNET)");
    check(result & NS_PROC, "namespace: /proc/net/dev lists only lo");
    check(result & NS_LINKS, "namespace: the route socket lists only the loopback link");
    check(result & NS_ADDRS, "namespace: no address of another interface");
    check(result & NS_ROUTES, "namespace: no route of the host");
    int after = 0;
    check(listed_interfaces(&after) >= 0 && after == foreign, "host: /proc/net/dev is as before");
}

// both rows of a loopback connection in /proc/net/tcp: local and remote address swapped, state 01, our uid
static void tcp_table(void) {
    int l = socket(AF_INET, SOCK_STREAM, 0), c = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET};
    inet_pton(AF_INET, "127.0.0.1", &a.sin_addr);
    socklen_t len = sizeof a;
    check(l >= 0 && c >= 0 && bind(l, (struct sockaddr *)&a, sizeof a) == 0 && listen(l, 1) == 0 &&
              getsockname(l, (struct sockaddr *)&a, &len) == 0,
          "tcp: a listener on 127.0.0.1");
    check(connect(c, (struct sockaddr *)&a, sizeof a) == 0, "tcp: connected over the loopback");
    int s = accept(l, NULL, NULL);
    struct sockaddr_in me;
    len = sizeof me;
    getsockname(c, (struct sockaddr *)&me, &len);
    char want_c[32], want_s[32], text[16384];
    snprintf(want_c, sizeof want_c, "%08X:%04X %08X:%04X 01", me.sin_addr.s_addr, ntohs(me.sin_port), a.sin_addr.s_addr, ntohs(a.sin_port));
    snprintf(want_s, sizeof want_s, "%08X:%04X %08X:%04X 01", a.sin_addr.s_addr, ntohs(a.sin_port), me.sin_addr.s_addr, ntohs(me.sin_port));
    int fd = open("/proc/net/tcp", O_RDONLY);
    ssize_t n = 0, got;  // Linux hands the table out a page at a time
    while (fd >= 0 && n < (ssize_t)sizeof text - 1 && (got = read(fd, text + n, sizeof text - 1 - n)) > 0) n += got;
    if (fd >= 0) close(fd);
    text[n] = 0;
    int found = 0, uid_ok = 0;
    char *save = NULL;
    char shown[16384];
    memcpy(shown, text, (size_t)n + 1);
    for (char *row = strtok_r(text, "\n", &save); row; row = strtok_r(NULL, "\n", &save)) {
        char *at = strchr(row, ':');
        if (!at) continue;
        at += 2;
        int both = strncmp(at, want_c, strlen(want_c)) == 0 || strncmp(at, want_s, strlen(want_s)) == 0;
        if (!both) continue;
        found++;
        unsigned uid = ~0u;
        if (sscanf(at, "%*s %*s %*s %*s %*s %*s %u", &uid) == 1 && uid == (unsigned)getuid()) uid_ok++;
    }
    check(n > 0, "tcp: /proc/net/tcp is readable");
    check(found == 2, "tcp: /proc/net/tcp lists both ends as established");
    if (found != 2) printf("       wanted %s / %s in:\n%s", want_c, want_s, shown);
    check(uid_ok == 2, "tcp: with the owner's user id");
    // another network namespace does not see the host's connection (OFFEN-PLAN 3.18)
    pid_t pid = fork();
    if (pid == 0) {
        if (unshare(CLONE_NEWNET) != 0) _exit(2);
        char other[16384];
        int f = open("/proc/net/tcp", O_RDONLY);
        ssize_t m = 0, r;
        while (f >= 0 && m < (ssize_t)sizeof other - 1 && (r = read(f, other + m, sizeof other - 1 - m)) > 0) m += r;
        other[m < 0 ? 0 : m] = 0;
        _exit(f >= 0 && m > 0 && !strstr(other, want_c) && !strstr(other, want_s) ? 0 : 1);
    }
    int st = -1;
    waitpid(pid, &st, 0);
    check(pid > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0, "tcp: a new network namespace does not list the host's connection");
    if (s >= 0) close(s);
    close(c);
    close(l);
}

// getpeername of local sockets: a program looks at a descriptor it was given before it takes it over
static void names_of_peers(int conn) {
    struct sockaddr_un at;
    memset(&at, 0xff, sizeof at);
    socklen_t len = sizeof at;
    check(getpeername(conn, (struct sockaddr *)&at, &len) == 0 && at.sun_family == AF_UNIX && len == 2, "unix: getpeername names AF_UNIX, without a name");
    unsigned char few[2] = {0xff, 0xff};
    len = 1;
    check(getpeername(conn, (struct sockaddr *)few, &len) == 0 && len == 2 && few[0] == AF_UNIX && few[1] == 0xff, "unix: getpeername writes no more than there is room for");
    int alone = socket(AF_UNIX, SOCK_STREAM, 0), file = open("/proc/self/stat", O_RDONLY);
    len = sizeof at;
    check(getpeername(alone, (struct sockaddr *)&at, &len) == -1 && errno == ENOTCONN, "unix: getpeername of a socket without a connection");
    check(getpeername(file, (struct sockaddr *)&at, &len) == -1 && errno == ENOTSOCK, "unix: getpeername of a file");
    int route = socket(AF_NETLINK, SOCK_RAW, 0);
    struct sockaddr_storage nl;
    len = sizeof nl;
    check(getpeername(route, (struct sockaddr *)&nl, &len) == 0 && nl.ss_family == AF_NETLINK && len == 12, "netlink: getpeername names the kernel");
    close(alone); close(file); close(route);
}

// a sequenced-packet pair: two messages come out as two, with a descriptor; the socket's own answers
static void seqpacket(void) {
    int sv[2];
    check(socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, sv) == 0, "seqpacket: socketpair");
    check(write(sv[0], "abc", 3) == 3 && write(sv[0], "hello", 5) == 5, "seqpacket: two writes");
    char b[64];
    ssize_t a = read(sv[1], b, sizeof b), c = read(sv[1], b, sizeof b);
    check(a == 3 && c == 5, "seqpacket: two reads give the two messages");
    int p2[2];
    check(pipe(p2) == 0, "seqpacket: a pipe to send");
    struct msghdr m = {0};
    struct iovec io = {.iov_base = "x", .iov_len = 1};
    union { char buf[CMSG_SPACE(sizeof(int))]; struct cmsghdr al; } u;
    memset(&u, 0, sizeof u);
    m.msg_iov = &io; m.msg_iovlen = 1; m.msg_control = u.buf; m.msg_controllen = sizeof u.buf;
    struct cmsghdr *cm = CMSG_FIRSTHDR(&m);
    cm->cmsg_level = SOL_SOCKET; cm->cmsg_type = SCM_RIGHTS; cm->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(cm), &p2[1], sizeof(int));
    check(sendmsg(sv[0], &m, 0) == 1 && write(sv[0], "yz", 2) == 2, "seqpacket: message with a descriptor, then one without");
    char rb[64];
    struct msghdr r = {0};
    struct iovec rio = {.iov_base = rb, .iov_len = sizeof rb};
    union { char buf[CMSG_SPACE(sizeof(int))]; struct cmsghdr al; } ru;
    r.msg_iov = &rio; r.msg_iovlen = 1; r.msg_control = ru.buf; r.msg_controllen = sizeof ru.buf;
    ssize_t n = recvmsg(sv[1], &r, 0);
    struct cmsghdr *rc = CMSG_FIRSTHDR(&r);
    check(n == 1 && rc && rc->cmsg_type == SCM_RIGHTS, "seqpacket: the descriptor arrives with its message");
    check(read(sv[1], rb, sizeof rb) == 2, "seqpacket: the next message alone");
    struct sockaddr_storage sa; socklen_t sl = sizeof sa;
    check(getsockname(sv[0], (struct sockaddr *)&sa, &sl) == 0 && sa.ss_family == AF_UNIX, "unix: getsockname names AF_UNIX");
    names_of_peers(sv[0]);
    int v = 0; socklen_t vl = sizeof v;
    check(getsockopt(sv[0], SOL_SOCKET, SO_TYPE, &v, &vl) == 0 && v == SOCK_SEQPACKET, "unix: SO_TYPE of a seqpacket pair");
    vl = sizeof v;
    check(getsockopt(sv[0], SOL_SOCKET, SO_PROTOCOL, &v, &vl) == 0 && v == 0, "unix: SO_PROTOCOL");
    int t = socket(AF_INET, SOCK_STREAM, 0); vl = sizeof v;
    check(t >= 0 && getsockopt(t, SOL_SOCKET, SO_DOMAIN, &v, &vl) == 0 && v == AF_INET, "tcp: SO_DOMAIN");
    close(t); close(p2[0]); close(p2[1]); close(sv[0]); close(sv[1]);
}

static int holds(const char *name, const char *text) {
    char b[32] = {0};
    int fd = open(name, O_RDONLY);
    ssize_t n = fd >= 0 ? read(fd, b, sizeof b - 1) : -1;
    if (fd >= 0) close(fd);
    return n == (ssize_t)strlen(text) && strcmp(b, text) == 0;
}

static void stored_when_replaced(void) {
    int fd = open("ersetzt", O_WRONLY | O_CREAT | O_TRUNC, 0644), null = open("/dev/null", O_WRONLY);
    check(fd >= 0 && null >= 0 && write(fd, "dup2\n", 5) == 5 && dup2(null, fd) == fd, "dup2 over a written file");
    check(holds("ersetzt", "dup2\n"), "the file dup2 closed is stored");
    close(fd);
    close(null);
    pid_t c = fork();
    if (c == 0) {
        int w = open("beiexec", O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
        if (w < 0 || write(w, "exec\n", 5) != 5) _exit(1);
        execl("/proc/self/exe", "fdtest", "--leer", (char *)NULL);
        _exit(2);
    }
    int st = -1;
    waitpid(c, &st, 0);
    check(c > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0, "execve of a process with a close-on-exec file");
    check(holds("beiexec", "exec\n"), "the file execve closed is stored");
}

static int verdict(void) {
    if (failures == 0)
        printf("FDTEST: ALLES OK\n");
    else
        printf("FDTEST: %d FEHLER\n", failures);
    return failures != 0;
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "--leer")) return 0;
    if (argc > 1 && !strcmp(argv[1], "bereich-nach-exec")) return pause();
    char dir[64];
    setvbuf(stdout, NULL, _IONBF, 0);
    umask(0);
    if (argc > 2 && !strcmp(argv[1], "datei"))
        return files(argv[2]), times(argv[2]), late(argv[2]), watched(argv[2]), passed_on(argv[2]), verdict();
    if (argc > 2 && !strcmp(argv[1], "dosen")) return sockets_in(argv[2]), verdict();
    if (argc > 2 && !strcmp(argv[1], "nurlesen")) return read_only_place(argv[2]), verdict();
    if (argc > 2 && !strcmp(argv[1], "namen")) return kept_names(argv[2], argc > 3), verdict();
    if (argc > 2 && !strcmp(argv[1], "zeit")) return times(argv[2]), verdict();
    if (argc > 2 && !strncmp(argv[1], "zeit-", 5)) return times_kept(argv[2], !strcmp(argv[1], "zeit-pruefen")), verdict();
    snprintf(dir, sizeof dir, "/tmp/fdtest-%d", (int)getpid());
    if (mkdir(dir, 0755) != 0 || chdir(dir) != 0) {
        printf("FDTEST: no working directory %s (%s)\n", dir, strerror(errno));
        return 1;
    }
    int sink = open("sink", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    check(sink >= 0, "a file to write into");
    write_only(sink);
    read_only(sink);
    read_write();
    other_kinds();
    reopen_as_other_user();
    close(sink);
    taken_by_a_link(dir);
    at_calls();
    network_namespace();
    tcp_table();
    seqpacket();
    stored_when_replaced();
    senders();
    files(dir);
    times(dir);
    watched(dir), passed_on(dir);
    waits();
    unterwegs(), made_files();
    static const char *const made[] = {"ersetzt", "beiexec", "sink", "secret", "fresh", "both", "public", "x", "made", "y", "l", "s"};
    for (unsigned i = 0; i < sizeof made / sizeof *made; i++) unlink(made[i]);
    rmdir("d"), rmdir("new");
    if (chdir("/") == 0) rmdir(dir);
    return verdict();
}
