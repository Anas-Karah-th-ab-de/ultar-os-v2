/* Pruefprogramm der npu-laufzeit: Level-Zero-Lader und NPU-Treiber des Pakets finden die NPU des Bau-Rechners.
 * Ausgabe "NPU-LAUFZEIT: ALLES OK", wenn ein Geraet vom Typ VPU (NPU) mit Namen da ist. */
#include <level_zero/ze_api.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    /* Der Lader sucht Treiber nur in den Bibliotheksordnern des Systems, nicht in seinem eigenen Ordner:
     * wie ultar-hal-npu ihm den Treiber des Pakets nennen. */
    setenv("ZE_ENABLE_ALT_DRIVERS", "/pkg/npu-laufzeit/lib/libze_intel_npu.so.1", 0);
    ze_result_t r = zeInit(0);
    printf("zeInit: 0x%x\n", (unsigned)r);
    if (r != ZE_RESULT_SUCCESS) return 1;
    uint32_t nd = 0;
    zeDriverGet(&nd, NULL);
    ze_driver_handle_t drv[8];
    if (nd > 8) nd = 8;
    zeDriverGet(&nd, drv);
    int npu = 0;
    for (uint32_t i = 0; i < nd; i++) {
        uint32_t n = 0;
        zeDeviceGet(drv[i], &n, NULL);
        ze_device_handle_t dev[8];
        if (n > 8) n = 8;
        zeDeviceGet(drv[i], &n, dev);
        for (uint32_t k = 0; k < n; k++) {
            ze_device_properties_t p = {.stype = ZE_STRUCTURE_TYPE_DEVICE_PROPERTIES};
            if (zeDeviceGetProperties(dev[k], &p) == ZE_RESULT_SUCCESS) {
                printf("driver %u device %u: %s type %d\n", i, k, p.name, (int)p.type);
                if (p.type == ZE_DEVICE_TYPE_VPU) npu++;
            }
        }
    }
    if (npu > 0) printf("NPU-LAUFZEIT: ALLES OK\n");
    return npu > 0 ? 0 : 1;
}

