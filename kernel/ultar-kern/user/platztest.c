// PLATZTEST - `fallocate` on a file: its blocks get their place at once and are not written (tools/kern-test/ext4-gross.sh)
//   platztest anlegen <dir> [langsam]  <dir>/platz (150 MiB, more than the kernel holds in memory) gets its place, reads as
//                                      zeros and takes what is written into it; ends with "PLATZTEST: ANGELEGT". `langsam`:
//                                      a file system without extents (ext3), where the zeros are written. <dir>/platz-leer gets
//                                      only its place (80 MiB)
//   platztest pruefen <dir>            after a hard stop: size, content and zeros; written on and removed, and the room is
//                                      back; ends with "PLATZTEST: ALLES OK"
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/vfs.h>
#include <time.h>
#include <unistd.h>

#define MB ((uint64_t)1 << 20)
// not whole blocks on purpose: the second piece goes on in a partly filled one
#define SIZE (150 * MB + 1234)
#define MORE (10 * MB + 99)
#define EMPTY (80 * MB)
#define FAST_MS 2000
static unsigned char got[4 * 4096], mine[3 * 4096 + 11];
static int bad;

static int line(int ok, const char *what) {
  printf("PLATZTEST: %s %s\n", ok ? "ok  " : "FAIL", what);
  bad |= !ok;
  return ok;
}
static uint64_t room(const char *dir) {
  struct statfs s;
  return statfs(dir, &s) < 0 ? 0 : (uint64_t)s.f_bfree * s.f_bsize;
}
static uint64_t size_of(int fd) {
  struct stat st;
  return fstat(fd, &st) < 0 ? (uint64_t)-1 : (uint64_t)st.st_size;
}
static long ms_now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}
// `n` bytes at `at` are `what`
static int all(int fd, uint64_t at, size_t n, int what) {
  if (pread(fd, got, n, at) != (ssize_t)n) return 0;
  for (size_t i = 0; i < n; i++) if (got[i] != what) return 0;
  return 1;
}
static int put(int fd, uint64_t at, size_t n) { return pwrite(fd, mine, n, at) == (ssize_t)n; }
static int refused(int r, int why) { return r < 0 && errno == why; }

// what is written into it: at the start, across blocks in the middle, and up to the end
static const uint64_t AT[] = {5, 75 * MB - 4097, SIZE - sizeof mine};
static int written(int fd) {
  int ok = 1;
  for (int i = 0; i < 3; i++) ok = all(fd, AT[i], sizeof mine, 0xa5) && ok;
  return ok;
}
// and what lies beside it: zeros
static int beside(int fd) {
  return all(fd, 0, 5, 0) && all(fd, AT[0] + sizeof mine, 5000, 0) && all(fd, AT[1] - 5000, 5000, 0) &&
         all(fd, AT[1] + sizeof mine, 5000, 0) && all(fd, 33 * MB, 16384, 0) && all(fd, AT[2] - 5000, 5000, 0);
}

// the free blocks hold what a removed file left in them: nobody is to read that in the zeros of the next one
static int litter(const char *path) {
  static char old[1 << 20];
  int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0600), ok = fd >= 0;
  memset(old, 0x5a, sizeof old);
  for (uint64_t done = 0; ok && done < SIZE + MORE; done += sizeof old) ok = write(fd, old, sizeof old) == (ssize_t)sizeof old;
  ok = fsync(fd) == 0 && close(fd) == 0 && unlink(path) == 0 && ok;
  sync();
  return ok;
}

