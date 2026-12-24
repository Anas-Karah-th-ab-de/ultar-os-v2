// Light sleep of a group (OFFEN-PLAN 3.2, groups/freeze.rs): a held group gets no processor, the
// kernel tells when data arrived on one of its connections, it goes on where it stood, and it
// can be ended while held. Also the group's processor time (3.3, `cpu.stat`): it counts what the
// child computed and does not fall when the child has ended. Then the time a process waited for a
// processor (3.3 a, `/proc/<pid>/schedstat` field 2) and the `rusage` that `wait4` gives for a child
// (3.3 b: user time, largest memory). Prints "SCHLAFTEST: ALLES OK".
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/timerfd.h>
#include <time.h>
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

// 3.3: more computing children than processors. Each touches 4 MiB and computes for 400 ms of
// wall time; at least one must have waited for a processor (schedstat field 2), and wait4 must
// report its user time and memory.
enum { RECHNER = 8 };
static long ms_now(void) {
  struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}
static void wartezeit_und_rusage(void) {
  pid_t kids[RECHNER];
  for (int k = 0; k < RECHNER; k++) {
    kids[k] = fork();
    if (kids[k] == 0) {
      char *m = malloc(4 << 20);
      if (!m) _exit(2);
      memset(m, 1, 4 << 20);
      long end = ms_now() + 400;
      // user code between the clock reads: without a vDSO every clock_gettime is a system call, and
      // a loop that reads the clock each step spends most of its time in the kernel (ru_stime)
      for (volatile unsigned long i = 0; i % 65536 != 0 || ms_now() < end; i++) m[i % (4 << 20)]++;
      pause(); // stays until the parent read its schedstat
      _exit(0);
    }
  }
  usleep(800000);
  long waited = 0, ran = 0;
  for (int k = 0; k < RECHNER; k++) {
    char p[64]; unsigned long long run = 0, wait = 0, n = 0;
    snprintf(p, sizeof p, "/proc/%d/schedstat", kids[k]);
    FILE *f = fopen(p, "r");
    CHECK(f && fscanf(f, "%llu %llu %llu", &run, &wait, &n) == 3, "schedstat von %d nicht lesbar", kids[k]);
    if (f) fclose(f);
    if (wait > 0) waited++;
    if (run > 0) ran++;
  }
  printf("schlaftest: %d Rechner: %ld mit Rechenzeit, %ld mit Wartezeit auf einen Prozessor\n", RECHNER, ran, waited);
  CHECK(ran == RECHNER, "schedstat: Rechenzeit fehlt (%ld von %d)", ran, RECHNER);
  CHECK(waited > 0, "schedstat: keine Wartezeit, obwohl %d Rechner um die Prozessoren liefen", RECHNER);
  for (int k = 0; k < RECHNER; k++) {
    struct rusage ru; int st = 0;
    memset(&ru, 0xff, sizeof ru);
    kill(kids[k], SIGKILL);
    pid_t w = wait4(kids[k], &st, 0, &ru);
    long user_ms = ru.ru_utime.tv_sec * 1000 + ru.ru_utime.tv_usec / 1000;
    if (k == 0) printf("schlaftest: wait4: utime %ld ms, stime %ld us, maxrss %ld KiB\n", user_ms, (long)ru.ru_stime.tv_usec + ru.ru_stime.tv_sec * 1000000L, ru.ru_maxrss);
    CHECK(w == kids[k], "wait4 %d", kids[k]);
    CHECK(user_ms >= 20 && user_ms <= 2000, "wait4: ru_utime %ld ms nach 400 ms Rechnen", user_ms);
    CHECK(ru.ru_stime.tv_sec >= 0 && ru.ru_stime.tv_sec < 10 && ru.ru_stime.tv_usec >= 0 && ru.ru_stime.tv_usec < 1000000, "wait4: ru_stime ungueltig");
    CHECK(ru.ru_maxrss >= 4096 && ru.ru_maxrss < 1 << 20, "wait4: ru_maxrss %ld KiB nach 4 MiB", ru.ru_maxrss);
  }
}

