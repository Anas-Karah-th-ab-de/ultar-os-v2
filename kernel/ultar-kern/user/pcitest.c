/* pcitest: the device handle /dev/ultar/pci for drivers in user mode (SECURITY-AUDIT V-07,
 * docs/archiv/architecture/adr-treiber-benutzermodus.md, kernel/ultar-kern/src/svcdev/pci.rs).
 *
 * Needs in QEMU: VT-d with interrupt remapping, virtio-rng without legacy interface (1af4:1044) named in
 * \ultar\treiberprozess, an e1000 (8086:100e, kept by the kernel) and /bin/ultar-zufallsquelle.
 * Checks the gates (right, device window, only devices left to user mode, one holder), what the
 * configuration space and the mappings refuse (BARs, MSI-X table, command register beyond its three bits,
 * executable mappings), DMA buffers (mapped, not freed while mapped), the teardown when the descriptor
 * goes, the first driver in user mode end to end (bytes to /dev/random by its interrupt), and that a
 * crashed driver leaves the device free for its restart.
 * Ends with "PCITEST: ALLES OK" or "PCITEST: FEHLER". */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

#define UPCI_BIND 0x55504301UL
#define UPCI_INFO 0x55504302UL
#define UPCI_CFG_READ 0x55504303UL
#define UPCI_CFG_WRITE 0x55504304UL
#define UPCI_DMA_ALLOC 0x55504305UL
#define UPCI_DMA_FREE 0x55504306UL
#define UPCI_IRQ 0x55504307UL
#define DMA_TAG (1UL << 46)
#define PR_RIGHTS_GET 0x554c5200UL
#define PR_RIGHTS_DROP 0x554c5201UL
#define PR_DEVICE_WINDOW 0x554c520aUL
#define PR_DEVICE_WINDOW_GET 0x554c520bUL
#define DEVICE_HANDLE (1UL << 17)
#define RNG 0x1af41044UL
#define NIC 0x8086100eUL
#define DRIVER "/bin/ultar-zufallsquelle"

static int fails;

static void check(const char *what, int ok) {
    printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    fflush(stdout);
    if (!ok) fails++;
}

/* ioctl with the full 64-bit result (glibc's ioctl() returns int) */
static long uioctl(int fd, unsigned long req, unsigned long arg) {
    long r = syscall(SYS_ioctl, fd, req, arg);
    return r;
}

static long uprctl(unsigned long op, unsigned long arg) {
    return syscall(SYS_prctl, op, arg, 0, 0, 0);
}

static unsigned long hexfile(const char *dir, const char *name) {
    char p[300];
    snprintf(p, sizeof p, "/sys/bus/pci/devices/%s/%s", dir, name);
    FILE *f = fopen(p, "r");
    if (!f) return 0;
    unsigned long v = 0;
    if (fscanf(f, "%lx", &v) != 1) v = 0;
    fclose(f);
    return v;
}

/* bus << 8 | dev << 3 | func of the first device vendor:device, or -1 */
static long find(unsigned long id) {
    DIR *d = opendir("/sys/bus/pci/devices");
    if (!d) return -1;
    struct dirent *e;
    long found = -1;
    while ((e = readdir(d))) {
        unsigned b, s, f;
        if (sscanf(e->d_name, "0000:%x:%x.%u", &b, &s, &f) != 3) continue;
        if ((hexfile(e->d_name, "vendor") << 16 | hexfile(e->d_name, "device")) == id) {
            found = (long)(b << 8 | s << 3 | f);
            break;
        }
    }
    closedir(d);
    return found;
}

static unsigned long griffe_wert(const char *key) {
    FILE *f = fopen("/proc/ultar/pci-griffe", "r");
    if (!f) return 0;
    char line[200];
    unsigned long v = 0;
    size_t n = strlen(key);
    while (fgets(line, sizeof line, f))
        if (!strncmp(line, key, n)) v = strtoul(line + n, 0, 10);
    fclose(f);
    return v;
}

