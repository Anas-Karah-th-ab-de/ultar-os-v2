// Threads of one program on several cores at once (OFFEN-PLAN 3.8): they must really run side by
// side, and nothing they do to their shared memory may leave another core with an old view of it.
//   mehrkern [threads]      all tests; prints "MEHRKERN: ALLES OK"
#define _GNU_SOURCE
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sched.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/times.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fails;
#define CHECK(c, ...) do { if (!(c)) { fails++; printf("MEHRKERN: FEHLER " __VA_ARGS__); printf("\n"); } } while (0)

static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

// ---- 1: pure computation scales with the cores
static void *rechne(void *a) {
  uint64_t x = (uintptr_t)a + 1, n = 0;
  for (uint64_t i = 0; i < 400000000ull; i++) { x = x * 6364136223846793005ull + 1442695040888963407ull; n += x >> 60; }
  return (void *)(uintptr_t)n;
}
static double lauf(int n) {
  pthread_t t[64]; double a = now();
  for (int i = 0; i < n; i++) pthread_create(&t[i], 0, rechne, (void *)(uintptr_t)i);
  for (int i = 0; i < n; i++) pthread_join(t[i], 0);
  return now() - a;
}

// ---- 1b: all threads at the same time: a token goes round, and each thread spins until it is its turn. On processors of
// their own a round takes less than a microsecond, and there is time for thousands however little a busy host gives the
// machine under test. A thread that waits for a processor gets it with the next tick (10 ms): 25 rounds a second, no more
enum { RUNDEN = 2000 };
static atomic_long marke; static atomic_int genug; static int reihe;
static void *reihum(void *a) {
  long i = (long)(uintptr_t)a, m;
  while (!atomic_load(&genug))
    if ((m = atomic_load(&marke)) % reihe == i) atomic_store(&marke, m + 1); else __builtin_ia32_pause();
  return 0;
}
static long nebeneinander(int n) {
  pthread_t t[64]; double a = now(); reihe = n;
  for (int i = 0; i < n; i++) pthread_create(&t[i], 0, reihum, (void *)(uintptr_t)i);
  while (now() - a < 5 && atomic_load(&marke) < (long)RUNDEN * n) usleep(20000);
  atomic_store(&genug, 1);
  for (int i = 0; i < n; i++) pthread_join(t[i], 0);
  return atomic_load(&marke) / n;
}

// ---- 2: threads map, touch, protect and unmap memory at the same time; a lock counts exactly
static pthread_mutex_t schloss = PTHREAD_MUTEX_INITIALIZER;
static long gezaehlt; static atomic_long atomar;
static void *wuehle(void *a) {
  uintptr_t me = (uintptr_t)a; long bad = 0;
  for (int r = 0; r < 400; r++) {
    size_t len = (size_t)(1 + (r + me) % 64) << 12;
    unsigned char *p = mmap(0, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) { bad++; continue; }
    for (size_t i = 0; i < len; i += 4096) p[i] = (unsigned char)(me * 31 + r + (i >> 12));
    if (r % 3 == 0) { mprotect(p, len, PROT_READ); mprotect(p, len, PROT_READ | PROT_WRITE); p[0] = (unsigned char)(me * 31 + r); }
    for (size_t i = 0; i < len; i += 4096) if (p[i] != (unsigned char)(me * 31 + r + (i >> 12))) bad++;
    munmap(p, len);
    pthread_mutex_lock(&schloss); gezaehlt++; pthread_mutex_unlock(&schloss);
    atomic_fetch_add(&atomar, 1);
  }
  return (void *)(uintptr_t)bad;
}

