/* growtest: the kernel's ext4 writer on a file system that ultar-ext4grow grew (new groups with
 * BLOCK_UNINIT / INODE_UNINIT): more files than the original groups have inodes and a file larger
 * than the original file system, each with fsync. tools/kern-test/ext4-grow.sh checks with e2fsck.
 * growtest <dir> viele <n>: makes the folder and n files and folders in it; growtest <dir> lesen <n>: they are all there
 * and hold what was written (tools/kern-test/gebraucht.sh: a disk that was used before, and a restart). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fails;

static void check(const char *name, int ok) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", name);
    if (!ok) fails++;
}

static int write_file(const char *path, const char *data, size_t len) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return 0;
    size_t done = 0;
    while (done < len) {
        ssize_t n = write(fd, data + done, len - done);
        if (n <= 0) break;
        done += (size_t)n;
    }
    int synced = fsync(fd) == 0;
    if (!synced || done != len) printf("       %s: %zu of %zu bytes, fsync %s\n", path, done, len, synced ? "ok" : strerror(errno));
    int closed = close(fd) == 0;
    return done == len && synced && closed;
}

/* entry i of the many: every 400th a folder, which holds the next ones; of the others every 5th a file with its own name
 * in it, the rest empty files */
#define PER_FOLDER 400
static char kind_of(int i) {
    return i % PER_FOLDER == 0 ? 'd' : i % 5 == 0 ? 'f' : 'e';
}

static void name_of(char *out, size_t size, const char *dir, int i) {
    if (kind_of(i) == 'd') snprintf(out, size, "%s/o%d", dir, i / PER_FOLDER);
    else snprintf(out, size, "%s/o%d/n%d", dir, i / PER_FOLDER, i);
}

static int made(const char *path, char kind) {
    if (kind == 'd') return mkdir(path, 0755) == 0;
    size_t n = kind == 'f' ? strlen(path) : 0;
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0644);
    if (fd < 0) return 0;
    int ok = n == 0 || write(fd, path, n) == (ssize_t)n;
    return close(fd) == 0 && ok;
}

static int as_made(const char *path, char kind) {
    char back[256];
    struct stat st;
    if (lstat(path, &st) != 0) return 0;
    if (kind == 'd') return S_ISDIR(st.st_mode);
    int fd = S_ISREG(st.st_mode) ? open(path, O_RDONLY) : -1;
    ssize_t n = fd < 0 ? -1 : read(fd, back, sizeof back);
    if (fd >= 0) close(fd);
    return n == (kind == 'e' ? 0 : (ssize_t)strlen(path)) && memcmp(back, path, (size_t)n) == 0;
}

/* all changes on the disk of `dir` are stored: `close` waits only for a file that was written, not for an empty one */
static int stored(const char *dir) {
    int fd = open(dir, O_RDONLY | O_DIRECTORY);
    int ok = fd >= 0 && syncfs(fd) == 0;
    if (fd >= 0) close(fd);
    return ok;
}

/* makes n entries below `dir`, or looks at them; ends at the first one that fails */
static int many(const char *dir, int making, int n) {
    char path[256];
    int i = 0;
    if (making && mkdir(dir, 0755) != 0) printf("FEHLER %s: %s\n", dir, strerror(errno));
    for (; i < n; i++) {
        name_of(path, sizeof path, dir, i);
        if (!(making ? made : as_made)(path, kind_of(i))) {
            printf("FEHLER entry %d of %d, %s: %s\n", i, n, path, strerror(errno));
            break;
        }
    }
    snprintf(path, sizeof path, "%d of %d files and folders %s in %s", i, n, making ? "made" : "as made", dir);
    check(path, i == n);
    if (making) check("stored", stored(dir));
    printf(fails ? "GROWTEST: %d FEHLER\n" : "GROWTEST: ALLES OK\n", fails);
    return fails != 0;
}

int main(int argc, char **argv) {
    const char *dir = argc > 1 ? argv[1] : "/data";
    if (argc > 3) return many(dir, strcmp(argv[2], "viele") == 0, atoi(argv[3]));
    char path[256];
    int made = 0;
    for (int i = 0; i < 400; i++) {
        snprintf(path, sizeof path, "%s/n%03d", dir, i);
        char text[32];
        int n = snprintf(text, sizeof text, "datei %d\n", i);
        made += write_file(path, text, (size_t)n);
    }
    check("400 files (inodes from groups the growth added)", made == 400);
    size_t big = 60u << 20; /* the kernel takes files up to 64 MiB in one piece */
    char *buf = malloc(big);
    check("memory for the large file", buf != NULL);
    if (buf) {
        for (size_t i = 0; i < big; i++) buf[i] = (char)(i * 7 + 3);
        snprintf(path, sizeof path, "%s/gross", dir);
        check("60 MiB file (blocks from groups the growth added)", write_file(path, buf, big));
        free(buf);
    }
    printf(fails ? "GROWTEST: %d FEHLER\n" : "GROWTEST: ALLES OK\n", fails);
    return fails != 0;
}
