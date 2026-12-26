// fdtest, part 8: a descriptor, a mapping and a lock stand for the file that was opened, not for the path of
// the open (docs/archiv/integration/kernel-ext4.md). `fdtest datei <dir>` runs this part alone in <dir> (on a disk:
// tools/kern-test/ext4-gross.sh).
//   - flock: lies on the file (found under its new name after a rename, not on what took the old name),
//     belongs to the open description (dup, fork, close), is shared or not, waits,
//   - fcntl: record locks (fdtest-bereich.c),
//   - MAP_SHARED: stored where the file is by then, nowhere when it was removed or replaced; seen by who
//     has the file open; a file that was cut stays cut; fsync stores what a mapping changed,
//   - statfs: of the disk the file lies on now, and whether it is written (fdtest-nurlesen.c),
//   - /proc/self/fd/N: a directory leads on (`/proc/self/fd/N/name`), stat and lstat, the name after a rename,
//   - rename of a folder with what is in it: names, modes, times, links and sockets – which lie only in memory,
//     whatever disk holds the folder (`fdtest dosen <dir>` runs this alone, on a stick: stick-schreiben.sh) – go along,
//   - renameat2: "only if nothing is there" replaces nothing; what it cannot do it refuses,
//   - syncfs: of the file system of a descriptor, which must be one,
//   - getdents64: the kind of every entry; rewinddir reads again,
//   - storing and renaming at once leaves one file.
#define _GNU_SOURCE
#include "fdtest.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/vfs.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PG 4096
#define BIG (40 * PG)

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int made(const char *name, const char *text, size_t n) {
    int fd = open(name, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (fd >= 0 && write(fd, text, n) != (ssize_t)n) return close(fd), -1;
    return fd;
}

// the file `name` holds exactly `n` bytes, the first `k` of them `text`
static int is(const char *name, const char *text, size_t k, off_t n) {
    char b[64] = {0};
    struct stat st;
    int fd = open(name, O_RDONLY);
    int ok = fd >= 0 && fstat(fd, &st) == 0 && st.st_size == n && read(fd, b, k) == (ssize_t)k && !memcmp(b, text, k);
    if (fd >= 0) close(fd);
    return ok;
}

static int gone(const char *name) {
    struct stat st;
    return stat(name, &st) == -1 && errno == ENOENT;
}

// what a lock asked for through a new open of `name` answers: 0 or the error
static int lock_of(const char *name, int op) {
    int fd = open(name, O_RDONLY);
    int r = fd < 0 ? -1 : flock(fd, op | LOCK_NB) == 0 ? 0 : errno;
    if (fd >= 0) close(fd);
    return r;
}

static void on_alarm(int s) { (void)s; }

static void locks(void) {
    int a = made("sperre", "x", 1);
    check(a >= 0 && flock(a, LOCK_EX) == 0 && lock_of("sperre", LOCK_EX) == EWOULDBLOCK, "flock: another open of the same process is refused");
    check(flock(a, LOCK_EX) == 0, "flock: the same description again");
    check(rename("sperre", "umbenannt") == 0 && lock_of("umbenannt", LOCK_SH) == EWOULDBLOCK, "flock: found under the new name after a rename");
    int b = made("sperre", "y", 1);
    check(b >= 0 && lock_of("sperre", LOCK_EX) == 0, "flock: a new file at the old name is free");
    check(rename("sperre", "umbenannt") == 0 && lock_of("umbenannt", LOCK_EX) == 0, "flock: the file that replaced it is free");
    close(b);
    int c = dup(a);
    close(a);
    a = open("umbenannt", O_RDWR);
    check(flock(a, LOCK_SH) == 0 && lock_of("umbenannt", LOCK_SH) == 0 && lock_of("umbenannt", LOCK_EX) == EWOULDBLOCK, "flock: shared by several, alone by nobody then");
    close(c);
    c = dup(a);
    close(a);
    check(lock_of("umbenannt", LOCK_EX) == EWOULDBLOCK, "flock: kept while a duplicate is open");
    pid_t p = fork();
    if (p == 0) _exit(0);
    waitpid(p, NULL, 0);
    check(lock_of("umbenannt", LOCK_EX) == EWOULDBLOCK, "flock: kept when a child with a copy ends");
    close(c);
    check(lock_of("umbenannt", LOCK_EX) == 0, "flock: gone with the last descriptor");
    // waiting for it: until the holder closes, and until a signal
    a = open("umbenannt", O_RDWR);
    flock(a, LOCK_EX);
    long t = ms();
    p = fork();
    if (p == 0) {
        close(a);
        int w = open("umbenannt", O_RDWR);
        _exit(flock(w, LOCK_EX) == 0 && ms() - t >= 290 ? 0 : 1);
    }
    usleep(300000);
    close(a);
    int st = -1;
    waitpid(p, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0 && ms() - t < 1200, "flock: waits until the holder closes, and no longer");
    a = open("umbenannt", O_RDWR), b = open("umbenannt", O_RDWR);
    struct sigaction sa = {.sa_handler = on_alarm}, was;
    sigaction(SIGALRM, &sa, &was);
    flock(a, LOCK_EX);
    alarm(1);
    int r = flock(b, LOCK_EX);
    check(r == -1 && errno == EINTR, "flock: a signal ends the wait");
    sigaction(SIGALRM, &was, NULL);
    close(a), close(b);
    int d = open(".", O_RDONLY | O_DIRECTORY), e = open(".", O_RDONLY | O_DIRECTORY);
    check(flock(d, LOCK_EX | LOCK_NB) == 0 && flock(e, LOCK_EX | LOCK_NB) == -1 && errno == EWOULDBLOCK, "flock: on a directory");
    close(d);
    check(flock(e, LOCK_EX | LOCK_NB) == 0, "flock: the directory is free after the close");
    close(e);
    unlink("umbenannt"), unlink("sperre");
}

// the table of the locks is everybody's: one user cannot take every place of it (until 25.12.2026 an app could, and the
// updater, which needs one, did not run)
static void lock_shares(void) {
    int to[2], from[2], got[2] = {0, 0}, a = made("anteil", "x", 1), b = made("anderes", "x", 1);
    if (geteuid() != 0 || pipe(to) || pipe(from) || chmod(".", 0755)) return;
    pid_t p = fork();
    if (p == 0) {
        struct rlimit r = {4096, 4096};
        int n = 0, fd = -1;
        if (setrlimit(RLIMIT_NOFILE, &r) || setresuid(20077, 20077, 20077)) _exit(1);
        while (n < 3000 && (fd = open("anteil", O_RDONLY)) >= 0 && flock(fd, LOCK_SH | LOCK_NB) == 0) n++;
        got[0] = n, got[1] = fd < 0 ? 0 : errno;
        n = write(from[1], got, sizeof got) + read(to[0], &r, 1);
        _exit(0);
    }
    int ok = read(from[0], got, sizeof got) == sizeof got;
    check(ok && got[0] >= 512 && got[1] == ENOLCK, "flock: a user has a bounded number of locks");
    check(flock(b, LOCK_EX | LOCK_NB) == 0, "flock: somebody else still gets one then");
    ok = write(to[1], "x", 1);
    waitpid(p, NULL, 0);
    for (int i = 0; i < 2; i++) close(to[i]), close(from[i]);
    close(a), close(b), unlink("anteil"), unlink("anderes");
}

static char *map(int fd, size_t n, int prot, int flags) {
    char *m = mmap(NULL, n, prot, flags, fd, 0);
    return m == MAP_FAILED ? NULL : m;
}

static void mappings(void) {
    char *page = calloc(1, BIG);
    memset(page, 'a', BIG);
    // renamed: the change goes to the file under its new name, the old name does not come back
    int fd = made("abbild", page, PG);
    char *m = map(fd, PG, PROT_READ | PROT_WRITE, MAP_SHARED);
    close(fd);
    int ok = m && rename("abbild", "verlegt") == 0;
    if (m) memcpy(m, "neu", 3), munmap(m, PG);
    check(ok && gone("abbild") && is("verlegt", "neuaaa", 6, PG), "mapping: stored under the new name, the old one stays gone");
    // replaced: the new file is not written over
    fd = open("verlegt", O_RDWR);
    m = map(fd, PG, PROT_READ | PROT_WRITE, MAP_SHARED);
    int other = made("ersatz", "ganz anders", 11);
    close(other);
    ok = m && rename("ersatz", "verlegt") == 0;
    if (m) memcpy(m, "alt", 3), msync(m, PG, MS_SYNC);
    char b[8] = {0};
    check(ok && pread(fd, b, 3, 0) == 3 && !memcmp(b, "alt", 3), "mapping: the replaced file goes on for who has it open");
    if (m) munmap(m, PG);
    close(fd);
    check(is("verlegt", "ganz anders", 11, 11), "mapping: the file that took the name is left alone");
    // removed: it stays gone
    fd = made("weg", page, PG);
    m = map(fd, PG, PROT_READ | PROT_WRITE, MAP_SHARED);
    ok = m && unlink("weg") == 0;
    if (m) m[0] = 'z', munmap(m, PG);
    check(ok && gone("weg") && pread(fd, b, 1, 0) == 1 && b[0] == 'z', "mapping: a removed file does not come back");
    close(fd);
    // who has the file open sees what somebody else's mapping changed, after that mapping is gone, too
    fd = made("geteilt", page, PG);
    int reader = open("geteilt", O_RDONLY);
    pid_t p = fork();
    if (p == 0) {
        int own = open("geteilt", O_RDWR);
        char *w = map(own, PG, PROT_READ | PROT_WRITE, MAP_SHARED);
        close(own);
        if (!w) _exit(1);
        memcpy(w, "kind", 4);
        _exit(munmap(w, PG) == 0 ? 0 : 1);
    }
    int st = -1;
    waitpid(p, &st, 0);
    usleep(20000);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0 && pread(reader, b, 4, 0) == 4 && !memcmp(b, "kind", 4), "mapping: a reader sees what another process changed");
    close(reader), close(fd);
    // cut while it is mapped: it stays cut
    fd = made("gekuerzt", page, 3 * PG);
    m = map(fd, 3 * PG, PROT_READ | PROT_WRITE, MAP_SHARED);
    ok = m && ftruncate(fd, 100) == 0;
    struct stat s;
    if (m) m[1] = 'k', munmap(m, 3 * PG);
    ok = ok && fstat(fd, &s) == 0 && s.st_size == 100;
    close(fd);
    check(ok && is("gekuerzt", "aka", 3, 100), "mapping: a file cut meanwhile stays cut");
    // a private mapping: rewriting the file shorter shows nobody the old rest
    fd = made("privat", page, BIG);
    m = map(fd, BIG, PROT_READ, MAP_PRIVATE);
    int w = open("privat", O_WRONLY | O_TRUNC);
    ok = m && write(w, "kurz", 4) == 4;
    close(w);
    check(ok && is("privat", "kurz", 4, 4), "mapping: a file rewritten while it is mapped privately has its new bytes only");
    if (m) munmap(m, BIG);
    close(fd);
    check(is("privat", "kurz", 4, 4), "mapping: and keeps them");
    // private while somebody has it mapped shared: what that mapping holds now
    fd = made("beides", page, BIG);
    m = map(fd, BIG, PROT_READ | PROT_WRITE, MAP_SHARED);
    if (m) memcpy(m, "jetzt", 5);
    char *q = map(fd, BIG, PROT_READ, MAP_PRIVATE), *r = map(fd, BIG, PROT_READ | PROT_WRITE, MAP_PRIVATE);
    check(m && q && r && !memcmp(q, "jetzt", 5) && !memcmp(r, "jetzt", 5), "mapping: a private one sees the shared one's bytes");
    if (r) r[0] = 'X';
    check(r && m[0] == 'j', "mapping: and keeps its own changes");
    if (m) munmap(m, BIG);
    if (q) munmap(q, BIG);
    if (r) munmap(r, BIG);
    close(fd);
    free(page);
    static const char *const names[] = {"abbild", "verlegt", "ersatz", "weg", "geteilt", "gekuerzt", "privat", "beides"};
    for (unsigned i = 0; i < sizeof names / sizeof *names; i++) unlink(names[i]);
}

