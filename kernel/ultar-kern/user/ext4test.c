/* Durable whole-file writes on a writable ext4 (/data): ext4test write | verify
 *  write : fragments the free space (256 KiB files, every other one removed), then writes a 64 MiB
 *          file and an 18 MiB file, each with fsync – both must succeed and be on the medium when
 *          fsync returns (extent trees of depth 1); then a file larger than the free space: fsync
 *          and close must fail with ENOSPC (nothing kept in memory as if it were stored); statvfs
 *          shows the ext4's own counts, and the 64 MiB file can still be changed although the free
 *          space holds no second copy of it (its own blocks are reused). On a full disk what is removed
 *          is room for the next file at once.
 *          Prints "EXT4TEST: GESCHRIEBEN"; the machine is then stopped hard.
 *  verify: after the restart both files read back byte for byte: "EXT4TEST: ALLES OK". */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <unistd.h>

#define MIB (1024L * 1024L)
static int failures;
static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok  " : "FEHLER", what);
    if (!ok) failures++;
}

static unsigned char pattern(long i, int seed) { return (unsigned char)((i * 2654435761u >> 13) + seed); }

static int write_file(const char *path, long size, int seed) {
    unsigned char *buf = malloc(MIB);
    int fd = open(path, O_CREAT | O_TRUNC | O_WRONLY, 0644);
    if (fd < 0 || !buf) return -1;
    for (long off = 0; off < size; off += MIB) {
        long n = size - off < MIB ? size - off : MIB;
        for (long i = 0; i < n; i++) buf[i] = pattern(off + i, seed);
        if (write(fd, buf, n) != n) return -1;
    }
    free(buf);
    int r = fsync(fd);
    int e = errno;
    int c = close(fd);
    errno = r ? e : errno;
    return r ? -1 : c;
}

static int same(const char *path, long size, int seed) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return 0;
    struct stat st;
    if (fstat(fd, &st) || st.st_size != size) return 0;
    unsigned char *buf = malloc(MIB);
    for (long off = 0; off < size;) {
        long n = read(fd, buf, MIB);
        if (n <= 0) return 0;
        for (long i = 0; i < n; i++)
            if (buf[i] != pattern(off + i, seed)) return 0;
        off += n;
    }
    free(buf);
    close(fd);
    return 1;
}

static void fragment(const char *dir) {
    char p[128];
    unsigned char *buf = calloc(1, 256 * 1024);
    for (int i = 0; i < 160; i++) {
        snprintf(p, sizeof p, "%s/frag%03d", dir, i);
        int fd = open(p, O_CREAT | O_TRUNC | O_WRONLY, 0644);
        if (fd < 0 || write(fd, buf, 256 * 1024) != 256 * 1024 || fsync(fd) || close(fd)) { check(0, "fragmenting"); return; }
    }
    for (int i = 0; i < 160; i += 2) {
        snprintf(p, sizeof p, "%s/frag%03d", dir, i);
        unlink(p);
    }
    // the holes are used for new files once their removal is on the medium (ext4/journal.rs)
    sync();
    free(buf);
    check(1, "free space fragmented (80 holes of 256 KiB)");
}

/* A directory with contents moved to another parent, and a hard link: on the disk after the stop,
 * with the right link counts (the host's e2fsck checks them too). */
static void moved_and_linked(const char *dir) {
    char a[160], b[160], f[200], hl[160], other[160];
    snprintf(a, sizeof a, "%s/mv-a", dir);
    snprintf(other, sizeof other, "%s/mv-other", dir);
    snprintf(b, sizeof b, "%s/mv-other/mv-b", dir);
    snprintf(f, sizeof f, "%s/sub", a);
    mkdir(a, 0755); mkdir(f, 0755); mkdir(other, 0755);
    snprintf(f, sizeof f, "%s/sub/datei", a);
    int fd = open(f, O_CREAT | O_TRUNC | O_WRONLY, 0644);
    check(fd >= 0 && write(fd, "inhalt", 6) == 6 && fsync(fd) == 0 && close(fd) == 0, "file in the directory to move");
    check(rename(a, b) == 0, "rename of a directory with contents to another parent");
    snprintf(f, sizeof f, "%s/sub/datei", b);
    snprintf(hl, sizeof hl, "%s/mv-link", dir);
    check(link(f, hl) == 0, "hard link");
    struct stat s1, s2;
    check(stat(f, &s1) == 0 && stat(hl, &s2) == 0 && s1.st_ino == s2.st_ino && s1.st_nlink == 2,
          "both names are one file (same inode, two links)");
}

static void moved_and_linked_after(const char *dir) {
    char f[200], hl[160], buf[16] = {0};
    snprintf(f, sizeof f, "%s/mv-other/mv-b/sub/datei", dir);
    snprintf(hl, sizeof hl, "%s/mv-link", dir);
    int fd = open(hl, O_RDONLY);
    int n = fd >= 0 ? (int)read(fd, buf, sizeof buf - 1) : -1;
    if (fd >= 0) close(fd);
    struct stat s1, s2;
    check(n == 6 && strcmp(buf, "inhalt") == 0 && stat(f, &s1) == 0 && stat(hl, &s2) == 0 && s1.st_ino == s2.st_ino
          && s1.st_nlink == 2, "moved directory and hard link intact after the hard stop");
}