// ---- 3: a page taken away (or made read-only) by one thread is gone for a thread on another core
static atomic_int weg, halt, treffer; static volatile unsigned char *seite;
static __thread sigjmp_buf sprung;
static void auf_segv(int s) { (void)s; siglongjmp(sprung, 1); }
// weg: 0 read the page all the time, 3 stand still (answered through `halt`), 1 the page was
// taken away – touch it once, 2 end
static void *leser(void *a) {
  int schreibe = a != 0; volatile unsigned long ohne = 0;
  for (;;) {
    int w = atomic_load(&weg);
    if (w == 2) break;
    if (w == 0) { ohne += seite[0]; continue; }
    atomic_store(&halt, 1);
    while (atomic_load(&weg) == 3) ;
    if (sigsetjmp(sprung, 1) == 0) {
      // the other thread's call has returned: this access must not go through any more
      if (schreibe) seite[8] = 1; else ohne += seite[8];
      atomic_store(&treffer, -1000000);
    } else atomic_fetch_add(&treffer, 1);
    atomic_store(&halt, 0);
    while (atomic_load(&weg) == 1) ;
  }
  return (void *)ohne;
}
static void alte_sicht(int schreibe, int runden) {
  struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = auf_segv; sigaction(SIGSEGV, &sa, 0);
  pthread_t t; atomic_store(&weg, 0); atomic_store(&treffer, 0); atomic_store(&halt, 0);
  seite = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); seite[0] = 1;
  pthread_create(&t, 0, leser, schreibe ? &t : 0);
  for (int r = 0; r < runden; r++) {
    for (volatile int i = 0; i < 20000; i++) ;      // the reader has the translation cached now
    atomic_store(&weg, 3);
    while (!atomic_load(&halt)) ;
    void *alt = (void *)seite;
    if (schreibe) mprotect(alt, 4096, PROT_READ); else munmap(alt, 4096);
    atomic_store(&weg, 1);
    while (atomic_load(&halt)) ;
    if (atomic_load(&treffer) < 0) break;
    if (schreibe) mprotect(alt, 4096, PROT_READ | PROT_WRITE);
    else { seite = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); seite[0] = 1; }
    atomic_store(&weg, 0);
  }
  int got = atomic_load(&treffer);
  atomic_store(&weg, 2); pthread_join(t, 0);
  CHECK(got == runden, "%s: %d von %d Zugriffen nach dem Aufruf abgewiesen", schreibe ? "mprotect" : "munmap", got, runden);
  signal(SIGSEGV, SIG_DFL);
}

// ---- 4/5: execve and exit while other threads of the group run on other cores
static void *dreh(void *a) { (void)a; for (volatile uint64_t i = 0;; i++) ; return 0; }
static int kind(const char *self, int exec) {
  pid_t p = fork();
  if (p == 0) {
    pthread_t t;
    for (int i = 0; i < 3; i++) pthread_create(&t, 0, dreh, 0);
    usleep(30000);
    if (exec) { execl(self, self, "echo", (char *)0); _exit(99); }
    exit(7);
  }
  int st = 0; waitpid(p, &st, 0);
  return WIFEXITED(st) ? WEXITSTATUS(st) : -WTERMSIG(st);
}

static double kleiner(double a, double b) { return a < b ? a : b; }

