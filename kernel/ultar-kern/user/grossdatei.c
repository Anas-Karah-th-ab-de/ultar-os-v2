// GROSSDATEI - a file larger than the kernel holds in memory (the limit is 64 MiB on a small
// machine): it goes to the disk piece by piece and is read from there piece by piece.
//   grossdatei write <dir>    writes <dir>/gross (300 MiB) and reads it through a second
//                             descriptor while it is written; ends with "GROSSDATEI: GESCHRIEBEN"
//   grossdatei verify <dir>   reads it back byte for byte, ends with "GROSSDATEI: ALLES OK"
//   grossdatei append <dir>   opens the existing file for writing, reads it through that
//                             descriptor, appends twice (the second time onto a partly filled
//                             last block); ends with "GROSSDATEI: ANGEHAENGT"
//   grossdatei verify-append <dir>  reads the grown file back, ends with "GROSSDATEI: ALLES OK"
//   grossdatei sync <dir>     appends, fsync, appends more, prints "GROSSDATEI: SYNCHRON" and waits:
//                             the machine is stopped, the fsynced part must be on the disk (3.9 (b))
//   grossdatei verify-sync <dir>  reads the file back with the fsynced part
//   grossdatei offen <dir>    appends without closing, prints "GROSSDATEI: OFFEN" and waits: the
//                             machine is stopped hard, and the file must be what it was before
//   grossdatei luecken <dir>  writes into the holes of <dir>/luecken (200 MiB with 1 MiB of data, made by
//                             mke2fs -d), ends with "GROSSDATEI: LUECKEN OK"; verify-luecken: read back
//   grossdatei neu <dir>      opens the existing file with O_TRUNC and writes a few bytes: it is not read before that
//                             (refused with ENOMEM until 25.12.2026); ends with "GROSSDATEI: NEU OK"
//   grossdatei warten <dir>   two threads on two processors: the one that is not on the first stores 48 MiB with one
//                             fsync, the other one raises an exception there and waits on its processor until the fsync is
//                             over (panik-test.sh, a slow disk): "GROSSDATEI: SPEICHERT" as it begins, "GROSSDATEI:
//                             GEWARTET <seconds>" at the end, or FEHLER when the other one did not wait or was off its processor
//   grossdatei aufrufen <dir> the same, and the other one makes a system call: it waits, too, but its processor is free for
//                             other programs meanwhile (nebenher.sh), or FEHLER
//   grossdatei rechnen <dir>  the same with 12 MiB, and the other one only computes: it does not wait. "GROSSDATEI: GERECHNET
//                             <percent>" of its speed before, or FEHLER below 50
//   grossdatei sperre <dir>   the same with two programs and 24 MiB: the other one asks for the size of a file all the time and
//                             waits there for the lock of the file systems, how long says GEWARTET (nebenher.sh judges it); also
//                             "GROSSDATEI: PAUSE <ms>", the longest time in which nobody read the keyboard, the pointer and
//                             the network
//   grossdatei knapp <dir>    memory is short while <dir>/gross is in memory: its pages go first, nobody is
//                             ended or slowed down for them (OFFEN-PLAN 7.7); a file that would fit in memory as a
//                             whole is read by a group that has less than its size; ends with "GROSSDATEI: KNAPP OK"
//   grossdatei privat <dir>   free memory lies in pieces: <dir>/gross is mapped private all the same, its pages are in
//                             memory once, and what is written into such a mapping stays there; ends with
//                             "GROSSDATEI: PRIVAT OK"
// Also checked: the size while writing, and that writing into the middle, past the end, cutting and mapping
// such a file work (refused before 23.12.2026: ESPIPE, EINVAL, ENOMEM).
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/vfs.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define MB (1 << 20)
#define SIZE_MB 300
#define BASE ((uint64_t)SIZE_MB * MB)
// odd sizes on purpose: the first leaves a partly filled last block, the second fills it up
#define ADD1 ((uint64_t)40 * MB + 1234)
#define ADD2 ((uint64_t)3 * MB + 777)
#define GROWN (BASE + ADD1 + ADD2)
#define ADD_OPEN ((uint64_t)50 * MB + 55)
static uint64_t buf[MB / 8];
static unsigned char want[MB], got[MB];

static void fill(uint64_t mb) {
  for (uint64_t i = 0; i < MB / 8; i++) buf[i] = (mb << 32 | i) * 0x9e3779b97f4a7c15ull;
}

// the bytes of the file from `off` on (the same content as `fill`, at any offset)
static void gen(uint64_t off, unsigned char *out, size_t len) {
  for (size_t k = 0; k < len;) {
    uint64_t o = off + k, w = ((o / MB) << 32 | (o % MB) / 8) * 0x9e3779b97f4a7c15ull;
    size_t b = o % 8, n = 8 - b < len - k ? 8 - b : len - k;
    memcpy(out + k, (char *)&w + b, n);
    k += n;
  }
}

static int line(int ok, const char *what) {
  printf("GROSSDATEI: %s %s\n", ok ? "ok  " : "FAIL", what);
  return ok;
}

// `len` bytes at `off` are what was written there (pread, or read from the position if `seq`)
static int same(int fd, uint64_t off, uint64_t len, int seq) {
  for (uint64_t done = 0; done < len;) {
    size_t n = len - done < MB ? len - done : MB, have = 0;
    while (have < n) {
      size_t room = n - have > MB ? MB : n - have;
      ssize_t r = seq ? read(fd, got + have, room) : pread(fd, got + have, room, off + done + have);
      if (r <= 0) return printf("GROSSDATEI: FEHLER read at %llu: %zd (%s)\n", (unsigned long long)(off + done + have), r, strerror(errno)), 0;
      have += r;
    }
    gen(off + done, want, n);
    if (memcmp(got, want, n)) return printf("GROSSDATEI: FEHLER content differs in MiB %llu\n", (unsigned long long)((off + done) / MB)), 0;
    done += n;
  }
  return 1;
}

// writes `len` bytes of the file's content from `off` on at the descriptor's position
static int put(int fd, uint64_t off, uint64_t len) {
  // odd pieces on purpose: the kernel must cut them into blocks itself
  for (uint64_t done = 0; done < len;) {
    size_t n = len - done < 65536 + 12345 ? len - done : 65536 + 12345;
    gen(off + done, want, n);
    ssize_t w = write(fd, want, n);
    if (w != (ssize_t)n) return printf("GROSSDATEI: FEHLER write at %llu: %zd (%s)\n", (unsigned long long)(off + done), w, strerror(errno)), 0;
    done += n;
  }
  return 1;
}

static uint64_t size_of(int fd, const char *path) {
  struct stat st;
  if ((path ? stat(path, &st) : fstat(fd, &st)) < 0) return (uint64_t)-1;
  return st.st_size;
}

