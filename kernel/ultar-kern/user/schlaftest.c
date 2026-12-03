// Light sleep of a group (OFFEN-PLAN 3.2, groups/freeze.rs): a held group gets no processor, the
// kernel tells when data arrived on one of its connections, it goes on where it stood, and it
// can be ended while held. Also the group's processor time (3.3, `cpu.stat`): it counts what the
// child computed and does not fall when the child has ended. Prints "SCHLAFTEST: ALLES OK".
#define _GNU_SOURCE
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define G "/sys/fs/cgroup/apps/schlaftest"
static int fails;
#define CHECK(c, ...) do { if (!(c)) { fails++; printf("SCHLAFTEST: FEHLER " __VA_ARGS__); printf("\n"); } } while (0)

static int put(const char *file, const char *text) {
  char p[160]; snprintf(p, sizeof p, G "/%s", file);
  int fd = open(p, O_WRONLY); if (fd < 0) return -1;
  int r = write(fd, text, strlen(text)) == (ssize_t)strlen(text) ? 0 : -1; close(fd); return r;
}
static int has(const char *file, const char *want) {
  char p[160], b[256] = {0}; snprintf(p, sizeof p, G "/%s", file);
  int fd = open(p, O_RDONLY); if (fd < 0) return 0;
  if (read(fd, b, sizeof b - 1) < 0) b[0] = 0;
  close(fd); return strstr(b, want) != 0;
}
// processor time of `pid` so far, in 1/100 s
static long zeit(pid_t pid) {
  char p[64]; long u = -1, s = -1; snprintf(p, sizeof p, "/proc/%d/stat", pid);
  FILE *f = fopen(p, "r"); if (!f) return -1;
  if (fscanf(f, "%*d %*s %*c %*d %*d %*d %*d %*d %*d %*d %*d %*d %*d %ld %ld", &u, &s) != 2) u = s = -1;
  fclose(f); return u + s;
}

// usage_usec of a `cpu.stat` (-1 if it cannot be read); `us`: user_usec, system_usec
static long cpu(const char *path, long us[2]) {
  char b[256] = {0}; long v = -1, t[2];
  int fd = open(path, O_RDONLY); if (fd < 0) return -1;
  if (read(fd, b, sizeof b - 1) < 0) b[0] = 0;
  close(fd);
  if (sscanf(b, "usage_usec %ld user_usec %ld system_usec %ld", &v, us ? &us[0] : &t[0], us ? &us[1] : &t[1]) != 3) return -1;
  return v;
}

int main(void) {
  setvbuf(stdout, 0, _IONBF, 0);
  int sv[2]; socketpair(AF_UNIX, SOCK_STREAM, 0, sv);
  mkdir(G, 0755);
  pid_t kid = fork();
  if (kid == 0) {
    close(sv[0]);
    fcntl(sv[1], F_SETFL, O_NONBLOCK);
    // computes all the time and answers what arrives
    for (volatile unsigned long i = 0;; i++) {
      char c;
      if ((i & 0xfffff) == 0 && read(sv[1], &c, 1) == 1) { c++; if (write(sv[1], &c, 1) != 1) _exit(3); }
    }
  }
  close(sv[1]);
  char pid[24]; snprintf(pid, sizeof pid, "%d", kid);
  CHECK(put("cgroup.procs", pid) == 0, "Kind nicht in die Gruppe gesetzt");
  usleep(100000);
  long a = zeit(kid);
  CHECK(a > 2, "Kind rechnet nicht (%ld)", a);

  CHECK(put("cgroup.freeze", "1") == 0 && has("cgroup.freeze", "1") && has("cgroup.events", "frozen 1"), "anhalten");
  usleep(50000);                       // a running thread stops at its next timer tick
  long b = zeit(kid); usleep(400000); long c = zeit(kid);
  CHECK(b >= 0 && c == b, "angehalten rechnet das Kind weiter (%ld -> %ld)", b, c);
  CHECK(has("ultar.wake", "0"), "ultar.wake ohne Daten nicht 0");

  // data arrives on its connection: the kernel says so, the group stays held
  char x = 'a';
  CHECK(write(sv[0], &x, 1) == 1, "schreiben");
  int told = 0;
  for (int i = 0; i < 20 && !told; i++) { usleep(50000); told = has("ultar.wake", "1"); }
  CHECK(told, "Daten angekommen wurde nicht gemeldet");
  CHECK(zeit(kid) == c, "das Kind lief trotz Halten");

  // it goes on where it stood and answers
  CHECK(put("cgroup.freeze", "0") == 0 && has("cgroup.events", "frozen 0") && has("ultar.wake", "0"), "fortsetzen");
  char y = 0; alarm(5);
  CHECK(read(sv[0], &y, 1) == 1 && y == 'b', "keine Antwort nach dem Fortsetzen (%d)", y);
  alarm(0);
  usleep(100000);
  CHECK(zeit(kid) > c, "nach dem Fortsetzen rechnet das Kind nicht");

  // processor time of the group: the child computed about 200 ms in it by now
  usleep(100000);
  long us[2] = {-1, -1}, use = cpu(G "/cpu.stat", us);
  CHECK(use > 100000, "cpu.stat: usage_usec %ld nach 200 ms Rechnen", use);
  CHECK(us[0] >= 0 && us[1] >= 0 && labs(us[0] + us[1] - use) <= 1000, "cpu.stat: user %ld + system %ld passt nicht zu usage %ld", us[0], us[1], use);
  CHECK(cpu("/sys/fs/cgroup/apps/cpu.stat", 0) >= use, "cpu.stat: apps zaehlt die Untergruppe nicht mit");
  CHECK(put("cpu.stat", "1") != 0, "cpu.stat liess sich beschreiben");

  // a held group can be ended; nobody holds a fixed group
  CHECK(put("cgroup.freeze", "1") == 0, "zweites Anhalten");
  usleep(50000);
  CHECK(put("cgroup.kill", "1") == 0, "cgroup.kill");
  int st = 0; alarm(5); pid_t w = waitpid(kid, &st, 0); alarm(0);
  CHECK(w == kid && WIFSIGNALED(st), "angehaltenes Kind nicht beendet");
  long after = cpu(G "/cpu.stat", 0);
  CHECK(after >= use && use >= 0, "cpu.stat: usage_usec faellt nach dem Ende des Kindes (%ld -> %ld)", use, after);
  CHECK(rmdir(G) == 0, "Gruppe nicht entfernt");
  int fd = open("/sys/fs/cgroup/system/cgroup.freeze", O_WRONLY);
  CHECK(fd < 0 || write(fd, "1", 1) < 0, "die Gruppe system liess sich anhalten");
  if (fd >= 0) close(fd);

  if (fails) { printf("SCHLAFTEST: %d FEHLER\n", fails); return 1; }
  printf("SCHLAFTEST: ALLES OK\n");
  return 0;
}