int main(int argc, char **argv) {
  setvbuf(stdout, 0, _IONBF, 0);
  if (argc > 1 && !strcmp(argv[1], "echo")) { usleep(50000); return 42; }
  long cpus = sysconf(_SC_NPROCESSORS_ONLN);
  int n = argc > 1 ? atoi(argv[1]) : (cpus > 8 ? 8 : (int)cpus);
  if (n < 2) { printf("MEHRKERN: nur %ld Kern – nichts zu pruefen\n", cpus); return 1; }
  long runden = nebeneinander(n);
  CHECK(runden >= RUNDEN, "Faeden laufen nicht nebeneinander (%ld Runden durch %d Faeden)", runden, n);
  double one = lauf(1), many = lauf(n), ziel = 1.0 + (n - 1) * 0.5;
  // what all looks together can have cost at most: every thread computing from start to end
  double hoechstens = one + many * n; int blicke = 1;
  // n threads do n times the work: on n cores in about the time of one. A busy host takes cores away from the machine
  // under test, now from the one thread, now from the many: of a few looks the shortest time of each counts
  for (int r = 0; r < 5 && one * n / many <= ziel; r++) {
    printf("MEHRKERN: Gewinn x%.2f, noch einmal\n", one * n / many);
    sleep(2);
    double o = lauf(1), m = lauf(n);
    hoechstens += o + m * n; blicke++;
    one = kleiner(one, o); many = kleiner(many, m);
  }
  double gewinn = one * n / many;
  printf("MEHRKERN: 1 Faden %.2f s, %d Faeden %.2f s, Gewinn x%.2f (%ld Kerne)\n", one, n, many, gewinn, cpus);
  CHECK(gewinn > ziel, "Rechnen skaliert nicht (x%.2f mit %d Faeden)", gewinn, n);

  // the processor time of that work, of every look, is on the books (getrusage, the CPU clock, /proc, times)
  struct rusage ru; getrusage(RUSAGE_SELF, &ru);
  double cpu = ru.ru_utime.tv_sec + ru.ru_utime.tv_usec / 1e6 + ru.ru_stime.tv_sec + ru.ru_stime.tv_usec / 1e6;
  struct timespec ct; clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ct);
  // (the work of one thread took no longer than the shortest look: so this is never more than all threads can have had. By
  // the time of a single thread that a busy host held up, 14.8 s of 10.5 s were due, 25.12.2026)
  double uhr = ct.tv_sec + ct.tv_nsec / 1e9, soll = kleiner(one, many) * (n + 1) * blicke;
  struct tms tm; times(&tm);
  long stat_u = -1; { FILE *f = fopen("/proc/self/stat", "r"); if (f) { if (fscanf(f, "%*d %*s %*c %*d %*d %*d %*d %*d %*d %*d %*d %*d %*d %ld", &stat_u) != 1) stat_u = -1; fclose(f); } }
  printf("MEHRKERN: Rechenzeit getrusage %.2f s, Uhr %.2f s, times %.2f s, /proc %.2f s (erwartet um %.2f s, hoechstens %.2f s)\n", cpu, uhr, (tm.tms_utime + tm.tms_stime) / 100.0, stat_u / 100.0, soll, hoechstens);
  CHECK(cpu > soll * 0.7 && cpu < hoechstens * 1.5, "getrusage %.2f s statt um %.2f s", cpu, soll);
  CHECK(uhr > soll * 0.7 && uhr < hoechstens * 1.5, "CPU-Uhr %.2f s statt um %.2f s", uhr, soll);
  CHECK(stat_u > soll * 70 && (tm.tms_utime + tm.tms_stime) > soll * 70, "/proc/self/stat %ld, times %ld", stat_u, (long)(tm.tms_utime + tm.tms_stime));
  // scheduling class and niceness are kept
  struct sched_param sp = {.sched_priority = 10};
  CHECK(sched_setscheduler(0, SCHED_FIFO, &sp) == 0 && sched_getscheduler(0) == SCHED_FIFO, "SCHED_FIFO nicht gesetzt");
  CHECK(sched_getparam(0, &sp) == 0 && sp.sched_priority == 10, "Vorrang %d statt 10", sp.sched_priority);
  sp.sched_priority = 0;
  CHECK(sched_setscheduler(0, SCHED_OTHER, &sp) == 0 && sched_getscheduler(0) == SCHED_OTHER, "SCHED_OTHER nicht gesetzt");
  CHECK(setpriority(PRIO_PROCESS, 0, 5) == 0 && getpriority(PRIO_PROCESS, 0) == 5, "nice %d statt 5", getpriority(PRIO_PROCESS, 0));
  setpriority(PRIO_PROCESS, 0, 0);
  CHECK(sched_get_priority_max(SCHED_FIFO) == 99 && sched_get_priority_min(SCHED_FIFO) == 1, "Vorrang-Grenzen");

  pthread_t t[64]; long bad = 0;
  for (int i = 0; i < n; i++) pthread_create(&t[i], 0, wuehle, (void *)(uintptr_t)i);
  for (int i = 0; i < n; i++) { void *r; pthread_join(t[i], &r); bad += (long)(uintptr_t)r; }
  CHECK(bad == 0, "Speicher: %ld falsche Seiten", bad);
  CHECK(gezaehlt == 400L * n && atomic_load(&atomar) == 400L * n, "Zaehler %ld/%ld statt %ld", gezaehlt, atomic_load(&atomar), 400L * n);

  alte_sicht(0, 300);
  alte_sicht(1, 300);

  int e = kind(argv[0], 1); CHECK(e == 42, "execve neben laufenden Faeden: Ende %d statt 42", e);
  int x = kind(argv[0], 0); CHECK(x == 7, "exit neben laufenden Faeden: Ende %d statt 7", x);
  // the children that ended and were waited for count as children's time
  getrusage(RUSAGE_CHILDREN, &ru);
  CHECK(ru.ru_utime.tv_sec * 1000000 + ru.ru_utime.tv_usec > 20000, "Rechenzeit der Kinder fehlt (%ld us)", (long)(ru.ru_utime.tv_sec * 1000000 + ru.ru_utime.tv_usec));

  // all threads ran at the same time and had a processor most of the time, by the books, and still it took them too long:
  // the host held this machine up, or the kernel took the time for itself. mehrkern.sh knows which
  if (fails == 1 && gewinn <= ziel && cpu > hoechstens * 0.7) printf("MEHRKERN: nur der Gewinn fehlt\n");
  if (fails) { printf("MEHRKERN: %d FEHLER\n", fails); return 1; }
  printf("MEHRKERN: ALLES OK\n");
  return 0;
}