// what such a file takes besides growing at its end (OFFEN-PLAN 3.9 (a)); it ends as it was: `size` bytes of
// its content. `rdwr`: the descriptor may read (a mapping needs that)
static int changes(int fd, uint64_t size, int rdwr) {
  static unsigned char mine[3 * 4096 + 11];
  uint64_t at[] = {5, size / 2 - 4097, size - 100000, size - 7};
  int ok = 1;
  memset(mine, 0xa5, sizeof mine);
  // over the middle, across block boundaries, and over the end
  for (int i = 0; i < 3; i++) ok = pwrite(fd, mine, sizeof mine, at[i]) == (ssize_t)sizeof mine && ok;
  ok = line(ok && size_of(fd, 0) == size, "writing into the middle") && ok;
  if (rdwr) {
    int r = 1;
    for (int i = 0; i < 3; i++) r = pread(fd, got, sizeof mine, at[i]) == (ssize_t)sizeof mine && !memcmp(got, mine, sizeof mine) && r;
    // the bytes beside them stayed
    r = r && same(fd, at[1] - 300, 300, 0) && same(fd, at[1] + sizeof mine, 5000, 0);
    ok = line(r, "the new bytes are read, their neighbours stayed") && ok;
  }
  for (int i = 0; i < 3; i++) { gen(at[i], want, sizeof mine); ok = pwrite(fd, want, sizeof mine, at[i]) == (ssize_t)sizeof mine && ok; }
  // cut in the middle of a block, then a write past the end: zeros between
  uint64_t cut = size - 5 * MB - 123, far = size - 2 * MB + 17;
  int t = ftruncate(fd, cut) == 0 && size_of(fd, 0) == cut;
  t = t && pwrite(fd, "x", 1, far) == 1 && size_of(fd, 0) == far + 1;
  if (t && rdwr) {
    t = pread(fd, got, 4096, cut) == 4096 && pread(fd, want, 4096, far - 4096) == 4096;
    for (int i = 0; i < 4096; i++) t = t && got[i] == 0 && want[i] == 0;
    t = t && same(fd, cut - 5000, 5000, 0);
  }
  t = t && ftruncate(fd, size) == 0 && size_of(fd, 0) == size;
  ok = line(t, "cutting, growing, a write past the end") && ok;
  off_t was = lseek(fd, 0, SEEK_CUR);
  ok = lseek(fd, cut, SEEK_SET) == (off_t)cut && put(fd, cut, size - cut) && lseek(fd, was, SEEK_SET) == was && ok;
  if (rdwr) {
    // a shared mapping: sees the file, its bytes reach the file with msync, write() reaches the mapping
    uint64_t off = 64 * (uint64_t)MB;
    unsigned char *m = mmap(0, MB, PROT_READ | PROT_WRITE, MAP_SHARED, fd, off);
    int k = m != MAP_FAILED;
    if (k) {
      gen(off, want, MB);
      k = !memcmp(m, want, MB);
      memset(m + 5000, 0x3c, 9000);
      k = k && msync(m, MB, MS_SYNC) == 0 && pread(fd, got, 9000, off + 5000) == 9000 && got[0] == 0x3c && got[8999] == 0x3c;
      k = k && pwrite(fd, want + 5000, 9000, off + 5000) == 9000 && !memcmp(m, want, MB);
      k = munmap(m, MB) == 0 && k;
      k = k && same(fd, off, MB, 0);
    } else printf("GROSSDATEI: mmap: %s\n", strerror(errno));
    unsigned char *c = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, off + 4096);
    k = k && c != MAP_FAILED && !memcmp(c, want + 4096, 8192);
    if (k) c[0] ^= 1;
    k = k && munmap(c, 8192) == 0 && same(fd, off, 8192, 0);
    ok = line(k, "mapped shared and private") && ok;
  } else {
    errno = 0;
    ok = line(mmap(0, 4096, PROT_READ, MAP_PRIVATE, fd, 0) == MAP_FAILED && errno == EACCES, "no mapping without the right to read") && ok;
  }
  return ok;
}

// a second descriptor reads what was written so far (on the disk already, and still in memory)
static int read_while_written(const char *path, uint64_t written) {
  int rd = open(path, O_RDONLY);
  if (rd < 0) return printf("GROSSDATEI: FEHLER open for reading while written: %s\n", strerror(errno)), 0;
  int ok = size_of(rd, 0) == written && same(rd, 0, written, 1);
  char one;
  ok = ok && read(rd, &one, 1) == 0 && same(rd, written / 2 - 12345, 300000, 0) && same(rd, written - 70001, 70001, 0);
  close(rd);
  return line(ok, "a second descriptor reads the file while it is written");
}

// the kernel's count of searches for free blocks and of the block bitmaps they looked at (/proc/ultar/ext4):
// printed for tools/kern-test/ext4-gross.sh, which checks that a large file does not walk over its own full
// groups again with every piece
static void allocation_line(void) {
  char text[512];
  int fd = open("/proc/ultar/ext4", O_RDONLY);
  ssize_t n = fd < 0 ? -1 : read(fd, text, sizeof text - 1);
  if (fd >= 0) close(fd);
  if (n <= 0) return;
  text[n] = 0;
  char *at = strstr(text, "zuteilung ");
  if (!at) return;
  char *end = strchr(at, '\n');
  if (end) *end = 0;
  printf("GROSSDATEI: %s\n", at);
}

// a time given while the file is still on its way to the disk stays when it is closed, and over the hard stop
static const struct timespec GIVEN[2] = {{1299215167, 890123457}, {1299215167, 890123457}};
static int as_given(const char *path) {
  struct stat s;
  return line(stat(path, &s) == 0 && s.st_mtim.tv_sec == GIVEN[1].tv_sec && s.st_mtim.tv_nsec == GIVEN[1].tv_nsec, "the time it was given");
}

// A mapping changes a byte in each of its pages, the file is given a time, the mapping goes, and every byte is written back
// at once. The kernel looks at the pages of the mapping once more a moment later: neither the time nor what was written goes
// (before 25.12.2026 both did: it put all pages back as they had been)
#define ROUNDS 12
static int mapped_given_written(int fd) {
  int kept = 0, whole = 0;
  for (int r = 0; r < ROUNDS; r++) {
    unsigned char *m = mmap(0, MB, PROT_READ | PROT_WRITE, MAP_SHARED, fd, MB);
    if (m == MAP_FAILED) break;
    for (int i = 9; i < MB; i += 4096) m[i] ^= 1;
    struct stat s;
    int ok = futimens(fd, GIVEN) == 0 && munmap(m, MB) == 0;
    kept += ok && fstat(fd, &s) == 0 && s.st_mtim.tv_sec == GIVEN[1].tv_sec && s.st_mtim.tv_nsec == GIVEN[1].tv_nsec;
    gen(MB, want, MB);
    for (int i = 9; i < MB; i += 4096) ok = pwrite(fd, want + i, 1, MB + i) == 1 && ok;
    usleep(4000);
    whole += ok && same(fd, MB, MB, 0);
  }
  int ok = line(kept == ROUNDS, "the time it was given after a mapping changed it stays when that goes");
  return line(whole == ROUNDS, "and what is written right after it is there") && ok;
}