static int make(const char *dir, const char *path, int slow) {
  line(litter(path), "a file of that size was there before, and was removed");
  uint64_t before = room(dir);
  int fd = open(path, O_RDWR | O_CREAT | O_TRUNC, 0644);
  if (fd < 0) return printf("PLATZTEST: FEHLER open: %s\n", strerror(errno)), 1;
  long from = ms_now();
  int r = fallocate(fd, 0, 0, SIZE);
  long ms = ms_now() - from;
  printf("PLATZTEST: fallocate %d (%s), %ld ms\n", r, r ? strerror(errno) : "ok", ms);
  line(r == 0 && size_of(fd) == SIZE, "a large file gets its place");
  if (!slow) line(ms < FAST_MS, "at once: its blocks are not written");
  line(room(dir) + SIZE <= before + MB, "nobody else gets that room");
  line(all(fd, 0, 16384, 0) && all(fd, 75 * MB, 16384, 0) && all(fd, SIZE - 777, 777, 0), "it reads as zeros");
  for (int i = 0; i < 3; i++) line(put(fd, AT[i], sizeof mine), "it takes what is written into it");
  line(written(fd) && beside(fd) && size_of(fd) == SIZE, "that is read, zeros beside it");
  // refused, and the file stays as it is (Linux takes all there is before it says so: not there, it is somebody's disk)
  if (access("/proc/ultar", F_OK) == 0) line(refused(fallocate(fd, 0, 0, before + SIZE), ENOSPC) && size_of(fd) == SIZE, "more than there is: no space");
  line(refused(fallocate(fd, FALLOC_FL_KEEP_SIZE, 0, 4096), EOPNOTSUPP) && refused(fallocate(fd, 0, 0, 0), EINVAL), "what it does not know, it says");
  int only = open(path, O_RDONLY);
  line(refused(fallocate(only, 0, 0, 2 * SIZE), EBADF) && size_of(fd) == SIZE, "a reader changes nothing");
  close(only);
  line(fallocate(fd, 0, SIZE, MORE) == 0 && size_of(fd) == SIZE + MORE && all(fd, SIZE, 10000, 0), "it grows behind a partly filled block");
  // through a mapping, and after an fsync
  line(fsync(fd) == 0 && put(fd, 120 * MB + 1, 7) && all(fd, 120 * MB + 1, 7, 0xa5) && all(fd, 120 * MB + 8, 4096, 0), "written on after an fsync");
  char *m = mmap(0, MB, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 40 * MB);
  if (m != MAP_FAILED) m[4096] = 0x5a;
  line(m != MAP_FAILED && munmap(m, MB) == 0 && all(fd, 40 * MB + 4096, 1, 0x5a), "written through a mapping");
  line(written(fd) && beside(fd) && close(fd) == 0, "closed");
  // a small file, as programs make them with posix_fallocate
  char small[600];
  snprintf(small, sizeof small, "%s-klein", path);
  fd = open(small, O_RDWR | O_CREAT | O_TRUNC, 0644);
  line(posix_fallocate(fd, 0, 3 * MB + 5) == 0 && size_of(fd) == 3 * MB + 5 && all(fd, 3 * MB, 5, 0) && close(fd) == 0, "a small one, too");
  // one that nobody writes into: closed, its extents say so on the disk (ext4-gross.sh looks there)
  snprintf(small, sizeof small, "%s-leer", path);
  fd = open(small, O_RDWR | O_CREAT | O_TRUNC, 0644);
  line(fallocate(fd, 0, 0, EMPTY) == 0 && close(fd) == 0, "one that stays empty");
  if (!bad) printf("PLATZTEST: ANGELEGT\n");
  return bad;
}

static int check(const char *dir, const char *path) {
  uint64_t before = room(dir);
  int fd = open(path, O_RDWR);
  if (fd < 0) return printf("PLATZTEST: FEHLER open: %s\n", strerror(errno)), 1;
  line(size_of(fd) == SIZE + MORE, "its size after the hard stop");
  line(written(fd) && all(fd, 120 * MB + 1, 7, 0xa5) && all(fd, 40 * MB + 4096, 1, 0x5a), "what was written into it");
  line(beside(fd) && all(fd, SIZE, 10000, 0) && all(fd, SIZE + MORE - 9, 9, 0), "zeros where nothing was");
  line(put(fd, 60 * MB, sizeof mine) && all(fd, 60 * MB, sizeof mine, 0xa5) && all(fd, 60 * MB + sizeof mine, 4096, 0), "written on");
  uint64_t end = SIZE + MORE, more = 3 * MB + 7;
  line(fallocate(fd, 0, end, more) == 0 && size_of(fd) == end + more && all(fd, end - 9, 10000, 0) && all(fd, end + more - 9000, 9000, 0), "it grows once more");
  line(put(fd, end + 2 * MB, sizeof mine) && all(fd, end + 2 * MB, sizeof mine, 0xa5) && all(fd, end + 2 * MB - 5000, 5000, 0) && written(fd), "and takes what is written there");
  line(close(fd) == 0 && unlink(path) == 0, "removed");
  char other[600];
  snprintf(other, sizeof other, "%s-leer", path);
  fd = open(other, O_RDONLY);
  line(size_of(fd) == EMPTY && all(fd, 0, 16384, 0) && all(fd, 41 * MB, 16384, 0) && all(fd, EMPTY - 16384, 16384, 0), "the empty one reads as zeros");
  line(close(fd) == 0 && unlink(other) == 0, "removed as well");
  sync();
  line(room(dir) >= before + EMPTY, "the room of both is back");
  if (!bad) printf("PLATZTEST: ALLES OK\n");
  return bad;
}

int main(int argc, char **argv) {
  if (argc < 3) return printf("usage: platztest anlegen|pruefen <dir> [langsam]\n"), 2;
  char path[512];
  snprintf(path, sizeof path, "%s/platz", argv[2]);
  memset(mine, 0xa5, sizeof mine);
  return argv[1][0] == 'a' ? make(argv[2], path, argc > 3) : check(argv[2], path);
}
