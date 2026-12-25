/* weckertest, part 3: waiting on a word (futex) as the C libraries and the runtimes of foreign programs use it.
 * One call that changes a second word and wakes who waits on either (FUTEX_WAKE_OP): Qt 6 gives its semaphores back this
 * way; who takes several at once waits on the second word, was never woken, and the program stood still while it painted
 * its window (OFFEN-PLAN 2.19, 25.12.2026). Then: waits that are not over early, waits for one of several things, and
 * waiters who are handed on to another word; and locks whose holder ended (`proc/robust.rs`). */
#define _GNU_SOURCE
#include <errno.h>
#include <limits.h>
#include <linux/futex.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define SECOND 1000000000L

static _Alignas(8) uint32_t half[2]; /* the two halves of a semaphore's counter */

static long futex(uint32_t *w, int op, uint32_t v, const void *t, uint32_t *second, uint32_t last) {
    return syscall(SYS_futex, w, op, v, t, second, last);
}

/* wakes up to one who waits on the first half; the second one as `op` says */
static long wake_op(uint32_t *second, uint32_t op) {
    return futex(&half[0], FUTEX_WAKE_OP | FUTEX_PRIVATE_FLAG, 1, (void *)(long)INT_MAX, second, op);
}

/* waits on a word as it is now, one second at most: whether it was woken */
static void *waiter(void *word) {
    struct timespec one = {1, 0};
    uint32_t *w = word;
    return (void *)(long)(futex(w, FUTEX_WAIT | FUTEX_PRIVATE_FLAG, *w, &one, NULL, 0) == 0);
}

/* one who waits on each half, then the call: who woke (1 the first half, 2 the second), and what the call said */
static int woke(uint32_t op, long *said) {
    pthread_t t[2];
    void *r[2];
    for (int i = 0; i < 2; i++) pthread_create(&t[i], NULL, waiter, &half[i]);
    usleep(300000);
    *said = wake_op(&half[1], op);
    for (int i = 0; i < 2; i++) pthread_join(t[i], &r[i]);
    return (r[0] != NULL) | (r[1] != NULL) << 1;
}

/* the same between two processes, each half in memory both have: the child waits on the second one */
static int woke_in_another_process(void) {
    struct timespec one = {1, 0};
    uint32_t *w = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    pid_t c = fork();
    if (c == 0) _exit(futex(&w[1], FUTEX_WAIT, 0, &one, NULL, 0) != 0 || w[1] != 1);
    usleep(300000);
    long n = futex(&w[0], FUTEX_WAKE_OP, 1, (void *)1L, &w[1], FUTEX_OP(FUTEX_OP_ADD, 1, FUTEX_OP_CMP_EQ, 0));
    int st = -1;
    waitpid(c, &st, 0);
    munmap(w, 4096);
    return n == 1 && st == 0;
}

static void second_word(void (*check)(const char *, int)) {
    long said = 0;
    half[1] = 3;
    int who = woke(FUTEX_OP(FUTEX_OP_OR, 0, FUTEX_OP_CMP_NE, 0), &said);
    check("futex: ein Aufruf weckt an beiden Wörtern (Semaphore von Qt 6)", who == 3 && said == 2 && half[1] == 3);
    who = woke(FUTEX_OP(FUTEX_OP_ADD, 4, FUTEX_OP_CMP_GT, 3), &said);
    check("futex: das zweite Wort wird geändert; passt es nicht, wartet man dort weiter",
          who == 1 && said == 1 && half[1] == 7);
    check("futex: dasselbe zwischen zwei Prozessen, im gemeinsamen Speicher", woke_in_another_process());
    pid_t c = fork();
    if (c == 0) _exit(wake_op(&half[1], FUTEX_OP(FUTEX_OP_SET, 9, FUTEX_OP_CMP_EQ, 0)) != 0 || half[1] != 9);
    int st = -1;
    waitpid(c, &st, 0);
    check("futex: nach fork ändert der Aufruf nur das eigene Wort", st == 0 && half[1] == 7);
    uint32_t *fixed = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    int r = mprotect(fixed, 4096, PROT_READ) == 0 && wake_op(fixed, 0) == -1 && errno == EFAULT;
    r = r && wake_op((uint32_t *)((char *)half + 2), 0) == -1 && errno == EINVAL;
    check("futex: ein zweites Wort, das man nicht schreiben darf, und eine unbekannte Änderung",
          r && wake_op(&half[1], 7u << 28) == -1 && errno == ENOSYS && half[1] == 7);
    munmap(fixed, 4096);
}

static long now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * SECOND + t.tv_nsec;
}

/* the most a wait of 1.7 ms ended early, in ns; `until`: with the moment it ends instead of its length */
static long early(int until) {
    uint32_t w = 0;
    long most = LONG_MIN;
    for (int i = 0; i < 20; i++) {
        long end = now_ns() + 1700000, t = until ? end : 1700000;
        struct timespec ts = {t / SECOND, t % SECOND};
        int op = until ? FUTEX_WAIT_BITSET : FUTEX_WAIT;
        long r = futex(&w, op | FUTEX_PRIVATE_FLAG, 0, &ts, NULL, FUTEX_BITSET_MATCH_ANY);
        if (r != -1 || errno != ETIMEDOUT) return LONG_MAX;
        long left = end - now_ns();
        most = left > most ? left : most;
    }
    return most;
}