static int do_write(const char *path) {
  int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644), ok = 1;
  if (fd < 0) return printf("GROSSDATEI: FEHLER open: %s\n", strerror(errno)), 1;
  for (uint64_t mb = 0; mb < SIZE_MB; mb++) {
    fill(mb);
    // odd pieces on purpose: the kernel must cut them into blocks itself
    size_t done = 0, step = 65536 + 12345;
    while (done < MB) {
      size_t n = MB - done < step ? MB - done : step;
      ssize_t w = write(fd, (char *)buf + done, n);
      if (w != (ssize_t)n) return printf("GROSSDATEI: FEHLER write at %llu MiB: %zd (%s)\n", (unsigned long long)mb, w, strerror(errno)), 1;
      done += n;
    }
    if (mb + 1 == 100) ok = read_while_written(path, (mb + 1) * MB) && ok;
  }
  ok = line(size_of(fd, 0) == BASE, "size while open") && ok;
  ok = changes(fd, BASE, 0) && ok;
  ok = line(futimens(fd, GIVEN) == 0, "it is given a time") && ok;
  if (close(fd) < 0) return printf("GROSSDATEI: FEHLER close: %s\n", strerror(errno)), 1;
  ok = as_given(path) && ok;
  if (size_of(-1, path) != BASE) return printf("GROSSDATEI: FEHLER size after close: %lld\n", (long long)size_of(-1, path)), 1;
  allocation_line();
  if (!ok) return 1;
  sync();
  printf("GROSSDATEI: GESCHRIEBEN\n");
  return 0;
}

static int do_verify(const char *path, uint64_t size) {
  int fd = open(path, O_RDONLY);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open: %s\n", strerror(errno)), 1;
  if (size_of(fd, 0) != size) return printf("GROSSDATEI: FEHLER size %lld, expected %llu\n", (long long)size_of(fd, 0), (unsigned long long)size), 1;
  if (!same(fd, 0, size, 1)) return 1;
  char one;
  if (read(fd, &one, 1) != 0) return printf("GROSSDATEI: FEHLER the file is longer than written\n"), 1;
  printf("GROSSDATEI: ALLES OK\n");
  return 0;
}

static int do_append(const char *path) {
  int fd = open(path, O_RDWR), ok = 1;
  if (fd < 0) return printf("GROSSDATEI: FEHLER open of the existing file for writing: %s\n", strerror(errno)), 1;
  ok = line(size_of(fd, 0) == BASE, "the existing file opens for writing with its size") && ok;
  ok = line(same(fd, 0, BASE, 1), "the existing file is read through the writing descriptor") && ok;
  ok = line(same(fd, BASE / 2 - 4097, 3 * 4096 + 5, 0), "pread across block boundaries") && ok;
  ok = changes(fd, BASE, 1) && ok;
  ok = mapped_given_written(fd) && ok;
  // the position is at the end now: the next bytes are appended
  ok = line(lseek(fd, 0, SEEK_END) == (off_t)BASE && put(fd, BASE, ADD1) && size_of(fd, 0) == BASE + ADD1, "appended at the end") && ok;
  ok = line(same(fd, BASE - 5000, 3 * MB, 0) && same(fd, BASE + ADD1 - 70001, 70001, 0), "old and new bytes read while the file is open") && ok;
  if (close(fd) < 0) return printf("GROSSDATEI: FEHLER close: %s\n", strerror(errno)), 1;
  ok = line(size_of(-1, path) == BASE + ADD1, "size after the first append") && ok;
  // once more with O_APPEND: the last block is partly filled now and is filled up in place
  fd = open(path, O_WRONLY | O_APPEND);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open with O_APPEND: %s\n", strerror(errno)), 1;
  ok = line(put(fd, BASE + ADD1, ADD2), "appended with O_APPEND onto a partly filled block") && ok;
  int rd = open(path, O_RDONLY);
  ok = line(rd >= 0 && size_of(rd, 0) == GROWN && same(rd, BASE + ADD1 - 70000, 200000, 0), "a reader sees the append before it is closed") && ok;
  if (rd >= 0) close(rd);
  if (close(fd) < 0) return printf("GROSSDATEI: FEHLER close: %s\n", strerror(errno)), 1;
  ok = line(size_of(-1, path) == GROWN, "size after the second append") && ok;
  if (!ok) return 1;
  sync();
  printf("GROSSDATEI: ANGEHAENGT\n");
  return 0;
}

// an append that is never finished: the machine is stopped while the descriptor is open
static int do_open(const char *path) {
  int fd = open(path, O_WRONLY | O_APPEND);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open with O_APPEND: %s\n", strerror(errno)), 1;
  if (!put(fd, GROWN, ADD_OPEN) || size_of(fd, 0) != GROWN + ADD_OPEN) return 1;
  printf("GROSSDATEI: OFFEN\n");
  fflush(stdout);
  for (;;) sleep(1000);
}

// fsync of a file written piece by piece stores what was written so far (OFFEN-PLAN 3.9 (b)): an
// append, fsync, more bytes without fsync, then the machine is stopped while the descriptor is open
#define ADD_SYNC_MORE ((uint64_t)7 * MB + 3)
// Beside it a small file that only a mapping changed, then fsync (before 24.12.2026 only msync stored that)
static int small(const char *path, int verify) {
  char p[600], b[16] = "";
  snprintf(p, sizeof p, "%s.klein", path);
  int fd = open(p, verify ? O_RDONLY : O_RDWR | O_CREAT | O_TRUNC, 0600);
  if (verify) return line(fd >= 0 && read(fd, b, 9) == 9 && !memcmp(b, "abgebildet", 9), "a small file changed through a mapping, fsync, hard stop");
  if (fd < 0 || write(fd, "----------", 10) != 10 || fsync(fd) != 0) return 0;
  char *m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  if (m == MAP_FAILED) return 0;
  memcpy(m, "abgebildet", 10);
  return fsync(fd) == 0;
}
static int do_sync(const char *path) {
  if (!line(small(path, 0), "a small file mapped, changed, fsync")) return 1;
  int fd = open(path, O_WRONLY | O_APPEND);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open with O_APPEND: %s\n", strerror(errno)), 1;
  if (!put(fd, GROWN, ADD_OPEN)) return 1;
  if (fsync(fd) != 0) return printf("GROSSDATEI: FEHLER fsync: %s\n", strerror(errno)), 1;
  if (size_of(-1, path) != GROWN + ADD_OPEN) return printf("GROSSDATEI: FEHLER size after fsync: %lld\n", (long long)size_of(-1, path)), 1;
  if (!put(fd, GROWN + ADD_OPEN, ADD_SYNC_MORE) || size_of(fd, 0) != GROWN + ADD_OPEN + ADD_SYNC_MORE) return 1;
  printf("GROSSDATEI: SYNCHRON\n");
  fflush(stdout);
  for (;;) sleep(1000);
}