// 3.2 (b): a held group is told about when a wait ends that had at least 60 s to go (an alarm clock), not when
// a short one does. `lang`: the long wait is a poll with a time limit, else a timerfd.
static void wecker(int lang) {
  pid_t kid = fork();
  if (kid == 0) {
    int t = timerfd_create(CLOCK_MONOTONIC, 0);
    struct itimerspec kurz = {{0, 0}, {2, 0}}, weit = {{0, 0}, {62, 0}};
    timerfd_settime(t, 0, lang ? &kurz : &weit, 0);
    if (lang) poll(0, 0, 62000);
    char b[8];
    if (read(t, b, 8) != 8) _exit(1);
    _exit(7);
  }
  char pid[24]; snprintf(pid, sizeof pid, "%d", kid);
  CHECK(mkdir(G, 0755) == 0 && put("cgroup.procs", pid) == 0, "Wecker: Gruppe");
  usleep(300000);
  long start = ms_now();
  CHECK(put("cgroup.freeze", "1") == 0, "Wecker: anhalten");
  // the short timer of the first kind ends after 2 s: nothing is said
  while (ms_now() - start < 55000 && has("ultar.wake", "0")) usleep(200000);
  long early = ms_now() - start;
  CHECK(early >= 55000, "Wecker (%s): schon nach %ld ms gemeldet", lang ? "poll" : "timerfd", early);
  while (ms_now() - start < 70000 && has("ultar.wake", "0")) usleep(50000);
  long at = ms_now() - start;
  CHECK(at < 64000, "Wecker (%s): nach %ld ms nicht gemeldet", lang ? "poll" : "timerfd", at);
  int st = 0;
  CHECK(waitpid(kid, &st, WNOHANG) == 0, "Wecker: das Kind lief trotz Halten");
  CHECK(put("cgroup.freeze", "0") == 0, "Wecker: fortsetzen");
  alarm(5);
  CHECK(waitpid(kid, &st, 0) == kid && WIFEXITED(st) && WEXITSTATUS(st) == 7, "Wecker: das Kind sah sein Ende nicht (%#x)", st);
  alarm(0);
  printf("schlaftest: Wecker (%s) nach %ld ms gemeldet\n", lang ? "poll" : "timerfd", at);
  CHECK(rmdir(G) == 0, "Wecker: Gruppe nicht entfernt");
}

// 3.2 (a): a program that was sending when its group was held (its connection took nothing more) is told about
// when the connection takes data again - an upload does not stand still
static void hochladen(void) {
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
  socklen_t len = sizeof a;
  int l = socket(AF_INET, SOCK_STREAM, 0);
  CHECK(bind(l, (struct sockaddr *)&a, sizeof a) == 0 && listen(l, 1) == 0 && getsockname(l, (struct sockaddr *)&a, &len) == 0, "Hochladen: lauschen");
  pid_t kid = fork();
  if (kid == 0) {
    close_range(3, ~0U, 0);            // a connection left over from an earlier part, closed by its peer, would count as data
    static char b[65536];
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(s, (struct sockaddr *)&a, sizeof a)) _exit(1);
    for (int i = 0; i < 64; i++)
      for (size_t n = 0; n < sizeof b;) { ssize_t w = write(s, b + n, sizeof b - n); if (w <= 0) _exit(2); n += w; }
    _exit(7);
  }
  int s = accept(l, 0, 0);
  char pid[24]; snprintf(pid, sizeof pid, "%d", kid);
  CHECK(s >= 0 && mkdir(G, 0755) == 0 && put("cgroup.procs", pid) == 0, "Hochladen: Gruppe");
  usleep(500000);                      // the child fills the connection and waits
  CHECK(put("cgroup.freeze", "1") == 0, "Hochladen: anhalten");
  usleep(700000);
  CHECK(has("ultar.wake", "0"), "Hochladen: gemeldet, obwohl niemand liest");
  static char b[65536];
  long got = 0; int told = 0;
  fcntl(s, F_SETFL, O_NONBLOCK);
  for (int i = 0; i < 60 && !told; i++) {
    ssize_t n;
    while ((n = read(s, b, sizeof b)) > 0) got += n;
    usleep(50000);
    told = has("ultar.wake", "1");
  }
  CHECK(told && got > 0 && got < 4 << 20, "Hochladen: Platz auf der Verbindung nicht gemeldet (%ld Bytes gelesen)", got);
  CHECK(put("cgroup.freeze", "0") == 0, "Hochladen: fortsetzen");
  fcntl(s, F_SETFL, 0);
  alarm(20);
  for (ssize_t n; (n = read(s, b, sizeof b)) > 0;) got += n;
  int st = 0;
  CHECK(got == 4 << 20 && waitpid(kid, &st, 0) == kid && WIFEXITED(st) && WEXITSTATUS(st) == 7, "Hochladen: %ld Bytes, Status %#x", got, st);
  alarm(0);
  close(s), close(l);
  CHECK(rmdir(G) == 0, "Hochladen: Gruppe nicht entfernt");
}

int main(int argc, char **argv) {
  if (argc > 1 && !strcmp(argv[1], "wecker")) {
    setvbuf(stdout, 0, _IONBF, 0);
    wecker(0);
    wecker(1);
    if (fails) printf("SCHLAFTEST-WECKER: %d FEHLER\n", fails);
    else printf("SCHLAFTEST-WECKER: ALLES OK\n");
    return fails != 0;
  }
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

  hochladen();
  wartezeit_und_rusage();

  if (fails) { printf("SCHLAFTEST: %d FEHLER\n", fails); return 1; }
  printf("SCHLAFTEST: ALLES OK\n");
  return 0;
}