static void times(void (*check)(const char *, int)) {
    uint32_t w = 0;
    struct timespec bad = {0, SECOND}, none = {0, 0};
    check("futex: eine Frist endet nie zu früh, als Dauer und als Zeitpunkt", early(0) <= 0 && early(1) <= 0);
    int r = futex(&w, FUTEX_WAIT, 0, (void *)16L, NULL, 0) == -1 && errno == EFAULT;
    r = r && futex(&w, FUTEX_WAIT, 0, &bad, NULL, 0) == -1 && errno == EINVAL;
    r = r && futex(&w, FUTEX_WAIT_BITSET, 0, &none, NULL, 0) == -1 && errno == EINVAL;
    check("futex: ein falscher Zeiger, eine falsche Zeit und ein Warten auf nichts",
          r && futex(&w, FUTEX_WAIT, 0, &none, NULL, 0) == -1 && errno == ETIMEDOUT);
}

static uint32_t door, lock_word;
static uint32_t came; /* one bit for each who was woken */

/* waits at the door for the bit its number names, and says that it was woken */
static void *guest(void *number) {
    struct timespec end = {0, 0};
    clock_gettime(CLOCK_MONOTONIC, &end);
    end.tv_sec += 2;
    uint32_t bit = 1u << (long)number;
    long r = futex(&door, FUTEX_WAIT_BITSET | FUTEX_PRIVATE_FLAG, 0, &end, NULL, bit);
    if (r == 0) __atomic_or_fetch(&came, bit, __ATOMIC_SEQ_CST);
    return NULL;
}

static uint32_t came_now(void) {
    usleep(200000);
    return __atomic_load_n(&came, __ATOMIC_SEQ_CST);
}

static void guests(void (*check)(const char *, int)) {
    pthread_t t[4];
    for (long i = 0; i < 4; i++) pthread_create(&t[i], NULL, guest, (void *)i), usleep(50000);
    usleep(200000);
    long n = futex(&door, FUTEX_WAKE_BITSET | FUTEX_PRIVATE_FLAG, 1, NULL, NULL, 1u << 2);
    check("futex: geweckt wird, wer auf das Genannte wartet, nicht der Erste", n == 1 && came_now() == 1u << 2);
    n = futex(&door, FUTEX_CMP_REQUEUE | FUTEX_PRIVATE_FLAG, 1, (void *)1L, &lock_word, 5);
    check("futex: umgehängt wird nur, solange das Wort noch gilt", n == -1 && errno == EAGAIN && came_now() == 1u << 2);
    n = futex(&door, FUTEX_CMP_REQUEUE | FUTEX_PRIVATE_FLAG, 1, (void *)(long)INT_MAX, &lock_word, 0);
    int one = __builtin_popcount(came_now()) == 2;
    check("futex: einer wird geweckt, die anderen warten am zweiten Wort weiter", n == 3 && one);
    one = futex(&door, FUTEX_WAKE | FUTEX_PRIVATE_FLAG, INT_MAX, NULL, NULL, 0) == 0;
    n = futex(&lock_word, FUTEX_WAKE | FUTEX_PRIVATE_FLAG, INT_MAX, NULL, NULL, 0);
    check("futex: und werden dort geweckt", one && n == 2 && came_now() == 15);
    for (int i = 0; i < 4; i++) pthread_join(t[i], NULL);
}

/* a lock that tells when its holder died, in memory another process has, too */
static pthread_mutex_t *robust(void) {
    pthread_mutex_t *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    pthread_mutexattr_t a;
    pthread_mutexattr_init(&a);
    pthread_mutexattr_setrobust(&a, PTHREAD_MUTEX_ROBUST);
    pthread_mutexattr_setpshared(&a, PTHREAD_PROCESS_SHARED);
    pthread_mutex_init(m, &a);
    return m;
}

/* takes the lock and ends with it after 300 ms */
static void *holder(void *m) {
    pthread_mutex_lock(m);
    usleep(300000);
    return NULL;
}

/* what the next one hears who asks for the lock, after two seconds at the latest; it can be used again then */
static int next(pthread_mutex_t *m) {
    struct timespec end;
    clock_gettime(CLOCK_REALTIME, &end);
    end.tv_sec += 2;
    int r = pthread_mutex_timedlock(m, &end);
    if (r != EOWNERDEAD) return r;
    return pthread_mutex_consistent(m) == 0 && pthread_mutex_unlock(m) == 0 && pthread_mutex_lock(m) == 0
        && pthread_mutex_unlock(m) == 0 ? EOWNERDEAD : -1;
}

static void dead_holders(void (*check)(const char *, int)) {
    pthread_mutex_t *m = robust();
    pthread_t t;
    pthread_create(&t, NULL, holder, m);
    usleep(100000);
    check("Sperre: ihr Halter, ein Faden, endet; der Wartende bekommt sie und erfährt es", next(m) == EOWNERDEAD);
    pthread_join(t, NULL);
    pid_t c = fork();
    if (c == 0) pthread_mutex_lock(m), pause();
    usleep(200000);
    kill(c, SIGKILL);
    check("Sperre: ihr Halter, ein anderer Prozess, wird beendet", next(m) == EOWNERDEAD);
    waitpid(c, NULL, 0);
    c = fork();
    if (c == 0) pthread_mutex_lock(m), execl("/proc/self/exe", "weckertest", "--sleep", "0", (char *)NULL), _exit(1);
    waitpid(c, NULL, 0);
    check("Sperre: ihr Halter startet ein anderes Programm", next(m) == EOWNERDEAD);
    int r = syscall(SYS_set_robust_list, NULL, 8) == -1 && errno == EINVAL;
    c = fork();
    if (c == 0) syscall(SYS_set_robust_list, (void *)16L, 24), _exit(0);
    int st = -1;
    check("Sperre: eine Liste, die es nicht gibt, stört das Ende nicht", r && waitpid(c, &st, 0) == c && st == 0);
    munmap(m, 4096);
}

void words(void (*check)(const char *, int)) {
    second_word(check);
    times(check);
    guests(check);
    dead_holders(check);
}