// Which file a descriptor is after a rename (the launcher compares it with the file the person chose; an app's
// second save was refused, Beelink 05.12.2026): the renamed file under its new name, and the file that was
// replaced or removed is no longer what stands at the name
static int same_file(int fd, const char *path) {
  struct stat f, p;
  return fstat(fd, &f) == 0 && stat(path, &p) == 0 && f.st_dev == p.st_dev && f.st_ino == p.st_ino;
}
static int do_identity(const char *dir) {
  char a[512], b[512], self[64];
  snprintf(a, sizeof a, "%s/kopie", dir);
  snprintf(b, sizeof b, "%s/datei", dir);
  unlink(a), unlink(b);
  int old = open(b, O_CREAT | O_RDWR, 0640), new = open(a, O_CREAT | O_RDWR, 0600);
  int ok = line(old >= 0 && new >= 0 && write(old, "alt", 3) == 3 && write(new, "neues", 5) == 5 && fsync(old) == 0 && fsync(new) == 0
                && same_file(old, b) && same_file(new, a), "two open files are the ones at their names");
  ok = line(rename(a, b) == 0 && same_file(new, b), "renamed while open: the descriptor is the file at the new name") && ok;
  struct stat s;
  ok = line(!same_file(old, b), "replaced while open: the descriptor is not the new file") && ok;
  ok = line(fstat(old, &s) == 0 && s.st_size == 3 && s.st_nlink == 0 && (s.st_mode & 07777) == 0640, "it keeps its size and mode, without a name") && ok;
  ok = line(fchmod(new, 0600) == 0 && fchmod(new, 0640) == 0 && stat(b, &s) == 0 && (s.st_mode & 07777) == 0640, "fchmod reaches the renamed file") && ok;
  fchmod(old, 0777);
  ok = line(stat(b, &s) == 0 && (s.st_mode & 07777) == 0640, "fchmod of the replaced file leaves the new one alone") && ok;
  char buf[8] = "";
  snprintf(self, sizeof self, "/proc/self/fd/%d", old);
  int again = open(self, O_RDONLY);
  ok = line(again >= 0 && read(again, buf, sizeof buf) == 3 && memcmp(buf, "alt", 3) == 0, "opened again through /proc/self/fd: the replaced file") && ok;
  close(again);
  ok = line(unlink(b) == 0 && close(open(b, O_CREAT | O_RDWR, 0600)) == 0 && !same_file(new, b), "removed and made anew: another file") && ok;
  close(old), close(new), unlink(b);
  return ok;
}

// What rename says about names (a program that moves away what may not be there counts on ENOENT: the
// launcher could not install an app while this was EIO, 23.12.2026)
static int do_names(const char *dir) {
  char a[512], b[512], d[512], x[512];
  snprintf(a, sizeof a, "%s/name-a", dir);
  snprintf(b, sizeof b, "%s/name-b", dir);
  snprintf(d, sizeof d, "%s/name-ordner", dir);
  snprintf(x, sizeof x, "%s/fehlt/x", dir);
  unlink(a), unlink(b), rmdir(d);
  int ok = line(rename(a, b) < 0 && errno == ENOENT, "rename of a name that is not there: ENOENT");
  int fd = open(a, O_CREAT | O_WRONLY, 0640);
  ok = line(fd >= 0 && write(fd, "eins", 4) == 4 && close(fd) == 0, "a small file") && ok;
  ok = line(rename(a, x) < 0 && errno == ENOENT, "into a folder that is not there: ENOENT") && ok;
  ok = line(mkdir(d, 0755) == 0 && rename(a, d) < 0 && errno == EISDIR, "onto a folder: EISDIR") && ok;
  ok = line(rename(d, a) < 0 && errno == ENOTDIR, "a folder onto a file: ENOTDIR") && ok;
  ok = line(rename(a, a) == 0 && size_of(-1, a) == 4, "onto itself: nothing changes") && ok;
  struct stat s;
  ok = line(rename(a, b) == 0 && stat(b, &s) == 0 && s.st_size == 4 && (s.st_mode & 07777) == 0640,
            "moved with its bytes and mode") && ok;
  ok = line(stat(a, &s) < 0 && errno == ENOENT, "the old name is gone") && ok;
  fd = open(a, O_CREAT | O_WRONLY, 0600);
  ok = line(fd >= 0 && write(fd, "zweite", 6) == 6 && rename(a, b) == 0 && write(fd, "!", 1) == 1 && close(fd) == 0
            && size_of(-1, b) == 7, "over a file, written on through the open descriptor") && ok;
  unlink(b), rmdir(d);
  return do_identity(dir) && ok;
}

