// The USB controller's driver as a process (tools/kern-test/usb-treiber.sh): what a program sees of it.
//
//   usbproz pruefe [voll]  the driver's keyboard and mouse are input nodes; a key and the pointer
//                          arrive ("USBPROZ: BEREIT (taste)" / "(zeiger)": the host types and moves
//                          through the QEMU monitor); voll: the keyboard is pulled ("(ab)") and
//                          plugged in again ("(an)", then "(taste2)")
//   usbproz tablett        the driver's tablet is an input node; a position and a click arrive
//                          ("(tablett)": the host places the pointer at 12345/23456 and clicks)
//   usbproz absturz        SIGKILL the driver: its input nodes go, the controller is bound to nobody
//
// Verdict lines: "USBPROZ-PRUEFE: ALLES OK" / "USBPROZ-TABLETT: ALLES OK" / "USBPROZ-ABSTURZ: ALLES OK".
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

#define KEYBOARD "USB-Tastatur (Treiberprozess)"
#define MOUSE "USB-Maus (Treiberprozess)"
#define TABLET "USB-Tablett (Treiberprozess)"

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
        if (readf(p, c, sizeof c) > 0 && strstr(c, "ultar-usbtreiber")) found = pid;
    }
    if (d) closedir(d);
    return found;
}

/* Opens the input node called `name`; -1: there is none. */
static int node(const char *name) {
    for (int i = 0; i < 64; i++) {
        char p[64], got[128] = "";
        snprintf(p, sizeof p, "/dev/input/event%d", i);
        int fd = open(p, O_RDONLY | O_NONBLOCK);
        if (fd < 0) continue;
        if (ioctl(fd, EVIOCGNAME(sizeof got), got) >= 0 && !strcmp(got, name)) return fd;
        close(fd);
    }
    return -1;
}

/* Waits up to `s` seconds until the node called `name` is there (want = 1) or gone (want = 0). */
static int wait_node(const char *name, int want, int s) {
    for (int i = 0; i < s * 5; i++) {
        int fd = node(name);
        if (fd >= 0) close(fd);
        if ((fd >= 0) == want) return 1;
        usleep(200000);
    }
    return 0;
}

/* Reads events of `fd` for up to `s` seconds; bit 0: `code` of `type` came with value 1, bit 1: with
 * value 0 after that, bit 2: a relative movement came. */
static int watch(int fd, int type, int code, int need, int s) {
    int seen = 0;
    for (int i = 0; i < s * 10 && (seen & need) != need; i++) {
        struct pollfd pf = {fd, POLLIN, 0};
        struct input_event ev[32];
        if (poll(&pf, 1, 100) <= 0) continue;
        ssize_t n = read(fd, ev, sizeof ev);
        for (ssize_t k = 0; n > 0 && k < n / (ssize_t)sizeof ev[0]; k++) {
            if (ev[k].type == type && ev[k].code == code && ev[k].value == 1) seen |= 1;
            if (ev[k].type == type && ev[k].code == code && ev[k].value == 0 && (seen & 1)) seen |= 2;
            if (ev[k].type == EV_REL && ev[k].value != 0) seen |= 4;
        }
    }
    return seen;
}

static void ready(const char *what) {
    printf("USBPROZ: BEREIT (%s)\n", what);
    fflush(stdout);
}

