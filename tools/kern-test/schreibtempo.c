/* What writing to /data costs (tools/kern-test/schreibtempo.sh, OFFEN-PLAN 7.34 d): one line per measurement,
 *   TEMPO <what> <number> <unit>
 * seq: 64 MiB in one file, write + fsync. neu4k: 200 new files of 4 KiB, each with fsync. zufall4k: 200 times
 * 4 KiB at a random place of a 1-MiB file, each with fsync. lesen: the 64 MiB read (after the restart). */
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}
static void die(const char *what) {
    printf("TEMPO-FEHLER %s\n", what);
    exit(1);
}
static char buf[1 << 20];

int main(int argc, char **argv) {
    unsigned r = 1;
    for (size_t i = 0; i < sizeof buf; i++) buf[i] = (r = r * 1103515245 + 12345) >> 16;
    if (argc > 1 && !strcmp(argv[1], "lesen")) {
        double a = now();
        long n, all = 0;
        int f = open("/data/seq", O_RDONLY);
        while ((n = read(f, buf, sizeof buf)) > 0) all += n;
        if (all != 64L << 20) die("lesen");
        printf("TEMPO lesen %.0f MiB/s\n", 64 / (now() - a));
        return 0;
    }
    for (int runde = 0; runde < 2; runde++) {
        double a = now();
        int f = open("/data/seq", O_CREAT | O_WRONLY | O_TRUNC, 0644);
        for (int i = 0; i < 64; i++)
            if (write(f, buf, sizeof buf) != sizeof buf) die("seq");
        if (fsync(f)) die("seq fsync");
        close(f);
        printf("TEMPO seq%d %.0f MiB/s\n", runde, 64 / (now() - a));
    }
    double a = now();
    for (int i = 0; i < 200; i++) {
        char p[40];
        snprintf(p, sizeof p, "/data/n%d", i);
        int f = open(p, O_CREAT | O_WRONLY, 0644);
        if (write(f, buf + i, 4096) != 4096 || fsync(f)) die("neu4k");
        close(f);
    }
    printf("TEMPO neu4k %.2f ms\n", (now() - a) * 1000 / 200);
    int f = open("/data/z", O_CREAT | O_RDWR, 0644);
    if (write(f, buf, sizeof buf) != sizeof buf || fsync(f)) die("z");
    a = now();
    for (int i = 0; i < 200; i++) {
        r = r * 1103515245 + 12345;
        if (pwrite(f, buf + i, 4096, (long)(r >> 16) % 256 * 4096) != 4096 || fsync(f)) die("zufall4k");
    }
    printf("TEMPO zufall4k %.2f ms\n", (now() - a) * 1000 / 200);
    printf("TEMPO-FERTIG\n");
    return 0;
}
