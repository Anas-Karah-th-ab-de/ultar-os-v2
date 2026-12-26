// fdtest, part 13: inotify – a program hears what happens to the files and folders it watches (kernel/ultar-kern/src/
// notify.rs). `fdtest datei <dir>` runs it on a disk as well. Every line is as on Linux 6.18, where this part passes
// unchanged; until 2026-12-25 the Ultar kernel did not know the calls.
//   - in a watched folder: made, written, closed after writing, mode and times, renamed (both halves joined), removed,
//   - a file or folder watched itself: followed through renames, told of its end – after the last close, not before,
//   - who opens, reads and closes; the masks; the errors,
//   - reading: whole events only, FIONREAD, a blocking read, poll and epoll end with an event,
//   - too many events: IN_Q_OVERFLOW once, then it goes on; several processes at once: every event once, in order.
#define _GNU_SOURCE
#include "fdtest.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/inotify.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#define CHANGES (IN_CREATE | IN_DELETE | IN_MODIFY | IN_ATTRIB | IN_CLOSE_WRITE | IN_MOVE | IN_DELETE_SELF | IN_MOVE_SELF)
#define READS (IN_OPEN | IN_ACCESS | IN_CLOSE_NOWRITE)
#define OTHER_USER 4242
// Ultar: gives up the rights (FILE_ADMIN passes every folder); unknown to Linux
#define PR_ULTAR_RIGHTS_DROP 0x554c5201
#define WORKERS 4
#define ROUNDS 200

static int ino;   // the instance of the part that runs
static int links; // symbolic links can be made here (the Ultar kernel: on a tmpfs, and in an app's own data on a disk)

static const char *name_of(uint32_t mask) {
    static const struct {
        uint32_t bit;
        const char *name;
    } all[] = {{IN_ACCESS, "ACCESS"}, {IN_MODIFY, "MODIFY"}, {IN_ATTRIB, "ATTRIB"}, {IN_CLOSE_WRITE, "CLOSE_WRITE"}, {IN_CLOSE_NOWRITE, "CLOSE_NOWRITE"}, {IN_OPEN, "OPEN"}, {IN_MOVED_FROM, "FROM"}, {IN_MOVED_TO, "TO"}, {IN_CREATE, "CREATE"}, {IN_DELETE, "DELETE"}, {IN_DELETE_SELF, "DELETE_SELF"}, {IN_MOVE_SELF, "MOVE_SELF"}, {IN_Q_OVERFLOW, "OVERFLOW"}, {IN_IGNORED, "IGNORED"}};
    for (unsigned i = 0; i < sizeof all / sizeof *all; i++)
        if (mask & all[i].bit) return all[i].name;
    return "?";
}

// the events that wait, as text: "<watch> <event>[/ for a folder][ name][ #<which rename>]", joined by ", "
static void heard(char *out, size_t size) {
    static char raw[65536] __attribute__((aligned(8)));
    uint32_t moves[16] = {0};
    size_t used = 0;
    out[0] = 0;
    for (ssize_t n; (n = read(ino, raw, sizeof raw)) > 0;)
        for (char *p = raw; p < raw + n;) {
            struct inotify_event *e = (void *)p;
            unsigned which = 0;
            while (e->cookie && which < 15 && moves[which] && moves[which] != e->cookie) which++;
            if (e->cookie) moves[which] = e->cookie;
            int k = snprintf(out + used, size - used, "%s%d %s%s%s%s", used ? ", " : "", e->wd, name_of(e->mask), e->mask & IN_ISDIR ? "/" : "", e->len ? " " : "", e->len ? e->name : "");
            if (e->cookie && used + k < size) k += snprintf(out + used + k, size - used - k, " #%u", which + 1);
            used = used + k < size ? used + k : size - 1;
            p += sizeof *e + e->len;
        }
}

// everything that waits is exactly `want`
static void hears(const char *want, const char *what) {
    char got[2048];
    heard(got, sizeof got);
    int ok = !strcmp(got, want);
    check(ok, what);
    if (!ok) printf("       heard    \"%s\"\n       expected \"%s\"\n", got, want);
}