static int griffe_gebunden(void) {
    FILE *f = fopen("/proc/ultar/pci-griffe", "r");
    if (!f) return 0;
    char line[200];
    int n = 0;
    while (fgets(line, sizeof line, f))
        if (strstr(line, " gebunden")) n++;
    fclose(f);
    return n;
}

static long cfg(int fd, unsigned off, unsigned width) {
    return uioctl(fd, UPCI_CFG_READ, off | width << 16);
}

/* MSI-X table: BIR and offset, or -1 */
static int msix_table(int fd, unsigned long *off) {
    if (!(cfg(fd, 6, 2) & 0x10)) return -1;
    unsigned at = cfg(fd, 0x34, 1) & 0xfc;
    for (int guard = 0; at && guard < 48; guard++) {
        if (cfg(fd, at, 1) == 0x11) {
            unsigned long t = (unsigned long)cfg(fd, at + 4, 4);
            *off = t & ~7UL;
            return (int)(t & 7);
        }
        at = cfg(fd, at + 1, 1) & 0xfc;
    }
    return -1;
}

/* Whether /proc/ultar/iommu lists the device at `at` (bus << 8 | dev << 3 | func) as stopped. */
static int iommu_gestoppt(long at) {
    char buf[4096], want[16];
    int f = open("/proc/ultar/iommu", O_RDONLY);
    if (f < 0) return -1;
    long n = read(f, buf, sizeof buf - 1);
    close(f);
    if (n <= 0) return -1;
    buf[n] = 0;
    char *line = strstr(buf, "dma gestoppt");
    if (!line) return 0;
    char *nl = strchr(line, '\n');
    if (nl) *nl = 0;
    snprintf(want, sizeof want, " %02lx:%02lx.%lx", (unsigned long)at >> 8 & 0xff, (unsigned long)at >> 3 & 0x1f, (unsigned long)at & 7);
    return strstr(line, want) != 0;
}

static int run_driver(const char *rounds, const char *pause) {
    pid_t p = fork();
    if (p == 0) {
        execl(DRIVER, DRIVER, "--runden", rounds, "--pause-ms", pause, (char *)0);
        _exit(127);
    }
    return p;
}

