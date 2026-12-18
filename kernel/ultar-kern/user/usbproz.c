// The USB controller's driver as a process (tools/kern-test/usb-treiber.sh): what a program sees of it.
//
//   usbproz pruefe [voll]  the driver's keyboard and mouse are input nodes; a key and the pointer
//                          arrive ("USBPROZ: BEREIT (taste)" / "(zeiger)": the host types and moves
//                          through the QEMU monitor); voll: the keyboard is pulled ("(ab)") and
//                          plugged in again ("(an)", then "(taste2)")
//   usbproz tablett        the driver's tablet is an input node; a position and a click arrive
//                          ("(tablett)": the host places the pointer at 12345/23456 and clicks)
//   usbproz absturz        SIGKILL the driver: its input nodes go, the controller is bound to nobody
//   usbproz geber          (started with `treiberprozess /bin/usbproz 1b36:000d -- geber`, instead of the
//                          driver) a camera behind the controller over the camera bridge: binds it,
//                          announces a camera, hands over a made-up JPEG every 50 ms while a program
//                          holds /dev/ultar/kamera (byte 2: 1 small, 2 full picture); once both were
//                          served and the node is closed it takes the camera away and ends
//   usbproz kamera         the program's side of it: /dev/ultar/kamera and kamera-voll give the
//                          pictures of the right size, a second opener gets EBUSY, the node goes
//                          when the camera is taken away
//   usbproz bt-geber       (started with `treiberprozess /bin/usbproz 1b36:000d -- bt-geber`) a made-up
//                          Bluetooth controller over the Bluetooth bridge: answers HCI_Reset with
//                          Command Complete, echoes ACL data; on Read_Local_Name it drops its handle
//                          and binds again (as a restarted driver), on Read_Local_Version it takes the
//                          controller away and ends
//   usbproz bt             the program's side of it: /dev/ultar/hciN answers, vendor commands EPERM,
//                          a second opener EBUSY, the restart reads ENODEV and the node opens again,
//                          the node goes when the controller is taken away
//
// Verdict lines: "USBPROZ-PRUEFE: ALLES OK" / "USBPROZ-TABLETT: ALLES OK" / "USBPROZ-ABSTURZ: ALLES OK" /
// "USBPROZ-KAMERA: ALLES OK" / "USBPROZ-BT: ALLES OK" (and "USBPROZ-GEBER: FERTIG" /
// "USBPROZ-BTGEBER: FERTIG" from the made-up drivers).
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
#include <sys/syscall.h>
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

#define UPCI_BIND 0x55504301UL
#define UPCI_CAM_ATTACH 0x55504317UL
#define UPCI_CAM_STATE 0x55504318UL
#define UPCI_CAM_DELIVER 0x55504319UL
#define UPCI_CAM_DETACH 0x5550431aUL

/* bus << 8 | dev << 3 | func of the first xHCI controller (1b36:000d), or -1 */
static long find_xhci(void) {
    DIR *d = opendir("/sys/bus/pci/devices");
    struct dirent *e;
    long found = -1;
    while (d && found < 0 && (e = readdir(d))) {
        unsigned b, s, f;
        char p[300], id[2][16] = {"", ""};
        if (sscanf(e->d_name, "0000:%x:%x.%u", &b, &s, &f) != 3) continue;
        for (int i = 0; i < 2; i++) {
            snprintf(p, sizeof p, "/sys/bus/pci/devices/%s/%s", e->d_name, i ? "device" : "vendor");
            if (readf(p, id[i], sizeof id[i]) < 0) id[i][0] = 0;
        }
        if (strtoul(id[0], 0, 16) == 0x1b36 && strtoul(id[1], 0, 16) == 0x000d) found = (long)(b << 8 | s << 3 | f);
    }
    if (d) closedir(d);
    return found;
}

