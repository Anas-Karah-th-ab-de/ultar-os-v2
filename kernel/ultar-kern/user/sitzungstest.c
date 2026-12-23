/* A session whose PID 1 dies (tools/kern-test/konsole-zu.sh, OFFEN-PLAN 3.7a): started as /sbin/ultar-init it starts
   two children that would run forever (one waits, one computes on another core) and then ends without them, as a
   service manager that crashed. The kernel has to end the children and start the session again; every start says how
   many processes are left from the start before. */
#include <ctype.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(void) {
    int others = 0;
    DIR *d = opendir("/proc");
    for (struct dirent *e; d && (e = readdir(d));)
        if (isdigit((unsigned char)e->d_name[0]) && atoi(e->d_name) != getpid()) others++;
    printf("SITZUNGSTEST: pid %d, andere prozesse %s\n", (int)getpid(), !d ? "unbekannt" : others ? "JA" : "keine");
    fflush(stdout);
    if (fork() == 0)
        for (;;) pause();
    if (fork() == 0)
        for (volatile unsigned long n = 0;; n++) {}
    sleep(1);
    printf("SITZUNGSTEST: pid 1 endet ohne seine kinder\n");
    fflush(stdout);
    _exit(1);
}