static void file_systems(const char *dir) {
    struct statfs a, b;
    char here[256];
    snprintf(here, sizeof here, "%s/platz", dir);
    unlink("/tmp/fdtest-platz");
    int fd = made("/tmp/fdtest-platz", "x", 1);
    // (Linux moves nothing to another file system: EXDEV)
    if (rename("/tmp/fdtest-platz", here) == 0)
        check(fstatfs(fd, &a) == 0 && statfs(here, &b) == 0 && a.f_blocks == b.f_blocks && a.f_type == b.f_type, "fstatfs: the disk the file lies on now");
    close(fd);
    unlink(here), unlink("/tmp/fdtest-platz");
    check(statfs("gibt-es-nicht", &a) == -1 && errno == ENOENT, "statfs of a name that is not there: ENOENT");
    check(fstatfs(999, &a) == -1 && errno == EBADF, "fstatfs of a closed number: EBADF");
}

/* the number an entry has in its directory's list */
static ino_t listed(const char *dir, const char *name) {
    DIR *d = opendir(dir);
    ino_t n = 0;
    for (struct dirent *e; d && (e = readdir(d));)
        if (!strcmp(e->d_name, name))
            n = e->d_ino;
    if (d)
        closedir(d);
    return n;
}

/* st_ino is the file's own: it goes along with a rename, and nobody who comes to the old name has it */
static void numbers(void) {
    struct stat a, b, c;
    int fd = made("nummer", "a", 1);
    check(fstat(fd, &a) == 0 && rename("nummer", "nummer-neu") == 0 && fstat(fd, &b) == 0 && stat("nummer-neu", &c) == 0 && a.st_ino == b.st_ino && a.st_ino == c.st_ino, "st_ino: the same after a rename");
    int other = made("nummer", "b", 1);
    check(fstat(other, &b) == 0 && a.st_ino != b.st_ino, "st_ino: a new file at the old name has another");
    check(rename("nummer", "nummer-neu") == 0 && stat("nummer-neu", &c) == 0 && b.st_ino == c.st_ino, "st_ino: a file that replaces another keeps its own");
    close(fd), close(other), unlink("nummer-neu");
    mkdir("nr", 0755), mkdir("nr/tief", 0755);
    close(made("nr/tief/datei", "x", 1));
    check(stat("nr", &a) == 0 && stat("nr/tief/datei", &b) == 0 && rename("nr", "nr-neu") == 0 && stat("nr-neu", &c) == 0 && a.st_ino == c.st_ino, "st_ino of a directory: the same after a rename");
    check(stat("nr-neu/tief/datei", &c) == 0 && b.st_ino == c.st_ino, "st_ino of what is in it too");
    check(listed("nr-neu/tief", "datei") == c.st_ino && stat("nr-neu", &a) == 0 && listed("nr-neu/tief", "..") == a.st_ino, "d_ino: what stat says");
    unlink("nr-neu/tief/datei"), rmdir("nr-neu/tief"), rmdir("nr-neu");
}