// A large file that is only read: what was opened stays what is read, also when the file is removed or
// replaced meanwhile and another one is written (it gets the freed blocks first)
#define HELD ((uint64_t)72 * MB)
static int fill_with(const char *path, int c) {
  static char b[1 << 20];
  memset(b, c, sizeof b);
  int fd = open(path, O_CREAT | O_TRUNC | O_WRONLY, 0644), ok = fd >= 0;
  for (uint64_t n = 0; ok && n < HELD; n += sizeof b) ok = write(fd, b, sizeof b) == (ssize_t)sizeof b;
  return ok && fsync(fd) == 0 && close(fd) == 0;
}
static int all_is(int fd, int c) {
  static unsigned char b[1 << 20];
  for (uint64_t n = 0; n < HELD; n += sizeof b) {
    if (pread(fd, b, sizeof b, (off_t)n) != (ssize_t)sizeof b) return 0;
    for (size_t i = 0; i < sizeof b; i++) if (b[i] != c) return 0;
  }
  return 1;
}
// The permission bits a file shows that got `mode`: on a person's drive with ext4 the files group has the owner's rights,
// whatever the file says (fs.rs `disk_attr`: a stick from another computer can be used), everywhere else what was set
static mode_t shown(const char *path, mode_t mode) {
  struct statfs s;
  int drive = !strncmp(path, "/media/", 7) && statfs(path, &s) == 0 && s.f_type == 0xEF53;
  return drive ? mode | (mode >> 3 & 070) : mode;
}
static long number_in(const char *path, const char *key);
// Bytes the drives have read and written for this program (booked when it leaves the processor)
static long moved_so_far(void) {
  usleep(2000);
  return number_in("/proc/self/io", "read_bytes: ") + number_in("/proc/self/io", "write_bytes: ");
}
// A large file gets another name while it is open and grows: it goes on there, and only its entry is written. (Until
// 25.12.2026 a FAT stick got a second copy of it; a file larger than the memory could not be renamed.)
static int do_other_name(const char *dir) {
  char a[512], b[512], end[9] = "";
  snprintf(a, sizeof a, "%s/Der Film.bin", dir);
  snprintf(b, sizeof b, "%s/Derselbe Film.bin", dir);
  int ok = line(fill_with(a, 0x44), "a large file that gets another name"), fd = open(a, O_WRONLY | O_APPEND);
  long before = moved_so_far();
  ok = line(fd >= 0 && write(fd, "eins", 4) == 4 && rename(a, b) == 0 && access(a, F_OK) < 0, "renamed while it grows") && ok;
  long moved = moved_so_far() - before;
  if (moved >= 8 * MB) printf("GROSSDATEI: %ld MiB moved\n", moved / MB);
  ok = line(moved < 8 * MB, "renamed by its name alone") && ok;
  ok = line(write(fd, "zwei", 4) == 4 && close(fd) == 0 && (fd = open(b, O_RDONLY)) >= 0 && size_of(fd, 0) == HELD + 8
                && all_is(fd, 0x44) && pread(fd, end, 8, HELD) == 8 && !strcmp(end, "einszwei") && access(a, F_OK) < 0,
            "written on under its new name") && ok;
  close(fd), unlink(b);
  return ok;
}
static int do_held(const char *dir) {
  char a[512], b[512];
  snprintf(a, sizeof a, "%s/gelesen", dir);
  snprintf(b, sizeof b, "%s/anderes", dir);
  int ok = line(fill_with(a, 0x11), "a large file");
  int fd = open(a, O_RDONLY);
  ok = line(fd >= 0 && unlink(a) == 0 && fill_with(b, 0xEE) && all_is(fd, 0x11), "removed while it is read, another one written: the reader sees its own") && ok;
  close(fd);
  fd = open(b, O_RDONLY);
  ok = line(fd >= 0 && fill_with(a, 0x22) && rename(a, b) == 0 && fill_with(a, 0x33) && all_is(fd, 0xEE), "replaced while it is read: the reader sees the old one") && ok;
  int now = open(b, O_RDONLY);
  ok = line(now >= 0 && all_is(now, 0x22), "who opens it now sees the new one") && ok;
  struct stat f, p;
  ok = line(chmod(b, 0640) == 0 && fstat(now, &f) == 0 && stat(b, &p) == 0 && f.st_ino == p.st_ino && f.st_dev == p.st_dev
                && f.st_mode == p.st_mode && (f.st_mode & 07777) == shown(b, 0640) && f.st_size == (off_t)HELD,
            "fstat of a large file: the file, its mode and size") && ok;
  ok = line(fstat(fd, &f) == 0 && f.st_nlink == 0 && f.st_ino != p.st_ino, "fstat of the replaced one: a file without a name") && ok;
  close(fd), close(now), unlink(a), unlink(b);
  ok = do_other_name(dir) && ok;
  return ok ? printf("GROSSDATEI: GEHALTEN OK\n"), 0 : 1;
}

// A large file with holes (OFFEN-PLAN 3.9): `HOLES` bytes, content only from 100 MiB to 101 MiB. Before
// 24.12.2026 opening it for writing gave EFBIG.
#define HOLES ((uint64_t)200 * MB)
#define DATA_AT ((uint64_t)100 * MB)
static int zeros(int fd, uint64_t off, size_t len) {
  if (pread(fd, got, len, off) != (ssize_t)len) return 0;
  for (size_t i = 0; i < len; i++) if (got[i]) return 0;
  return 1;
}
// places in holes, over the edges of the data, and across the old end; the file ends 5 bytes later
static const struct { uint64_t at; size_t len; } HOLE_WRITES[] = {
  {3, 10}, {10 * (uint64_t)MB + 4095, 8194}, {DATA_AT - 5000, 10000}, {DATA_AT + MB - 1, 70000},
  {150 * (uint64_t)MB, MB}, {HOLES - 95, 100}};
#define HOLE_WRITES_N (sizeof HOLE_WRITES / sizeof *HOLE_WRITES)
static int holes_are(int fd) {
  int ok = 1;
  for (size_t i = 0; i < HOLE_WRITES_N; i++) ok = same(fd, HOLE_WRITES[i].at, HOLE_WRITES[i].len, 0) && ok;
  ok = ok && same(fd, DATA_AT, MB, 0) && size_of(fd, 0) == HOLES + 5;
  return ok && zeros(fd, 13, 9000) && zeros(fd, 10 * (uint64_t)MB, 4095) && zeros(fd, 60 * (uint64_t)MB, MB)
    && zeros(fd, 151 * (uint64_t)MB, MB) && zeros(fd, HOLES - 95 - 5000, 5000);
}
static int do_holes(const char *path) {
  int fd = open(path, O_RDWR), ok = 1;
  if (fd < 0) return printf("GROSSDATEI: FEHLER open of a file with holes for writing: %s\n", strerror(errno)), 1;
  ok = line(size_of(fd, 0) == HOLES && zeros(fd, 0, MB) && same(fd, DATA_AT, MB, 0) && zeros(fd, HOLES - MB, MB), "a file with holes opens for writing") && ok;
  for (size_t i = 0; i < HOLE_WRITES_N; i++) {
    gen(HOLE_WRITES[i].at, want, HOLE_WRITES[i].len);
    ok = pwrite(fd, want, HOLE_WRITES[i].len, HOLE_WRITES[i].at) == (ssize_t)HOLE_WRITES[i].len && ok;
  }
  ok = line(ok && holes_are(fd), "written into its holes, the rest stays zero") && ok;
  // a shared mapping writes into a hole, too
  uint64_t off = 170 * (uint64_t)MB;
  unsigned char *m = mmap(0, 65536, PROT_READ | PROT_WRITE, MAP_SHARED, fd, off);
  int k = m != MAP_FAILED && m[0] == 0;
  if (k) gen(off, m, 65536), k = msync(m, 65536, MS_SYNC) == 0 && munmap(m, 65536) == 0 && same(fd, off, 65536, 0);
  ok = line(k, "mapped and written over a hole") && ok;
  ok = line(fsync(fd) == 0 && holes_are(fd), "stored with fsync") && ok;
  if (close(fd) < 0) return printf("GROSSDATEI: FEHLER close: %s\n", strerror(errno)), 1;
  if (!ok) return 1;
  sync();
  printf("GROSSDATEI: LUECKEN OK\n");
  return 0;
}
static int do_verify_holes(const char *path) {
  int fd = open(path, O_RDONLY);
  int ok = line(fd >= 0 && holes_are(fd) && same(fd, 170 * (uint64_t)MB, 65536, 0), "the file with holes after the hard stop");
  if (ok) printf("GROSSDATEI: LUECKEN OK\n");
  return !ok;
}

