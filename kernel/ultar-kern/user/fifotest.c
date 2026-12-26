/* fifotest: named pipes (kernel fifo.rs) – mkfifo and mknod, who opens an end waits for the other one, O_NONBLOCK, O_RDWR,
 * what poll says before the first writer and after the last, EPIPE, a signal during the wait, renaming and removing one that
 * is open; and a Unix socket that is bound: refused until it listens, reached under its new name after a rename.
 * Holds on Linux too (as a user: the nodes of devices are refused there only then). fifotest [folder] */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <sys/time.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fails;

static void check(const char *name, int ok) {
    int e = errno;
    printf("%s %s", ok ? "ok    " : "FEHLER", name);
    if (!ok) printf(" (errno %d)", e), fails++;
    printf("\n");
    fflush(stdout);
}

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void rest(long n) {
    struct timespec t = {n / 1000, n % 1000 * 1000000};
    while (nanosleep(&t, &t) < 0 && errno == EINTR) {}
}

/* what poll says of fd now */
static int seen(int fd, int events) {
    struct pollfd p = {fd, events, 0};
    return poll(&p, 1, 0) < 0 ? -1 : p.revents;
}

/* and select */
static int readable(int fd) {
    struct timeval none = {0, 0};
    fd_set f;
    FD_ZERO(&f);
    FD_SET(fd, &f);
    return select(fd + 1, &f, NULL, NULL, &none) == 1;
}

static int reads(int fd, const char *want) {
    char b[64] = {0};
    ssize_t n = read(fd, b, sizeof b - 1);
    return n == (ssize_t)strlen(want) && memcmp(b, want, n) == 0;
}

static int over(pid_t child) {
    int how = -1;
    return waitpid(child, &how, 0) == child && how == 0;
}

static void entries(void) {
    struct stat s;
    umask(027);
    check("mkfifo", mkfifo("rohr", 0666) == 0 && lstat("rohr", &s) == 0 && S_ISFIFO(s.st_mode) && (s.st_mode & 0777) == 0640 && s.st_size == 0);
    umask(022);
    check("a name that is taken", mkfifo("rohr", 0600) < 0 && errno == EEXIST);
    check("no folder there", mkfifo("fehlt/rohr", 0600) < 0 && errno == ENOENT);
    check("mknod of a file", mknod("datei", S_IFREG | 0600, 0) == 0 && stat("datei", &s) == 0 && S_ISREG(s.st_mode) && s.st_size == 0);
    check("mknod of a device is refused", mknod("geraet", S_IFCHR | 0600, makedev(1, 3)) < 0 && errno == EPERM);
    check("open with O_CREAT | O_EXCL", open("rohr", O_RDWR | O_CREAT | O_EXCL, 0600) < 0 && errno == EEXIST);
    int kind = -1;
    DIR *d = opendir(".");
    for (struct dirent *e; d && (e = readdir(d));) if (!strcmp(e->d_name, "rohr")) kind = e->d_type;
    if (d) closedir(d);
    check("the folder says what it is", kind == DT_FIFO);
}

/* one side waits until the other comes, 80 ms later */
static void waiting(int first, int second, const char *name) {
    pid_t child = fork();
    if (child == 0) {
        rest(80);
        int fd = open("rohr", second);
        _exit(fd < 0 || (second == O_WRONLY ? write(fd, "hallo", 5) != 5 : !reads(fd, "hallo")));
    }
    long from = ms();
    int fd = open("rohr", first);
    long took = ms() - from;
    char what[96];
    snprintf(what, sizeof what, "%s waits for the other side", name);
    check(what, fd >= 0 && took >= 60 && took < 5000);
    int ok = first == O_RDONLY ? reads(fd, "hallo") && over(child) && reads(fd, "") : write(fd, "hallo", 5) == 5 && over(child);
    snprintf(what, sizeof what, "%s: the bytes arrive, then the end", name);
    check(what, ok);
    close(fd);
}

static void at_once(void) {
    int place = open("rohr", O_PATH);
    char c;
    check("who only has its place holds no end", place >= 0 && open("rohr", O_WRONLY | O_NONBLOCK) < 0 && errno == ENXIO && read(place, &c, 1) < 0 && errno == EBADF);
    close(place);
    int r = open("rohr", O_RDONLY | O_NONBLOCK);
    check("a reader that does not wait", r >= 0 && reads(r, ""));
    check("poll before the first writer", seen(r, POLLIN) == 0 && !readable(r));
    int w = open("rohr", O_WRONLY | O_NONBLOCK);
    check("a writer that finds the reader", w >= 0 && seen(w, POLLOUT) == POLLOUT && read(r, &c, 1) < 0 && errno == EAGAIN);
    check("the reader hears it", write(w, "ab", 2) == 2 && seen(r, POLLIN) == POLLIN && reads(r, "ab"));
    close(w);
    check("poll after the last writer", seen(r, POLLIN) == POLLHUP && readable(r) && reads(r, ""));
    w = open("rohr", O_WRONLY);
    check("the next writer", w >= 0 && seen(r, POLLIN) == 0);
    close(r);
    check("the last reader is gone", write(w, "x", 1) < 0 && errno == EPIPE && seen(w, POLLOUT) & POLLERR);
    r = open("rohr", O_RDONLY);
    check("the next reader", r >= 0 && write(w, "neu", 3) == 3 && reads(r, "neu"));
    check("no place in a pipe", lseek(r, 0, SEEK_SET) < 0 && errno == ESPIPE);
    close(r);
    close(w);
    int both = open("rohr", O_RDWR);
    check("both ends at once do not wait", both >= 0 && write(both, "selbst", 6) == 6 && reads(both, "selbst"));
    check("what nobody read", write(both, "weg", 3) == 3 && close(both) == 0);
    r = open("rohr", O_RDONLY | O_NONBLOCK);
    check("is gone with the last who had it open", reads(r, ""));
    close(r);
}

