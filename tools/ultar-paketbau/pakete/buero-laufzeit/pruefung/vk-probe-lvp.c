/* The probe of grafik-laufzeit (vk-probe.c) with the software driver of this package named as the only
 * driver: the check runs where no graphics device exists. ICD is given by the build (-DICD=...). */
#include <stdlib.h>
#define main probe_main
#include "vk-probe.c"
#undef main
int main(void) {
    setenv("VK_DRIVER_FILES", ICD, 1);
    return probe_main();
}
