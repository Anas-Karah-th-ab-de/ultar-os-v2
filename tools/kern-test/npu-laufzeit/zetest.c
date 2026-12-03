// ZETEST - Intel's user-space NPU driver (Level Zero, libze_intel_npu) on the Ultar kernel's
// /dev/accel/accel0 (stage N4): the loader finds the driver, the driver finds and describes the
// device, a context is made, host memory is allocated through the driver (a buffer object the
// kernel maps into the NPU) and used. No model is run here.
// Ends with "ZETEST: ALLES OK" or "ZETEST: FEHLER (n)".
// The few declarations follow the oneAPI Level Zero specification (ze_api.h, MIT).
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uint32_t ze_result_t;
typedef void *ze_handle;
struct desc { uint32_t stype; uint32_t pad; const void *next; uint32_t flags; uint32_t pad2; };
ze_result_t zeInit(uint32_t flags);
ze_result_t zeDriverGet(uint32_t *count, ze_handle *drivers);
ze_result_t zeDeviceGet(ze_handle driver, uint32_t *count, ze_handle *devices);
ze_result_t zeDeviceGetProperties(ze_handle device, void *props);
ze_result_t zeContextCreate(ze_handle driver, const struct desc *d, ze_handle *ctx);
ze_result_t zeContextDestroy(ze_handle ctx);
ze_result_t zeMemAllocHost(ze_handle ctx, const struct desc *d, size_t size, size_t align, void **ptr);
ze_result_t zeMemFree(ze_handle ctx, void *ptr);

static int fails;
static void check(int ok, const char *what, const char *detail) {
  printf("ZETEST: %s %s%s%s\n", ok ? "ok  " : "FAIL", what, detail[0] ? ": " : "", detail);
  fflush(stdout);
  fails += !ok;
}

int main(void) {
  char d[400];
  ze_result_t r = zeInit(0);
  snprintf(d, sizeof d, "result %#x", r);
  check(r == 0, "zeInit", d);
  uint32_t n = 0;
  ze_handle drivers[4] = {0}, devices[4] = {0};
  r = zeDriverGet(&n, 0);
  if (n > 4) n = 4;
  if (!r && n) r = zeDriverGet(&n, drivers);
  snprintf(d, sizeof d, "result %#x, %u driver(s)", r, n);
  check(r == 0 && n >= 1, "the loader found a driver", d);
  if (r || !n) goto end;
  uint32_t m = 0;
  r = zeDeviceGet(drivers[0], &m, 0);
  if (m > 4) m = 4;
  if (!r && m) r = zeDeviceGet(drivers[0], &m, devices);
  snprintf(d, sizeof d, "result %#x, %u device(s)", r, m);
  check(r == 0 && m >= 1, "the driver found the NPU", d);
  if (r || !m) goto end;
  // ze_device_properties_t: type at 16, vendor 20, device 24, core clock 36, max contexts 48, name at 112
  uint8_t props[1024] = {0};
  uint32_t stype = 0x3, v[4];
  memcpy(props, &stype, 4);
  r = zeDeviceGetProperties(devices[0], props);
  memcpy(v, props + 16, 12);
  uint32_t clock, ctxs;
  memcpy(&clock, props + 36, 4), memcpy(&ctxs, props + 48, 4);
  props[112 + 255] = 0;
  snprintf(d, sizeof d, "result %#x, type %u, %04x:%04x, clock %u MHz, %u contexts, \"%s\"", r, v[0], v[1], v[2], clock, ctxs, (char *)props + 112);
  check(r == 0 && v[1] == 0x8086 && v[2] == 0x7d1d, "device properties", d);
  ze_handle ctx = 0;
  struct desc cd = {0xd, 0, 0, 0, 0};
  r = zeContextCreate(drivers[0], &cd, &ctx);
  snprintf(d, sizeof d, "result %#x", r);
  check(r == 0 && ctx, "context", d);
  if (r || !ctx) goto end;
  void *mem = 0;
  struct desc hd = {0x16, 0, 0, 0, 0};
  r = zeMemAllocHost(ctx, &hd, 1 << 20, 4096, &mem);
  int same = 0;
  if (!r && mem) {
    memset(mem, 0x5a, 1 << 20);
    same = ((uint8_t *)mem)[0] == 0x5a && ((uint8_t *)mem)[(1 << 20) - 1] == 0x5a;
  }
  snprintf(d, sizeof d, "result %#x, pointer %p", r, mem);
  check(r == 0 && same, "1 MiB of host memory through the driver (a buffer of the NPU)", d);
  if (mem) {
    r = zeMemFree(ctx, mem);
    snprintf(d, sizeof d, "result %#x", r);
    check(r == 0, "memory freed", d);
  }
  r = zeContextDestroy(ctx);
  snprintf(d, sizeof d, "result %#x", r);
  check(r == 0, "context destroyed", d);
end:
  if (fails)
    printf("ZETEST: FEHLER (%d)\n", fails);
  else
    printf("ZETEST: ALLES OK\n");
  return fails != 0;
}