// nothing is made below a folder that is not there, nor below a file (in memory a folder was, and the missing one was
// there as long as it; 25.12.2026)
static void nowhere(void) {
    check(mkdir("fehlt/neu", 0755) == -1 && errno == ENOENT && gone("fehlt"), "mkdir below a missing folder: ENOENT, and neither is there");
    check(open("fehlt/neu", O_WRONLY | O_CREAT, 0644) == -1 && errno == ENOENT, "a file below a missing folder: ENOENT");
    close(made("keiner", "x", 1));
    check(mkdir("keiner/neu", 0755) == -1 && errno == ENOTDIR, "mkdir below a file: ENOTDIR");
    unlink("keiner");
}

static const char *fd_path(int fd, const char *rest) {
    static char b[4][96];
    static int next;
    char *p = b[next++ % 4];
    snprintf(p, sizeof b[0], "/proc/self/fd/%d%s", fd, rest);
    return p;
}

static void through_proc(const char *dir) {
    char b[300] = {0}, want[300];
    struct stat s, t;
    mkdir("ordner", 0755), mkdir("ordner/tief", 0755);
    close(made("ordner/tief/datei", "inhalt", 6));
    int d = open("ordner", O_RDONLY | O_DIRECTORY), f = open("ordner/tief/datei", O_RDONLY);
    check(is(fd_path(d, "/tief/datei"), "inhalt", 6, 6), "/proc/self/fd/N/name: a file below an open directory");
    check(is(fd_path(d, "/tief/../../ordner/tief/datei"), "inhalt", 6, 6), "/proc/self/fd/N/..: from that directory on");
    close(made(fd_path(d, "/neu"), "n", 1));
    check(is("ordner/neu", "n", 1, 1) && unlink(fd_path(d, "/neu")) == 0 && gone("ordner/neu"), "/proc/self/fd/N/name: made and removed there");
    check(open(fd_path(f, "/x"), O_RDONLY) == -1 && errno == ENOTDIR, "/proc/self/fd/N/name of a file: ENOTDIR");
    check(open(fd_path(999, "/x"), O_RDONLY) == -1 && errno == ENOENT, "/proc/self/fd/N/name of a closed number: ENOENT");
    int e = open(fd_path(d, ""), O_RDONLY | O_DIRECTORY);
    int g = openat(e, "tief/datei", O_RDONLY);
    check(e >= 0 && g >= 0, "a directory opened again leads on");
    close(g);
    check(fstat(f, &s) == 0 && stat(fd_path(f, ""), &t) == 0 && s.st_ino == t.st_ino && s.st_dev == t.st_dev, "stat of /proc/self/fd/N: the file");
    check(lstat(fd_path(f, ""), &t) == 0 && S_ISLNK(t.st_mode) && lstat("/proc/self/exe", &t) == 0 && S_ISLNK(t.st_mode), "lstat of /proc/self/fd/N: a link");
    check(rename("ordner", "umzug") == 0, "the directory is renamed");
    g = openat(d, "tief/datei", O_RDONLY);
    check(g >= 0 && fstat(g, &t) == 0 && s.st_ino == t.st_ino, "openat goes on in the renamed directory");
    close(g);
    check(fstat(d, &s) == 0 && stat("umzug", &t) == 0 && s.st_ino == t.st_ino && s.st_mode == t.st_mode, "fstat of the renamed directory: the entry it is now");
    ssize_t n = readlink(fd_path(f, ""), b, sizeof b - 1);
    snprintf(want, sizeof want, "%s/umzug/tief/datei", dir);
    check(n > 0 && !strcmp(b, want), "readlink of /proc/self/fd/N: the name it has now");
    unlink("umzug/tief/datei");
    memset(b, 0, sizeof b);
    n = readlink(fd_path(f, ""), b, sizeof b - 1);
    strcat(want, " (deleted)");
    check(n > 0 && !strcmp(b, want), "readlink of /proc/self/fd/N: removed");
    // O_TRUNC through the link empties the file
    int o = made("leeren", "voll", 4);
    int l = open(fd_path(o, ""), O_WRONLY | O_TRUNC);
    check(l >= 0 && fstat(o, &s) == 0 && s.st_size == 0, "O_TRUNC through /proc/self/fd/N");
    close(l), close(o), close(d), close(e), close(f);
    unlink("leeren"), rmdir("umzug/tief"), rmdir("umzug");
}

