// ersatzbild – a computer that starts without a screen (OFFEN-PLAN 3.26, tools/kern-test/ohne-bildschirm.sh):
//   ersatzbild start             /dev/fb0 exists with the size of the stand-in, shows what is written, cannot be mapped,
//                                has exactly one mode; the input nodes exist; four coloured quarters are painted
//   ersatzbild wechsel <vvvv:dddd> <driver> [arguments]   the same, then – /dev/fb0 stays open – the driver process of the
//                                graphics card starts with that device window: within 30 s its screen has to be behind
//                                /dev/fb0 in the same size with the picture painted before, and the kernel has sent
//                                `change` for fb0. Paints nothing more, stays for 20 s (the screenshot from outside)
//   ersatzbild adresse           where the picture lies: ERSATZBILD-ADRESSE <physical address> <w> <h> <bytes per line>
//                                (desktop-qemu.py reads it from outside: there is no screen to photograph)
//   ersatzbild schaden           virtio-gpu (OFFEN-PLAN 4.6, virtio-gpu.sh): the picture is written a few lines at a time
//                                for three seconds; the driver compares only what was written, the whole picture about
//                                once a second, and what stays on the screen are the four quarters. Waits 3 s for the
//                                screenshot. "ERSATZBILD-SCHADEN: ALLES OK"
//   ersatzbild zweiter           a second display that comes and goes (virtio-gpu, OFFEN-PLAN 4.6, virtio-gpu.sh): waits for
//                                /dev/fb1, paints the four quarters, changes to 800x600 and paints them again, then waits
//                                until it is gone. "ERSATZBILD-ZWEITER: DA <w>x<h>", "… KLEINER", "ERSATZBILD-ZWEITER: ALLES OK"
// Verdict lines: "ERSATZBILD-START: ALLES OK", "ERSATZBILD-DA: ALLES OK".
#include <errno.h>
#include <fcntl.h>
#include <linux/fb.h>
#include <linux/netlink.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

enum { W = 1920, H = 1080 };
static int fails;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    fails += !ok;
    fflush(stdout);
}

static uint32_t colour(unsigned x, unsigned y, unsigned w, unsigned h) {
    static const uint32_t quarter[4] = {0x00c02040, 0x0020a050, 0x003060d0, 0x00e0c030};
    return quarter[(y >= h / 2) * 2 + (x >= w / 2)];
}

// the line that starts with `key` in /proc/ultar/anzeige holds `text` right behind it
static int shows(const char *key, const char *text) {
    char l[512];
    int yes = 0;
    FILE *f = fopen("/proc/ultar/anzeige", "r");
    while (f && fgets(l, sizeof l, f)) yes |= !strncmp(l, key, strlen(key)) && !strncmp(l + strlen(key), text, strlen(text));
    if (f) fclose(f);
    return yes;
}

static int size_of(int fd, unsigned *w, unsigned *h, unsigned *line) {
    struct fb_var_screeninfo v;
    struct fb_fix_screeninfo x;
    if (ioctl(fd, FBIOGET_VSCREENINFO, &v) || ioctl(fd, FBIOGET_FSCREENINFO, &x)) return 0;
    *w = v.xres, *h = v.yres, *line = x.line_length;
    return v.bits_per_pixel == 32 && x.line_length >= v.xres * 4;
}

// how many of 64 × 64 points spread over the screen carry the colour painted
static int points(int fd, unsigned w, unsigned h, unsigned line) {
    int n = 0;
    for (unsigned i = 0; i < 64 * 64; i++) {
        unsigned x = (i % 64) * w / 64 + 3, y = (i / 64) * h / 64 + 3;
        uint32_t p = 0;
        n += pread(fd, &p, 4, (off_t)y * line + x * 4) == 4 && (p & 0xffffff) == colour(x, y, w, h);
    }
    return n;
}

