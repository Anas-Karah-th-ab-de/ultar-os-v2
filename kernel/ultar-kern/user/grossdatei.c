// GROSSDATEI - a file larger than the kernel holds in memory while it is written (the limit is
// 64 MiB on a small machine): 300 MiB written in a row go to the disk piece by piece.
//   grossdatei write <dir>   writes <dir>/gross, ends with "GROSSDATEI: GESCHRIEBEN"
//   grossdatei verify <dir>  reads it back byte for byte, ends with "GROSSDATEI: ALLES OK"
// Also checked: the size while writing, and that writing in the middle of such a file is refused
// instead of damaging it.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define MB (1 << 20)
#define SIZE_MB 300
static uint64_t buf[MB / 8];

static void fill(uint64_t mb) {
  for (uint64_t i = 0; i < MB / 8; i++) buf[i] = (mb << 32 | i) * 0x9e3779b97f4a7c15ull;
}

static int do_write(const char *path) {
  int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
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
  }
  struct stat st;
  fstat(fd, &st);
  printf("GROSSDATEI: %s size while open: %lld\n", st.st_size == (off_t)SIZE_MB * MB ? "ok  " : "FAIL", (long long)st.st_size);
  int back = pwrite(fd, "x", 1, 5) < 0;
  printf("GROSSDATEI: %s writing into the middle is refused (errno %d)\n", back ? "ok  " : "FAIL", back ? errno : 0);
  if (close(fd) < 0) return printf("GROSSDATEI: FEHLER close: %s\n", strerror(errno)), 1;
  if (stat(path, &st) < 0 || st.st_size != (off_t)SIZE_MB * MB) return printf("GROSSDATEI: FEHLER size after close: %lld\n", (long long)st.st_size), 1;
  if (!back) return 1;
  sync();
  printf("GROSSDATEI: GESCHRIEBEN\n");
  return 0;
}

static int do_verify(const char *path) {
  static uint64_t got[MB / 8];
  int fd = open(path, O_RDONLY);
  if (fd < 0) return printf("GROSSDATEI: FEHLER open: %s\n", strerror(errno)), 1;
  for (uint64_t mb = 0; mb < SIZE_MB; mb++) {
    fill(mb);
    size_t done = 0;
    while (done < MB) {
      ssize_t r = read(fd, (char *)got + done, MB - done);
      if (r <= 0) return printf("GROSSDATEI: FEHLER read at %llu MiB: %zd\n", (unsigned long long)mb, r), 1;
      done += r;
    }
    if (memcmp(got, buf, MB)) return printf("GROSSDATEI: FEHLER content differs in MiB %llu\n", (unsigned long long)mb), 1;
  }
  char one;
  if (read(fd, &one, 1) != 0) return printf("GROSSDATEI: FEHLER the file is longer than written\n"), 1;
  printf("GROSSDATEI: ALLES OK\n");
  return 0;
}

int main(int argc, char **argv) {
  if (argc < 3) return printf("usage: grossdatei write|verify <dir>\n"), 2;
  char path[512];
  snprintf(path, sizeof path, "%s/gross", argv[2]);
  return strcmp(argv[1], "write") == 0 ? do_write(path) : do_verify(path);
}
