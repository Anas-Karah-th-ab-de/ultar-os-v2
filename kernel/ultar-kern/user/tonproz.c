// tonproz – waits for and crashes the sound card's driver process (ultar-tontreiber) for
// tools/kern-test/ton-treiber.sh; the sound itself is checked by pcmtest over /dev/ultar/pcm.
//
//   tonproz warte     wait until the driver process the kernel console started
//                     (`treiberprozess /bin/ultar-tontreiber 8086:fffd`) announced the card over the
//                     sound bridge; nobody else gets the controller meanwhile
//   tonproz absturz   SIGKILL the driver: the node stays, without driver (/proc/ultar/pci-griffe),
//                     opening it gives ENODEV, and the controller is free again
//   tonproz liste <node> <key=value>…   /proc/ultar/ton says all of this about the sound node, to a
//                     program with the right `sound` only
//   tonproz anzeige-warte [WxH]   wait until the display driver (ultar-anzeigetreiber) shows WxH (or
//                     any mode) and has sent pictures over the display bridge
//   tonproz anzeige-absturz   the same as absturz for the display driver (ultar-anzeigetreiber): its picture
//                     memory stays without driver, the device is free again
//
// Verdict lines: "TONPROZ-WARTE: ALLES OK" / "TONPROZ-ABSTURZ: ALLES OK" / "TONPROZ-LISTE: ALLES OK" /
// "TONPROZ-ANZEIGE-WARTE: ALLES OK" / "TONPROZ-ANZEIGE: ALLES OK".
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int fails;
#define CHECK(c, ...)                                                                                                   \
    do {                                                                                                                \
        if (c) {                                                                                                        \
            printf("ok    ");                                                                                           \
        } else {                                                                                                        \
            printf("FEHLER ");                                                                                          \
            fails++;                                                                                                    \
        }                                                                                                               \
        printf(__VA_ARGS__);                                                                                            \
        printf("\n");                                                                                                   \
        fflush(stdout);                                                                                                 \
    } while (0)

static int readf(const char *path, char *buf, size_t n) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t k = read(fd, buf, n - 1);
    close(fd);
    if (k < 0) return -1;
    buf[k] = 0;
    return (int)k;
}

static int griffe(const char *needle) {
    char b[1024];
    return readf("/proc/ultar/pci-griffe", b, sizeof b) > 0 && strstr(b, needle) != NULL;
}

/* The pid of the process whose command line holds `name`; 0: none. */
static pid_t pid_of(const char *name) {
    DIR *d = opendir("/proc");
    struct dirent *e;
    pid_t found = 0;
    while (d && (e = readdir(d))) {
        char p[300], c[256];
        int pid = atoi(e->d_name);
        if (pid <= 0) continue;
        snprintf(p, sizeof p, "/proc/%d/cmdline", pid);
        if (readf(p, c, sizeof c) > 0 && strstr(c, name)) found = pid;
    }
    if (d) closedir(d);
    return found;
}

/* The pid of the sound driver process; 0: none. */
static pid_t driver_pid(void) { return pid_of("ultar-tontreiber"); }

/* A second binder of every HDA controller of Intel: EBUSY while the driver holds it. */
static long second_bind(void) {
    int fd = open("/dev/ultar/pci", O_RDWR);
    if (fd < 0) return -1000;
    long w = syscall(SYS_prctl, 0x554c520aUL, 0x8086fffdUL, 0, 0, 0);
    long r = -1;
    for (int devfn = 0; w == 0 && devfn < 32 * 8 && r != -EBUSY; devfn++) {
        r = syscall(SYS_ioctl, fd, 0x55504301UL, (unsigned long)devfn);
        if (r < 0) r = -errno;
        else break;
    }
    close(fd);
    return w == 0 ? r : -2000;
}

#define LISTE "/proc/ultar/ton"
#define PR_RIGHTS_DROP 0x554c5201UL
#define R_SOUND (1UL << 12)

