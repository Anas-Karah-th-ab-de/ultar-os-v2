// WECHSELTEST - an ejected drive as a raw node for the drive service (rawpart/wechsel.rs, OFFEN-PLAN 9.9d).
//   wechseltest <name> <program> [arguments]   <name>: the drive's place below /media, mounted now. Checks who
//                             may open /dev/ultar/wechsel/<name> and when, runs the program (which gets the node as
//                             its last argument) as the drive service's user, mounts the drive again.
//                             Ends with "WECHSELTEST: ALLES OK <name>"
//   wechseltest --geraet …    the same with a drive people buy (geraet-stick.sh): it may know no BLKDISCARD, and what
//                             it reads where it let go is its own affair – what lies beside that stays all the same
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define VOLUMED 828
static int fails;

static void check(int ok, const char *what) {
  printf("%s %s%s%s\n", ok ? "ok    " : "FEHLER", what, ok ? "" : ": ", ok ? "" : strerror(errno));
  fails += !ok;
}

// open(node, flags) as user `uid`: 0 or the error
static int open_as(int uid, const char *node, int flags) {
  pid_t c = fork();
  if (c == 0) {
    if (setresgid(uid, uid, uid) || setresuid(uid, uid, uid)) _exit(255);
    int fd = open(node, flags);
    _exit(fd < 0 ? errno : 0);
  }
  int st = -1;
  waitpid(c, &st, 0);
  return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

// The drive is told that a range holds nothing any more (BLKDISCARD, rawpart/discard.rs): QEMU's stick gives zeros
// back there, its card ones; what lies beside it stays. In the last MiB of the open node `fd`, which ends at `end`.
static int discards(int fd, off_t end) {
  static unsigned char a[1 << 20], b[1 << 20];
  enum { DISCARD = 0x1277, SECURE = 0x127d, HALF = 1 << 19 };
  off_t at = end - sizeof a;
  unsigned long long half[2] = {at, HALF}, odd[2] = {at + 1, 512}, over[2] = {at, 2 * sizeof a}, wrap[2] = {512, -512ULL};
  memset(a, 0xa5, sizeof a);
  int fine = pwrite(fd, a, sizeof a, at) == sizeof a && pread(fd, b, sizeof b, at) == sizeof b && !memcmp(a, b, sizeof a);
  fine &= ioctl(fd, DISCARD, odd) < 0 && errno == EINVAL;
  fine &= ioctl(fd, DISCARD, over) < 0 && errno == EINVAL;
  fine &= ioctl(fd, DISCARD, wrap) < 0 && errno == EINVAL;
  fine &= ioctl(fd, DISCARD, (void *)8) < 0 && errno == EFAULT;
  fine &= ioctl(fd, SECURE, half) < 0 && errno == EOPNOTSUPP;
  if (!fine) return 1;
  if (ioctl(fd, DISCARD, half) != 0) return errno == EOPNOTSUPP ? 6 : 2;
  if (pread(fd, b, sizeof b, at) != sizeof b) return 3;
  if (memcmp(a + HALF, b + HALF, HALF)) return 5;
  for (int i = 1; i < HALF; i++)
    if (b[i] != b[0]) return 4;
  return b[0] == 0xa5 ? 4 : 0;
}

// The same on a node open for reading only: 0 or the error
static int discard_readonly(const char *node) {
  pid_t c = fork();
  if (c == 0) {
    unsigned long long first[2] = {0, 512};
    int fd = setresuid(VOLUMED, VOLUMED, VOLUMED) ? -1 : open(node, O_RDONLY);
    _exit(fd < 0 ? 255 : ioctl(fd, 0x1277, first) < 0 ? errno : 0);
  }
  int st = -1;
  waitpid(c, &st, 0);
  return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

int main(int argc, char **argv) {
  int device = argc > 1 && !strcmp(argv[1], "--geraet");
  argc -= device, argv += device;
  if (argc < 3) return printf("usage: wechseltest <name> <program> [arguments]\n"), 2;
  char at[256], node[256];
  struct stat s;
  snprintf(at, sizeof at, "/media/%s", argv[1]);
  snprintf(node, sizeof node, "/dev/ultar/wechsel/%s", argv[1]);
  check(open_as(VOLUMED, node, O_RDWR) == EBUSY, "eingehaengt: nicht zu beschreiben");
  check(open_as(VOLUMED, node, O_RDONLY) == 0, "eingehaengt: der Dienst liest den Namen darin");
  check(open_as(0, node, O_RDONLY) == EACCES && open_as(1000, node, O_RDONLY) == EACCES, "eingehaengt: sonst niemand");
  check(umount(at) == 0, "ausgeworfen");
  check(stat(node, &s) == 0 && S_ISBLK(s.st_mode) && s.st_uid == VOLUMED && (s.st_mode & 0777) == 0600, "der Knoten ist da und gehoert dem Dienst");
  check(open_as(0, node, O_RDWR) == EACCES, "root bekommt ihn nicht");
  check(open_as(1000, node, O_RDONLY) == EACCES, "eine Person bekommt ihn nicht");
  check(open_as(VOLUMED, "/dev/ultar/wechsel/virtio0-0", O_RDWR) == ENOENT, "eine eingebaute Platte hat keinen Knoten");
  // held open by the service: nobody else gets it, and it is not mounted
  int p[2], q[2];
  char c;
  if (pipe(p) || pipe(q)) return 1;
  pid_t holder = fork();
  if (holder == 0) {
    int fd = setresuid(VOLUMED, VOLUMED, VOLUMED) ? -1 : open(node, O_RDWR);
    close(q[1]);
    off_t end = fd < 0 ? -1 : lseek(fd, 0, SEEK_END);
    char sector[512];
    int fine = fd >= 0 && end > 0 && pread(fd, sector, 512, end - 512) == 512 && pread(fd, sector, 512, end) == 0
               && pwrite(fd, sector, 512, end) < 0;
    if (write(p[1], fine ? "j" : "n", 1) != 1) _exit(1);
    char how = fine ? '0' + discards(fd, end) : '9';
    if (write(p[1], &how, 1) != 1 || read(q[0], &c, 1) != 0) _exit(1);
    _exit(0);
  }
  check(read(p[0], &c, 1) == 1 && c == 'j', "der Dienst oeffnet ihn, er endet mit der Partition");
  check(read(p[0], &c, 1) == 1 && (c == '0' || (device && (c == '4' || c == '6'))), "das Laufwerk gibt Bloecke frei, die daneben bleiben (BLKDISCARD)");
  if (c != '0') printf("       Schritt %c\n", c);
  check(open_as(VOLUMED, node, O_RDWR) == EBUSY, "nur einmal zugleich");
  errno = 0;
  check(mount("none", at, "none", 0, "") < 0 && errno == EBUSY, "solange wird nicht eingehaengt");
  close(q[1]);
  int st;
  waitpid(holder, &st, 0);
  check(discard_readonly(node) == EBADF, "zum Lesen geoeffnet gibt er nichts frei");
  pid_t w = fork();
  if (w == 0) {
    if (setresuid(VOLUMED, VOLUMED, VOLUMED)) _exit(1);
    argv[argc] = NULL;
    char *args[16] = {0};
    int n = 0;
    for (int i = 2; i < argc && n < 14; i++) args[n++] = argv[i];
    args[n] = node;
    execv(args[0], args);
    _exit(127);
  }
  check(waitpid(w, &st, 0) == w && WIFEXITED(st) && WEXITSTATUS(st) == 0, "das neue Dateisystem ist geschrieben");
  check(mount("none", at, "none", 0, "") == 0, "wieder eingehaengt");
  check(open_as(VOLUMED, node, O_RDWR) == EBUSY, "wieder nur zu lesen");
  // (on a read-only mount the file would land in memory)
  char mounts[8192] = {0}, want[300];
  int m = open("/proc/mounts", O_RDONLY);
  snprintf(want, sizeof want, " %s ", at);
  char *line = m >= 0 && read(m, mounts, sizeof mounts - 1) > 0 ? strstr(mounts, want) : 0;
  char *mode = line ? strstr(line, " rw") : 0;
  check(mode && mode < line + strcspn(line, "\n"), "beschreibbar eingehaengt");
  char file[300];
  snprintf(file, sizeof file, "%s/neu.txt", at);
  int fd = open(file, O_CREAT | O_WRONLY, 0644);
  check(fd >= 0 && write(fd, "neu\n", 4) == 4 && fsync(fd) == 0 && close(fd) == 0, "eine Datei darauf");
  if (fails) printf("WECHSELTEST: %d FEHLER %s\n", fails, argv[1]);
  else printf("WECHSELTEST: ALLES OK %s\n", argv[1]);
  return fails != 0;
}