// the kind `getdents64` gives for `name` in `at`: 0 unknown, -1 not listed
static int kind(const char *at, const char *name) {
    DIR *d = opendir(at);
    int k = -1;
    for (struct dirent *e; d && (e = readdir(d));)
        if (!strcmp(e->d_name, name)) k = e->d_type;
    if (d) closedir(d);
    return k;
}

static void kinds(void) {
    mkdir("arten", 0755), mkdir("arten/ordner", 0755);
    close(made("arten/datei", "x", 1)), close(made("arten/leer", "", 0));
    int link = symlink("datei", "arten/zeiger") == 0;
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un a = {.sun_family = AF_UNIX, .sun_path = "arten/dose"};
    int bound = bind(s, (void *)&a, sizeof a) == 0;
    check(kind("arten", "datei") == DT_REG && kind("arten", "leer") == DT_REG && kind("arten", "ordner") == DT_DIR && kind("arten", ".") == DT_DIR, "getdents: files and directories");
    // (outside a cell Ultar makes no symbolic links on a disk or in /tmp: EPERM)
    if (link) check(kind("arten", "zeiger") == DT_LNK, "getdents: a link is a link");
    check(!bound || kind("arten", "dose") == DT_SOCK, "getdents: a socket is a socket");
    check(kind("/dev", "null") == DT_CHR && kind("/proc", "self") == DT_LNK && kind("/proc/self", "exe") == DT_LNK && kind("/proc/self/fd", "0") == DT_LNK, "getdents: device nodes and the links of /proc");
    // rewinddir reads the directory as it is then
    DIR *d = opendir("arten");
    int n = 0, m = 0;
    while (d && readdir(d)) n++;
    unlink("arten/leer");
    if (d) rewinddir(d);
    while (d && readdir(d)) m++;
    check(d && m == n - 1, "rewinddir: the directory as it is now");
    if (d) closedir(d);
    close(s);
    unlink("arten/datei"), unlink("arten/zeiger"), unlink("arten/dose"), rmdir("arten/ordner"), rmdir("arten");
}

