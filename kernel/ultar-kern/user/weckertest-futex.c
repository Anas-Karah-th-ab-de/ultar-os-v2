/* weckertest, part 3: one call that changes a second word and wakes who waits on either (FUTEX_WAKE_OP). Qt 6 gives its
 * semaphores back this way; who takes several at once waits on the second word, was never woken, and the program stood
 * still while it painted its window (OFFEN-PLAN 2.19, 25.12.2026). */
#define _GNU_SOURCE
#include <errno.h>
#include <limits.h>
#include <linux/futex.h>
#include <pthread.h>
#include <stdint.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static _Alignas(8) uint32_t half[2]; /* the two halves of a semaphore's counter */

/* wakes up to one who waits on the first half; the second one as `op` says */
static long wake_op(uint32_t *second, uint32_t op) {
    return syscall(SYS_futex, &half[0], FUTEX_WAKE_OP | FUTEX_PRIVATE_FLAG, 1, (void *)(long)INT_MAX, second, op);
}

/* waits on a word as it is now, one second at most: whether it was woken */
static void *waiter(void *word) {
    struct timespec one = {1, 0};
    uint32_t *w = word;
    return (void *)(long)(syscall(SYS_futex, w, FUTEX_WAIT | FUTEX_PRIVATE_FLAG, *w, &one, NULL, 0) == 0);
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

/* the same between two processes, in memory both have: the child waits on the second word */
static int woke_in_another_process(void) {
    struct timespec one = {1, 0};
    uint32_t *w = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    pid_t c = fork();
    if (c == 0) _exit(syscall(SYS_futex, &w[1], FUTEX_WAIT, 0, &one, NULL, 0) != 0 || w[1] != 1);
    usleep(300000);
    long n = syscall(SYS_futex, &w[0], FUTEX_WAKE_OP, 1, (void *)1L, &w[1], FUTEX_OP(FUTEX_OP_ADD, 1, FUTEX_OP_CMP_EQ, 0));
    int st = -1;
    waitpid(c, &st, 0);
    munmap(w, 4096);
    return n == 1 && st == 0;
}

void second_word(void (*check)(const char *, int)) {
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