// Memory is short while a large file that was read is still in memory (kernel: groups/reclaim.rs)
#define GROUP "/sys/fs/cgroup/apps/knapp"
static int put_in(const char *file, const char *text) {
  char path[128];
  snprintf(path, sizeof path, GROUP "/%s", file);
  int fd = open(path, O_WRONLY), ok = fd >= 0 && write(fd, text, strlen(text)) == (ssize_t)strlen(text);
  close(fd);
  return ok;
}
// the number after `key` in `path` (key "": the first one)
static long number_in(const char *path, const char *key) {
  static char text[16384];
  int fd = open(path, O_RDONLY);
  ssize_t n = 0, r;
  while (fd >= 0 && (r = read(fd, text + n, sizeof text - 1 - n)) > 0) n += r;
  close(fd);
  text[n] = 0;
  char *at = strstr(text, key);
  return at ? strtol(at + strlen(key), 0, 10) : -1;
}
static long ms_of(clockid_t clock) {
  struct timespec t;
  clock_gettime(clock, &t);
  return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}
static long ms_now(void) { return ms_of(CLOCK_MONOTONIC); }
// child in the group: reads `mb` MiB of the file, then uses `more` MiB of its own (0: all that is free but
// 180 MiB), then reads the file again. Ended by the kernel if the file's pages did not go
static int tight(const char *path, long mb, long more) {
  if (!put_in("cgroup.procs", "0")) return 2;
  int fd = open(path, O_RDONLY);
  if (fd < 0 || !same(fd, 0, (uint64_t)mb * MB, 0)) return 3;
  long held = number_in(GROUP "/memory.current", "") / MB;
  if (!more) more = number_in("/proc/meminfo", "MemFree:") / 1024 - 180;
  unsigned char *own = mmap(0, more * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  long t0 = ms_now(), away = t0 - ms_of(CLOCK_THREAD_CPUTIME_ID);
  if (own == MAP_FAILED) return 4;
  for (long i = 0; i < more * MB; i += 4096) own[i] = 1;
  long now = ms_now(), ms = now - t0;
  away = now - ms_of(CLOCK_THREAD_CPUTIME_ID) - away;
  printf("GROSSDATEI: (%ld MiB with %ld MiB of the file read, then %ld MiB more in %ld ms, %ld of them off the processor)\n", held, mb, more, ms, away);
  // who is slowed down at memory.high stands still, many times this long; how fast the pages come is the host's affair
  // (847 MiB took 7376 and 8585 ms on a busy one, run 51892017010, and counted as slowed down)
  int slowed = away >= 3000 + 5 * more, whole = same(fd, 0, 16 * (uint64_t)MB, 0);
  if (held < mb || slowed || !whole) printf("GROSSDATEI: FEHLER %s\n", held < mb ? "the file's pages were not there" : slowed ? "slowed down" : "the file reads differently");
  fflush(stdout);
  return held < mb || slowed || !whole;
}
static int in_group(const char *path, long mb, long more) {
  int st = -1;
  fflush(stdout);
  pid_t c = fork();
  if (c == 0) _exit(tight(path, mb, more));
  if (c < 0 || waitpid(c, &st, 0) != c) return 0;
  if (st) printf("GROSSDATEI: (the child ended with status %#x)\n", st);
  return st == 0;
}
// child in the group: reads the file of `mb` MiB at `path` in large pieces, for which the group has no room either
static int larger_than_group(const char *path, long mb) {
  if (!put_in("cgroup.procs", "0")) return 2;
  int fd = open(path, O_RDONLY);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open: %s\n", strerror(errno)), fflush(stdout), 3;
  int ok = same(fd, 0, (uint64_t)mb * MB, 1) && read(fd, got, 1) == 0 && same(fd, MB / 2 + 7, 3 * (uint64_t)MB, 0);
  static unsigned char large[8 * MB];
  ssize_t n = pread(fd, large, sizeof large, 5 * (off_t)MB);
  for (int i = 0; ok && i < 8; i++) {
    gen((uint64_t)(5 + i) * MB, want, MB);
    ok = n == (ssize_t)sizeof large && memcmp(large + i * MB, want, MB) == 0;
  }
  if (!ok) printf("GROSSDATEI: FEHLER content, or pread gave %zd of %zu bytes\n", n, sizeof large);
  return fflush(stdout), !ok;
}
// a file that memory holds as a whole (below 64 MiB): opened by a group with less memory than that it is read page by
// page (`ENOMEM` until 25.12.2026, also where free memory lay in pieces – the backup's packs on CI)
static int do_middle(const char *dir) {
  char path[512];
  snprintf(path, sizeof path, "%s/mittel", dir);
  int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644), st = -1;
  for (uint64_t i = 0; fd >= 0 && i < 40; i++) {
    fill(i);
    if (write(fd, buf, MB) != MB) return line(0, "a file of 40 MiB written");
  }
  int ok = line(close(fd) == 0 && put_in("memory.max", "24M"), "a file of 40 MiB, a group of 24 MiB");
  fflush(stdout);
  pid_t c = fork();
  if (c == 0) _exit(larger_than_group(path, 40));
  ok = line(waitpid(c, &st, 0) == c && st == 0, "who has less memory than the file reads it all the same") && ok;
  return unlink(path) == 0 && put_in("memory.max", "96M") && ok;
}
static int do_tight(const char *path, const char *dir) {
  long before = number_in("/proc/ultar/gruppen", "zurueckgeholt ");
  int ok = line(mkdir(GROUP, 0755) == 0 && put_in("memory.max", "96M"), "a group of 96 MiB");
  ok = do_middle(dir) && ok;
  ok = line(in_group(path, 40, 80), "the pages of a file that was read go before its reader is ended at memory.max") && ok;
  ok = line(number_in(GROUP "/memory.events", "oom_kill ") == 0, "nobody was ended") && ok;
  ok = line(put_in("memory.max", "max") && put_in("memory.high", "96M") && in_group(path, 40, 80), "they go before it is slowed down at memory.high") && ok;
  ok = line(put_in("memory.high", "max") && in_group(path, 200, 0), "they go when the whole machine is short") && ok;
  long back = number_in("/proc/ultar/gruppen", "zurueckgeholt ") - before, left = 0;
  // (the files of a process that ended are closed right after its parent has heard of it)
  for (long end = ms_now() + 2000; (left = number_in(GROUP "/memory.current", "")) != 0 && ms_now() < end;) usleep(5000);
  printf("GROSSDATEI: (%ld MiB taken back, %ld bytes still charged)\n", back / MB, left);
  ok = line(back >= 60 * (long)MB && left == 0 && rmdir(GROUP) == 0, "counted, and nothing stays charged") && ok;
  if (ok) printf("GROSSDATEI: KNAPP OK\n");
  return !ok;
}

