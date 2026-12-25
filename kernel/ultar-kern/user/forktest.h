/* forktest – what the files of the test share (forktest.c, forktest-wege.c). */
#ifndef FORKTEST_H
#define FORKTEST_H
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define SEITE 4096L
#define MB (1L << 20)

/* one line per check ("ok" / "FEHLER") */
void check(int ok, const char *fmt, ...) __attribute__((format(printf, 2, 3)));
long now_us(void);
/* fresh private memory of `pages` pages, every byte of page i filled with muster(i, seed) */
unsigned char *feld(long pages, int seed);
/* whether page `i` of `p` holds that pattern whole */
int ist(const unsigned char *p, long i, int seed);
void fuelle(unsigned char *p, long i, int seed);

/* A child that runs `fn(arg)` and ends with its result; both sides may take turns: `dran()` waits until the
 * other side said `weiter()`. */
struct paar {
    pid_t kind;
    int in, out;
};
void paar_neu(struct paar *p, int (*fn)(struct paar *, void *), void *arg);
void weiter(struct paar *p);
int dran(struct paar *p);
/* the child's exit code, -1 when it ended by a signal */
int ende(struct paar *p);

/* forktest-wege.c: every way the kernel itself writes into a process, and every change of the mapping */
void aufrufe(void);
void signale(void);
void rechte(void);
void abbildungen(void);
void dateien(void);
#endif