static void start(void) { ino = inotify_init1(IN_NONBLOCK | IN_CLOEXEC); }

static int file(const char *name, int flags) { return open(name, flags | O_CREAT, 0644); }

static void in_a_folder(void) {
    start();
    check(ino >= 0 && inotify_add_watch(ino, ".", CHANGES) == 1, "inotify: a folder is watched, the first watch is number 1");
    int f = file("a", O_WRONLY);
    int ok = write(f, "x", 1) == 1 && write(f, "y", 1) == 1;
    hears(ok ? "1 CREATE a, 1 MODIFY a" : "-", "inotify: a new file, written twice: the same event in a row is told once");
    close(f);
    hears("1 CLOSE_WRITE a", "inotify: closed after writing");
    struct timespec t[2] = {{1000, 0}, {2000, 0}};
    ok = chmod("a", 0600) == 0;
    hears(ok ? "1 ATTRIB a" : "-", "inotify: a new mode");
    ok = utimensat(AT_FDCWD, "a", t, 0) == 0 && chown("a", getuid(), getgid()) == 0;
    hears(ok ? "1 ATTRIB a" : "-", "inotify: new times and an owner");
    t[0].tv_nsec = UTIME_OMIT;
    ok = utimensat(AT_FDCWD, "a", t, 0) == 0;
    hears(ok ? "1 MODIFY a" : "-", "inotify: only the time of the last change is set");
    f = open("a", O_WRONLY | O_TRUNC);
    ok = f >= 0 && ftruncate(f, 5) == 0 && close(f) == 0;
    hears(ok ? "1 MODIFY a, 1 CLOSE_WRITE a" : "-", "inotify: emptied by open, and made longer");
    f = open("a", O_RDONLY);
    char b[4];
    ok = read(f, b, 4) == 4 && close(f) == 0;
    hears("", "inotify: who only reads changes nothing");
    ok = ok && rename("a", "b") == 0 && link("b", "c") == 0 && (!links || symlink("b", "l") == 0);
    hears(!ok ? "-" : links ? "1 FROM a #1, 1 TO b #1, 1 CREATE c, 1 CREATE l" : "1 FROM a #1, 1 TO b #1, 1 CREATE c", links ? "inotify: renamed, a second name, a symbolic link" : "inotify: renamed, a second name");
    ok = mkdir("d", 0755) == 0 && rename("b", "d/b") == 0 && rename("d/b", "e") == 0 && rename("d", "g") == 0;
    hears(ok ? "1 CREATE/ d, 1 FROM b #1, 1 TO e #2, 1 FROM/ d #3, 1 TO/ g #3" : "-", "inotify: a folder; out of the watched one and in again; the folder renamed");
    ok = unlink("e") == 0 && unlink("c") == 0 && (!links || unlink("l") == 0) && rmdir("g") == 0;
    hears(!ok ? "-" : links ? "1 DELETE e, 1 DELETE c, 1 DELETE l, 1 DELETE/ g" : "1 DELETE e, 1 DELETE c, 1 DELETE/ g", "inotify: removed");
    struct sockaddr_un at = {AF_UNIX, "sock"};
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    ok = bind(s, (void *)&at, sizeof at) == 0 && unlink("sock") == 0 && close(s) == 0;
    hears(ok ? "1 CREATE sock, 1 DELETE sock" : "-", "inotify: the name of a socket");
    ok = inotify_rm_watch(ino, 1) == 0;
    hears(ok ? "1 IGNORED" : "-", "inotify: a watch is taken away, and says so");
    check(inotify_rm_watch(ino, 1) == -1 && errno == EINVAL, "inotify: a second time there is none (EINVAL)");
    close(file("after", O_WRONLY));
    unlink("after");
    hears("", "inotify: after that nothing is told");
    close(ino);
}