static int listening(const char *name) {
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    strcpy(a.sun_path, name);
    return s >= 0 && bind(s, (void *)&a, sizeof a) == 0 && listen(s, 1) == 0 ? s : (close(s), -1);
}

static int reached(const char *name) {
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    strcpy(a.sun_path, name);
    int ok = connect(s, (void *)&a, sizeof a) == 0;
    close(s);
    return ok;
}

// `name` itself is a node of this kind
static int is_node(const char *name, mode_t kind) {
    struct stat st;
    return lstat(name, &st) == 0 && (st.st_mode & S_IFMT) == kind;
}

// A folder with sockets in it – one that listens, one whose program is gone – and a pipe (the Ultar kernel makes none
// yet) is renamed like any other; `disk`: where a name may not be too long. (Until 25.12.2026 this was EXDEV on a disk:
// the office app had left a socket among its data, and no second person could sign in, G1.)
static void sockets_move(int disk) {
    struct stat a, b;
    char lang[300] = {0};
    memset(lang, 'n', sizeof lang - 1);
    mkdir("laden", 0755), mkdir("laden/tief", 0755), mkdir("ziel", 0755), mkdir("nur", 0755);
    close(made("laden/tief/datei", "inhalt", 6));
    int s = listening("laden/tief/dose"), t = listening("nur/dose"), p = mkfifo("laden/rohr", 0600) == 0;
    close(listening("laden/rest"));
    check(s >= 0 && t >= 0 && chmod("laden/tief/dose", 0620) == 0 && stat("laden/tief/dose", &a) == 0, "sockets in a folder");
    usleep(2100000);
    if (disk) check(rename("laden", lang) == -1 && (errno == ENAMETOOLONG || errno == EINVAL) && reached("laden/tief/dose") && is_node("laden/rest", S_IFSOCK), "a name the disk refuses: the folder stays, with its sockets");
    check(rename("laden", "ziel/umzug") == 0 && gone("laden") && is("ziel/umzug/tief/datei", "inhalt", 6, 6), "a folder with sockets in it is renamed");
    check(reached("ziel/umzug/tief/dose") && !reached("laden/tief/dose"), "who listens there is reached at the new place, not at the old one");
    check(stat("ziel/umzug/tief/dose", &b) == 0 && S_ISSOCK(b.st_mode) && (b.st_mode & 0777) == 0620 && b.st_mtime == a.st_mtime, "a socket keeps its mode and time");
    check(is_node("ziel/umzug/rest", S_IFSOCK) && (!p || is_node("ziel/umzug/rohr", S_IFIFO)), "what an ended program left behind went along");
    check(kind("ziel/umzug", "rest") == DT_SOCK && kind("ziel/umzug", "tief") == DT_DIR, "and is listed there");
    check(rename("nur", "ziel/nur") == 0 && gone("nur") && reached("ziel/nur/dose"), "a folder with nothing but a socket in it");
    check(mkdir("laden", 0755) == 0 && kind("laden", "tief") == -1 && kind("laden", "rest") == -1, "a new folder at the old name is empty");
    close(s), close(t);
    unlink("ziel/umzug/tief/datei"), unlink("ziel/umzug/tief/dose"), rmdir("ziel/umzug/tief"), unlink("ziel/umzug/rest"), unlink("ziel/umzug/rohr");
    unlink("ziel/nur/dose"), rmdir("ziel/nur"), rmdir("laden");
    check(rmdir("ziel/umzug") == 0 && rmdir("ziel") == 0, "removed one by one, nothing is left");
}