/* What the kernel says of the node argv[0], line by line; then the same question without the right. */
static int liste(int argc, char **argv) {
    static char b[8192];
    char head[64];
    int n = readf(LISTE, b, sizeof b);
    CHECK(n > 0, LISTE " can be read (%d bytes)", n);
    snprintf(head, sizeof head, "[%s]\n", argv[0]);
    char *at = n > 0 ? strstr(b, head) : NULL;
    CHECK(at, "it has the node %s", argv[0]);
    char *end = at ? strstr(at + 1, "\n[") : NULL;
    if (end) end[1] = 0;
    for (int i = 1; i < argc; i++) {
        char line[200];
        snprintf(line, sizeof line, "\n%s\n", argv[i]);
        CHECK(at && strstr(at, line), "%s: %s", argv[0], argv[i]);
    }
    pid_t p = fork();
    if (p == 0) {
        long dropped = syscall(SYS_prctl, PR_RIGHTS_DROP, R_SOUND, 0, 0, 0);
        int fd = open(LISTE, O_RDONLY);
        _exit(dropped == 0 && fd < 0 && errno == ENOENT ? 0 : 1);
    }
    int st = -1;
    waitpid(p, &st, 0);
    CHECK(p > 0 && st == 0, "without the right `sound` there is no such file");
    printf(fails ? "TONPROZ-LISTE: %d FEHLER\n" : "TONPROZ-LISTE: ALLES OK\n", fails);
    return fails != 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc >= 2 && !strcmp(argv[1], "warte")) {
        int up = 0;
        for (int i = 0; i < 100 && !up; i++) {
            up = griffe("ton ") && griffe(" bereit");
            if (!up) usleep(200000);
        }
        CHECK(up && griffe("gebunden"), "/proc/ultar/pci-griffe: the controller is bound, the card ready behind the driver");
        pid_t pid = driver_pid();
        CHECK(pid > 0 && kill(pid, 0) == 0, "the driver process runs (pid %d)", (int)pid);
        long r = second_bind();
        CHECK(r == -EBUSY, "a second program cannot take the controller while the driver holds it (EBUSY, got %ld)", r);
        printf(fails ? "TONPROZ-WARTE: %d FEHLER\n" : "TONPROZ-WARTE: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 2 && !strcmp(argv[1], "absturz")) {
        pid_t pid = driver_pid();
        CHECK(pid > 1 && griffe(" bereit"), "driver %d drives the card", (int)pid);
        CHECK(kill(pid, SIGKILL) == 0, "SIGKILL to the driver process");
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = griffe("ohne-treiber") && griffe("keine");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "after the crash: the card stays without driver, the controller is bound to nobody");
        int fd = open("/dev/ultar/pcm", O_RDWR | O_NONBLOCK);
        int err = errno;
        CHECK(fd < 0 && err == ENODEV, "/dev/ultar/pcm without driver: ENODEV (got %s)", fd < 0 ? strerror(err) : "open");
        if (fd >= 0) close(fd);
        printf(fails ? "TONPROZ-ABSTURZ: %d FEHLER\n" : "TONPROZ-ABSTURZ: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 3 && !strcmp(argv[1], "liste")) return liste(argc - 2, argv + 2);
    if (argc >= 2 && !strcmp(argv[1], "anzeige-warte")) {
        /* the display driver shows the mode argv[2] (or any) and has sent a picture */
        char want[64], b[1024];
        snprintf(want, sizeof want, "gezeigt %s,", argc >= 3 ? argv[2] : "");
        int up = 0;
        for (int i = 0; i < 150 && !up; i++) {
            const char *a = readf("/proc/ultar/pci-griffe", b, sizeof b) > 0 ? strstr(b, "anzeige ") : NULL;
            const char *f = a ? strstr(a, "bilder ") : NULL;
            up = a && strstr(a, " treiber da") && (argc < 3 || strstr(a, want)) && !strstr(a, "gezeigt 0x0") && f && atoi(f + 7) > 0;
            if (!up) usleep(200000);
        }
        CHECK(up, "the display driver shows %s and sent pictures (/proc/ultar/pci-griffe)", argc >= 3 ? argv[2] : "a mode");
        CHECK(pid_of("ultar-anzeigetreiber") > 0, "the display driver process runs");
        printf(fails ? "TONPROZ-ANZEIGE-WARTE: %d FEHLER\n" : "TONPROZ-ANZEIGE-WARTE: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 2 && !strcmp(argv[1], "anzeige-absturz")) {
        pid_t pid = pid_of("ultar-anzeigetreiber");
        CHECK(pid > 1 && griffe("anzeige ") && griffe(" treiber da"), "display driver %d drives the screen", (int)pid);
        CHECK(kill(pid, SIGKILL) == 0, "SIGKILL to the display driver process");
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = griffe("ohne treiber") && griffe("keine");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "after the crash: the picture memory stays without driver, the device is bound to nobody");
        printf(fails ? "TONPROZ-ANZEIGE: %d FEHLER\n" : "TONPROZ-ANZEIGE: ALLES OK\n", fails);
        return fails != 0;
    }
    fprintf(stderr, "tonproz warte | absturz | liste <node> | anzeige-absturz\n");
    return 2;
}