static int pruefe(int voll) {
    CHECK(wait_node(KEYBOARD, 1, 30) && wait_node(MOUSE, 1, 30), "keyboard and mouse of the driver process are input nodes");
    pid_t pid = driver_pid();
    CHECK(pid > 0 && kill(pid, 0) == 0 && griffe("gebunden"), "the driver process runs (pid %d) and holds the controller", (int)pid);
    int kb = node(KEYBOARD), ms = node(MOUSE);
    ready("taste");
    CHECK(kb >= 0 && watch(kb, EV_KEY, KEY_A, 3, 20) == 3, "key A pressed and released arrives from the keyboard");
    ready("zeiger");
    CHECK(ms >= 0 && (watch(ms, EV_KEY, BTN_LEFT, 7, 20) & 7) == 7, "the mouse moves and its left button clicks");
    if (voll) {
        if (kb >= 0) close(kb);
        ready("ab");
        CHECK(wait_node(KEYBOARD, 0, 20), "keyboard pulled: its input node is gone");
        int still = node(MOUSE);
        CHECK(still >= 0, "the mouse stays");
        if (still >= 0) close(still);
        ready("an");
        CHECK(wait_node(KEYBOARD, 1, 30), "keyboard plugged in again: a new input node");
        kb = node(KEYBOARD);
        ready("taste2");
        CHECK(kb >= 0 && watch(kb, EV_KEY, KEY_B, 3, 20) == 3, "key B arrives from the new keyboard");
    }
    printf(fails ? "USBPROZ-PRUEFE: %d FEHLER\n" : "USBPROZ-PRUEFE: ALLES OK\n", fails);
    return fails != 0;
}

/* The tablet: the position the host sets arrives as absolute X and Y, its click as the left button. */
static int tablett(void) {
    CHECK(wait_node(TABLET, 1, 30), "the tablet of the driver process is an input node");
    int fd = node(TABLET), seen = 0;
    ready("tablett");
    for (int i = 0; fd >= 0 && i < 200 && seen != 15; i++) {
        struct pollfd pf = {fd, POLLIN, 0};
        struct input_event ev[32];
        if (poll(&pf, 1, 100) <= 0) continue;
        ssize_t n = read(fd, ev, sizeof ev);
        for (ssize_t k = 0; n > 0 && k < n / (ssize_t)sizeof ev[0]; k++) {
            if (ev[k].type == EV_ABS && ev[k].code == ABS_X && ev[k].value == 12345) seen |= 1;
            if (ev[k].type == EV_ABS && ev[k].code == ABS_Y && ev[k].value == 23456) seen |= 2;
            if (ev[k].type == EV_KEY && ev[k].code == BTN_LEFT && ev[k].value == 1) seen |= 4;
            if (ev[k].type == EV_KEY && ev[k].code == BTN_LEFT && ev[k].value == 0 && (seen & 4)) seen |= 8;
        }
    }
    CHECK((seen & 3) == 3, "the position 12345/23456 arrives as absolute X and Y");
    CHECK((seen & 12) == 12, "the left button is pressed and released");
    printf(fails ? "USBPROZ-TABLETT: %d FEHLER\n" : "USBPROZ-TABLETT: ALLES OK\n", fails);
    return fails != 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc >= 2 && !strcmp(argv[1], "pruefe")) return pruefe(argc >= 3 && !strcmp(argv[2], "voll"));
    if (argc >= 2 && !strcmp(argv[1], "tablett")) return tablett();
    if (argc >= 2 && !strcmp(argv[1], "absturz")) {
        pid_t pid = driver_pid();
        CHECK(pid > 1 && wait_node(KEYBOARD, 1, 1), "driver %d drives the keyboard", (int)pid);
        CHECK(kill(pid, SIGKILL) == 0, "SIGKILL to the driver process");
        int gone = 0;
        for (int i = 0; i < 50 && !gone; i++) {
            gone = wait_node(KEYBOARD, 0, 1) && wait_node(MOUSE, 0, 1) && griffe("keine");
            if (!gone) usleep(100000);
        }
        CHECK(gone, "after the crash: no input node of the driver is left and the controller is bound to nobody");
        printf(fails ? "USBPROZ-ABSTURZ: %d FEHLER\n" : "USBPROZ-ABSTURZ: ALLES OK\n", fails);
        return fails != 0;
    }
    fprintf(stderr, "usbproz pruefe [voll] | tablett | absturz\n");
    return 2;
}