// The memory the sockets of a folder take is counted under their names: it is given back with them also after the folder
// got another name (22 blocks for these; what else the machine does with its memory meanwhile stays below 8).
static void sockets_counted(void) {
    char name[120];
    struct statfs a, b;
    int left = 0;
    statfs("/tmp", &a), mkdir("viele", 0755);
    for (int i = 0; i < 400; i++) snprintf(name, sizeof name, "viele/%03d-%080d", i, i), close(listening(name));
    check(rename("viele", "umgezogen") == 0, "a folder with 400 sockets in it is renamed");
    for (int i = 0; i < 400; i++) snprintf(name, sizeof name, "umgezogen/%03d-%080d", i, i), left += unlink(name) != 0;
    left += rmdir("umgezogen") != 0, statfs("/tmp", &b);
    check(!left && labs((long)a.f_bfree - (long)b.f_bfree) < 8, "they are removed there, and their memory is free again");
}

void sockets_in(const char *dir) {
    if (chdir(dir) != 0) return check(0, "the working directory of the sockets");
    sockets_move(1);
    sockets_counted();
}

// a folder with entries is renamed within its file system; `memory`: with a link (here no disk holds one)
static void folder_moves(int memory) {
    struct stat a, b;
    mkdir("alt", 0750), mkdir("alt/tief", 0700), mkdir("voll", 0755), mkdir("leer", 0755);
    close(made("alt/tief/datei", "inhalt", 6)), close(made("voll/x", "x", 1)), close(made("alten", "n", 1));
    chmod("alt/tief/datei", 0640);
    int l = memory && symlink("datei", "alt/tief/zeiger") == 0;
    stat("alt/tief/datei", &a);
    usleep(1100000);
    check(rename("alt", "voll") == -1 && errno == ENOTEMPTY, "a folder onto one with entries: ENOTEMPTY");
    check(rename("alt", "alt/tief/alt") == -1 && errno == EINVAL, "a folder into itself: EINVAL");
    check(rename("alt", "fehlt/neu") == -1 && errno == ENOENT, "a folder into a missing one: ENOENT");
    check(rename("alt", "alten") == -1 && errno == ENOTDIR, "a folder onto a file: ENOTDIR");
    check(rename("alt", "leer") == 0 && gone("alt") && gone("alt/tief/datei"), "a folder onto an empty one: it takes its place");
    check(is("leer/tief/datei", "inhalt", 6, 6) && stat("leer/tief/datei", &b) == 0 && b.st_mode == a.st_mode && b.st_mtime == a.st_mtime, "what is in it has its bytes, mode and time");
    check(stat("leer", &b) == 0 && (b.st_mode & 0777) == 0750 && stat("leer/tief", &b) == 0 && (b.st_mode & 0777) == 0700, "the folders keep their modes");
    check(is("alten", "n", 1, 1), "a name that only begins alike stays");
    if (l) check(readlink("leer/tief/zeiger", (char[64]){0}, 63) == 5 && is("leer/tief/zeiger", "inhalt", 6, 6), "a link went along");
    mkdir("alt", 0755);
    check(kind("alt", "tief") == -1 && kind("leer", "tief") == DT_DIR, "a new folder at the old name is empty");
    unlink("leer/tief/datei"), unlink("leer/tief/zeiger"), rmdir("leer/tief"), rmdir("leer"), rmdir("alt");
    unlink("voll/x"), rmdir("voll"), unlink("alten");
}