static void one_file(void) {
    start();
    close(file("a", O_WRONLY));
    int ok = inotify_add_watch(ino, "a", CHANGES) == 1 && rename("a", "b") == 0;
    hears(ok ? "1 MOVE_SELF" : "-", "inotify: a watched file is renamed");
    int f = open("b", O_WRONLY);
    ok = write(f, "x", 1) == 1 && fchmod(f, 0600) == 0;
    hears(ok ? "1 MODIFY, 1 ATTRIB" : "-", "inotify: its watch goes with it");
    ok = unlink("b") == 0 && write(f, "y", 1) == 1;
    hears(ok ? "1 ATTRIB, 1 MODIFY" : "-", "inotify: removed while it is open: still watched");
    close(f);
    hears("1 CLOSE_WRITE, 1 DELETE_SELF, 1 IGNORED", "inotify: its end comes with the last close");
    close(file("a", O_WRONLY)), close(file("neu", O_WRONLY));
    ok = inotify_add_watch(ino, "a", CHANGES) == 2 && inotify_add_watch(ino, "neu", CHANGES) == 3 && rename("neu", "a") == 0;
    char got[256];
    heard(got, sizeof got);
    // (Linux tells the end of the replaced file after the move of the new one, older kernels before)
    ok = ok && strstr(got, "2 ATTRIB") && strstr(got, "2 DELETE_SELF, 2 IGNORED") && strstr(got, "3 MOVE_SELF") && !strstr(got, "3 IGNORED");
    check(ok, "inotify: replaced by a rename: the old file's watch ends, the new one's goes on");
    ok = chmod("a", 0644) == 0 && unlink("a") == 0;
    hears(ok ? "3 ATTRIB, 3 DELETE_SELF, 3 IGNORED" : "-", "inotify: the new file at that name");
    close(ino);
}

static void folders_that_move(void) {
    start();
    int ok = mkdir("d", 0755) == 0 && mkdir("d/e", 0755) == 0 && inotify_add_watch(ino, "d", CHANGES) == 1 && inotify_add_watch(ino, "d/e", CHANGES) == 2 && rename("d", "n") == 0;
    hears(ok ? "1 MOVE_SELF" : "-", "inotify: a watched folder moves with what is in it");
    close(file("n/x", O_WRONLY)), close(file("n/e/y", O_WRONLY));
    hears("1 CREATE x, 1 CLOSE_WRITE x, 2 CREATE y, 2 CLOSE_WRITE y", "inotify: its watch and the one below go on at the new place");
    ok = mkdir("d", 0755) == 0 && mkdir("d/e", 0755) == 0;
    close(file("d/e/z", O_WRONLY));
    hears(ok ? "" : "-", "inotify: a new folder at the old name is another one");
    ok = unlink("d/e/z") == 0 && rmdir("d/e") == 0 && rmdir("d") == 0 && unlink("n/e/y") == 0 && rmdir("n/e") == 0;
    hears(ok ? "2 DELETE y, 2 DELETE_SELF, 2 IGNORED, 1 DELETE/ e" : "-", "inotify: a watched folder is removed");
    ok = unlink("n/x") == 0 && rmdir("n") == 0;
    hears(ok ? "1 DELETE x, 1 DELETE_SELF, 1 IGNORED" : "-", "inotify: and the one above it");
    close(ino);
}

static void who_reads(void) {
    start();
    char b[512];
    int f = file("a", O_WRONLY), ok = write(f, "hallo", 5) == 5 && close(f) == 0;
    ok = ok && mkdir("d", 0755) == 0 && inotify_add_watch(ino, ".", READS) == 1 && inotify_add_watch(ino, "a", READS) == 2;
    f = open("a", O_RDONLY);
    ok = ok && read(f, b, 5) == 5 && read(f, b, 5) == 0;
    hears(ok ? "1 OPEN a, 2 OPEN, 1 ACCESS a, 2 ACCESS" : "-", "inotify: opened and read: the folder hears it, then the file's own watch");
    int g = dup(f);
    close(f);
    hears("", "inotify: one of two descriptors closed: nothing yet");
    close(g);
    hears("1 CLOSE_NOWRITE a, 2 CLOSE_NOWRITE", "inotify: the last one, nothing was written");
    f = open("d", O_RDONLY | O_DIRECTORY);
    DIR *d = fdopendir(f);
    ok = d && readdir(d) && closedir(d) == 0;
    hears(ok ? "1 OPEN/ d, 1 ACCESS/ d, 1 CLOSE_NOWRITE/ d" : "-", "inotify: a folder is opened and listed");
    unlink("a"), rmdir("d");
    close(ino);
}