static int start(void) {
    unsigned w = 0, h = 0, line = 0;
    int fd = open("/dev/fb0", O_RDWR);
    check(fd >= 0, "/dev/fb0 opens without a screen");
    if (fd < 0) return -1;
    check(shows("anzeige=", "ohne-bildschirm "), "/proc/ultar/anzeige: ohne-bildschirm");
    check(size_of(fd, &w, &h, &line) && w == W && h == H, "the stand-in is 1920x1080, 32 bits");
    check(access("/dev/input/event0", F_OK) == 0 && access("/dev/input/event1", F_OK) == 0, "the input nodes exist");
    void *m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    check(m == MAP_FAILED && errno == ENODEV, "it cannot be mapped (a mapping would hold it when a screen comes)");
    struct fb_var_screeninfo v;
    ioctl(fd, FBIOGET_VSCREENINFO, &v);
    v.xres = v.xres_virtual = 1024, v.yres = v.yres_virtual = 768;
    check(ioctl(fd, FBIOPUT_VSCREENINFO, &v) != 0, "it has one size only");
    uint32_t *row = malloc(line);
    int whole = row != 0;
    for (unsigned y = 0; whole && y < h; y++) {
        for (unsigned x = 0; x < w; x++) row[x] = colour(x, y, w, h);
        whole = pwrite(fd, row, w * 4, (off_t)y * line) == (ssize_t)(w * 4);
    }
    check(whole && points(fd, w, h, line) == 64 * 64, "what a program draws can be read back (remote view, screenshots)");
    printf("ERSATZBILD-START: %s\n", fails ? "FEHLER" : "ALLES OK");
    fflush(stdout);
    return fd;
}

// starts the driver process `argv` with a device window of the one device `id`
static pid_t driver(unsigned long id, char **argv) {
    pid_t k = fork();
    if (k == 0) {
        if (prctl(0x554c520a /* PR_ULTAR_DEVICE_WINDOW */, id, 0, 0, 0)) perror("window");
        execv(argv[0], argv);
        perror(argv[0]);
        _exit(127);
    }
    return k;
}

static int changes(unsigned long id, char **argv) {
    char ev[2048];
    unsigned w = 0, h = 0, line = 0;
    int fd = start(), came = 0, event = 0;
    if (fd < 0) return 1;
    struct sockaddr_nl a = {.nl_family = AF_NETLINK, .nl_groups = 1};
    int nl = socket(AF_NETLINK, SOCK_DGRAM | SOCK_NONBLOCK, NETLINK_KOBJECT_UEVENT);
    check(nl >= 0 && bind(nl, (void *)&a, sizeof a) == 0, "uevents can be read");
    pid_t k = driver(id, argv);
    for (int i = 0; i < 300 && !(came && event); i++) {
        came = came || shows("anzeige=", "treiberprozess ");
        for (ssize_t n; (n = recv(nl, ev, sizeof ev - 1, 0)) > 0;) ev[n] = 0, event |= !strncmp(ev, "change@", 7) && strstr(ev, "/fb0") != 0;
        usleep(100000);
    }
    check(came, "the driver's screen took the place of the stand-in while a program holds /dev/fb0");
    check(event, "the kernel sent `change` for fb0");
    check(size_of(fd, &w, &h, &line) && w == W && h == H, "/dev/fb0 kept its size");
    check(points(fd, w, h, line) == 64 * 64, "the picture of the program went along");
    void *m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    check(m != MAP_FAILED, "a real screen can be mapped");
    printf("ERSATZBILD-DA: %s\n", fails ? "FEHLER" : "ALLES OK");
    fflush(stdout);
    sleep(20);
    kill(k, SIGKILL);
    waitpid(k, 0, 0);
    return fails != 0;
}

// the driver's looks at the picture so far, and those that compared all of it
static int looks(unsigned *all, unsigned *whole) {
    char l[512];
    int ok = 0;
    FILE *f = fopen("/proc/ultar/anzeige", "r");
    while (f && fgets(l, sizeof l, f)) {
        const char *p = strstr(l, "looks ");
        ok |= !strncmp(l, "virtio-gpu=", 11) && p && sscanf(p, "looks %u (%u of the whole", all, whole) == 2;
    }
    if (f) fclose(f);
    return ok;
}

static int damage(void) {
    unsigned w, h, line, a0 = 0, w0 = 0, a1 = 0, w1 = 0;
    int fd = open("/dev/fb0", O_RDWR), whole = 1;
    if (fd < 0 || !size_of(fd, &w, &h, &line) || !looks(&a0, &w0)) {
        printf("FEHLER /dev/fb0 of virtio-gpu\n");
        return 1;
    }
    uint32_t *row = malloc(line);
    for (unsigned i = 0, y = 0; i < 300; i++) {
        // three lines each time, all over the picture; the last pass puts every line in its place
        for (unsigned n = 0; row && n < h / 100 + 1; n++, y = (y + 1) % h) {
            for (unsigned x = 0; x < w; x++) row[x] = i < 200 ? i * 0x010305 + x : colour(x, y, w, h);
            whole &= pwrite(fd, row, w * 4, (off_t)y * line) == (ssize_t)(w * 4);
        }
        usleep(10000);
    }
    check(whole, "the picture is written a few lines at a time");
    check(looks(&a1, &w1), "the driver's figures");
    a1 -= a0, w1 -= w0;
    printf("--     %u looks, %u of the whole picture\n", a1, w1);
    check(a1 >= 30 && w1 >= 2 && w1 * 5 <= a1, "only what was written is compared, everything about once a second");
    printf("ERSATZBILD-SCHADEN: %s\n", fails ? "FEHLER" : "ALLES OK");
    fflush(stdout);
    sleep(3);
    return fails != 0;
}

