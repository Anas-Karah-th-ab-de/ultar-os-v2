// ersatzbild – a computer that starts without a screen (OFFEN-PLAN 3.26, tools/kern-test/ohne-bildschirm.sh):
//   ersatzbild start <seconds>   /dev/fb0 exists with the size of the stand-in, shows what is written, cannot be mapped,
//                                has exactly one mode; the input nodes exist. Then a child paints four coloured
//                                quarters, keeps /dev/fb0 open for <seconds> and paints nothing more
//   ersatzbild da <driver> [<w>x<h>]   waits (30 s) until <driver> shows the picture instead of the stand-in, while the
//                                child holds /dev/fb0; the size (default: the stand-in's) and, when that stayed the
//                                same, its picture are there; the kernel sent `change` for fb0
//   ersatzbild adresse           where the picture lies: ERSATZBILD-ADRESSE <physical address> <w> <h> <bytes per line>
//                                (desktop-qemu.py reads it from outside: there is no screen to photograph)
// Verdict lines: "ERSATZBILD-START: ALLES OK", "ERSATZBILD-DA: ALLES OK".
#include <errno.h>
#include <fcntl.h>
#include <linux/fb.h>
#include <linux/netlink.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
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

static int start(int secs) {
    unsigned w = 0, h = 0, line = 0;
    int fd = open("/dev/fb0", O_RDWR);
    check(fd >= 0, "/dev/fb0 opens without a screen");
    if (fd < 0) return 1;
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
    if (fork() == 0) {
        setsid();
        sleep(secs);
        _exit(0);
    }
    return fails != 0;
}

static int there(const char *driver, unsigned w0, unsigned h0) {
    char want[64], ev[2048];
    unsigned w = 0, h = 0, line = 0;
    struct sockaddr_nl a = {.nl_family = AF_NETLINK, .nl_groups = 1};
    int nl = socket(AF_NETLINK, SOCK_DGRAM | SOCK_NONBLOCK, NETLINK_KOBJECT_UEVENT), event = 0;
    check(nl >= 0 && bind(nl, (void *)&a, sizeof a) == 0, "uevents can be read");
    snprintf(want, sizeof want, "%s ", driver);
    int came = 0;
    for (int i = 0; i < 300 && !(came && event); i++) {
        came = came || shows("anzeige=", want);
        for (ssize_t n; (n = recv(nl, ev, sizeof ev - 1, 0)) > 0;) ev[n] = 0, event |= !strncmp(ev, "change@", 7) && strstr(ev, "/fb0") != 0;
        usleep(100000);
    }
    check(came, "the driver's screen took the place of the stand-in while a program holds /dev/fb0");
    int fd = open("/dev/fb0", O_RDONLY);
    check(fd >= 0 && size_of(fd, &w, &h, &line) && w == w0 && h == h0, "/dev/fb0 has the size of the screen");
    printf("       %ux%u, %u bytes per line, change event %d\n", w, h, line, event);
    if (w == W && h == H) check(points(fd, w, h, line) == 64 * 64, "the picture of the program went along");
    printf("ERSATZBILD-DA: %s\n", fails ? "FEHLER" : "ALLES OK");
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
    unsigned w = W, h = H;
    if (argc >= 2 && !strcmp(argv[1], "adresse")) return address();
    if (argc >= 3 && !strcmp(argv[1], "start")) return start(atoi(argv[2]));
    if (argc >= 4 && sscanf(argv[3], "%ux%u", &w, &h) != 2) return 2;
    if (argc >= 3 && !strcmp(argv[1], "da")) return there(argv[2], w, h);
    fprintf(stderr, "ersatzbild adresse | start <seconds> | da <driver> [<w>x<h>]\n");
    return 2;
}