static void masks(void) {
    start();
    close(file("a", O_WRONLY));
    int one = inotify_add_watch(ino, ".", IN_CREATE | IN_ONESHOT);
    close(file("b", O_WRONLY)), close(file("c", O_WRONLY));
    hears(one == 1 ? "1 CREATE b, 1 IGNORED" : "-", "inotify: IN_ONESHOT ends after one event");
    int again = inotify_add_watch(ino, ".", IN_CREATE), same = inotify_add_watch(ino, ".", IN_DELETE | IN_MASK_ADD);
    unlink("b"), close(file("b", O_WRONLY));
    hears(again == 2 && same == 2 ? "2 DELETE b, 2 CREATE b" : "-", "inotify: the same folder again is the same watch; IN_MASK_ADD adds, numbers are not reused");
    same = inotify_add_watch(ino, ".", IN_DELETE);
    unlink("c"), close(file("c", O_WRONLY));
    hears(same == 2 ? "2 DELETE c" : "-", "inotify: without it the new mask counts alone");
    check(inotify_add_watch(ino, ".", IN_CREATE | IN_MASK_CREATE) == -1 && errno == EEXIST, "inotify: IN_MASK_CREATE does not change one that is there (EEXIST)");
    check(inotify_add_watch(ino, "a", IN_MODIFY | IN_ONLYDIR) == -1 && errno == ENOTDIR, "inotify: IN_ONLYDIR on a file: ENOTDIR");
    int f = open("a", O_WRONLY), itself = inotify_add_watch(ino, "a", IN_DELETE_SELF | IN_ATTRIB), dir = inotify_add_watch(ino, ".", IN_MODIFY);
    unlink("a");
    hears(itself == 3 && dir == 2 ? "3 ATTRIB" : "-", "inotify: an open file without a name");
    int ok = write(f, "x", 1) == 1;
    hears(ok ? "2 MODIFY a" : "-", "inotify: its folder hears of it under the name it had");
    ok = inotify_add_watch(ino, ".", IN_MODIFY | IN_EXCL_UNLINK) == 2 && write(f, "x", 1) == 1;
    hears(ok ? "" : "-", "inotify: with IN_EXCL_UNLINK no more");
    close(f);
    hears("3 DELETE_SELF, 3 IGNORED", "inotify: until it is closed");
    unlink("b"), unlink("c");
    close(ino);
}

static void through_a_link(void) {
    start();
    close(file("a", O_WRONLY));
    int ok = symlink("a", "l") == 0 && inotify_add_watch(ino, ".", IN_DELETE) == 1;
    int link = inotify_add_watch(ino, "l", IN_DELETE_SELF | IN_DONT_FOLLOW), target = inotify_add_watch(ino, "l", IN_DELETE_SELF | IN_ATTRIB), same = inotify_add_watch(ino, "a", IN_DELETE_SELF | IN_MASK_ADD);
    check(ok && link == 2 && target == 3 && same == 3, "inotify: IN_DONT_FOLLOW watches a symbolic link, else it is what it leads to");
    unlink("l");
    hears("2 DELETE_SELF, 2 IGNORED, 1 DELETE l", "inotify: the link is removed, the file stays");
    unlink("a");
    hears("3 ATTRIB, 3 DELETE_SELF, 3 IGNORED, 1 DELETE a", "inotify: then the file");
    close(ino);
}

// what depends on the file system, on the one of the working directory
static void changes(void) {
    links = symlink("nowhere", "l") == 0 && unlink("l") == 0;
    in_a_folder();
    one_file();
    folders_that_move();
    masks();
    if (links) through_a_link();
}

