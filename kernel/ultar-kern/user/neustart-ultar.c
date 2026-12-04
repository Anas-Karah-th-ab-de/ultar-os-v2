/* neustart-ultar: restart into the same boot entry again (BootNext = BootCurrent), for the developer
 * loop on a real machine: a new kernel written into the running slot starts right away, without the
 * firmware's first boot entry in between. reboot(2) LINUX_REBOOT_CMD_RESTART2 with the argument "ultar". */
#include <unistd.h>
#include <sys/syscall.h>
#include <stdio.h>

int main(void) {
    sync();
    long r = syscall(SYS_reboot, 0xfee1dead, 672274793, 0xA1B2C3D4, "ultar");
    perror("neustart-ultar");
    return r == 0 ? 0 : 1;
}
