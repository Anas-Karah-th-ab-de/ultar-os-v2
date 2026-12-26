// What programs of other systems need from the Ultar kernel (docs/archiv/integration/ultar-foreign.md, kernel
// gaps found with dpkg/apt): execve resets caught signals; rmdir/unlink each remove only their own kind;
// a directory named with a trailing slash lists its entries; close_range, sync_file_range, msync, fchdir;
// pseudo-terminals (/dev/ptmx, /dev/pts/N: line discipline, raw mode, TIOCGPTPEER, owner check);
// a program without rights asks for its capabilities and hears that it has none.
// Verdict line: "FREMDTEST: ALLES OK".
#define _GNU_SOURCE
#include <sys/prctl.h>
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
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <linux/capability.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

#define OTHER_USER 4242
// Ultar: gives up the rights; unknown to Linux
#define PR_ULTAR_RIGHTS_DROP 0x554c5201

static int failures;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok    " : "FEHLER", what);
    if (!ok) failures++;
}

static void on_usr1(int s) { (void)s; }

// child mode: raise a signal after exec and report survival
static int child_raise(int sig) {
    raise(sig);
    return 0;
}

static int run_child(const char *self, const char *mode) {
    pid_t pid = fork();
    if (pid == 0) {
        execl(self, self, mode, (char *)NULL);
        _exit(99);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    return st;
}

static void signals_after_exec(const char *self) {
    signal(SIGUSR1, on_usr1);
    int st = run_child(self, "--raise-usr1");
    check(WIFSIGNALED(st) && WTERMSIG(st) == SIGUSR1, "exec: a caught signal acts by default afterwards");
    signal(SIGUSR2, SIG_IGN);
    st = run_child(self, "--raise-usr2");
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "exec: an ignored signal stays ignored");
    signal(SIGUSR1, SIG_DFL);
    signal(SIGUSR2, SIG_DFL);
}

static void remove_kinds(const char *base) {
    char dir[256], file[256];
    snprintf(dir, sizeof dir, "%s/ft-dir", base);
    snprintf(file, sizeof file, "%s/ft-file", base);
    rmdir(dir);
    unlink(file);
    check(mkdir(dir, 0755) == 0, "mkdir");
    int fd = open(file, O_CREAT | O_WRONLY | O_TRUNC, 0644);
    check(fd >= 0 && write(fd, "x", 1) == 1 && close(fd) == 0, "file created");
    errno = 0;
    check(rmdir(file) == -1 && errno == ENOTDIR, "rmdir of a file: ENOTDIR (dpkg's test)");
    check(access(file, F_OK) == 0, "the file is still there");
    errno = 0;
    check(unlinkat(AT_FDCWD, file, AT_REMOVEDIR) == -1 && errno == ENOTDIR, "unlinkat(AT_REMOVEDIR) of a file: ENOTDIR");
    errno = 0;
    check(unlink(dir) == -1 && errno == EISDIR, "unlink of a directory: EISDIR");
    // the trailing slash: the same listing
    char sub[300];
    snprintf(sub, sizeof sub, "%s/inner", dir);
    fd = open(sub, O_CREAT | O_WRONLY, 0644);
    close(fd);
    char slash[300];
    snprintf(slash, sizeof slash, "%s/", dir);
    int seen = 0;
    DIR *d = opendir(slash);
    for (struct dirent *e; d && (e = readdir(d));)
        seen += strcmp(e->d_name, "inner") == 0;
    if (d) closedir(d);
    check(seen == 1, "a directory named with a trailing slash lists its entries");
    unlink(sub);
    check(unlink(file) == 0, "unlink of the file");
    check(rmdir(dir) == 0, "rmdir of the empty directory");
}