// the same on a tmpfs of a mount namespace of its own
static void on_a_tmpfs(void) {
    int st = -1;
    pid_t c = mkdir("t", 0755) == 0 ? fork() : -1;
    if (c == 0) {
        if (unshare(CLONE_NEWNS) != 0) _exit(100);
        // Linux: keep the mount out of the namespace this one was copied from
        mount(NULL, "/", NULL, MS_REC | MS_PRIVATE, NULL);
        if (mount("tmpfs", "t", "tmpfs", 0, NULL) != 0 || chdir("t") != 0) _exit(101);
        int before = failures;
        changes();
        _exit(!links ? 102 : failures != before);
    }
    waitpid(c, &st, 0);
    if (WIFEXITED(st) && WEXITSTATUS(st) == 100) printf("skip   inotify: no mount namespace of its own can be made here\n");
    else check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "inotify: all of that on a tmpfs, too, with symbolic links");
    rmdir("t");
}

static void errors(void) {
    start();
    int other = open("/dev/null", O_RDONLY);
    check(inotify_init1(1) == -1 && errno == EINVAL, "inotify: unknown flags: EINVAL");
    check(inotify_add_watch(ino, ".", 0) == -1 && errno == EINVAL, "inotify: an empty mask: EINVAL");
    check(inotify_add_watch(ino, ".", IN_CREATE | IN_MASK_ADD | IN_MASK_CREATE) == -1 && errno == EINVAL, "inotify: IN_MASK_ADD with IN_MASK_CREATE: EINVAL");
    check(inotify_add_watch(other, ".", IN_CREATE) == -1 && errno == EINVAL, "inotify: another kind of descriptor: EINVAL");
    check(inotify_add_watch(999, ".", IN_CREATE) == -1 && errno == EBADF, "inotify: a closed one: EBADF");
    check(inotify_add_watch(ino, "gibtsnicht", IN_CREATE) == -1 && errno == ENOENT, "inotify: nothing there: ENOENT");
    check(inotify_add_watch(ino, "", IN_CREATE) == -1 && errno == ENOENT, "inotify: an empty path: ENOENT");
    check(inotify_add_watch(ino, (char *)16, IN_CREATE) == -1 && errno == EFAULT, "inotify: a bad pointer: EFAULT");
    check(inotify_rm_watch(ino, 7) == -1 && errno == EINVAL && inotify_rm_watch(999, 1) == -1 && errno == EBADF, "inotify: a watch or an instance that is not there");
    check(write(ino, "x", 1) == -1 && errno == EBADF, "inotify: nothing can be written to it");
    char at[64], shown[64] = "";
    snprintf(at, sizeof at, "/proc/self/fd/%d", ino);
    check(readlink(at, shown, sizeof shown - 1) > 0 && !strcmp(shown, "anon_inode:inotify"), "inotify: /proc/self/fd names it");
    close(other), close(ino);
}

// a folder that another user may not read cannot be watched by it
static void not_allowed(void) {
    int st = -1;
    mkdir("zu", 0711), mkdir("zu/auf", 0755);
    pid_t c = fork();
    if (c == 0) {
        if (setresgid(OTHER_USER, OTHER_USER, OTHER_USER) || setresuid(OTHER_USER, OTHER_USER, OTHER_USER)) _exit(9);
        prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
        start();
        int closed = inotify_add_watch(ino, "zu", IN_CREATE), e = errno;
        _exit((closed == -1 && e == EACCES ? 0 : 1) | (inotify_add_watch(ino, "zu/auf", IN_CREATE) == 1 ? 0 : 2));
    }
    waitpid(c, &st, 0);
    if (WIFEXITED(st) && WEXITSTATUS(st) == 9) printf("skip   inotify: another user cannot be tried here\n");
    else check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "inotify: a folder one may not list cannot be watched (EACCES), one that is reached through it can");
    rmdir("zu/auf"), rmdir("zu");
}

