/* halttest: what its parts share */
#ifndef HALTTEST_H
#define HALTTEST_H
#include <sys/types.h>

void check(int ok, const char *what);
long now_ms(void);
void nap_ms(long ms);
/* The letter `/proc/<pid>/stat` gives the process ('?': none). */
char state_of(pid_t pid);
/* Waits at most `ms` for something `flags` ask for; its wait status, or -1: nothing came. */
int news(pid_t pid, int flags, long ms);
/* Whether such a status says: stopped by `sig`. */
int stopped(int st, int sig);
/* halttest-terminal.c */
void terminal_checks(void);
void shell_checks(void);
#endif