static void descriptors(void) {
    int a = open("/dev/null", O_RDONLY), b = dup(a), c = dup(a);
    check(syscall(436, b, ~0U, 4) == 0 && (fcntl(b, F_GETFD) & FD_CLOEXEC) && (fcntl(c, F_GETFD) & FD_CLOEXEC),
          "close_range(CLOEXEC) marks the range");
    check(syscall(436, b, ~0U, 0) == 0 && fcntl(b, F_GETFD) == -1 && fcntl(c, F_GETFD) == -1 && fcntl(a, F_GETFD) >= 0,
          "close_range closes the range, not below it");
    errno = 0;
    check(syscall(436, 5, 3, 0) == -1 && errno == EINVAL, "close_range(first > last): EINVAL");
    close(a);
    int f = open("/tmp/ft-sync", O_CREAT | O_RDWR | O_TRUNC, 0644);
    check(f >= 0 && sync_file_range(f, 0, 0, SYNC_FILE_RANGE_WRITE) == 0, "sync_file_range on a file");
    int p[2];
    check(pipe(p) == 0, "pipe");
    errno = 0;
    check(sync_file_range(p[0], 0, 0, 0) == -1 && errno == ESPIPE, "sync_file_range on a pipe: ESPIPE");
    close(p[0]);
    close(p[1]);
    close(f);
    unlink("/tmp/ft-sync");
    char *m = mmap(NULL, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    check(m != MAP_FAILED && msync(m, 8192, MS_SYNC) == 0, "msync");
    errno = 0;
    check(msync(m + 1, 10, MS_SYNC) == -1 && errno == EINVAL, "msync of an unaligned start: EINVAL");
    munmap(m, 8192);
    mkdir("/tmp/ft-cwd", 0755);
    int dfd = open("/tmp/ft-cwd", O_RDONLY | O_DIRECTORY);
    char cwd[256] = "";
    check(dfd >= 0 && fchdir(dfd) == 0 && getcwd(cwd, sizeof cwd) && strcmp(cwd, "/tmp/ft-cwd") == 0, "fchdir");
    errno = 0;
    int nd = open("/dev/null", O_RDONLY);
    check(fchdir(nd) == -1 && errno == ENOTDIR, "fchdir of a file: ENOTDIR");
    close(nd);
    close(dfd);
    if (chdir("/") != 0) failures++;
    rmdir("/tmp/ft-cwd");
}

static ssize_t read_some(int fd, char *buf, size_t n) {
    for (int i = 0; i < 50; i++) {
        ssize_t r = read(fd, buf, n);
        if (r > 0 || (r < 0 && errno != EAGAIN)) return r;
        usleep(10000);
    }
    return -1;
}

static void terminals(void) {
    int m = posix_openpt(O_RDWR | O_NOCTTY);
    check(m >= 0, "posix_openpt (/dev/ptmx)");
    if (m < 0) return;
    check(grantpt(m) == 0 && unlockpt(m) == 0, "grantpt, unlockpt");
    char *name = ptsname(m);
    check(name && strncmp(name, "/dev/pts/", 9) == 0, "ptsname gives /dev/pts/N");
    if (!name) return;
    int s = open(name, O_RDWR | O_NOCTTY);
    check(s >= 0 && isatty(s), "the slave opens and is a terminal");
    struct stat st;
    check(fstat(s, &st) == 0 && S_ISCHR(st.st_mode), "the slave is a character device");
    fcntl(m, F_SETFL, O_NONBLOCK);
    fcntl(s, F_SETFL, O_NONBLOCK);
    char buf[64] = "";
    check(write(m, "hal", 3) == 3 && read(s, buf, sizeof buf) == -1 && errno == EAGAIN, "canonical: no line before its end");
    check(write(m, "lo\r", 3) == 3 && read_some(s, buf, sizeof buf) == 6 && memcmp(buf, "hallo\n", 6) == 0, "canonical: the line with ICRNL");
    memset(buf, 0, sizeof buf);
    check(read_some(m, buf, sizeof buf) == 7 && memcmp(buf, "hallo\r\n", 7) == 0, "echo to the master");
    check(write(s, "out\n", 4) == 4 && read_some(m, buf, sizeof buf) == 5 && memcmp(buf, "out\r\n", 5) == 0, "output: ONLCR");
    struct termios t;
    check(tcgetattr(s, &t) == 0, "tcgetattr");
    cfmakeraw(&t);
    check(tcsetattr(s, TCSANOW, &t) == 0, "raw mode");
    check(write(m, "x", 1) == 1 && read_some(s, buf, sizeof buf) == 1 && buf[0] == 'x', "raw: a byte at once, no echo");
    errno = 0;
    check(read(m, buf, sizeof buf) == -1 && errno == EAGAIN, "raw: nothing echoed");
    int peer = ioctl(m, 0x5441, O_RDWR | O_NOCTTY);
    check(peer >= 0 && isatty(peer), "TIOCGPTPEER");
    char num[16];
    snprintf(num, sizeof num, "%s", name + 9);
    int listed = 0;
    DIR *d = opendir("/dev/pts");
    for (struct dirent *e; d && (e = readdir(d));)
        listed += strcmp(e->d_name, num) == 0;
    if (d) closedir(d);
    check(listed == 1, "/dev/pts lists the terminal");
    pid_t pid = fork();
    if (pid == 0) {
        if (setuid(4321) != 0) _exit(2);
        prctl(0x554c5201, ~0UL, 0, 0, 0); // PR_ULTAR_RIGHTS_DROP: all rights (FILE_ADMIN would open it)
        int o = open(name, O_RDWR | O_NOCTTY);
        _exit(o < 0 && errno == EACCES ? 0 : 1);
    }
    int ws = 0;
    waitpid(pid, &ws, 0);
    check(WIFEXITED(ws) && WEXITSTATUS(ws) == 0, "another user cannot open the slave (EACCES)");
    close(peer);
    close(s);
    close(m);
}

// The Android runtime keeps its heap twice below 2 GiB, plus 64 MiB that never move; ultar-apk-run gives it 256 MiB
// when /proc/ultar_low_mb says at least 1024, else 64 (OFFEN-PLAN 3.22). What it is given must really fit.
static long capget(void *head, void *data) { return syscall(SYS_capget, head, data); }
static long capset(void *head, void *data) { return syscall(SYS_capset, head, data); }

// capget and capset of a program without rights: none, for each of the three layouts; none can be taken
static int no_capabilities(void) {
    static const uint32_t layouts[] = {_LINUX_CAPABILITY_VERSION_1, _LINUX_CAPABILITY_VERSION_2, _LINUX_CAPABILITY_VERSION_3};
    if (setresgid(OTHER_USER, OTHER_USER, OTHER_USER) != 0 || setresuid(OTHER_USER, OTHER_USER, OTHER_USER) != 0) return 99;
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    int bad = 0;
    struct __user_cap_header_struct h = {7, 0};
    struct __user_cap_data_struct d[3], none[3] = {0};
    if (capget(&h, NULL) != 0 || h.version != _LINUX_CAPABILITY_VERSION_3) bad |= 1;
    h.version = 7;
    if (capget(&h, d) != -1 || errno != EINVAL || h.version != _LINUX_CAPABILITY_VERSION_3) bad |= 1;
    for (int i = 0; i < 3; i++) {
        int groups = i == 0 ? 1 : 2;
        memset(d, 0x55, sizeof d);
        h.version = layouts[i], h.pid = i == 2 ? getpid() : 0;
        if (capget(&h, d) != 0 || memcmp(d, none, groups * sizeof *d) != 0) bad |= 2;
        if (((unsigned char *)d)[groups * sizeof *d] != 0x55 || h.version != layouts[i]) bad |= 4;
        if (capset(&h, none) != 0) bad |= 8;
        d[0].effective = d[0].permitted = 1 << CAP_CHOWN;
        if (capset(&h, d) != -1 || errno != EPERM) bad |= 8;
    }
    h.pid = 999999;
    if (capget(&h, d) != -1 || errno != ESRCH) bad |= 16;
    h.pid = -1;
    if (capget(&h, d) != -1 || errno != EINVAL) bad |= 16;
    h.pid = 0;
    if (capget(&h, (void *)16) != -1 || errno != EFAULT || capget(NULL, d) != -1 || errno != EFAULT) bad |= 32;
    return bad;
}

static void capabilities(void) {
    int st = -1;
    pid_t c = fork();
    if (c == 0) _exit(no_capabilities());
    int bad = waitpid(c, &st, 0) == c && WIFEXITED(st) ? WEXITSTATUS(st) : 99;
    check(bad != 99, "capget: tried as another user without rights");
    check(!(bad & 1), "capget: an unknown layout is answered with the one the kernel likes best");
    check(!(bad & 6), "capget: no capability, in every layout, and not a byte more is written");
    check(!(bad & 8), "capset: none stays allowed, one is EPERM");
    check(!(bad & 48), "capget: no such process, a bad pointer");
}

static void heap_below_2g(void) {
    FILE *f = fopen("/proc/ultar_low_mb", "r");
    long room = 0;
    int read_ok = f && fscanf(f, "%ld", &room) == 1;
    if (f) fclose(f);
    size_t heap = (size_t)(room >= 1024 ? 256 : 64) << 20;
    const size_t want[] = {heap, heap, (size_t)64 << 20};
    void *at[3] = {MAP_FAILED, MAP_FAILED, MAP_FAILED};
    int fits = read_ok;
    for (int i = 0; i < 3; i++) {
        at[i] = mmap(NULL, want[i], PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_32BIT, -1, 0);
        if (at[i] == MAP_FAILED || (unsigned long)at[i] + want[i] > 0x80000000UL) fits = 0;
        // both ends hold what is written there
        else ((char *)at[i])[0] = (char)(i + 1), ((char *)at[i])[want[i] - 1] = (char)(i + 7);
    }
    for (int i = 0; i < 3 && fits; i++) fits = ((char *)at[i])[0] == i + 1 && ((char *)at[i])[want[i] - 1] == i + 7;
    if (!fits) {
        printf("       placed at %p %p %p\n", at[0], at[1], at[2]);
        FILE *maps = fopen("/proc/self/maps", "r");
        char line[256];
        while (maps && fgets(line, sizeof line, maps)) printf("       %s", line);
        if (maps) fclose(maps);
    }
    for (int i = 0; i < 3; i++)
        if (at[i] != MAP_FAILED) munmap(at[i], want[i]);
    char what[120];
    snprintf(what, sizeof what, "heap of the Android runtime below 2 GiB: 2 x %zu MiB and 64 MiB (room %ld MiB)", heap >> 20, room);
    check(fits, what);
}

static void *low_map(size_t len) {
    void *p = mmap(NULL, len, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_32BIT, -1, 0);
    return p == MAP_FAILED ? NULL : p;
}

// With KPTI the pages of a program below 2 GiB hang in its own view alone (kernel, paging/sicht.rs): there the whole
// first window is open however little memory the machine has (from 1.25 GiB on: below, the kernel lies in it).
static int own_view(void) {
    char line[16] = "";
    FILE *f = fopen("/proc/ultar/kpti", "r");
    int on = f && fgets(line, sizeof line, f) && !strncmp(line, "kpti an", 7);
    if (f) fclose(f);
    return on;
}

// The largest piece below 2 GiB (OFFEN-PLAN 3.16): all of the room but the second window, in one piece. This is
// what a 32-bit Windows program or a runtime can have at most as long as the kernel's direct map lies there. The number
// in /proc is what a program should plan with: with less than 4 GiB of memory it stays small also with KPTI.
static void largest_piece_below_2g(void) {
    long room = 0;
    FILE *f = fopen("/proc/ultar_low_mb", "r");
    int read_ok = f && fscanf(f, "%ld", &room) == 1;
    if (f) fclose(f);
    size_t fits = 0, no = 2048;
    while (no - fits > 1) {
        size_t mid = (fits + no) / 2;
        void *p = low_map(mid << 20);
        if (p) munmap(p, mid << 20), fits = mid;
        else no = mid;
    }
    int own = own_view();
    char what[120];
    snprintf(what, sizeof what, "largest piece below 2 GiB: %zu MiB of %ld MiB room%s", fits, room, own ? ", own view" : "");
    check(read_ok && (long)fits == (own ? 1276 : room), what);
}

// A program with thousands of mappings below 2 GiB gets the next one quickly: the search passes over what is
// there once instead of trying every 64 KiB against every mapping.
static void many_below_2g(void) {
    enum { N = 3000 };
    static char *at[N];
    struct timespec a, b;
    int made = 0, apart = 1;
    clock_gettime(CLOCK_MONOTONIC, &a);
    for (; made < N; made++) {
        // (every second one with other rights: neighbours stay ranges of their own)
        at[made] = low_map(4096);
        if (!at[made] || (made & 1 && mprotect(at[made], 4096, PROT_READ | PROT_WRITE))) break;
        apart &= ((unsigned long)at[made] & 0xffff) == 0;
    }
    clock_gettime(CLOCK_MONOTONIC, &b);
    long ms = (b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000;
    // each at a place of its own, the lowest that was free
    for (int i = 1; i < made; i++) apart &= at[i] > at[i - 1];
    char *hole = made > 100 ? at[100] : NULL;
    if (hole) munmap(hole, 4096);
    apart &= hole && low_map(4096) == (void *)hole;
    for (int i = 0; i < made; i++) munmap(at[i], 4096);
    char what[120];
    snprintf(what, sizeof what, "%d mappings below 2 GiB in %ld ms, each at the lowest free 64 KiB", made, ms);
    check(made == N && apart && ms < 2000, what);
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "--raise-usr1") == 0) return child_raise(SIGUSR1);
    if (argc > 1 && strcmp(argv[1], "--raise-usr2") == 0) return child_raise(SIGUSR2);
    setvbuf(stdout, NULL, _IONBF, 0);
    signals_after_exec(argv[0]);
    remove_kinds("/tmp");
    if (access("/data", W_OK) == 0) remove_kinds("/data");
    descriptors();
    terminals();
    capabilities();
    heap_below_2g();
    largest_piece_below_2g();
    many_below_2g();
    if (failures == 0)
        printf("FREMDTEST: ALLES OK\n");
    else
        printf("FREMDTEST: %d FEHLER\n", failures);
    return failures != 0;
}
