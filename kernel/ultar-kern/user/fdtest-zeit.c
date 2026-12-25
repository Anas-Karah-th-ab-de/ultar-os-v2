// fdtest, part 12: the times of files and folders (docs/technik/kern.md). `fdtest datei <dir>` runs it in <dir> too
// (on a disk: tools/kern-test/ext4-gross.sh), `fdtest zeit <dir>` alone, `fdtest zeit-merken|zeit-pruefen <dir>`
// across a restart (tools/kern-test/ext4-durable.sh, stick-schreiben.sh).
//   - utimensat, futimens, futimesat, utimes, utime: to the nanosecond, one kept, now, before 1970; the file's own
//     change is now; what no clock says is refused,
//   - a time given while the file is open and written is there after it is closed (so do cp, tar and a restore); what
//     is written later has a time of its own; the same of what a mapping changed before and after,
//   - it goes along with a rename; a link has times of its own,
//   - a folder is of the time a name in it was last made, renamed or removed – or of the one it was given,
//   - who may: the owner any time, who may write the file "now", nobody on a mount that is only read.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <utime.h>

// 2011-03-04 05:06:07.890123457
#define THEN 1299215167L
#define PART 890123457L
#define OTHER_USER 4242
#define PR_ULTAR_RIGHTS_DROP 0x554c5201

static int give(const char *name, long as, long an, long ms, long mn, int flags) {
    struct timespec t[2] = {{as, an}, {ms, mn}};
    return utimensat(AT_FDCWD, name, t, flags);
}

// both times of `name` are those of the constants above
static int old(const char *name) { return give(name, THEN, PART, THEN, PART, 0) == 0; }

static struct stat at(const char *name) {
    struct stat s;
    memset(&s, 0, sizeof s);
    lstat(name, &s);
    return s;
}

static int is(struct timespec t, long s, long n) { return t.tv_sec == s && t.tv_nsec == n; }
static int still_old(const char *name) { return is(at(name).st_mtim, THEN, PART); }

// `t` is of the last seconds
static int recent(struct timespec t) {
    struct timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    long ms = (now.tv_sec - t.tv_sec) * 1000 + (now.tv_nsec - t.tv_nsec) / 1000000;
    return ms > -50 && ms < 20000;
}
static int fresh(const char *name) { return recent(at(name).st_mtim); }

