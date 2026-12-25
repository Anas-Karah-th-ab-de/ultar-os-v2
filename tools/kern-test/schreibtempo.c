/* What writing to a disk costs (tools/kern-test/schreibtempo.sh, OFFEN-PLAN 7.34 d; on a device geraet-platte.sh,
 * 7.35 b): one line per measurement, "TEMPO <what> <number> <unit>".
 *   schreibtempo [directory]          (default /data) seq: 64 MiB in one file, write + fsync. neu4k: 200 new files of
 *                                     4 KiB, each with fsync; flush4k: how often the disks emptied their write cache
 *                                     for one of them (/proc/diskstats). zufall4k: 200 times 4 KiB at a random place
 *                                     of a 1-MiB file, each with fsync. The files stay.
 *   schreibtempo neu [directory]      only neu4k and flush4k; its files go again (tools/kern-test/stromausfall.sh)
 *   schreibtempo lesen [directory]    the 64 MiB read (after a restart)
 *   schreibtempo weg [directory]      removes the files */
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { NEW = 200 };
static char buf[1 << 20];

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}
static void die(const char *what) {
    printf("TEMPO-FEHLER %s\n", what);
    exit(1);
}

/* flush requests of all disks so far; -1: this kernel does not count them */
static long flushes(void) {
    long all = 0, seen = 0, one;
    char line[512];
    FILE *f = fopen("/proc/diskstats", "r");
    while (f && fgets(line, sizeof line, f))
        if (sscanf(line, "%*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %*s %ld", &one) == 1)
            all += one, seen++;
    if (f) fclose(f);
    return seen ? all : -1;
}

static void in_a_row(int runde) {
    double a = now();
    int f = open("seq", O_CREAT | O_WRONLY | O_TRUNC, 0644);
    for (int i = 0; i < 64; i++)
        if (write(f, buf, sizeof buf) != sizeof buf) die("seq");
    if (fsync(f)) die("seq fsync");
    close(f);
    printf("TEMPO seq%d %.0f MiB/s\n", runde, 64 / (now() - a));
}

static void new_files(void) {
    long before = flushes();
    double a = now();
    for (int i = 0; i < NEW; i++) {
        char p[16];
        snprintf(p, sizeof p, "n%d", i);
        int f = open(p, O_CREAT | O_WRONLY, 0644);
        if (write(f, buf + i, 4096) != 4096 || fsync(f)) die("neu4k");
        close(f);
    }
    printf("TEMPO neu4k %.2f ms\n", (now() - a) * 1000 / NEW);
    if (before >= 0) printf("TEMPO flush4k %.2f je-Datei\n", (flushes() - before) / (double)NEW);
}

static void anywhere(void) {
    unsigned r = 1;
    int f = open("z", O_CREAT | O_RDWR, 0644);
    if (write(f, buf, sizeof buf) != sizeof buf || fsync(f)) die("z");
    double a = now();
    for (int i = 0; i < 200; i++) {
        r = r * 1103515245 + 12345;
        if (pwrite(f, buf + i, 4096, (long)(r >> 16) % 256 * 4096) != 4096 || fsync(f)) die("zufall4k");
    }
    close(f);
    printf("TEMPO zufall4k %.2f ms\n", (now() - a) * 1000 / 200);
}

static void read_back(void) {
    double a = now();
    long n, all = 0;
    int f = open("seq", O_RDONLY);
    while ((n = read(f, buf, sizeof buf)) > 0) all += n;
    if (all != 64L << 20) die("lesen");
    printf("TEMPO lesen %.0f MiB/s\n", 64 / (now() - a));
}

static void away(void) {
    unlink("seq"), unlink("z");
    for (int i = 0; i < NEW; i++) {
        char p[16];
        snprintf(p, sizeof p, "n%d", i);
        unlink(p);
    }
}

int main(int argc, char **argv) {
    int lesen = argc > 1 && !strcmp(argv[1], "lesen"), weg = argc > 1 && !strcmp(argv[1], "weg");
    int neu = argc > 1 && !strcmp(argv[1], "neu");
    const char *dir = argc > 1 + (lesen || weg || neu) ? argv[argc - 1] : "/data";
    unsigned r = 1;
    if (chdir(dir)) die(dir);
    for (size_t i = 0; i < sizeof buf; i++) buf[i] = (r = r * 1103515245 + 12345) >> 16;
    if (lesen) return read_back(), 0;
    if (weg) return away(), 0;
    if (neu) return new_files(), away(), 0;
    in_a_row(0);
    in_a_row(1);
    new_files();
    anywhere();
    printf("TEMPO-FERTIG\n");
    return 0;
}