/* The made-up camera driver. */
static int geber(void) {
    int fd = open("/dev/ultar/pci", O_RDWR);
    long at = find_xhci();
    unsigned long sizes = 320UL | 240UL << 16 | 1280UL << 32 | 720UL << 48;
    if (fd < 0 || at < 0 || syscall(SYS_ioctl, fd, UPCI_BIND, at) != 0 || syscall(SYS_ioctl, fd, UPCI_CAM_ATTACH, sizes) != 0) {
        printf("USBPROZ-GEBER: FEHLER (fd %d, geraet %ld, errno %d)\n", fd, at, errno);
        return 1;
    }
    /* a bad picture first: not a JPEG, too large */
    static unsigned char pic[4096];
    unsigned long head[2] = {(unsigned long)pic, 64};
    printf("USBPROZ-GEBER: BEREIT\n");
    int served = 0;
    for (int round = 0; round < 3000; round++) {
        long want = syscall(SYS_ioctl, fd, UPCI_CAM_STATE, 0);
        if (want < 0) break;
        if (want == 0 && served == 3) {
            long r = syscall(SYS_ioctl, fd, UPCI_CAM_DETACH, 0);
            printf("USBPROZ-GEBER: FERTIG (abgemeldet: %ld)\n", r);
            return r != 0;
        }
        if (want > 0) {
            memset(pic, 0x5a, sizeof pic);
            head[1] = 64;
            int bad = syscall(SYS_ioctl, fd, UPCI_CAM_DELIVER, head) == -1 && errno == EINVAL;
            head[1] = 2UL << 20;
            bad += syscall(SYS_ioctl, fd, UPCI_CAM_DELIVER, head) == -1 && errno == EINVAL;
            pic[0] = 0xff, pic[1] = 0xd8, pic[2] = (unsigned char)want, pic[62] = 0xff, pic[63] = 0xd9;
            head[1] = 64;
            if (bad == 2 && syscall(SYS_ioctl, fd, UPCI_CAM_DELIVER, head) == 64) served |= want;
        }
        usleep(50000);
    }
    printf("USBPROZ-GEBER: FEHLER (served %d)\n", served);
    return 1;
}

/* One picture of the node `path`: its byte 2, or -1. */
static int picture(const char *path, int *busy) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    int second = open("/dev/ultar/kamera", O_RDONLY);
    *busy = second < 0 && errno == EBUSY;
    if (second >= 0) close(second);
    static unsigned char buf[1 << 20];
    struct pollfd p = {fd, POLLIN, 0};
    long n = -1;
    if (poll(&p, 1, 5000) == 1) n = read(fd, buf, sizeof buf);
    close(fd);
    return n == 64 && buf[0] == 0xff && buf[1] == 0xd8 && buf[63] == 0xd9 ? buf[2] : -1;
}

static int kamera(void) {
    int there = 0, busy = 0;
    for (int i = 0; i < 50 && !there; i++) {
        there = access("/dev/ultar/kamera", F_OK) == 0;
        if (!there) usleep(100000);
    }
    CHECK(there, "/dev/ultar/kamera is there (the camera behind the driver process)");
    CHECK(picture("/dev/ultar/kamera", &busy) == 1, "kamera: a whole picture of the small size");
    CHECK(busy, "a second opener gets EBUSY");
    CHECK(picture("/dev/ultar/kamera-voll", &busy) == 2, "kamera-voll: a whole picture of the full size");
    int gone = 0;
    for (int i = 0; i < 50 && !gone; i++) {
        gone = access("/dev/ultar/kamera", F_OK) != 0;
        if (!gone) usleep(100000);
    }
    CHECK(gone, "taken away: the node is gone");
    CHECK(open("/dev/ultar/kamera", O_RDONLY) < 0 && errno == ENOENT, "open after that: ENOENT");
    printf(fails ? "USBPROZ-KAMERA: %d FEHLER\n" : "USBPROZ-KAMERA: ALLES OK\n", fails);
    return fails != 0;
}

#define UPCI_HCI_ATTACH 0x5550431bUL
#define UPCI_HCI_DELIVER 0x5550431cUL
#define UPCI_HCI_FETCH 0x5550431dUL
#define UPCI_HCI_DETACH 0x5550431eUL