static void reading(void) {
    start();
    char b[256] __attribute__((aligned(8)));
    int n = -1, wd = inotify_add_watch(ino, ".", IN_CREATE | IN_DELETE);
    check(read(ino, b, sizeof b) == -1 && errno == EAGAIN, "inotify: nothing waits: EAGAIN");
    close(file("kurz", O_WRONLY)), unlink("kurz"), close(file("sechzehnzeichen!", O_WRONLY)), unlink("sechzehnzeichen!");
    check(wd == 1 && ioctl(ino, FIONREAD, &n) == 0 && n == 32 + 32 + 48 + 48, "inotify: FIONREAD counts the bytes of all events");
    check(read(ino, b, 31) == -1 && errno == EINVAL, "inotify: a buffer too small for the first event: EINVAL, nothing is lost");
    ssize_t one = read(ino, b, 33), rest = read(ino, b, sizeof b);
    struct inotify_event *e = (void *)b;
    check(one == 32 && rest == 128 && e->len == 16 && !strcmp(e->name, "kurz"), "inotify: only whole events are read, the rest waits");
    check(ioctl(ino, FIONREAD, &n) == 0 && n == 0, "inotify: read empty");
    close(ino);
}

// in a child: something is made 60 ms from now
static pid_t soon(const char *name) {
    pid_t c = fork();
    if (c == 0) {
        usleep(60 * 1000);
        close(file(name, O_WRONLY));
        _exit(0);
    }
    return c;
}

static void waiting(void) {
    char b[256] __attribute__((aligned(8)));
    struct inotify_event *e = (void *)b;
    ino = inotify_init();
    int ok = inotify_add_watch(ino, ".", IN_CREATE | IN_DELETE) == 1;
    alarm(10);
    pid_t c = soon("w1");
    ok = ok && read(ino, b, sizeof b) == 32 && !strcmp(e->name, "w1");
    check(waitpid(c, NULL, 0) == c && ok, "inotify: a blocking read ends with the next event");
    struct pollfd p = {ino, POLLIN, 0};
    ok = poll(&p, 1, 0) == 0;
    c = soon("w2");
    ok = ok && poll(&p, 1, 9000) == 1 && p.revents == POLLIN && read(ino, b, sizeof b) == 32;
    check(waitpid(c, NULL, 0) == c && ok, "inotify: poll waits for it");
    int ep = epoll_create1(0);
    struct epoll_event ev = {.events = EPOLLIN | EPOLLET, .data.u32 = 7}, got = {0};
    int none = epoll_ctl(ep, EPOLL_CTL_ADD, ino, &ev) == 0 ? epoll_wait(ep, &got, 1, 0) : -2;
    c = soon("w3");
    int one = epoll_wait(ep, &got, 1, 9000), kind = got.events;
    ok = waitpid(c, NULL, 0) == c && got.data.u32 == 7;
    /* (a process that has the same descriptors and ends is no event) */
    if ((c = fork()) == 0) _exit(0);
    ok = waitpid(c, NULL, 0) == c && ok;
    int again = epoll_wait(ep, &got, 1, 0);
    c = soon("w4");
    int next = epoll_wait(ep, &got, 1, 9000);
    ssize_t bytes = read(ino, b, sizeof b);
    ok = waitpid(c, NULL, 0) == c && ok && none == 0 && one == 1 && kind == EPOLLIN && again == 0 && next == 1 && bytes == 64;
    if (!ok) printf("       epoll: %d before, %d (%#x), %d again, %d for the next, %zd bytes\n", none, one, kind, again, next, bytes);
    check(ok, "inotify: epoll too, and edge triggered once per event");
    alarm(0);
    unlink("w1"), unlink("w2"), unlink("w3"), unlink("w4");
    close(ep), close(ino);
}

static int bound(const char *name) {
    char at[80], b[32] = "";
    snprintf(at, sizeof at, "/proc/sys/fs/inotify/%s", name);
    int f = open(at, O_RDONLY), n = f < 0 ? -1 : (int)read(f, b, sizeof b - 1);
    close(f);
    return n > 0 ? atoi(b) : -1;
}

// reads all events; how many, and the last one
static int count(struct inotify_event *last) {
    static char raw[65536] __attribute__((aligned(8)));
    int all = 0;
    for (ssize_t n; (n = read(ino, raw, sizeof raw)) > 0;)
        for (char *p = raw; p < raw + n; p += sizeof *last + ((struct inotify_event *)p)->len, all++) memcpy(last, p, sizeof *last);
    return all;
}

