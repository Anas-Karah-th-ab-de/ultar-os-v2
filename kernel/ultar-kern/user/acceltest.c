// ACCELTEST - a program on /dev/accel/accel0, the NPU's node with the requests of the Linux
// ivpu driver (stage N3): version, parameters, buffers with mmap, jobs on the NPU's DMA engines
// (fill, copy, fence) checked through the program's own mappings without any cache flush, a
// buffer in the DMA range, a write-combining buffer, job latency, refusals, a second open, a
// job that faults (it must end as aborted and the next job must work again), and a job after
// the NPU was powered down for idling.
// Ends with "ACCELTEST: ALLES OK" or "ACCELTEST: FEHLER (n)".
// Layouts: include/uapi/drm/ivpu_accel.h, drm.h; commands: vpu_jsm_job_cmd_api.h.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#define IOWR(nr, size) (0xc0000000u | ((unsigned)(size) << 16) | ('d' << 8) | (nr))
#define IOW(nr, size) (0x40000000u | ((unsigned)(size) << 16) | ('d' << 8) | (nr))
#define VERSION IOWR(0x00, 64)
#define GEM_CLOSE IOW(0x09, 8)
#define GET_PARAM IOWR(0x40, 16)
#define BO_CREATE IOWR(0x42, 24)
#define BO_INFO IOWR(0x43, 32)
#define SUBMIT IOW(0x45, 32)
#define BO_WAIT IOWR(0x46, 24)
#define BO_MAPPABLE 0x2u
#define BO_DMA 0x4u
#define BO_WC 0x20000u

struct param { uint32_t param, index; uint64_t value; };
struct bo_create { uint64_t size; uint32_t flags, handle; uint64_t vpu_addr; };
struct bo_info { uint32_t handle, flags; uint64_t vpu_addr, mmap_offset, size; };
struct submit { uint64_t buffers_ptr; uint32_t buffer_count, engine, flags, commands_offset, priority, pad; };
struct bo_wait { uint32_t handle, flags; int64_t timeout_ns; uint32_t job_status, pad; };
struct bo { uint32_t handle; uint64_t va; uint8_t *map; uint64_t size; };

static int fails;
static void check(int ok, const char *what, const char *fmt, ...) __attribute__((format(printf, 3, 4)));
#include <stdarg.h>
static void check(int ok, const char *what, const char *fmt, ...) {
  char d[200];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(d, sizeof d, fmt, ap);
  va_end(ap);
  printf("ACCELTEST: %s %s%s%s\n", ok ? "ok  " : "FAIL", what, d[0] ? ": " : "", d);
  fails += !ok;
}

static int64_t now_ns(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static uint64_t get(int fd, uint32_t p, uint32_t index, int *err) {
  struct param a = {p, index, 0};
  int r = ioctl(fd, GET_PARAM, &a);
  if (err) *err = r < 0 ? errno : 0;
  return a.value;
}

static int create(int fd, uint64_t size, uint32_t flags, struct bo *b) {
  struct bo_create c = {size, flags, 0, 0};
  if (ioctl(fd, BO_CREATE, &c) < 0) return -errno;
  struct bo_info i = {c.handle, 0, 0, 0, 0};
  if (ioctl(fd, BO_INFO, &i) < 0) return -errno;
  b->handle = c.handle, b->va = c.vpu_addr, b->size = i.size, b->map = 0;
  if (i.vpu_addr != c.vpu_addr || i.flags != flags) return -1000;
  void *m = mmap(0, i.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)i.mmap_offset);
  if (m == MAP_FAILED) return -errno;
  b->map = m;
  return 0;
}

static void destroy(int fd, struct bo *b) {
  if (b->map) munmap(b->map, b->size);
  uint32_t a[2] = {b->handle, 0};
  ioctl(fd, GEM_CLOSE, a);
}

// command buffer: a 48-byte header (size, offset of the commands, context save area), commands
static uint32_t cmd_at;
static void cmd_begin(void) { cmd_at = 48; }
static uint8_t *cmd_add(struct bo *c, uint16_t type, uint16_t size) {
  uint8_t *p = c->map + cmd_at;
  memset(p, 0, size);
  memcpy(p, &type, 2), memcpy(p + 2, &size, 2);
  cmd_at += size;
  return p;
}
static void cmd_fence(struct bo *c, uint64_t addr, uint64_t value) {
  uint8_t *p = cmd_add(c, 0x0102, 24);
  memcpy(p + 8, &addr, 8), memcpy(p + 16, &value, 8);
}
static void cmd_fill(struct bo *c, uint64_t addr, uint64_t size, uint32_t pattern) {
  uint8_t *p = cmd_add(c, 0x0202, 32);
  memcpy(p + 8, &addr, 8), memcpy(p + 16, &size, 8), memcpy(p + 24, &pattern, 4);
}
static void cmd_copy(struct bo *c, uint64_t desc, uint32_t count) {
  uint8_t *p = cmd_add(c, 0x0302, 24);
  memcpy(p + 8, &desc, 8), memcpy(p + 16, &count, 4);
}
static void cmd_end(struct bo *c) {
  uint32_t size = cmd_at, off = 48;
  uint64_t save = c->va + ((cmd_at + 63) & ~63u);
  memset(c->map, 0, 48);
  memcpy(c->map, &size, 4), memcpy(c->map + 4, &off, 4), memcpy(c->map + 40, &save, 8);
}
static void copy_desc(uint8_t *d, uint64_t src, uint64_t dst, uint32_t size) {
  memset(d, 0, 64);
  memcpy(d + 16, &src, 8), memcpy(d + 24, &dst, 8), memcpy(d + 32, &size, 4);
}