/* Binds the xHCI controller and announces a Bluetooth controller: the handle, -1 on failure. */
static int bt_bind(long *node) {
    int fd = open("/dev/ultar/pci", O_RDWR);
    long at = find_xhci();
    if (fd < 0 || at < 0 || syscall(SYS_ioctl, fd, UPCI_BIND, at) != 0) return -1;
    *node = syscall(SYS_ioctl, fd, UPCI_HCI_ATTACH, 0);
    return *node >= 0 ? fd : -1;
}

static long bt_deliver(int fd, const unsigned char *rec, unsigned long n) {
    unsigned long head[2] = {(unsigned long)rec, n};
    return syscall(SYS_ioctl, fd, UPCI_HCI_DELIVER, head);
}

/* The made-up Bluetooth controller. */
static int bt_geber(void) {
    long node = -1, again = -1;
    int fd = bt_bind(&node);
    if (fd < 0) {
        printf("USBPROZ-BTGEBER: FEHLER (errno %d)\n", errno);
        return 1;
    }
    /* what a controller must not hand over: a cut event, a command */
    static const unsigned char cut[] = {0x04, 0x0e, 0x04, 0x01, 0x03}, cmd[] = {0x01, 0x03, 0x0c, 0x00};
    int bad = bt_deliver(fd, cut, sizeof cut) == -1 && errno == EINVAL;
    bad += bt_deliver(fd, cmd, sizeof cmd) == -1 && errno == EINVAL;
    printf("USBPROZ-BTGEBER: BEREIT hci%ld (abgelehnt %d von 2)\n", node, bad);
    static unsigned char rec[1100];
    unsigned long head[2] = {(unsigned long)rec, sizeof rec};
    for (int round = 0; round < 12000; round++) {
        long n = syscall(SYS_ioctl, fd, UPCI_HCI_FETCH, head);
        if (n < 0 && errno != EAGAIN) break;
        if (n <= 0) {
            usleep(10000);
            continue;
        }
        unsigned op = rec[0] == 0x01 && n >= 4 ? (unsigned)(rec[1] | rec[2] << 8) : 0;
        if (rec[0] == 0x02) {
            bt_deliver(fd, rec, (unsigned long)n);
        } else if (op == 0x0c03) {
            static const unsigned char done[] = {0x04, 0x0e, 0x04, 0x01, 0x03, 0x0c, 0x00};
            bt_deliver(fd, done, sizeof done);
        } else if (op == 0x0c14) {
            /* as a driver that died and was started again */
            close(fd);
            fd = bt_bind(&again);
            printf("USBPROZ-BTGEBER: NEU GEBUNDEN hci%ld\n", again);
            if (fd < 0) break;
        } else if (op == 0x1001) {
            long r = syscall(SYS_ioctl, fd, UPCI_HCI_DETACH, 0);
            printf("USBPROZ-BTGEBER: FERTIG (abgemeldet: %ld, gleicher knoten: %d, abgelehnt: %d)\n", r, again == node, bad);
            return r != 0 || again != node || bad != 2;
        }
    }
    printf("USBPROZ-BTGEBER: FEHLER (errno %d)\n", errno);
    return 1;
}

/* The first /dev/ultar/hciN there within `s` seconds, into `path`. */
static int bt_node(char *path, size_t n, int s) {
    for (int i = 0; i < s * 10; i++) {
        DIR *d = opendir("/dev/ultar");
        struct dirent *e;
        int found = 0;
        while (d && !found && (e = readdir(d)))
            if (!strncmp(e->d_name, "hci", 3)) found = snprintf(path, n, "/dev/ultar/%s", e->d_name) > 0;
        if (d) closedir(d);
        if (found) return 1;
        usleep(100000);
    }
    return 0;
}