static void too_many(void) {
    struct inotify_event last = {0};
    int most = bound("max_queued_events"), ok = 1;
    start();
    close(file("a", O_WRONLY)), close(file("b", O_WRONLY));
    ok = inotify_add_watch(ino, ".", IN_ATTRIB) == 1;
    // (the same event twice in a row would be told once)
    for (int i = 0; i < most + 100; i++) ok &= chmod(i & 1 ? "a" : "b", 0600) == 0;
    int n = count(&last);
    check(ok && most >= 1024 && n == most + 1 && last.wd == -1 && last.mask == IN_Q_OVERFLOW, "inotify: more events than wait: as many as max_queued_events says, then IN_Q_OVERFLOW once");
    chmod("a", 0644);
    hears("1 ATTRIB a", "inotify: after that it goes on");
    unlink("a"), unlink("b");
    close(ino);
}

static void instances(void) {
    static int all[1024];
    int most = bound("max_user_instances"), n = 0;
    while (n < 1024 && (all[n] = inotify_init1(0)) >= 0) n++;
    int e = errno, again = -1;
    if (n > 0) close(all[--n]), again = inotify_init1(0);
    check(most > 0 && n > 0 && n < most && e == EMFILE && again >= 0, "inotify: one process cannot have any number of instances (EMFILE), and what it closes is free again");
    if (again >= 0) close(again);
    while (n > 0) close(all[--n]);
}

// several processes make and remove files at once
static void at_once(void) {
    static char raw[65536] __attribute__((aligned(8)));
    int next[WORKERS] = {0}, wrong = 0, left = WORKERS, st;
    ino = inotify_init1(IN_NONBLOCK);
    int ok = inotify_add_watch(ino, ".", IN_CREATE | IN_DELETE) == 1;
    for (int w = 0; w < WORKERS; w++) {
        if (fork() != 0) continue;
        for (int i = 0; i < ROUNDS; i++) {
            char name[32];
            snprintf(name, sizeof name, "w%d-%d", w, i);
            close(file(name, O_WRONLY));
            unlink(name);
        }
        _exit(0);
    }
    struct pollfd p = {ino, POLLIN, 0};
    alarm(60);
    while (left > 0 || poll(&p, 1, 0) == 1) {
        while (left > 0 && waitpid(-1, &st, WNOHANG) > 0) left--;
        if (poll(&p, 1, 20) != 1) continue;
        ssize_t n = read(ino, raw, sizeof raw);
        for (char *q = raw; n > 0 && q < raw + n; q += sizeof(struct inotify_event) + ((struct inotify_event *)q)->len) {
            struct inotify_event *e = (void *)q;
            int w = -1, i = -1;
            // worker w: made 0, removed 0, made 1 …
            if (e->len == 0 || sscanf(e->name, "w%d-%d", &w, &i) != 2 || w < 0 || w >= WORKERS) wrong++;
            else if (next[w]++ != 2 * i + (e->mask == IN_DELETE)) wrong++;
        }
    }
    alarm(0);
    for (int w = 0; w < WORKERS; w++) wrong += next[w] != 2 * ROUNDS;
    check(ok && wrong == 0, "inotify: four processes at once: every event once, in the order of each");
    close(ino);
}

// `dir`: a folder on the file system to be tried
void watched(const char *dir) {
    char own[256], back[256];
    if (!getcwd(back, sizeof back)) back[0] = 0;
    snprintf(own, sizeof own, "%s/beobachtet-%d", dir, (int)getpid());
    if (mkdir(own, 0755) != 0 || chdir(own) != 0) {
        check(0, "inotify: a folder of its own");
        return;
    }
    changes();
    on_a_tmpfs();
    who_reads();
    errors();
    not_allowed();
    reading();
    waiting();
    too_many();
    instances();
    at_once();
    check(chdir(back) == 0 && rmdir(own) == 0, "inotify: nothing is left behind");
}
