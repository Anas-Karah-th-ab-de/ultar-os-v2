// netzproz – starts and crashes the network card's driver process (ultar-netztreiber) for
// tools/kern-test/netz-treiber.sh; the network itself is checked by nettest against the interface
// of the driver "treiberprozess".
//
//   netzproz warte     wait for the interface of the driver process the kernel console started
//                      (`treiberprozess /bin/ultar-netztreiber 1af4:1041 1af4:1000`); nobody else
//                      gets the card meanwhile
//   netzproz absturz   SIGKILL the driver: the interface stays, without link and without driver
//                      (/proc/ultar/pci-griffe), and the card is free again
//
// Verdict lines: "NETZPROZ-WARTE: ALLES OK" / "NETZPROZ-ABSTURZ: ALLES OK".
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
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

/* The interface whose driver is "treiberprozess"; 0 if there is none. */
static int find_if(char *out, size_t n) {
    DIR *d = opendir("/sys/class/net");
    struct dirent *e;
    int found = 0;
    while (d && (e = readdir(d))) {
        char p[300], dr[64];
        if (e->d_name[0] == '.') continue;
        snprintf(p, sizeof p, "/sys/class/net/%s/ultar_driver", e->d_name);
        if (readf(p, dr, sizeof dr) > 0 && !strncmp(dr, "treiberprozess", 14)) {
            snprintf(out, n, "%.60s", e->d_name);
            found = 1;
        }
    }
    if (d) closedir(d);
    return found;
}

static int carrier(const char *ifn) {
    char p[300], b[8];
    snprintf(p, sizeof p, "/sys/class/net/%s/carrier", ifn);
    return readf(p, b, sizeof b) > 0 ? b[0] == '1' : -1;
}

static int griffe(const char *needle) {
    char b[1024];
    return readf("/proc/ultar/pci-griffe", b, sizeof b) > 0 && strstr(b, needle) != NULL;
}

/* The pid of the driver process (the kernel console started it: `treiberprozess`); 0: none. */
static pid_t driver_pid(void) {
    DIR *d = opendir("/proc");
    struct dirent *e;
    pid_t found = 0;
    while (d && (e = readdir(d))) {
        char p[300], c[256];
        int pid = atoi(e->d_name);
        if (pid <= 0) continue;
        snprintf(p, sizeof p, "/proc/%d/cmdline", pid);
        if (readf(p, c, sizeof c) > 0 && strstr(c, "ultar-netztreiber")) found = pid;
    }
    if (d) closedir(d);
    return found;
}

/* Waits up to `s` seconds until the driver's interface is there with a link. */
static int wait_up(int s, char *ifn, size_t n) {
    for (int i = 0; i < s * 5; i++) {
        if (find_if(ifn, n) && carrier(ifn) == 1) return 1;
        usleep(200000);
    }
    return 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    char ifn[64] = "";
    if (argc >= 2 && !strcmp(argv[1], "warte")) {
        CHECK(wait_up(20, ifn, sizeof ifn), "interface %s of the driver process has a link", ifn);
        CHECK(griffe("verbunden") && griffe("gebunden"), "/proc/ultar/pci-griffe: the card is bound, its interface connected");
        pid_t pid = driver_pid();
        CHECK(pid > 0 && kill(pid, 0) == 0, "the driver process runs (pid %d)", (int)pid);
        /* this program holds every right, but the card has a holder */
        int fd = open("/dev/ultar/pci", O_RDWR);
        CHECK(fd >= 0, "/dev/ultar/pci opens for the test");
        if (fd >= 0) {
            /* the window of the driver under test: virtio-net, or the one `warte vvvv:dddd` names */
            unsigned long win = 0x1af41041UL | 0x1af41000UL << 32;
            unsigned v = 0, d = 0;
            if (argc >= 3 && sscanf(argv[2], "%4x:%4x", &v, &d) == 2) win = (unsigned long)v << 16 | d;
            long w = syscall(SYS_prctl, 0x554c520aUL, win, 0, 0, 0);
            long r = -1;
            /* (bus << 8 | device << 3 | function: also behind a port, pci-hotplug.sh) */
            for (int at = 0; at < 16 * 256 && r != -EBUSY; at++) {
                r = syscall(SYS_ioctl, fd, 0x55504301UL, (unsigned long)at);
                if (r < 0) r = -errno;
                else break;
            }
            CHECK(w == 0 && r == -EBUSY, "a second program cannot take the card while the driver holds it (EBUSY, got %ld)", r);
            close(fd);
        }
        printf(fails ? "NETZPROZ-WARTE: %d FEHLER\n" : "NETZPROZ-WARTE: ALLES OK\n", fails);
        return fails != 0;
    }
    if (argc >= 2 && !strcmp(argv[1], "absturz")) {
        pid_t pid = driver_pid();
        CHECK(pid > 1 && find_if(ifn, sizeof ifn) && carrier(ifn) == 1, "driver %d drives %s", (int)pid, ifn);
        CHECK(kill(pid, SIGKILL) == 0, "SIGKILL to the driver process");
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = carrier(ifn) == 0 && griffe("ohne-treiber") && griffe("keine");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "after the crash: %s stays, without link and driver, and the card is bound to nobody", ifn);
        printf(fails ? "NETZPROZ-ABSTURZ: %d FEHLER\n" : "NETZPROZ-ABSTURZ: ALLES OK\n", fails);
        return fails != 0;
    }
    fprintf(stderr, "netzproz warte | absturz\n");
    return 2;
}