static int made(const char *name, const char *text) {
    int fd = open(name, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (fd >= 0 && write(fd, text, strlen(text)) != (ssize_t)strlen(text)) return close(fd), -1;
    return fd;
}

static void calls(void) {
    close(made("z", "eins"));
    struct stat s = at("z");
    check(recent(s.st_atim) && recent(s.st_mtim) && recent(s.st_ctim), "a new file is of now");
    check(give("z", THEN, PART, THEN + 1, PART + 1, 0) == 0, "utimensat");
    s = at("z");
    check(is(s.st_atim, THEN, PART) && is(s.st_mtim, THEN + 1, PART + 1) && recent(s.st_ctim), "both times to the nanosecond; the file's own change is now");
    check(give("z", 0, UTIME_OMIT, -2, 500000000, 0) == 0, "utimensat with one time kept");
    s = at("z");
    check(is(s.st_atim, THEN, PART) && is(s.st_mtim, -2, 500000000), "it is, and the other lies before 1970");
    s = give("z", 0, UTIME_NOW, 0, UTIME_OMIT, 0) == 0 ? at("z") : s;
    check(recent(s.st_atim) && is(s.st_mtim, -2, 500000000), "one time is now, the other kept");
    check(old("z") && utimensat(AT_FDCWD, "z", NULL, 0) == 0 && fresh("z") && recent(at("z").st_atim), "no times at all: now");
    // (the C library makes utimensat of these)
    struct timeval v[2] = {{THEN, 250000}, {THEN + 2, 750001}};
    check(syscall(SYS_utimes, "z", v) == 0 && is(at("z").st_atim, THEN, 250000000) && is(at("z").st_mtim, THEN + 2, 750001000), "utimes: microseconds");
    v[1].tv_usec = 5;
    check(syscall(SYS_futimesat, AT_FDCWD, "z", v) == 0 && is(at("z").st_mtim, THEN + 2, 5000), "futimesat");
    struct utimbuf u = {THEN + 5, THEN + 6};
    check(syscall(SYS_utime, "z", &u) == 0 && is(at("z").st_atim, THEN + 5, 0) && is(at("z").st_mtim, THEN + 6, 0), "utime: seconds");
    check(old("z") && syscall(SYS_utime, "z", NULL) == 0 && fresh("z"), "utime without times: now");

    old("z");
    check(give("z", THEN, 1000000000, THEN, 0, 0) == -1 && errno == EINVAL && give("z", THEN, 0, THEN, -1, 0) == -1 && errno == EINVAL, "a second has no 1000000000th nanosecond: EINVAL");
    v[0].tv_usec = 1000000;
    check(syscall(SYS_utimes, "z", v) == -1 && errno == EINVAL, "nor a 1000000th microsecond");
    check(syscall(SYS_utimensat, AT_FDCWD, "z", (void *)8, 0) == -1 && errno == EFAULT, "times that cannot be read: EFAULT");
    check(utimensat(AT_FDCWD, "z", NULL, 0x40000) == -1 && errno == EINVAL, "a flag nobody knows: EINVAL");
    check(old("fehlt") == 0 && errno == ENOENT, "a name that is not there: ENOENT");
    check(futimens(999, NULL) == -1 && errno == EBADF, "a descriptor that is not open: EBADF");
    check(still_old("z"), "and none of these changed anything");
    unlink("z");
}

static void while_it_is_open(void) {
    struct timespec t[2] = {{THEN, PART}, {THEN, PART}};
    int fd = made("z", "eins"), other = open("z", O_RDONLY);
    check(futimens(fd, t) == 0 && close(fd) == 0 && still_old("z"), "a time given before the written file is closed stays");
    close(other);
    fd = open("z", O_WRONLY | O_APPEND);
    int wrote = write(fd, "zwei", 4) == 4;
    check(wrote && old("z") && close(fd) == 0 && still_old("z"), "given by name while somebody writes it");
    fd = open("z", O_RDONLY);
    check(close(fd) == 0 && still_old("z"), "opened and closed: nothing changed");
    fd = open("z", O_RDWR);
    char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (m != MAP_FAILED) {
        m[0] = 'E';
        check(futimens(fd, t) == 0 && munmap(m, 4096) == 0 && close(fd) == 0 && still_old("z"), "given while a mapping of it is changed");
    }
    fd = open("z", O_WRONLY);
    check(futimens(fd, t) == 0 && write(fd, "drei", 4) == 4 && close(fd) == 0 && fresh("z"), "what is written after it has a time of its own");
    struct stat s = at("z");
    check(s.st_size == 8 && is(s.st_atim, THEN, PART), "and only that one");
    unlink("z");
}

// The kernel looks at a mapped file when a mapping goes, and on any processor once more a moment after the last one has
// gone – the file may be closed by then. What was stored before the time was given is no change any more. (Until
// 25.12.2026 a store after the close gave the file the time of now: seen once in a while in the line above.)
// `first`: the file is closed before the mapping changes it.
static int keeps_its_time(int first) {
    struct timespec t[2] = {{THEN, PART}, {THEN, PART}};
    int fd = made("z", "eins"), ok = 0;
    char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (first) close(fd);
    if (m != MAP_FAILED) {
        m[0] = 'E';
        ok = (first ? old("z") : futimens(fd, t) == 0) && munmap(m, 4096) == 0;
    }
    if (!first) close(fd);
    ok = ok && still_old("z");
    usleep(2000);
    return ok && still_old("z");
}

// and what a mapping changes after the time was given is a change
static int is_a_change(int first) {
    char got[5] = "";
    int fd = made("z", "eins");
    char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (first) close(fd);
    if (m != MAP_FAILED && old("z")) m[0] = 'E', munmap(m, 4096);
    if (!first) close(fd);
    usleep(2000);
    fd = open("z", O_RDONLY);
    int ok = read(fd, got, 5) == 4 && !memcmp(got, "Eins", 4);
    return close(fd) == 0 && ok && fresh("z");
}

#define ROUNDS 40
static void while_it_is_mapped(void) {
    int kept[2] = {0, 0}, changed[2] = {0, 0};
    for (int i = 0; i < 2 * ROUNDS; i++) kept[i % 2] += keeps_its_time(i % 2), changed[i % 2] += is_a_change(i % 2);
    printf("       a time given after a mapping changed the file: kept %d and %d times of %d\n", kept[0], kept[1], ROUNDS);
    check(kept[0] == ROUNDS, "it stays when the mapping goes and the file is closed after it");
    check(kept[1] == ROUNDS, "and when only the mapping held the file");
    check(changed[0] == ROUNDS && changed[1] == ROUNDS, "what the mapping changes after it has a time of its own");
    unlink("z");
}

static void renamed(void) {
    close(made("a", "eins")), close(made("b", "zwei"));
    check(old("a") && rename("a", "b") == 0 && still_old("b"), "a file renamed onto another one keeps its time");
    mkdir("o", 0755), mkdir("o/tief", 0755), close(made("o/tief/f", "x"));
    check(old("o/tief/f") && old("o/tief") && old("o") && rename("o", "p") == 0, "a folder is renamed");
    check(still_old("p") && still_old("p/tief") && still_old("p/tief/f"), "it and all that is in it keep their times");
    mkdir("leer", 0755);
    check(old("leer") && rename("leer", "leer2") == 0 && still_old("leer2"), "an empty folder too");
    // (outside a cell Ultar makes no links on a disk or in /tmp; those of a cell: rechtetest-zeiger.c)
    if (symlink("b", "l") == 0) {
        check(give("l", THEN + 7, 0, THEN + 7, 0, AT_SYMLINK_NOFOLLOW) == 0 && is(at("l").st_mtim, THEN + 7, 0) && still_old("b"), "a link has times of its own");
        check(utimensat(AT_FDCWD, "l", NULL, 0) == 0 && fresh("b") && is(at("l").st_mtim, THEN + 7, 0), "and leads to those of the file");
    }
    unlink("l"), unlink("b"), unlink("p/tief/f"), rmdir("p/tief"), rmdir("p"), rmdir("leer2");
}

static void folders(void) {
    mkdir("o", 0755);
    check(fresh("o"), "a new folder is of now");
    int fd = old("o") ? made("o/x", "x") : -1;
    check(fd >= 0 && fresh("o"), "a new name in it");
    check(old("o") && write(fd, "y", 1) == 1 && close(fd) == 0 && still_old("o"), "a file in it is written: the folder stays as it is");
    check(old("o") && rename("o/x", "o/y") == 0 && fresh("o"), "a name in it is another");
    check(old("o") && mkdir("o/u", 0755) == 0 && fresh("o"), "a folder in it");
    check(old("o") && rmdir("o/u") == 0 && fresh("o"), "that goes");
    check(old("o") && unlink("o/y") == 0 && fresh("o"), "a file in it goes");
    fd = open("o", O_RDONLY | O_DIRECTORY);
    struct timespec t[2] = {{0, UTIME_OMIT}, {THEN, PART}};
    check(futimens(fd, t) == 0 && close(fd) == 0 && still_old("o"), "through its descriptor");
    rmdir("o");
}

// what another user got: 0, or the error
static int got(int r) { return r == 0 ? 0 : errno; }

static int as_another_user(void) {
    if (setresgid(OTHER_USER, OTHER_USER, OTHER_USER) != 0 || setresuid(OTHER_USER, OTHER_USER, OTHER_USER) != 0) return 1;
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    int bad = 0, fd = open("offen", O_WRONLY);
    struct timespec now[2] = {{0, UTIME_NOW}, {0, UTIME_NOW}}, then[2] = {{THEN, 0}, {THEN, 0}};
    if (got(old("fremd") - 1) != EPERM || got(utimensat(AT_FDCWD, "fremd", NULL, 0)) != EACCES) bad |= 2;
    if (got(old("offen") - 1) != EPERM || got(give("offen", 0, UTIME_NOW, 0, UTIME_OMIT, 0)) != EPERM) bad |= 4;
    if (got(utimensat(AT_FDCWD, "offen", now, 0)) != 0 || got(utimensat(AT_FDCWD, "offen", NULL, 0)) != 0) bad |= 8;
    if (fd < 0 || got(futimens(fd, then)) != EPERM || got(futimens(fd, NULL)) != 0) bad |= 16;
    if (!old("eigen") || !still_old("eigen")) bad |= 32;
    return bad;
}

static void who_may(void) {
    close(made("fremd", "x")), close(made("offen", "x")), close(made("eigen", "x"));
    chmod("offen", 0666);
    int given = chown("eigen", OTHER_USER, OTHER_USER), st = -1;
    pid_t pid = fork();
    if (pid == 0) _exit(as_another_user());
    waitpid(pid, &st, 0);
    int bad = given == 0 && WIFEXITED(st) ? WEXITSTATUS(st) : 1;
    check(!(bad & 1), "another user");
    check(!(bad & 2), "a file it may not write: EPERM for a time, EACCES for now");
    check(!(bad & 4), "one it may write: EPERM for a time");
    check(!(bad & 8), "now it may say there");
    check(!(bad & 16), "the same through a descriptor");
    check(!(bad & 32), "its own file: any time");
    unlink("fremd"), unlink("offen"), unlink("eigen");
}

static void only_read(void) {
    mkdir("quelle", 0755), mkdir("sicht", 0755), close(made("quelle/f", "x"));
    int st = -1;
    pid_t pid = fork();
    if (pid == 0) {
        if (unshare(CLONE_NEWNS) != 0) _exit(0);
        mount(NULL, "/", NULL, MS_REC | MS_PRIVATE, NULL);
        // (Linux makes a bind mount read-only with a second call)
        if (mount("quelle", "sicht", NULL, MS_BIND | MS_RDONLY, NULL) != 0) _exit(0);
        mount(NULL, "sicht", NULL, MS_BIND | MS_REMOUNT | MS_RDONLY, NULL);
        // (through a descriptor: zelltest-zelle.c, where the file is in no other place of the view)
        _exit(got(old("sicht/f") - 1) == EROFS && got(utimensat(AT_FDCWD, "sicht/f", NULL, 0)) == EROFS ? 1 : 2);
    }
    waitpid(pid, &st, 0);
    int ok = WIFEXITED(st) ? WEXITSTATUS(st) : 2;
    if (ok) check(ok == 1, "on a mount that is only read: EROFS");
    unlink("quelle/f"), rmdir("quelle"), rmdir("sicht");
}

void times(const char *dir) {
    if (chdir(dir) != 0) return check(0, "the working directory of part 12");
    calls();
    while_it_is_open();
    while_it_is_mapped();
    renamed();
    folders();
    who_may();
    only_read();
}

// how exactly the file system of the working directory keeps a time (FAT: 2 s, exFAT: 10 ms)
static long step_s(void) { return at("zeit-fein").st_mtim.tv_nsec ? 1 : 2; }

// An app (group 836, the person's files) on a drive of the person's: whose a file is it does not say, who may write
// it gives it any time – else nothing that is unpacked or copied there would keep one.
static void on_a_persons_drive(void) {
    int st = -1;
    pid_t pid = fork();
    if (pid == 0) {
        gid_t files = 836;
        if (setgroups(1, &files) != 0 || setresgid(OTHER_USER, OTHER_USER, OTHER_USER) != 0 || setresuid(OTHER_USER, OTHER_USER, OTHER_USER) != 0) _exit(1);
        prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
        int fd = made("zeit-app", "x");
        _exit(fd >= 0 && close(fd) == 0 && old("zeit-app") && at("zeit-app").st_mtim.tv_sec / 2 == THEN / 2 ? 0 : 2);
    }
    waitpid(pid, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "an app gives its file on a person's drive a time");
}

// across a restart: a file and a folder with times of their own, on the medium
void times_kept(const char *dir, int look) {
    if (chdir(dir) != 0) return check(0, "the folder of part 12");
    if (!look) {
        close(made("zeit-fein", "x")), close(made("zeit-datei", "x")), mkdir("zeit-ordner", 0755), close(made("zeit-ordner/f", "x"));
        check(old("zeit-fein") && give("zeit-datei", THEN, 0, THEN + 1, 0, 0) == 0 && old("zeit-ordner"), "times given to files and a folder");
        if (!strncmp(dir, "/media/", 7)) on_a_persons_drive();
        sync();
        return;
    }
    struct stat f = at("zeit-datei"), o = at("zeit-ordner"), n = at("zeit-fein");
    long part = step_s() == 2 ? 0 : n.st_mtim.tv_nsec, s = step_s();
    printf("ZEIT %ld %ld.%09ld %ld\n", (long)f.st_mtim.tv_sec, (long)n.st_mtim.tv_sec, n.st_mtim.tv_nsec, (long)o.st_mtim.tv_sec);
    check(f.st_mtim.tv_sec == (THEN + 1) / s * s && o.st_mtim.tv_sec == THEN / s * s, "after the restart both are of the time they were given");
    check(n.st_mtim.tv_sec == THEN / s * s && (part == 0 || part == PART || part == PART / 10000000 * 10000000), "in the steps of the file system");
}