// Private mappings of a file, as the loader makes them of a program and its libraries (kernel: shm.rs `lend` and
// `copy`). Until 25.12.2026 each took a buffer of its own size in one piece: Ultar Office (152 MiB) did not start any
// more after an hour and a half, with 3.9 GiB free
static long free_mb(void) { return number_in("/proc/meminfo", "MemFree:") / 1024; }
// leaves free memory in pieces of 2 MiB and one of 200 MiB at most: takes all but that, gives every second piece back
static int in_pieces(void) {
  long mb = (free_mb() - 200) / 4 * 4;
  unsigned char *own = mmap(0, mb * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (own == MAP_FAILED) return 0;
  for (long i = 0; i < mb * MB; i += 4096) own[i] = 1;
  for (long i = 0; i < mb; i += 4) if (madvise(own + i * MB, 2 * MB, MADV_DONTNEED)) return 0;
  return free_mb() > SIZE_MB + 150;
}
// `m` holds the bytes of the file from `off` on: looked at every 37 MiB and at the end
static int holds(const unsigned char *m, uint64_t off, uint64_t len) {
  int ok = 1;
  for (uint64_t at = 0; at < len; at += 37 * (uint64_t)MB) {
    uint64_t here = at + MB > len ? len - MB : at;
    gen(off + here, want, MB);
    ok = !memcmp(m + here, want, MB) && ok;
  }
  gen(off + len - MB, want, MB);
  return !memcmp(m + len - MB, want, MB) && ok;
}
static int do_private(const char *path) {
  int fd = open(path, O_RDONLY), ok = line(fd >= 0 && size_of(fd, 0) == BASE && in_pieces(), "free memory lies in pieces");
  long before = free_mb();
  unsigned char *a = mmap(0, BASE, PROT_READ, MAP_PRIVATE, fd, 0), *b = mmap(0, BASE, PROT_READ, MAP_PRIVATE, fd, 0);
  if (a == MAP_FAILED || b == MAP_FAILED) return printf("GROSSDATEI: FEHLER private mapping of %d MiB, %ld MiB free: %s\n", SIZE_MB, before, strerror(errno)), 1;
  long taken_mb = before - free_mb();
  printf("GROSSDATEI: (%ld MiB free, two mappings of %d MiB took %ld)\n", before, SIZE_MB, taken_mb);
  ok = line(holds(a, 0, BASE) && holds(b, 0, BASE), "a file larger than every piece is mapped private, twice") && ok;
  ok = line(taken_mb < SIZE_MB + 32, "its pages are in memory once") && ok;
  // made writable: a copy of these pages, for this mapping alone
  int r = mprotect(a + 5 * MB, 2 * MB, PROT_READ | PROT_WRITE) == 0;
  if (r) memset(a + 5 * MB + 100, 0x5a, MB);
  gen(5 * MB, want, 100);
  r = r && !memcmp(a + 5 * MB, want, 100) && a[5 * MB + 100] == 0x5a && a[6 * MB + 99] == 0x5a && holds(a + 7 * MB, 7 * MB, 40 * MB);
  ok = line(r && holds(b, 0, 40 * MB) && same(fd, 0, 40 * MB, 0), "written after mprotect: in this mapping alone") && ok;
  // mapped writable from the start, as a program's data is
  unsigned char *c = mmap(0, 100 * MB, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 100 * MB);
  r = c != MAP_FAILED && holds(c, 100 * MB, 100 * MB);
  if (r) memset(c + 3 * MB, 0x5a, MB);
  ok = line(r && holds(a + 100 * MB, 100 * MB, 40 * MB) && same(fd, 100 * MB, 8 * MB, 0), "mapped writable: a copy") && ok;
  r = munmap(a, BASE) == 0 && munmap(b, BASE) == 0 && munmap(c, 100 * MB) == 0 && close(fd) == 0;
  printf("GROSSDATEI: (%ld MiB free afterwards)\n", free_mb());
  ok = line(r && free_mb() > before - 16, "nothing of it stays in memory") && ok;
  if (ok) printf("GROSSDATEI: PRIVAT OK\n");
  return !ok;
}

// two threads, or two programs that share this page, each on a processor of its own: the one that is not on the first stores,
// the other one does there what `other_does` says: w(arten) an exception, a(ufrufen) a system call, r(echnen) nothing but
// compute, s(perre) ask for the size of the file `asked`
static struct {
  volatile int at[2], taken;
  // rounds of each, ms the storing took (-1: not yet, -2: it failed), how far the other one got meanwhile (percent of its rounds
  // before), ms it waited for an answer on the first processor in all; the questions from SETTLED_MS after the storing began
  // on: how many, ms for all of them, for the longest; ms the other one was on no processor
  volatile long rounds[2], took, meanwhile, waited, asked, spent, longest, began, away;
} *two;
#define SETTLED_MS 3000 // the first pieces that go to a disk can be large: how slow it is shows then
static int store_fd, other_does;
static char asked[600];
// the processor this thread is on right now (its APIC id; the first one has 0)
static int here(void) {
  unsigned a = 1, b, c = 0, d;
  __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
  return b >> 24;
}
// out of the handler without `rt_sigreturn`: that is a system call, and a thread that waits with one gives its processor up
// (until 26.12.2026 it did so in every second run, and nothing was held up)
static __thread jmp_buf back;
static void go_on(int sig) {
  (void)sig;
  _longjmp(back, 1);
}
static void one_round(int me) {
  two->at[me] = here(), two->rounds[me]++;
  if (other_does == 'a') syscall(SYS_getppid);
  if (other_does == 'w' && !_setjmp(back)) __asm__ volatile("ud2");
  if (other_does != 's') return;
  struct stat s;
  long from = ms_now();
  stat(asked, &s);
  long ms = ms_now() - from;
  if (two->taken && two->at[me] == 0 && here() == 0) two->waited += ms;
  if (two->began && two->took == -1 && from - two->began > SETTLED_MS) {
    two->asked++, two->spent += ms;
    if (ms > two->longest) two->longest = ms;
  }
  if (two->taken && two->at[me]) usleep(1000); // (perhaps it goes on on the first processor)
}
// the longest time in which nobody read the keyboard, the pointer and the network since `from` (us): the kernel names it for each
// of the last eight spans of ten seconds, the running one first; they go to `each`
static long longest_pause(long from, char *each, size_t room) {
  char text[2048] = "", *at;
  int fd = open("/proc/ultar/zeitplan", O_RDONLY);
  long most = -1, spans = ms_now() / 10000 - from / 10000 + 1;
  *each = 0;
  if (fd >= 0 && read(fd, text, sizeof text - 1) > 0 && (at = strstr(text, "takt_pause_us"))) {
    at += strlen("takt_pause_us");
    snprintf(each, room, "%.*s", (int)strcspn(at, "\n"), at);
    for (; spans > 0 && *at == ' '; spans--) {
      long one = strtol(at, &at, 10);
      if (one > most) most = one;
    }
  }
  close(fd);
  return most;
}
static void *one_of_two(void *which) {
  long me = (long)which, other = 1 - me, stores = 0, away = ms_now() - ms_of(CLOCK_THREAD_CPUTIME_ID);
  while (two->took == -1) {
    one_round(me);
    if (me == 0 && two->at[0] && two->at[1]) usleep(1000); // (neither is on the first processor: this one is given another)
    if (two->at[me] == 0 || two->at[other] != 0 || two->taken) continue;
    long from = ms_now(), before = two->rounds[other];
    while (ms_now() < from + 100) two->rounds[me]++;
    long rate = (two->rounds[other] - before) / (ms_now() - from);
    if (here() == 0 || two->at[other] != 0 || rate == 0 || __sync_lock_test_and_set(&two->taken, 1)) continue;
    printf("GROSSDATEI: SPEICHERT\n"), fflush(stdout), stores = 1;
    two->began = from = ms_now(), before = two->rounds[other];
    int ok = fsync(store_fd) == 0;
    char each[200];
    long ms = ms_now() - from, pause = longest_pause(from, each, sizeof each);
    two->meanwhile = (two->rounds[other] - before) / rate * 100 / (ms + 1);
    if (other_does == 's') printf("GROSSDATEI: PAUSE %ld.%ld ms (us in je 10 s, die letzten zuerst:%s)\n", pause / 1000, pause / 100 % 10, each);
    two->took = ok ? ms : -2;
  }
  if (!stores) two->away = ms_now() - ms_of(CLOCK_THREAD_CPUTIME_ID) - away;
  return 0;
}
static int do_wait(const char *path, int how) {
  struct sigaction on = {.sa_handler = go_on, .sa_flags = SA_NODEFER};
  pthread_t t;
  pid_t c = 1;
  two = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
  int ok = two != MAP_FAILED && (store_fd = open(path, O_RDWR | O_CREAT | O_TRUNC, 0644)) >= 0 && sigaction(SIGILL, &on, 0) == 0;
  for (int i = 0; ok && i < (how == 'r' ? 12 : how == 's' ? 24 : 48); i++) fill(i), ok = write(store_fd, buf, MB) == MB;
  if (ok) two->at[0] = two->at[1] = -1, two->took = -1, other_does = how;
  if (ok && how == 's') {
    snprintf(asked, sizeof asked, "%s.klein", path);
    ok = close(open(asked, O_CREAT | O_WRONLY, 0644)) == 0 && (c = fork()) >= 0;
    if (c == 0) one_of_two((void *)1), _exit(0);
  } else ok = ok && pthread_create(&t, 0, one_of_two, (void *)1) == 0;
  if (!ok) return printf("GROSSDATEI: FEHLER %s\n", strerror(errno)), 1;
  one_of_two(0);
  how == 's' ? waitpid(c, 0, 0) : pthread_join(t, 0);
  // (between two pieces of the file the program that asks gets some answers)
  long average = two->asked ? two->spent / two->asked : 0, half = two->took / 2;
  // whoever waits with an exception keeps its processor, whoever waits with a system call does not
  int wrong = how == 's' ? two->waited < half : how != 'r' && (two->meanwhile > 5 || (how == 'w') != (two->away < half));
  if (two->took < 0 || wrong)
    return printf("GROSSDATEI: FEHLER fsync %ld ms, the other one got on with %ld %% of its rounds, was on no processor for %ld ms, waited "
                  "%ld ms on the first one, %ld ms on average, %ld ms at most\n", two->took, two->meanwhile, two->away, two->waited, average, two->longest), 1;
  if (how == 'r') printf("GROSSDATEI: GERECHNET %ld %%\n", two->meanwhile);
  else if (how == 's')
    printf("GROSSDATEI: GEWARTET %ld s, %ld Fragen, im Mittel %ld ms, hoechstens %ld ms, %ld ms auf dem ersten Prozessor\n",
           two->took / 1000, two->asked, average, two->longest, two->waited);
  else printf("GROSSDATEI: GEWARTET %ld s\n", two->took / 1000);
  return 0;
}

static int do_anew(const char *path) {
  int ok = line(size_of(-1, path) > BASE, "a file larger than memory may hold is there");
  int fd = open(path, O_WRONLY | O_TRUNC);
  ok = line(fd >= 0 && size_of(fd, 0) == 0, "opened with O_TRUNC it is empty") && ok;
  if (fd < 0) return printf("GROSSDATEI: FEHLER open with O_TRUNC: %s\n", strerror(errno)), 1;
  ok = line(write(fd, "kurz", 4) == 4 && close(fd) == 0 && size_of(-1, path) == 4, "and holds what is written then") && ok;
  if (ok) printf("GROSSDATEI: NEU OK\n");
  return !ok;
}

int main(int argc, char **argv) {
  if (argc < 3) return printf("usage: grossdatei names|held|write|verify|append|verify-append|offen|sync|verify-sync|luecken|verify-luecken|knapp|privat|neu|warten|aufrufen|rechnen|sperre <dir>\n"), 2;
  char path[512];
  snprintf(path, sizeof path, "%s/gross", argv[2]);
  if (strcmp(argv[1], "names") == 0) return do_names(argv[2]) ? printf("GROSSDATEI: NAMEN OK\n"), 0 : 1;
  if (strcmp(argv[1], "held") == 0) return do_held(argv[2]);
  if (strstr(argv[1], "luecken")) {
    snprintf(path, sizeof path, "%s/luecken", argv[2]);
    return argv[1][0] == 'v' ? do_verify_holes(path) : do_holes(path);
  }
  if (strcmp(argv[1], "write") == 0) return do_names(argv[2]) ? do_write(path) : 1;
  if (strcmp(argv[1], "knapp") == 0) return do_tight(path, argv[2]);
  if (strcmp(argv[1], "privat") == 0) return do_private(path);
  if (strcmp(argv[1], "neu") == 0) return do_anew(path);
  if (!strcmp(argv[1], "warten") || !strcmp(argv[1], "aufrufen") || !strcmp(argv[1], "rechnen") || !strcmp(argv[1], "sperre"))
    return do_wait(path, argv[1][0]);
  if (strcmp(argv[1], "append") == 0) return do_append(path);
  if (strcmp(argv[1], "offen") == 0) return do_open(path);
  if (strcmp(argv[1], "sync") == 0) return do_sync(path);
  if (strcmp(argv[1], "verify-sync") == 0) return !small(path, 1) || do_verify(path, GROWN + ADD_OPEN);
  if (strcmp(argv[1], "verify-append") == 0) return do_verify(path, GROWN);
  return !as_given(path) || do_verify(path, BASE);
}