// Fills the disk with files of 4 MiB, then puts a new one in the place of each: the blocks of the old one are not to be had
// before its removal is on the medium, and with nothing else left the kernel brings it there first (journal.rs, make_room).
static void room_again(const char *dir) {
    char p[160], msg[120];
    int n = 0, again = 0;
    do snprintf(p, sizeof p, "%s/voll%d", dir, n);
    while (write_file(p, 4 * MIB, 10 + n) == 0 && ++n < 64);
    int full = errno == ENOSPC;
    unlink(p);
    for (int k = 0; k < n; k++) {
        snprintf(p, sizeof p, "%s/voll%d", dir, k);
        if (unlink(p) != 0 || write_file(p, 4 * MIB, 80 + k) != 0) break;
        again += same(p, 4 * MIB, 80 + k);
    }
    snprintf(msg, sizeof msg, "full disk (%d files of 4 MiB): %d removed and written again at once (%s)", n, again, again == n ? "ok" : strerror(errno));
    check(full && n > 2 && again == n, msg);
    for (int k = 0; k < n; k++) snprintf(p, sizeof p, "%s/voll%d", dir, k), unlink(p);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    const char *dir = argc > 2 ? argv[2] : "/data";
    char big[128], bundle[128], huge[128];
    snprintf(big, sizeof big, "%s/big64", dir);
    snprintf(bundle, sizeof bundle, "%s/bundle18", dir);
    snprintf(huge, sizeof huge, "%s/too-big", dir);
    if (argc > 1 && strcmp(argv[1], "write") == 0) {
        moved_and_linked(dir);
        fragment(dir);
        check(write_file(big, 64 * MIB, 1) == 0, "64 MiB file written, fsync ok");
        check(write_file(bundle, 18 * MIB, 2) == 0, "18 MiB file written, fsync ok");
        check(same(big, 64 * MIB, 1) && same(bundle, 18 * MIB, 2), "both read back before the stop");
        int r = write_file(huge, 60 * MIB, 3);
        char msg[80];
        snprintf(msg, sizeof msg, "file larger than the free space: fsync fails (%s)", r ? strerror(errno) : "succeeded");
        check(r != 0 && errno == ENOSPC, msg);
        // statvfs reports the ext4 itself (not the machine's memory); a file larger than the free
        // space can still be changed: its own blocks take the new bytes
        struct statvfs sv;
        int sr = statvfs(dir, &sv);
        unsigned long long size = (unsigned long long)sv.f_blocks * sv.f_frsize, room = (unsigned long long)sv.f_bavail * sv.f_frsize;
        check(sr == 0 && size > 100 * MIB && size <= 170 * MIB && sv.f_files > 0 && sv.f_ffree < sv.f_files,
              "statvfs: the ext4's own size and inode counts");
        check(sr == 0 && room < 64 * MIB, "statvfs: less room than the 64 MiB file");
        unsigned char *b = malloc(MIB);
        for (long i = 0; i < MIB; i++) b[i] = pattern(i, 1);
        int fd = open(big, O_RDWR);
        int done = fd >= 0 && pwrite(fd, b, MIB, 0) == MIB && fsync(fd) == 0 && close(fd) == 0;
        free(b);
        check(done, "64 MiB file changed although the free space holds no second copy of it");
        check(same(big, 64 * MIB, 1), "the changed 64 MiB file reads back");
        room_again(dir);
        // a directory in an indexed (HTree) directory: made on the disk or refused – never kept in memory
        char sub[160];
        snprintf(sub, sizeof sub, "%s/bigdir/neu", dir);
        if (access(sub, F_OK) != 0 && access(dir, F_OK) == 0) {
            snprintf(bundle, sizeof bundle, "%s/bigdir", dir);
            if (access(bundle, F_OK) == 0) {
                int m = mkdir(sub, 0755);
                printf("ok   mkdir in the indexed directory: %s\n", m == 0 ? "made" : strerror(errno));
                FILE *f = fopen("/tmp/ext4test-mkdir", "w");
                if (f) { fprintf(f, "%d\n", m == 0); fclose(f); }
                char flag[192];
                snprintf(flag, sizeof flag, "%s/mkdir-result", dir);
                int fd = open(flag, O_CREAT | O_TRUNC | O_WRONLY, 0644);
                if (fd >= 0) { if (write(fd, m == 0 ? "1" : "0", 1) != 1) failures++; fsync(fd); close(fd); }
            }
        }
        printf(failures ? "EXT4TEST: FEHLER (%d)\n" : "EXT4TEST: GESCHRIEBEN\n", failures);
    } else {
        check(same(big, 64 * MIB, 1), "64 MiB file intact after the hard stop");
        check(same(bundle, 18 * MIB, 2), "18 MiB file intact after the hard stop");
        moved_and_linked_after(dir);
        // what mkdir answered in the indexed directory must hold after the restart
        char flag[192], sub[160], r = 0;
        snprintf(flag, sizeof flag, "%s/mkdir-result", dir);
        snprintf(sub, sizeof sub, "%s/bigdir/neu", dir);
        int fd = open(flag, O_RDONLY);
        if (fd >= 0 && read(fd, &r, 1) == 1) {
            struct stat st;
            int there = stat(sub, &st) == 0 && S_ISDIR(st.st_mode);
            check(r == '1' ? there : !there, r == '1' ? "the directory made in the indexed directory is on the disk" : "the refused directory is nowhere (not kept in memory)");
        }
        if (fd >= 0) close(fd);
        printf(failures ? "EXT4TEST: FEHLER (%d)\n" : "EXT4TEST: ALLES OK\n", failures);
    }
    return failures != 0;
}
