/* The first process of a small ARM system for the CI (qemu-system-arm with a real ARM
 * kernel, workflow tvbox-web-host): the bundle of the full engine is the whole root file
 * system, mounted as ultar-init mounts it on the TV box (system/core/ultar-init/src/boot.rs:
 * /dev/shm and /tmp for everyone, WebKit's shared memory lies in /dev/shm). It starts the
 * program named after "--" on the kernel command line as the user 65534, like an app of the
 * box, so the engine confines itself with a real system call filter: qemu-user takes no
 * seccomp filter, a kernel does. Variables ULTAR_SHOT_…=… on the kernel command line (the
 * kernel hands them to the first process) are passed on to the program. Afterwards it counts
 * the two colours of the probe page in /tmp/shot.ppm and turns the machine off.
 *
 *   ARM-INIT: kernel <release>
 *   ARM-INIT: exit <code>            (or: signal <n>)
 *   ARM-INIT: pixels <w>x<h> e0a020 <n> 204080 <n>
 */
#define _GNU_SOURCE
#include <errno.h>
#include <grp.h>
#include <stdio.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>

#define NOBODY 65534
#define PASSED "ULTAR_SHOT_"

extern char **environ;

static void mnt(const char *type, const char *dir, unsigned long flags, const char *data)
{
    mkdir(dir, 0755);
    if (mount(type, dir, type, flags, data) != 0)
        printf("ARM-INIT: mount %s: %s\n", dir, strerror(errno));
}

static void pixels(const char *path)
{
    FILE *f = fopen(path, "rb");
    int w = 0, h = 0, max = 0;
    if (!f || fscanf(f, "P6 %d %d %d", &w, &h, &max) != 3 || max != 255 || fgetc(f) == EOF) {
        printf("ARM-INIT: no picture at %s\n", path);
        if (f)
            fclose(f);
        return;
    }
    long box = 0, ground = 0, total = 0;
    unsigned char p[3];
    while (fread(p, 1, 3, f) == 3) {
        total++;
        if (p[0] == 0xe0 && p[1] == 0xa0 && p[2] == 0x20)
            box++;
        else if (p[0] == 0x20 && p[1] == 0x40 && p[2] == 0x80)
            ground++;
    }
    fclose(f);
    printf("ARM-INIT: pixels %dx%d (%ld read) e0a020 %ld 204080 %ld\n", w, h, total, box, ground);
}

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    mnt("proc", "/proc", MS_NOSUID, NULL);
    mnt("sysfs", "/sys", MS_NOSUID, NULL);
    mnt("devtmpfs", "/dev", MS_NOSUID, "mode=0755");
    mnt("tmpfs", "/dev/shm", MS_NOSUID | MS_NODEV, "mode=1777");
    mnt("tmpfs", "/tmp", MS_NOSUID | MS_NODEV, "mode=1777");
    struct utsname u;
    if (uname(&u) == 0)
        printf("ARM-INIT: kernel %s %s\n", u.release, u.machine);

    int first = 1;
    while (first < argc && strcmp(argv[first], "--") == 0)
        first++;
    if (first >= argc) {
        printf("ARM-INIT: no program named\n");
    } else {
        pid_t child = fork();
        if (child == 0) {
            if (chdir("/tmp") != 0 || setgroups(0, NULL) != 0 || setgid(NOBODY) != 0 ||
                setuid(NOBODY) != 0) {
                printf("ARM-INIT: cannot become %d: %s\n", NOBODY, strerror(errno));
                _exit(126);
            }
            char *env[16] = {"PATH=/usr/bin:/bin", "LANG=C.UTF-8"};
            int n = 2;
            for (char **e = environ; *e && n < 15; e++)
                if (strncmp(*e, PASSED, strlen(PASSED)) == 0)
                    env[n++] = *e;
            execve(argv[first], &argv[first], env);
            printf("ARM-INIT: %s: %s\n", argv[first], strerror(errno));
            _exit(127);
        }
        int status = 0;
        while (waitpid(child, &status, 0) < 0 && errno == EINTR)
            ;
        if (WIFEXITED(status))
            printf("ARM-INIT: exit %d\n", WEXITSTATUS(status));
        else if (WIFSIGNALED(status))
            printf("ARM-INIT: signal %d\n", WTERMSIG(status));
        pixels("/tmp/shot.ppm");
    }
    sync();
    reboot(RB_POWER_OFF);
    return 0;
}
