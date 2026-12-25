// tastebild – from a key press to the changed picture in the frame buffer, on a device (OFFEN-PLAN 4.16):
//   tastebild <x> <y> <w> <h> [<presses>]
// A text field has the focus and the caret stands in the rectangle (screen pixels). The program presses
// the key `m` and then Backspace, in turn, through the kernel's keyboard node (the way the remote control
// takes, docs/archiv/integration/ssh.md) and reads the rectangle until its picture has changed: compositor, program and compositor again are
// in the time, the way of the key over USB (one polling interval) and the panel's own delay are not. A
// blinking caret changes fewer points than a letter and does not count. The pauses between the presses
// are uneven, so that they do not fall into step with the screen.
// Last line: "TASTEBILD: n=<answered>/<presses> mittel=<ms> median=<ms> p95=<ms> max=<ms>".
#include <errno.h>
#include <fcntl.h>
#include <linux/fb.h>
#include <linux/input.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

enum { LETTER = 60, WAIT_MS = 1000, MOST = 1000 };

struct view {
    const uint8_t *map;
    size_t line, first;
    unsigned w, h;
};

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static void rest_ms(unsigned ms) {
    struct timespec t = {ms / 1000, (long)(ms % 1000) * 1000000};
    nanosleep(&t, NULL);
}

// the points of the rectangle that differ from `old`; `take`: they become the new `old`
static unsigned changed(const struct view *v, uint32_t *old, int take) {
    unsigned n = 0;
    uint32_t row[4096];
    for (unsigned y = 0; y < v->h; y++) {
        memcpy(row, v->map + v->first + y * v->line, v->w * 4);
        for (unsigned x = 0; x < v->w; x++) n += (row[x] ^ old[y * v->w + x]) & 0xffffff ? 1 : 0;
        if (take) memcpy(old + y * v->w, row, v->w * 4);
    }
    return n;
}

static int key(int fd, uint16_t code, int down) {
    struct input_event e[2];
    memset(e, 0, sizeof e);
    e[0].type = EV_KEY, e[0].code = code, e[0].value = down;
    e[1].type = EV_SYN, e[1].code = SYN_REPORT;
    return write(fd, e, sizeof e) == sizeof e;
}

static int up(const void *a, const void *b) {
    double d = *(const double *)a - *(const double *)b;
    return (d > 0) - (d < 0);
}

static int look(struct view *v, int fb, unsigned x, unsigned y) {
    struct fb_var_screeninfo var;
    struct fb_fix_screeninfo fix;
    if (ioctl(fb, FBIOGET_VSCREENINFO, &var) || ioctl(fb, FBIOGET_FSCREENINFO, &fix)) return 0;
    if (var.bits_per_pixel != 32 || !v->w || !v->h || v->w > 4096 || x + v->w > var.xres || y + v->h > var.yres) return 0;
    v->line = fix.line_length;
    v->first = (size_t)(y + var.yoffset) * v->line + (size_t)x * 4;
    void *m = mmap(NULL, fix.smem_len, PROT_READ, MAP_SHARED, fb, 0);
    v->map = m;
    return m != MAP_FAILED;
}

int main(int argc, char **argv) {
    if (argc < 5) return fprintf(stderr, "tastebild <x> <y> <w> <h> [<presses>]\n"), 2;
    struct view v = {0};
    v.w = strtoul(argv[3], NULL, 10), v.h = strtoul(argv[4], NULL, 10);
    unsigned presses = argc > 5 ? strtoul(argv[5], NULL, 10) : 60, n = 0;
    int fb = open("/dev/fb0", O_RDONLY), keys = open("/dev/input/event1", O_WRONLY);
    if (fb < 0 || keys < 0 || presses > MOST || !look(&v, fb, strtoul(argv[1], NULL, 10), strtoul(argv[2], NULL, 10)))
        return printf("TASTEBILD: FEHLER (fb0 %d, event1 %d, %s)\n", fb, keys, strerror(errno)), 1;
    uint32_t *old = calloc((size_t)v.w * v.h, 4);
    static double took[MOST];
    double sum = 0, at = now_ms(), read_once;
    if (!old) return 1;
    changed(&v, old, 1);
    read_once = now_ms() - at;
    for (unsigned i = 0; i < presses; i++) {
        uint16_t code = i % 2 ? KEY_BACKSPACE : KEY_M;
        changed(&v, old, 1);
        at = now_ms();
        if (!key(keys, code, 1)) return printf("TASTEBILD: FEHLER (event1: %s)\n", strerror(errno)), 1;
        double seen = 0;
        while (!seen && now_ms() - at < WAIT_MS)
            if (changed(&v, old, 0) >= LETTER) seen = now_ms() - at;
        key(keys, code, 0);
        if (seen) took[n++] = seen, sum += seen;
        rest_ms(130 + (i * 37) % 101);
    }
    if (!n) return puts("TASTEBILD: FEHLER (no press changed the rectangle - focus? place?)"), 1;
    qsort(took, n, sizeof *took, up);
    printf("one look at the rectangle: %.2f ms\n", read_once);
    printf("TASTEBILD: n=%u/%u mittel=%.1f median=%.1f p95=%.1f max=%.1f\n", n, presses, sum / n, took[n / 2], took[(n * 95) / 100 < n ? (n * 95) / 100 : n - 1], took[n - 1]);
    return 0;
}