// a rename that may not replace anything (renameat2, RENAME_NOREPLACE), and wishes nobody here can fulfil
static void replaces_nothing(void) {
    close(made("meins", "neu", 3)), close(made("deins", "alt", 3)), mkdir("fach", 0755);
    int l = symlink("nirgends", "zeiger") == 0;
    const char *taken[] = {"deins", "fach", "zeiger"};
    int kept = 1;
    for (int i = 0; i < 2 + l; i++) kept = kept && renameat2(AT_FDCWD, "meins", AT_FDCWD, taken[i], RENAME_NOREPLACE) == -1 && errno == EEXIST;
    check(kept && is("deins", "alt", 3, 3) && is("meins", "neu", 3, 3), "renameat2 that may replace nothing: EEXIST, both files stay");
    check(renameat2(AT_FDCWD, "fehlt", AT_FDCWD, "deins", RENAME_NOREPLACE) == -1 && errno == ENOENT, "a name that is not there: ENOENT");
    int r = renameat2(AT_FDCWD, "meins", AT_FDCWD, "deins", 1 << 5) == -1 && errno == EINVAL;
    check(r && is("deins", "alt", 3, 3), "a wish it does not know: EINVAL, nothing is replaced");
    check(renameat2(AT_FDCWD, "meins", AT_FDCWD, "frei", RENAME_NOREPLACE) == 0 && gone("meins") && is("frei", "neu", 3, 3), "to a name that is free: moved");
    int dir = open(".", O_RDONLY | O_DIRECTORY);
    check(syncfs(dir) == 0 && close(dir) == 0 && syncfs(dir) == -1 && errno == EBADF, "syncfs of a folder; of no descriptor: EBADF");
    unlink("frei"), unlink("deins"), unlink("zeiger"), rmdir("fach");
}