int main(int argc, char **argv) {
    long rng = find(RNG), nic = find(NIC);
    check("virtio-rng 1af4:1044 und e1000 8086:100e vorhanden", rng >= 0 && nic >= 0);
    if (rng < 0 || nic < 0) goto end;

    int fd = open("/dev/ultar/pci", O_RDWR);
    check("/dev/ultar/pci offen (recht device_handle)", fd >= 0);
    if (fd < 0) goto end;
    check("ohne geraetefenster: binden EACCES", uioctl(fd, UPCI_BIND, rng) == -1 && errno == EACCES);
    check("fenster setzen", uprctl(PR_DEVICE_WINDOW, RNG | NIC << 32) == 0);
    check("fenster lesen", (unsigned long)uprctl(PR_DEVICE_WINDOW_GET, 0) == (RNG | NIC << 32));
    check("geraet des kerns (e1000): binden EPERM", uioctl(fd, UPCI_BIND, nic) == -1 && errno == EPERM);
    check("virtio-rng binden", uioctl(fd, UPCI_BIND, rng) == 0);
    int fd2 = open("/dev/ultar/pci", O_RDWR);
    check("zweiter halter: EBUSY", fd2 >= 0 && uioctl(fd2, UPCI_BIND, rng) == -1 && errno == EBUSY);
    if (fd2 >= 0) close(fd2);

    unsigned char info[112];
    memset(info, 0, sizeof info);
    check("info", uioctl(fd, UPCI_INFO, (unsigned long)info) == 0 && info[0] == 0xf4 && info[1] == 0x1a && info[2] == 0x44 && info[3] == 0x10);
    check("konfigurationsraum lesen (kennung)", (unsigned long)cfg(fd, 0, 4) == (0x1044UL << 16 | 0x1af4));
    check("bar 0 schreiben: EPERM", uioctl(fd, UPCI_CFG_WRITE, 0x10 | 4UL << 16 | 0xfffffff0UL << 32) == -1 && errno == EPERM);
    long cmd = cfg(fd, 4, 2);
    check("befehlsregister: io-bit umschalten EPERM", uioctl(fd, UPCI_CFG_WRITE, 4 | 2UL << 16 | (unsigned long)((cmd ^ 1) & 0xffff) << 32) == -1 && errno == EPERM);
    check("befehlsregister: speicher + bus-master erlaubt", uioctl(fd, UPCI_CFG_WRITE, 4 | 2UL << 16 | (unsigned long)((cmd | 6) & 0xffff) << 32) == 0 && (cfg(fd, 4, 2) & 6) == 6);

    unsigned long toff = 0;
    int bir = msix_table(fd, &toff);
    void *m = bir >= 0 ? mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)((unsigned long)bir << 40 | (toff & ~0xfffUL))) : MAP_FAILED;
    check("msi-x-tabelle abbilden: EACCES", bir >= 0 && m == MAP_FAILED && errno == EACCES);
    unsigned bar4 = (unsigned)info[16 + 4 * 16] | (unsigned)info[17 + 4 * 16] << 8 | (unsigned)info[18 + 4 * 16] << 16;
    m = mmap(0, 4096, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_SHARED, fd, (off_t)(4UL << 40));
    check("register ausfuehrbar abbilden: EINVAL", m == MAP_FAILED && errno == EINVAL);
    m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)(4UL << 40 | bar4));
    check("hinter dem bar abbilden: EINVAL", m == MAP_FAILED && errno == EINVAL);
    m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)(4UL << 40));
    check("bar 4 abbilden (virtio common cfg) und lesen", m != MAP_FAILED);
    if (m != MAP_FAILED) munmap(m, 4096);

    long dma = uioctl(fd, UPCI_DMA_ALLOC, 2);
    check("dma-puffer (2 seiten, eigene domaene)", dma > 0);
    check("dma-puffer zu gross: EINVAL", uioctl(fd, UPCI_DMA_ALLOC, 257) == -1 && errno == EINVAL);
    if (dma > 0) {
        volatile unsigned char *b = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)(DMA_TAG | (unsigned long)dma));
        check("dma-puffer abbilden, genullt, beschreibbar", b != MAP_FAILED && b[0] == 0 && b[8191] == 0 && (b[100] = 0x5a, b[100] == 0x5a));
        check("dma-puffer freigeben solange abgebildet: EBUSY", uioctl(fd, UPCI_DMA_FREE, dma) == -1 && errno == EBUSY);
        if (b != MAP_FAILED) munmap((void *)b, 8192);
        check("dma-puffer freigeben", uioctl(fd, UPCI_DMA_FREE, dma) == 0);
    }
    check("unterbrechung einrichten (msi-x)", uioctl(fd, UPCI_IRQ, 1) == 1);
    check("unterbrechung zweimal: EBUSY", uioctl(fd, UPCI_IRQ, 1) == -1 && errno == EBUSY);
    check("griff in /proc/ultar/pci-griffe", griffe_gebunden() == 1);
    close(fd);
    check("schliessen gibt das geraet frei", griffe_gebunden() == 0);

    /* the first driver in user mode, end to end */
    unsigned long irq0 = griffe_wert("unterbrechungen:"), bytes0 = griffe_wert("zufall-von-programmen:");
    int st = -1;
    pid_t p = run_driver("2", "0");
    waitpid(p, &st, 0);
    check("ultar-zufallsquelle: zwei runden, ende 0", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    unsigned long irq1 = griffe_wert("unterbrechungen:"), bytes1 = griffe_wert("zufall-von-programmen:");
    printf("     unterbrechungen %lu -> %lu, bytes an /dev/random %lu -> %lu\n", irq0, irq1, bytes0, bytes1);
    check("treiber geweckt durch die unterbrechung des geraets", irq1 > irq0);
    check("bytes des geraets im zufallsvorrat", bytes1 >= bytes0 + 512);

    /* a crash: the kernel stops the device, the next driver binds it */
    p = run_driver("0", "200");
    for (int i = 0; i < 50 && griffe_gebunden() == 0; i++) usleep(100000);
    check("treiber laeuft und haelt das geraet", griffe_gebunden() == 1);
    usleep(500000);
    kill(p, SIGKILL);
    waitpid(p, &st, 0);
    check("treiber abgestuerzt (SIGKILL)", WIFSIGNALED(st));
    check("nach dem absturz: geraet frei", griffe_gebunden() == 0);
    p = run_driver("1", "0");
    waitpid(p, &st, 0);
    check("neustart des treibers: ende 0", WIFEXITED(st) && WEXITSTATUS(st) == 0);

    /* without the right, and with a narrowed window */
    p = fork();
    if (p == 0) {
        uprctl(PR_RIGHTS_DROP, DEVICE_HANDLE);
        int f = open("/dev/ultar/pci", O_RDWR);
        _exit(f < 0 && errno == EACCES ? 0 : 1);
    }
    waitpid(p, &st, 0);
    check("ohne recht device_handle: oeffnen EACCES", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    p = fork();
    if (p == 0) {
        int ok = uprctl(PR_DEVICE_WINDOW, RNG) == 0 && (unsigned long)uprctl(PR_DEVICE_WINDOW_GET, 0) == RNG;
        ok = ok && uprctl(PR_DEVICE_WINDOW, NIC) == 0 && uprctl(PR_DEVICE_WINDOW_GET, 0) == 0;
        int f = open("/dev/ultar/pci", O_RDWR);
        ok = ok && f >= 0 && uioctl(f, UPCI_BIND, rng) == -1 && errno == EACCES;
        _exit(ok ? 0 : 1);
    }
    waitpid(p, &st, 0);
    check("fenster wird nur enger (kein zurueck)", WIFEXITED(st) && WEXITSTATUS(st) == 0);

    /* OFFEN-PLAN 7.27: a driver whose device writes outside its DMA domain (fault storm). The kernel
     * stops the device's bus mastering, ends the driver process and releases the device; bus mastering
     * comes back only after a function level reset, otherwise the device stays stopped (fail closed). */
    if (argc > 1 && strcmp(argv[1], "ohne-sturm") == 0) {
        /* QEMU 8.2's AMD IOMMU writes no event log: no fault reaches the kernel there */
        printf("STURM: uebersprungen (ohne-sturm)\n");
        goto end;
    }
    p = fork();
    if (p == 0) {
        execl(DRIVER, DRIVER, "--dma-fehler", "4000", (char *)0);
        _exit(127);
    }
    waitpid(p, &st, 0);
    /* the kernel stops the device first (the driver's next wait or bus-master write gets EIO, HW-11) and then
     * ends the process: either may come first */
    check("dma-fehlersturm: der kern beendet den treiber (SIGKILL oder EIO)", (WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL) || (WIFEXITED(st) && WEXITSTATUS(st) != 0));
    for (int i = 0; i < 20 && griffe_gebunden() != 0; i++) usleep(100000);
    check("nach dem dma-fehlersturm: geraet frei", griffe_gebunden() == 0);
    int gestoppt = iommu_gestoppt(rng);
    check("/proc/ultar/iommu lesbar", gestoppt >= 0);
    p = run_driver("1", "0");
    waitpid(p, &st, 0);
    int neu = WIFEXITED(st) && WEXITSTATUS(st) == 0;
    if (gestoppt == 0) {
        /* reset done: the next driver works as before */
        check("nach flr: neustart des treibers, ende 0", neu);
        printf("STURM: neustart nach flr ok\n");
    } else {
        /* no reset possible: the device stays stopped, a new binding is refused with EIO (HW-11) */
        check("ohne flr: geraet bleibt gestoppt, neustart scheitert", !neu);
        int f = open("/dev/ultar/pci", O_RDWR);
        int ok = f >= 0 && uioctl(f, UPCI_BIND, rng) == -1 && errno == EIO;
        if (f >= 0) close(f);
        check("ohne flr: binden EIO", ok);
        printf("STURM: geraet bleibt gestoppt (kein flr)\n");
    }

end:
    printf("PCITEST: %s (%d fehler)\n", fails ? "FEHLER" : "ALLES OK", fails);
    return fails != 0;
}
