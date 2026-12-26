// fdtest: whether a place can be written, and that everything that says so agrees (`syscall/statfs.rs`).
//   - `writable_place`, in every run and with `fdtest datei <dir>`: `statfs` and `fstatfs` fill their flags in, and a
//     place that is written is not called read-only,
//   - `read_only_place`, `fdtest nurlesen <dir>`: <dir> lies on a disk that takes nothing – another system's, only read
//     (tools/kern-test/fremd-platten.sh), or one that stopped because its journal could not be written
//     (platten-fehler.sh). `statfs`, `fstatfs`, `access`, `/proc/mounts` and the attempt say so; the same in a mount
//     namespace that sees the disk through a bind of a folder above it.
// (Until 25.12.2026 the flags were 0 everywhere, and the backup offered disks it could not write to.)
#define _GNU_SOURCE
#include "fdtest.h"
#include "orte.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/vfs.h>
#include <sys/wait.h>
#include <unistd.h>

#define RDONLY 1
#define VALID 0x20

// of the flags `statfs` gives: is it read-only? -1: it failed, or the flags are not filled in
static int says(int r, const struct statfs *s) {
    return r != 0 || !(s->f_flags & VALID) ? -1 : (s->f_flags & RDONLY) != 0;
}

static int by_path(const char *path) {
    struct statfs s;
    int r = statfs(path, &s);
    return says(r, &s);
}

static int by_fd(const char *path, int how) {
    struct statfs s;
    int fd = open(path, how), r = fstatfs(fd, &s);
    if (fd >= 0) close(fd);
    return says(r, &s);
}

// what `/proc/mounts` says of `path`: the options of the longest place that holds it (of two the later one)
static int by_table(const char *path) {
    char line[1024], at[512], how[128];
    size_t best = 0;
    int ro = -1;
    FILE *f = fopen("/proc/mounts", "r");
    while (f && fgets(line, sizeof line, f)) {
        if (sscanf(line, "%*s %511s %*s %127s", at, how) != 2) continue;
        size_t n = strcmp(at, "/") ? strlen(at) : 0;
        if (n < best || strncmp(path, at, n) || (path[n] && path[n] != '/')) continue;
        best = n, ro = !strcmp(how, "ro") || !strncmp(how, "ro,", 3);
    }
    if (f) fclose(f);
    return ro;
}

void writable_place(const char *dir) {
    int fd = open("frei", O_RDWR | O_CREAT | O_TRUNC, 0644);
    struct statfs s;
    check(by_path(dir) == 0 && by_path("frei") == 0, "statfs: the flags are there, and a place that is written is not read-only");
    check(fd >= 0 && says(fstatfs(fd, &s), &s) == 0 && by_fd("frei", O_RDONLY) == 0 && by_fd(".", O_RDONLY | O_DIRECTORY) == 0, "fstatfs of a file and a folder there: the same");
    check(by_table(dir) == 0, "/proc/mounts: rw");
    check(infos_agree(0), "/proc/self/mountinfo: the same places, with the devices stat names");
    int p[2];
    check(pipe(p) == 0 && says(fstatfs(p[0], &s), &s) == 0, "fstatfs of a pipe: the flags are there");
    close(p[0]), close(p[1]), close(fd), unlink("frei");
}

static int stored(const char *path) {
    struct stat st;
    return lstat(path, &st) == 0;
}

static void all_say_so(const char *dir) {
    char p[600], file[600] = "";
    DIR *d = opendir(dir);
    for (struct dirent *e; d && !*file && (e = readdir(d));)
        if (e->d_type == DT_REG) snprintf(file, sizeof file, "%s/%s", dir, e->d_name);
    if (d) closedir(d);
    check(by_path(dir) == 1, "statfs of a disk that takes nothing: read-only");
    check(by_fd(dir, O_RDONLY | O_DIRECTORY) == 1, "fstatfs of its folder: read-only");
    check(*file && by_path(file) == 1 && by_fd(file, O_RDONLY) == 1, "statfs and fstatfs of a file on it: read-only");
    check(by_table(dir) == 1 && infos_agree(0), "/proc/mounts and /proc/self/mountinfo: ro");
    check(access(dir, W_OK) == -1 && errno == EROFS, "access to write there: EROFS");
    check(open(file, O_WRONLY) == -1 && errno == EROFS, "a file there opened to write: EROFS");
    snprintf(p, sizeof p, "%s/neu", dir);
    check(open(p, O_WRONLY | O_CREAT, 0644) == -1 && errno == EROFS && !stored(p), "a new file: EROFS, and none is there");
    check(mkdir(p, 0755) == -1 && errno == EROFS && !stored(p), "a new folder: EROFS, and none is there");
    check(mkfifo(p, 0644) == -1 && errno == EROFS && !stored(p), "a named pipe: EROFS, and none is there");
    check(rename(file, p) == -1 && errno == EROFS && stored(file) && !stored(p), "a new name: EROFS, the old one stays");
}

void read_only_place(const char *dir) {
    char p[600];
    int st = 0;
    all_say_so(dir);
    check(by_path("/tmp") == 0 && by_table("/tmp") == 0, "/tmp beside it is written");
    mkdir("/tmp/fdtest-oben", 0755);
    pid_t c = fork();
    if (c == 0) {
        int own = unshare(CLONE_NEWNS) == 0 && mount("none", "/", NULL, MS_REC | MS_PRIVATE, NULL) == 0;
        check(own && mount("/", "/tmp/fdtest-oben", NULL, MS_BIND | MS_REC, NULL) == 0, "a mount namespace that sees it through a folder above");
        snprintf(p, sizeof p, "/tmp/fdtest-oben%s", dir);
        all_say_so(p);
        _exit(failed() != 0);
    }
    check(c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0, "there it is the same");
    rmdir("/tmp/fdtest-oben");
}