// submits the command buffer with the given buffers and waits; job status or -errno
static int run(int fd, uint32_t *handles, uint32_t n, int64_t limit_ns) {
  struct submit s = {(uint64_t)(uintptr_t)handles, n, 0, 0, 0, 0, 0};
  if (ioctl(fd, SUBMIT, &s) < 0) return -errno;
  struct bo_wait w = {handles[0], 0, now_ns() + limit_ns, 0, 0};
  if (ioctl(fd, BO_WAIT, &w) < 0) return -errno;
  return (int)w.job_status;
}

#define SRC_WORD 0x5a170000u
#define FILL 0xa5a55a5au
#define FENCE 0x0123456789abcdefull

// one job over `data` (four pages: source, target, descriptors+fence) and optionally `far`
static int job(int fd, struct bo *cmd, struct bo *data, struct bo *far, uint32_t seed, int64_t *ns) {
  uint64_t src = data->va, dst = data->va + 0x1000, misc = data->va + 0x3000;
  uint32_t *s = (uint32_t *)data->map;
  for (int i = 0; i < 256; i++) s[i] = SRC_WORD + seed + i;
  memset(data->map + 0x1000, 0, 0x2000);
  memset(data->map + 0x3000, 0, 8);
  copy_desc(data->map + 0x3040, src, dst, 1024);
  if (far) memset(far->map, 0, 1024), copy_desc(data->map + 0x3080, src, far->va, 1024);
  cmd_begin();
  cmd_fill(cmd, dst + 2048, 1024, FILL + seed);
  cmd_copy(cmd, misc + 0x40, far ? 2 : 1);
  cmd_fence(cmd, misc, FENCE + seed);
  cmd_end(cmd);
  uint32_t h[3] = {cmd->handle, data->handle, far ? far->handle : 0};
  int64_t t0 = now_ns();
  int st = run(fd, h, far ? 3 : 2, 3000000000ll);
  if (ns) *ns = now_ns() - t0;
  if (st) return st < 0 ? st : 10000 + st;
  uint32_t fill = FILL + seed;
  uint64_t fence;
  memcpy(&fence, data->map + 0x3000, 8);
  if (memcmp(data->map + 0x1000, data->map, 1024)) return 1;
  for (int i = 0; i < 256; i++) if (memcmp(data->map + 0x1800 + 4 * i, &fill, 4)) return 2;
  if (fence != FENCE + seed) return 3;
  if (far && memcmp(far->map, data->map, 1024)) return 4;
  return 0;
}

static void identity(int fd) {
  char name[32] = {0};
  uint64_t v[8] = {0};
  v[2] = sizeof name - 1, v[3] = (uint64_t)(uintptr_t)name;
  int r = ioctl(fd, VERSION, v);
  check(r == 0 && !strcmp(name, "intel_vpu") && (int)v[0] == 1, "driver version", "%s %d.%d", name, (int)v[0], (int)(v[0] >> 32));
  int e1, e2, e3;
  uint64_t id = get(fd, 0, 0, &e1), ctx = get(fd, 7, 0, &e2), jsm = get(fd, 8, 4, &e3);
  check(!e1 && id == 0x7d1d, "device id", "%#llx", (unsigned long long)id);
  check(!e2 && ctx >= 2 && ctx <= 63, "job context", "%llu", (unsigned long long)ctx);
  check(!e3 && (jsm >> 16) >= 3, "firmware job interface", "%llu.%llu", (unsigned long long)(jsm >> 16), (unsigned long long)(jsm & 0xffff));
  uint64_t hb = get(fd, 9, 0, &e1), clk = get(fd, 3, 0, &e2);
  check(!e1, "engine heartbeat", "%llu", (unsigned long long)hb);
  check(!e2 && clk > 100000000, "clock rate", "%llu MHz", (unsigned long long)(clk / 1000000));
  get(fd, 99, 0, &e1);
  check(e1 == EINVAL, "unknown parameter refused", "errno %d", e1);
}