/* Waits up to 5 s for one record of `fd`: its length, or -errno. */
static long bt_read(int fd, unsigned char *buf, size_t n) {
    struct pollfd p = {fd, POLLIN, 0};
    if (poll(&p, 1, 5000) != 1) return -ETIMEDOUT;
    long r = read(fd, buf, n);
    return r < 0 ? -errno : r;
}

/* HCI_Reset written, its Command Complete read. */
static int bt_reset(int fd) {
    static const unsigned char reset[] = {0x01, 0x03, 0x0c, 0x00}, done[] = {0x04, 0x0e, 0x04, 0x01, 0x03, 0x0c, 0x00};
    unsigned char got[300];
    return write(fd, reset, sizeof reset) == (long)sizeof reset && bt_read(fd, got, sizeof got) == (long)sizeof done &&
           !memcmp(got, done, sizeof done);
}

static int bt(void) {
    char path[64] = "";
    CHECK(bt_node(path, sizeof path, 10), "a Bluetooth node is there (%s, behind the driver process)", path);
    int fd = open(path, O_RDWR);
    CHECK(fd >= 0, "the node opens");
    int second = open(path, O_RDWR);
    CHECK(second < 0 && errno == EBUSY, "a second opener gets EBUSY");
    CHECK(bt_reset(fd), "HCI_Reset: Command Complete comes back");
    static const unsigned char vendor[] = {0x01, 0x01, 0xfc, 0x00}, broken[] = {0x01, 0x03, 0x0c, 0x05};
    CHECK(write(fd, vendor, sizeof vendor) < 0 && errno == EPERM, "a vendor command: EPERM");
    CHECK(write(fd, broken, sizeof broken) < 0 && errno == EINVAL, "a cut command: EINVAL");
    static const unsigned char acl[] = {0x02, 0x01, 0x20, 0x05, 0x00, 'h', 'a', 'l', 'l', 'o'};
    unsigned char got[1100];
    CHECK(write(fd, acl, sizeof acl) == (long)sizeof acl && bt_read(fd, got, sizeof got) == (long)sizeof acl && !memcmp(got, acl, sizeof acl),
          "ACL data comes back whole");
    static const unsigned char restart[] = {0x01, 0x14, 0x0c, 0x00}, end[] = {0x01, 0x01, 0x10, 0x00};
    CHECK(write(fd, restart, sizeof restart) == (long)sizeof restart && bt_read(fd, got, sizeof got) == -ENODEV,
          "the driver restarts: the open node reads ENODEV");
    close(fd);
    fd = -1;
    for (int i = 0; i < 100 && fd < 0; i++) {
        fd = open(path, O_RDWR);
        if (fd < 0) usleep(100000);
    }
    CHECK(fd >= 0 && bt_reset(fd), "opened again behind the new driver: HCI_Reset answers");
    CHECK(fd >= 0 && write(fd, end, sizeof end) == (long)sizeof end && bt_read(fd, got, sizeof got) == -ENODEV,
          "taken away: the open node reads ENODEV");
    if (fd >= 0) close(fd);
    CHECK(open(path, O_RDWR) < 0 && errno == ENOENT, "the node is gone (ENOENT)");
    printf(fails ? "USBPROZ-BT: %d FEHLER\n" : "USBPROZ-BT: ALLES OK\n", fails);
    return fails != 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc >= 2 && !strcmp(argv[1], "pruefe")) return pruefe(argc >= 3 && !strcmp(argv[2], "voll"));
    if (argc >= 2 && !strcmp(argv[1], "tablett")) return tablett();
    if (argc >= 2 && !strcmp(argv[1], "geber")) return geber();
    if (argc >= 2 && !strcmp(argv[1], "kamera")) return kamera();
    if (argc >= 2 && !strcmp(argv[1], "bt-geber")) return bt_geber();
    if (argc >= 2 && !strcmp(argv[1], "bt")) return bt();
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
    fprintf(stderr, "usbproz pruefe [voll] | tablett | absturz | geber | kamera | bt-geber | bt\n");
    return 2;
}
