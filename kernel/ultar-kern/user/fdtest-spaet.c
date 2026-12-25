// fdtest: when `close` of a written file does not wait for the medium (kernel src/ofile/late.rs, OFFEN-PLAN 3.34): the
// file was made new by who holds the right LATE_FILES, in a folder that is not finished (`*.new`), and is closed through
// the descriptor that made it. Everything else is on the medium when `close` returns. Told by the flushes the disks
// counted (/proc/diskstats). Only on the Ultar kernel and on a disk: Linux does not wait at `close`.
#define _GNU_SOURCE
#include "fdtest.h"
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define PR_ULTAR_RIGHTS_GET 0x554c5200
#define PR_ULTAR_RIGHTS_DROP 0x554c5201
#define R_LATE_FILES (1UL << 19)
#define FILES 40

static long flushes(void) {
    FILE *f = fopen("/proc/diskstats", "r");
    char line[512];
    unsigned long n, all = 0;
    while (f && fgets(line, sizeof line, f))
        if (sscanf(line, "%*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %lu", &n) == 1) all += n;
    if (f) fclose(f);
    return (long)all;
}

// the flushes for FILES files in `folder`, opened with `flags`, written, given a time (as unpacking does) and closed;
// -1: one was refused, or does not hold what was written
static long cost(const char *folder, int flags) {
    const struct timespec then[2] = {{1700000000, 0}, {1700000000, 0}};
    char name[64], back[64];
    long before = flushes();
    int ok = 1;
    for (int i = 0; i < FILES; i++) {
        size_t n = (size_t)snprintf(name, sizeof name, "%s/datei%d", folder, i);
        int fd = open(name, O_WRONLY | flags, 0644);
        ok = ok && fd >= 0 && write(fd, name, n) == (ssize_t)n && futimens(fd, then) == 0 && close(fd) == 0;
    }
    long after = flushes();
    for (int i = 0; i < FILES; i++) {
        struct stat st;
        size_t n = (size_t)snprintf(name, sizeof name, "%s/datei%d", folder, i);
        int fd = open(name, O_RDONLY);
        ok = ok && fd >= 0 && fstat(fd, &st) == 0 && st.st_mtime == 1700000000 && read(fd, back, sizeof back) == (ssize_t)n && !memcmp(name, back, n);
        close(fd);
    }
    return ok ? after - before : -1;
}

static void waits_for(int all, long n, const char *what) {
    char text[200];
    snprintf(text, sizeof text, "%s: %ld flushes for %d files", what, n, FILES);
    check(all ? n >= FILES : n >= 0 && n < FILES / 2, text);
}

static int new_file(const char *name) {
    int fd = open(name, O_WRONLY | O_CREAT | O_EXCL, 0644);
    return fd >= 0 && write(fd, name, strlen(name)) > 0 ? fd : -1;
}

// one file: asked for with fsync; closed when the folder has its name; opened once more by somebody
static void one_by_one(void) {
    int fd = new_file("bereich.new/eins");
    long before = flushes();
    check(fsync(fd) == 0 && flushes() > before && close(fd) == 0, "fsync of such a file waits");
    int first = new_file("bereich.new/zwei"), again = open("bereich.new/zwei", O_WRONLY | O_APPEND);
    before = flushes();
    check(write(again, "mehr", 4) == 4 && close(again) == 0 && flushes() > before && close(first) == 0, "who opens it once more waits at close");
    fd = new_file("bereich.new/drei");
    int moved = rename("bereich.new", "fertig") == 0;
    before = flushes();
    check(moved && close(fd) == 0 && flushes() > before, "when the folder has its name, close waits");
}

static const char *const folders[] = {"bereich.new", "bereich.new/usr", "bereich.new/ohne", "bereich", ".new", "bereich.newer", "fertig/usr", "fertig/ohne", "fertig"};

static void away(void) {
    char name[64];
    for (int k = 0; k < 9; k++) {
        for (int i = 0; i < FILES; i++) snprintf(name, sizeof name, "%s/datei%d", folders[k], i), unlink(name);
    }
    unlink("fertig/eins"), unlink("fertig/zwei"), unlink("fertig/drei");
    for (int round = 0; round < 2; round++)
        for (int k = 0; k < 9; k++) rmdir(folders[k]);
}

void late(const char *dir) {
    long rights = prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0);
    if (rights == -1 || strncmp(dir, "/data", 5) || chdir(dir)) return;
    away();
    int made = 1, new = O_CREAT | O_EXCL;
    for (int i = 0; i < 6; i++) made = made && mkdir(folders[i], 0755) == 0;
    check(made, "folders for later files");
    // (on a device the test runs without the right: then everybody waits)
    waits_for(!(rights & R_LATE_FILES), cost("bereich.new/usr", new), "new files in a folder that is not finished");
    waits_for(1, cost("bereich.new/usr", O_TRUNC), "files that were there already");
    waits_for(1, cost("bereich", new), "another folder");
    waits_for(1, cost(".new", new), "a folder without a name before the ending");
    waits_for(1, cost("bereich.newer", new), "a folder with another ending");
    fflush(stdout);
    int st = 0;
    pid_t c = fork();
    if (c == 0) {
        int dropped = prctl(PR_ULTAR_RIGHTS_DROP, R_LATE_FILES, 0, 0, 0) == 0;
        long n = cost("bereich.new/ohne", new);
        _exit(!dropped || n < 0 ? 255 : n > 200 ? 200 : (int)n);
    }
    waitpid(c, &st, 0);
    waits_for(1, WIFEXITED(st) && WEXITSTATUS(st) < 255 ? WEXITSTATUS(st) : -1, "without the right");
    one_by_one();
    away();
}