static void jobs(int fd) {
  struct bo cmd, data, far, wc;
  int r1 = create(fd, 4096, BO_MAPPABLE, &cmd), r2 = create(fd, 0x4000, BO_MAPPABLE, &data);
  int r3 = create(fd, 0x4000, BO_MAPPABLE | BO_DMA, &far), r4 = create(fd, 0x4000, BO_MAPPABLE | BO_WC, &wc);
  check(!r1 && !r2 && !r3 && !r4, "buffers created and mapped", "%d %d %d %d; cmd %#llx data %#llx dma %#llx wc %#llx", r1, r2, r3, r4,
        (unsigned long long)cmd.va, (unsigned long long)data.va, (unsigned long long)far.va, (unsigned long long)wc.va);
  if (r1 || r2 || r3 || r4) return;
  int64_t ns;
  int r = job(fd, &cmd, &data, 0, 1, &ns);
  check(r == 0, "job through the program's cached mappings (fill, copy, fence)", "result %d, %lld us", r, (long long)ns / 1000);
  r = job(fd, &cmd, &data, &far, 2, &ns);
  check(r == 0, "copy into a buffer of the DMA range", "result %d, %lld us", r, (long long)ns / 1000);
  r = job(fd, &cmd, &wc, 0, 3, &ns);
  check(r == 0, "job over a write-combining buffer", "result %d, %lld us", r, (long long)ns / 1000);
  int64_t sum = 0, worst = 0;
  int bad = 0;
  for (int i = 0; i < 50; i++) {
    bad += job(fd, &cmd, &data, 0, 10 + i, &ns) != 0;
    sum += ns;
    if (ns > worst) worst = ns;
  }
  check(!bad, "50 jobs in a row", "%d wrong, mean %lld us, worst %lld us", bad, (long long)sum / 50000, (long long)worst / 1000);
  uint32_t h[2] = {cmd.handle, 777};
  struct submit s = {(uint64_t)(uintptr_t)h, 2, 0, 0, 0, 0, 0};
  r = ioctl(fd, SUBMIT, &s);
  check(r < 0 && errno == ENOENT, "job with an unknown buffer refused", "errno %d", r < 0 ? errno : 0);
  // a job that writes where nothing is mapped: aborted, and the NPU works again afterwards
  cmd_begin();
  cmd_fence(&cmd, data.va + 0x100000, 1);
  cmd_end(&cmd);
  uint32_t h1[1] = {cmd.handle};
  int64_t t0 = now_ns();
  r = run(fd, h1, 1, 5000000000ll);
  check(r == 256, "faulting job ends as aborted", "result %d after %lld ms", r, (long long)(now_ns() - t0) / 1000000);
  r = job(fd, &cmd, &data, 0, 99, &ns);
  check(r == 0, "job after the fault", "result %d, %lld us", r, (long long)ns / 1000);
  destroy(fd, &far), destroy(fd, &wc), destroy(fd, &data), destroy(fd, &cmd);
}

// 32 s without a request: the kernel powers the NPU down and keeps this file's buffers; the next
// job must run (after a fresh firmware start)
static void idle(int fd) {
  struct bo cmd, data;
  int64_t ns;
  if (create(fd, 4096, BO_MAPPABLE, &cmd) || create(fd, 0x4000, BO_MAPPABLE, &data)) {
    check(0, "buffers for the idle test", "%s", "");
    return;
  }
  int r = job(fd, &cmd, &data, 0, 7, &ns);
  sleep(32);
  int r2 = job(fd, &cmd, &data, 0, 8, &ns);
  check(r == 0 && r2 == 0, "job after 32 s of idling (NPU powered down in between)", "results %d %d, %lld us", r, r2, (long long)ns / 1000);
  r2 = job(fd, &cmd, &data, 0, 9, &ns);
  check(r2 == 0, "next job", "result %d, %lld us", r2, (long long)ns / 1000);
  destroy(fd, &data), destroy(fd, &cmd);
}

int main(void) {
  int fd = open("/dev/accel/accel0", O_RDWR);
  check(fd >= 0, "open /dev/accel/accel0", "%s", fd < 0 ? strerror(errno) : "");
  if (fd >= 0) {
    identity(fd);
    jobs(fd);
    // a second open beside the first: its own context
    int fd2 = open("/dev/accel/accel0", O_RDWR);
    int e;
    uint64_t c1 = get(fd, 7, 0, 0), c2 = fd2 >= 0 ? get(fd2, 7, 0, &e) : 0;
    check(fd2 >= 0 && c2 != c1 && c2 >= 2, "second open has its own context", "%llu and %llu", (unsigned long long)c1, (unsigned long long)c2);
    if (fd2 >= 0) {
      struct bo cmd, data;
      int64_t ns;
      int r = create(fd2, 4096, BO_MAPPABLE, &cmd) || create(fd2, 0x4000, BO_MAPPABLE, &data) ? -1 : job(fd2, &cmd, &data, 0, 5, &ns);
      check(r == 0, "job in the second context", "result %d", r);
      close(fd2);
    }
    idle(fd);
    close(fd);
  }
  if (fails)
    printf("ACCELTEST: FEHLER (%d)\n", fails);
  else
    printf("ACCELTEST: ALLES OK\n");
  return fails != 0;
}