// paints the four quarters of the display behind `fd`
static int paints(int fd, unsigned w, unsigned h, unsigned line) {
    uint32_t *row = malloc(line);
    int whole = row != 0;
    for (unsigned y = 0; whole && y < h; y++) {
        for (unsigned x = 0; x < w; x++) row[x] = colour(x, y, w, h);
        whole &= pwrite(fd, row, w * 4, (off_t)y * line) == (ssize_t)(w * 4);
    }
    free(row);
    return whole;
}

// until the kernel sent `what` for fb1 (60 s)
static int told(int nl, const char *what) {
    char ev[2048];
    for (int i = 0; i < 600; i++, usleep(100000)) {
        for (ssize_t n; (n = recv(nl, ev, sizeof ev - 1, 0)) > 0;) {
            ev[n] = 0;
            if (!strncmp(ev, what, strlen(what)) && strstr(ev, "@/devices/virtual/graphics/fb1")) return 1;
        }
    }
    return 0;
}

static int second(void) {
    unsigned w = 0, h = 0, line = 0;
    struct sockaddr_nl a = {.nl_family = AF_NETLINK, .nl_groups = 1};
    int nl = socket(AF_NETLINK, SOCK_DGRAM | SOCK_NONBLOCK, NETLINK_KOBJECT_UEVENT);
    check(nl >= 0 && bind(nl, (void *)&a, sizeof a) == 0, "uevents can be read");
    check(open("/dev/fb1", O_RDWR) < 0, "no second display at first");
    printf("ERSATZBILD-ZWEITER: WARTET\n");
    fflush(stdout);
    check(told(nl, "add"), "the kernel sent `add` for fb1");
    int fd = open("/dev/fb1", O_RDWR);
    check(fd >= 0 && size_of(fd, &w, &h, &line), "/dev/fb1 has a size");
    check(paints(fd, w, h, line), "it is painted");
    sleep(1);
    printf("ERSATZBILD-ZWEITER: DA %ux%u\n", w, h);
    fflush(stdout);
    sleep(4);
    struct fb_var_screeninfo v;
    check(!ioctl(fd, FBIOGET_VSCREENINFO, &v), "its mode can be read");
    v.xres = 800, v.yres = 600;
    check(!ioctl(fd, FBIOPUT_VSCREENINFO, &v) && size_of(fd, &w, &h, &line) && w == 800 && h == 600, "it changes to 800x600");
    check(shows("zweiter=", "800x600"), "/proc/ultar/anzeige says so");
    check(paints(fd, w, h, line), "it is painted again");
    sleep(1);
    printf("ERSATZBILD-ZWEITER: KLEINER %ux%u\n", w, h);
    fflush(stdout);
    check(told(nl, "remove"), "the kernel sent `remove` for fb1");
    check(pwrite(fd, &w, 4, 0) < 0 && open("/dev/fb1", O_RDWR) < 0, "/dev/fb1 is gone, a write to it fails");
    printf("ERSATZBILD-ZWEITER: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}

static int address(void) {
    struct fb_fix_screeninfo x;
    unsigned w, h, line;
    int fd = open("/dev/fb0", O_RDONLY);
    if (fd < 0 || !size_of(fd, &w, &h, &line) || ioctl(fd, FBIOGET_FSCREENINFO, &x)) return 1;
    printf("ERSATZBILD-ADRESSE %#lx %u %u %u\n", x.smem_start, w, h, line);
    return 0;
}

int main(int argc, char **argv) {
    unsigned v, d;
    if (argc >= 2 && !strcmp(argv[1], "adresse")) return address();
    if (argc >= 2 && !strcmp(argv[1], "schaden")) return damage();
    if (argc >= 2 && !strcmp(argv[1], "zweiter")) return second();
    if (argc >= 2 && !strcmp(argv[1], "start")) return start() < 0 || fails;
    if (argc >= 4 && !strcmp(argv[1], "wechsel") && sscanf(argv[2], "%4x:%4x", &v, &d) == 2) return changes((unsigned long)v << 16 | d, argv + 3);
    fprintf(stderr, "ersatzbild adresse | start | schaden | zweiter | wechsel <vvvv:dddd> <driver> [arguments]\n");
    return 2;
}