static volatile sig_atomic_t rang;

static void ring(int s) {
    (void)s;
    rang++;
}

static void interrupted(void) {
    struct sigaction a = {.sa_handler = ring};
    sigaction(SIGALRM, &a, NULL);
    struct itimerval soon = {{0, 0}, {0, 50000}};
    setitimer(ITIMER_REAL, &soon, NULL);
    check("a signal ends the wait", open("rohr", O_RDONLY) < 0 && errno == EINTR && rang == 1);
    check("and leaves no reader behind", open("rohr", O_WRONLY | O_NONBLOCK) < 0 && errno == ENXIO);
    a.sa_flags = SA_RESTART;
    sigaction(SIGALRM, &a, NULL);
    pid_t child = fork();
    if (child == 0) {
        rest(150);
        int fd = open("rohr", O_WRONLY);
        _exit(fd < 0 || write(fd, "spaet", 5) != 5);
    }
    setitimer(ITIMER_REAL, &soon, NULL);
    int r = open("rohr", O_RDONLY);
    check("with SA_RESTART it goes on", r >= 0 && rang == 2 && reads(r, "spaet") && over(child));
    close(r);
}

static void other_name(void) {
    int both = open("rohr", O_RDWR | O_NONBLOCK);
    check("renamed while it is open", rename("rohr", "umbenannt") == 0 && open("rohr", O_RDONLY | O_NONBLOCK) < 0 && errno == ENOENT);
    int w = open("umbenannt", O_WRONLY | O_NONBLOCK);
    check("it is the same pipe", w >= 0 && write(w, "da", 2) == 2 && reads(both, "da"));
    close(w);
    char at[256], link[64];
    snprintf(link, sizeof link, "/proc/self/fd/%d", both);
    ssize_t n = readlink(link, at, sizeof at - 1);
    at[n > 0 ? n : 0] = 0;
    check("its descriptor names it", n > 9 && !strcmp(at + n - 10, "/umbenannt"));
    check("another one under the name of a removed one", unlink("umbenannt") == 0 && mkfifo("umbenannt", 0600) == 0
          && open("umbenannt", O_WRONLY | O_NONBLOCK) < 0 && errno == ENXIO);
    close(both);
    unlink("umbenannt");
}

static struct sockaddr_un address(const char *path) {
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    snprintf(a.sun_path, sizeof a.sun_path, "%s", path);
    return a;
}

static int joins(const char *path) {
    struct sockaddr_un a = address(path);
    int s = socket(AF_UNIX, SOCK_STREAM, 0), ok = connect(s, (struct sockaddr *)&a, sizeof a) == 0, e = errno;
    close(s);
    errno = e;
    return ok;
}

static void bound_socket(void) {
    struct sockaddr_un a = address("dose"), named = {0};
    struct stat s;
    socklen_t n = sizeof named;
    int own = socket(AF_UNIX, SOCK_STREAM, 0);
    check("a socket is bound", bind(own, (struct sockaddr *)&a, sizeof a) == 0 && stat("dose", &s) == 0 && S_ISSOCK(s.st_mode));
    check("nobody comes in before it listens", !joins("dose") && errno == ECONNREFUSED);
    check("it is renamed", rename("dose", "neu") == 0 && listen(own, 4) == 0 && !joins("dose") && errno == ENOENT);
    check("and reached under the new name", joins("neu"));
    check("its own name stays the first", getsockname(own, (struct sockaddr *)&named, &n) == 0 && named.sun_family == AF_UNIX && !strcmp(named.sun_path, "dose"));
    close(own);
    check("closed: refused", !joins("neu") && errno == ECONNREFUSED);
    unlink("neu");
}

int main(int argc, char **argv) {
    char at[256];
    snprintf(at, sizeof at, "%s/fifotest-%d", argc > 1 ? argv[1] : "/tmp", (int)getpid());
    if (mkdir(at, 0755) < 0 || chdir(at) < 0) return perror(at), 2;
    signal(SIGPIPE, SIG_IGN);
    entries();
    waiting(O_RDONLY, O_WRONLY, "a reader");
    waiting(O_WRONLY, O_RDONLY, "a writer");
    at_once();
    interrupted();
    other_name();
    bound_socket();
    unlink("datei");
    check("the folder is empty again", chdir("/") == 0 && rmdir(at) == 0);
    printf(fails ? "FIFOTEST: %d FEHLER\n" : "FIFOTEST: ALLES OK\n", fails);
    return fails != 0;
}