static volatile int storing;
static void *store(void *arg) {
    int fd = *(int *)arg;
    for (int i = 0; storing; i++) {
        char t[16];
        snprintf(t, sizeof t, "%08d", i % 100000000);
        if (pwrite(fd, t, 8, 0) != 8 || fsync(fd) != 0) return arg;
    }
    return NULL;
}

// one thread stores the file while the other renames it to and fro: there is one file all the time
static void at_once(void) {
    int fd = made("hin", "--------", 8), twice = 0, lost = 0;
    pthread_t t;
    storing = 1;
    pthread_create(&t, NULL, store, &fd);
    for (long end = ms() + 1500; ms() < end;) {
        lost += rename("hin", "her") != 0;
        twice += !gone("hin");
        lost += rename("her", "hin") != 0;
        twice += !gone("her");
    }
    storing = 0;
    void *bad = &fd;
    pthread_join(t, &bad);
    char mine[9] = {0}, its[9] = {0};
    int other = open("hin", O_RDONLY);
    check(!twice && !lost && !bad, "stored while it is renamed: one file, at one name");
    check(fsync(fd) == 0 && pread(fd, mine, 8, 0) == 8 && pread(other, its, 8, 0) == 8 && !strcmp(mine, its), "and what was stored last is in it");
    close(fd), close(other);
    unlink("hin"), unlink("her");
}

void files(const char *dir) {
    if (chdir(dir) != 0) return check(0, "the working directory of part 8");
    locks();
    lock_shares();
    record_locks();
    mappings();
    file_systems(dir);
    writable_place(dir);
    nowhere();
    numbers();
    through_proc(dir);
    kinds();
    folder_moves(!strncmp(dir, "/tmp", 4));
    sockets_move(strncmp(dir, "/tmp", 4) != 0);
    sockets_counted();
    replaces_nothing();
    at_once();
}
