/* rechtetest – identities on the Ultar kernel: user/group ids, file modes and owners, Unix socket
 * nodes with permission check and SO_PEERCRED, fsync. One line per check ("ok" / "FEHLER"); the last
 * line is "RECHTETEST: ALLES OK" when every check passed.
 *   rechtetest                 everything that needs no disk
 *   rechtetest --ext4 <dir>    write a file below <dir> (a writable ext4), chmod/chown/fsync it and then
 *                              wait without closing it – the host inspects the disk (rechte-ext4.sh)
 *   init /bin/rechtetest       (console command) as PID 1: the kernel gives PID 1 the rights of ultar-init,
 *                              not every right (SECURITY-AUDIT K-11); last line "RECHTETEST-INIT: ALLES OK"
 * Runs as a program started by the kernel: root, every right. */
#define _GNU_SOURCE
#include "rechtetest.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <sched.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#define PR_ULTAR_RIGHTS_GET 0x554c5200
#define PR_ULTAR_RIGHTS_DROP 0x554c5201
#define PR_ULTAR_ID_WINDOW 0x554c5208
#define PR_ULTAR_ID_WINDOW_GET 0x554c5209
#define PR_ULTAR_ID_WINDOW_CELL_ROOT 0x554c520c
#define PR_ULTAR_ID_WINDOW_CELL_ROOT_GET 0x554c520d
#define R_MOUNT 0x1UL
#define R_KILL_ANY 0x10UL
#define R_MANAGE_GROUPS 0x80UL
#define R_LOAD_DRIVER 0x4UL
#define R_SET_ID 0x100UL
#define R_FILE_ADMIN 0x200UL
#define R_DEVICE_NODES 0x10000UL
#define R_ALL 0xfffffUL
/* the set ultar-init starts with (Rights::INIT, kernel/ultar-kern/src/isolation/rights.rs) */
#define R_INIT (R_ALL & ~R_LOAD_DRIVER)
#define D "/tmp/rt"
enum { ALICE = 1000, BOB = 2000, CAROL = 3000, STAFF = 100, OTHERS = 200 };

int fails;
static const char *bin_dir = "/bin";

void say(const char *fmt, ...) {
    char b[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(b, sizeof b, fmt, ap);
    va_end(ap);
    if (n > (int)sizeof b - 1) n = sizeof b - 1;
    if (n > 0 && write(1, b, n) < 0) fails++;
}

void check(const char *name, int ok) {
    if (!ok) fails++;
    say("%s %s\n", ok ? "ok    " : "FEHLER", name);
}

/* the call must have failed with exactly this error */
void denied(const char *name, long r, int want) {
    int e = errno, ok = r == -1 && e == want;
    if (!ok) fails++;
    say("%s %s -> %s\n", ok ? "ok    " : "FEHLER", name, r == -1 ? strerror(e) : "angenommen");
}

static void as_with(uid_t uid, gid_t gid, gid_t extra, unsigned long keep, int (*fn)(void));

/* run fn as the given user without any right; its failed checks count here */
void as(uid_t uid, gid_t gid, gid_t extra, int (*fn)(void)) {
    as_with(uid, gid, extra, 0, fn);
}

/* run fn as the given user with exactly the rights in keep; its failed checks count here */
static void as_with(uid_t uid, gid_t gid, gid_t extra, unsigned long keep, int (*fn)(void)) {
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        gid_t g[1] = {extra};
        int ok = setgroups(extra ? 1 : 0, g) == 0 && setresgid(gid, gid, gid) == 0 && setresuid(uid, uid, uid) == 0;
        prctl(PR_ULTAR_RIGHTS_DROP, ~keep, 0, 0, 0);
        if (!ok || (unsigned long)prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0) != keep) _exit(99);
        _exit(fn() ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    if (!WIFEXITED(st) || WEXITSTATUS(st) == 99) check("Hilfsprozess mit eigener Kennung lief", 0);
    else if (WEXITSTATUS(st)) fails++;
}

int mode_is(const char *path, mode_t mode, uid_t uid, gid_t gid) {
    struct stat sb;
    if (lstat(path, &sb) != 0) return 0;
    if (sb.st_mode != mode || sb.st_uid != uid || sb.st_gid != gid) say("       (%s: Modus %o, Besitzer %d:%d)\n", path, sb.st_mode, sb.st_uid, sb.st_gid);
    return sb.st_mode == mode && sb.st_uid == uid && sb.st_gid == gid;
}

int put_file(const char *path, const char *text, mode_t mode) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);
    if (fd < 0) return -1;
    int ok = write(fd, text, strlen(text)) == (ssize_t)strlen(text);
    return close(fd) == 0 && ok ? 0 : -1;
}

int file_is(const char *path, const char *text) {
    char b[64] = {0};
    int fd = open(path, O_RDONLY);
    if (fd < 0) return 0;
    ssize_t n = read(fd, b, sizeof b - 1);
    close(fd);
    return n == (ssize_t)strlen(text) && !strcmp(b, text);
}

static int copy_file(const char *from, const char *to, mode_t mode) {
    static char buf[65536];
    int in = open(from, O_RDONLY), out = open(to, O_WRONLY | O_CREAT | O_TRUNC, mode);
    ssize_t n;
    int ok = in >= 0 && out >= 0;
    while (ok && (n = read(in, buf, sizeof buf)) > 0) ok = write(out, buf, n) == n;
    if (in >= 0) close(in);
    return (out < 0 || close(out) == 0) && ok ? 0 : -1;
}

static int runs(const char *path) {
    pid_t c = fork();
    if (c == 0) {
        int nul = open("/dev/null", O_WRONLY);
        if (nul >= 0) dup2(nul, 1);
        execl(path, path, (char *)NULL);
        _exit(errno == EACCES ? 77 : 78);
    }
    int st = -1;
    waitpid(c, &st, 0);
    return WIFEXITED(st) ? WEXITSTATUS(st) : -1;
}

static const char *hallo(void) {
    static char b[64];
    snprintf(b, sizeof b, "%s/hallo", bin_dir);
    return b;
}

/* ------------------------------------------------------------------ ids */

static int ids_without_right(void) {
    uid_t r, e, s;
    check("Kennungen: setresuid(1000, 2000, 3000) mit Recht SET_ID", setresuid(1000, 2000, 3000) == 0 && getresuid(&r, &e, &s) == 0 && r == 1000 && e == 2000 && s == 3000 && getuid() == 1000 && geteuid() == 2000);
    check("Kennungen: solange das Recht da ist, führt setuid(0) zurück (das Recht zählt, nicht die Nummer)", setresuid(0, 0, 0) == 0 && setresuid(1000, 2000, 3000) == 0);
    prctl(PR_ULTAR_RIGHTS_DROP, R_SET_ID, 0, 0, 0);
    denied("Ohne SET_ID: setuid(0)", setuid(0), EPERM);
    denied("Ohne SET_ID: seteuid auf eine fremde Nummer", seteuid(4000), EPERM);
    denied("Ohne SET_ID: setresuid(0, 0, 0)", setresuid(0, 0, 0), EPERM);
    denied("Ohne SET_ID: setgid auf eine fremde Nummer", syscall(SYS_setgid, 7), EPERM);
    gid_t g = 5;
    denied("Ohne SET_ID: setgroups", setgroups(1, &g), EPERM);
    check("Ohne SET_ID: wechseln zwischen den eigenen Nummern geht (seteuid 1000, 3000)", seteuid(1000) == 0 && geteuid() == 1000 && seteuid(3000) == 0 && geteuid() == 3000);
    check("Ohne SET_ID: setreuid tauscht echte und wirksame Nummer", setreuid(3000, 1000) == 0 && getuid() == 3000 && geteuid() == 1000);
    denied("Kennungen: setuid(-1)", syscall(SYS_setuid, -1), EINVAL);
    return fails;
}

static int ids_after_exec(void) {
    uid_t r, e, s;
    gid_t gr, ge, gs, groups[8];
    int n = getgroups(8, groups);
    int ok = getresuid(&r, &e, &s) == 0 && r == 1000 && e == 1001 && s == 1002 && getresgid(&gr, &ge, &gs) == 0 && gr == 100 && ge == 101 && gs == 102 && n == 2 && groups[0] == 7 && groups[1] == 8;
    return ok ? 0 : 1;
}

static void id_tests(const char *self) {
    uid_t r = 9, e = 9, s = 9;
    gid_t gr = 9, ge = 9, gs = 9;
    say("== Benutzer- und Gruppen-Kennungen\n");
    check("Kennungen: vom Kern gestartet = root (alle sechs 0, keine Zusatzgruppen)", getuid() == 0 && geteuid() == 0 && getgid() == 0 && getegid() == 0 && getresuid(&r, &e, &s) == 0 && r + e + s == 0 && getresgid(&gr, &ge, &gs) == 0 && gr + ge + gs == 0 && getgroups(0, NULL) == 0);
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        _exit(ids_without_right() ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    if (st) fails++;
    check("Kennungen: der Elternprozess ist unverändert root", getuid() == 0 && geteuid() == 0);
    c = fork();
    if (c == 0) {
        gid_t g[2] = {7, 8};
        if (setgroups(2, g) || setresgid(100, 101, 102) || setresuid(1000, 1001, 1002)) _exit(50);
        pid_t k = fork();
        if (k == 0) _exit(ids_after_exec());
        int s2 = -1;
        waitpid(k, &s2, 0);
        if (s2) _exit(51);
        execl(self, self, "--ids", (char *)NULL);
        _exit(52);
    }
    st = -1;
    waitpid(c, &st, 0);
    check("Kennungen: fork und execve vererben alle Nummern und Zusatzgruppen", st == 0);
    gid_t many[49] = {0};
    denied("Kennungen: mehr als 48 Zusatzgruppen", setgroups(49, many), EINVAL);
}

/* the id window (SECURITY-AUDIT V-06): a service such as the launcher keeps SET_ID, KILL_ANY and
 * FILE_ADMIN, but they reach only the ids 20000..20010 and its own (30000) – never root */
static int window_bounds(void) {
    int f0 = fails;
    unsigned long w = 20000UL | 20010UL << 32;
    check("Ausweisfenster: setzen", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, w, 0, 0, 0) == 0);
    check("Ausweisfenster: lesen", (unsigned long)syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_GET, 0, 0, 0, 0) == w);
    syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, 0UL | 60000UL << 32, 0, 0, 0);
    check("Ausweisfenster: wird nie weiter", (unsigned long)syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_GET, 0, 0, 0, 0) == w);
    denied("Ausweisfenster: setuid(0) trotz SET_ID", setuid(0), EPERM);
    denied("Ausweisfenster: setresgid(0) trotz SET_ID", setresgid(0, 0, 0), EPERM);
    gid_t root_group[1] = {0};
    denied("Ausweisfenster: Zusatzgruppe 0 trotz SET_ID", setgroups(1, root_group), EPERM);
    denied("Ausweisfenster: Signal an root (Elternprozess) trotz KILL_ANY", kill(getppid(), 0), EPERM);
    denied("Ausweisfenster: chown an root trotz FILE_ADMIN", chown("/tmp/rt-fenster", 0, 0), EPERM);
    check("Ausweisfenster: chown an eine Kennung im Fenster", chown("/tmp/rt-fenster", 20004, 20004) == 0);
    gid_t app_group[1] = {20003};
    check("Ausweisfenster: Zusatzgruppe im Fenster", setgroups(1, app_group) == 0);
    check("Ausweisfenster: setresgid im Fenster", setresgid(20005, 20005, 20005) == 0);
    check("Ausweisfenster: setresuid im Fenster", setresuid(20005, 20005, 20005) == 0);
    check("Ausweisfenster: zurück zur eigenen Kennung", setresuid(30000, 30000, 30000) == 0 && getuid() == 30000);
    denied("Ausweisfenster: danach setuid(0) weiter verboten", setuid(0), EPERM);
    return fails != f0;
}

/* a child that becomes root (uid and group 0) – inside a cell of its own (`cell`) or in the host view */
static int root_from(int cell) {
    pid_t c = cell ? syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0) : fork();
    if (c == 0) _exit(setresgid(0, 0, 0) == 0 && setresuid(0, 0, 0) == 0 && getuid() == 0 ? 0 : 1);
    int st = -1;
    waitpid(c, &st, 0);
    return WIFEXITED(st) && WEXITSTATUS(st) == 0;
}

/* SA-3 N-01: a service that is root of its cells (ultar-foreign) gets the window "nobody" plus root in a
 * cell: never a person, another service or root of the host tree */
static int window_cell_root(void) {
    int f0 = fails;
    unsigned long w = 65534UL | 65534UL << 32;
    check("Zellen-root: Fenster setzen", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_CELL_ROOT, w, 0, 0, 0) == 0);
    check("Zellen-root: Fenster und Zeichen lesen", (unsigned long)syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_GET, 0, 0, 0, 0) == w && syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_CELL_ROOT_GET, 0, 0, 0, 0) == 1);
    check("Zellen-root: root im eigenen Dateibaum (Zelle)", root_from(1));
    check("Zellen-root: kein root im Wirtsbaum", !root_from(0));
    denied("Zellen-root: setuid(0) im Wirtsbaum", setuid(0), EPERM);
    denied("Zellen-root: setuid einer Person (1000)", setuid(1000), EPERM);
    denied("Zellen-root: setuid eines Dienstes (802)", setuid(802), EPERM);
    gid_t root_group[1] = {0};
    denied("Zellen-root: Zusatzgruppe 0 im Wirtsbaum", setgroups(1, root_group), EPERM);
    denied("Zellen-root: Signal an root (Elternprozess) trotz KILL_ANY", kill(getppid(), 0), EPERM);
    pid_t c = syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) _exit(kill(getppid(), 0) == -1 && errno == EPERM ? 0 : 1);
    int st = -1;
    waitpid(c, &st, 0);
    check("Zellen-root: auch aus der Zelle kein Signal an root", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    check("Zellen-root: nobody (65534) bleibt erreichbar", setresuid(65534, 65534, 65534) == 0 && getuid() == 65534);
    return fails != f0;
}

/* a plain window never gains root in a cell afterwards */
static int window_no_cell_root_later(void) {
    int f0 = fails;
    syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, 20000UL | 20010UL << 32, 0, 0, 0);
    syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_CELL_ROOT, 20000UL | 20010UL << 32, 0, 0, 0);
    check("Zellen-root: wird einem Fenster nie nachträglich gegeben", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_CELL_ROOT_GET, 0, 0, 0, 0) == 0);
    check("Zellen-root: ohne das Zeichen auch in der Zelle kein root", !root_from(1));
    return fails != f0;
}

/* SA-3b N-10: root of a cell is root on the cell's own mounts only. A new mount namespace alone is a copy
 * of the host tree: id 0 reached there reads no file of root, owns nothing it makes, and a bound tree of
 * another user is neither its own for `chown` nor a place where it is root. */
#define R_CELL_CHOWN 0x4000UL
static int cell_root_only_on_own_mounts(void) {
    int f0 = fails;
    unsigned long w = 65534UL | 65534UL << 32;
    check("Zellen-root N-10: Fenster setzen", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_CELL_ROOT, w, 0, 0, 0) == 0);
    check("Zellen-root N-10: eigenes Verzeichnis anlegen", mkdir("/tmp/rt-n10/eigen", 0700) == 0);
    pid_t c = syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) {
        struct stat st;
        int bad = 0, fd;
        /* the binds come first, as in the installation cell; then root */
        if (mount("/tmp/rt-n10/eigen", "/tmp/rt-n10/eigen", NULL, MS_BIND, NULL) != 0) bad |= 1;
        if (mount("/tmp/rt-n10/fremd", "/tmp/rt-n10/sicht", NULL, MS_BIND, NULL) != 0) bad |= 2;
        if (setresgid(0, 0, 0) != 0 || setresuid(0, 0, 0) != 0 || getuid() != 0) bad |= 4;
        if (!(open("/tmp/rt-n10/rootgeheim", O_RDWR) == -1 && errno == EACCES)) bad |= 8;
        if (!(open("/tmp/rt-n10/sicht/geheim", O_RDONLY) == -1 && errno == EACCES)) bad |= 16;
        if (!(chown("/tmp/rt-n10/sicht/geheim", 0, 0) == -1 && errno == EPERM)) bad |= 32;
        if (!(chmod("/tmp/rt-n10/rootgeheim", 0666) == -1 && errno == EPERM)) bad |= 64;
        /* its own tree: handed to root of the cell with CELL_CHOWN, then root there */
        fd = chown("/tmp/rt-n10/eigen", 0, 0) == 0 ? open("/tmp/rt-n10/eigen/f", O_CREAT | O_WRONLY, 0600) : -1;
        if (fd < 0) bad |= 128; else close(fd);
        if (stat("/tmp/rt-n10/eigen/f", &st) != 0 || st.st_uid != 0) bad |= 256;
        if (chown("/tmp/rt-n10/eigen/f", 1000, 1000) != 0 || chown("/tmp/rt-n10/eigen/f", 0, 0) != 0 || open("/tmp/rt-n10/eigen/f", O_RDWR) < 0) bad |= 512;
        fd = open("/tmp/rt-n10/offen/neu", O_CREAT | O_WRONLY, 0600);
        if (fd >= 0) close(fd);
        if (stat("/tmp/rt-n10/offen/neu", &st) != 0 || st.st_uid != 65534) bad |= 1024;
        if (syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, w, 0, 0, 0) != -1) bad |= 2048;
        if (bad) say("       Zellen-root N-10: Fehlerbits 0x%x\n", bad);
        _exit(bad ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    check("Zellen-root N-10: root nur auf eigenen Einhängungen (Wirtsdatei, fremder Baum, chown, chmod, neue Datei, Fenster)", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    return fails != f0;
}

static void cell_root_tests(void) {
    int fd;
    mkdir("/tmp/rt-n10", 0755);
    mkdir("/tmp/rt-n10/fremd", 0755);
    mkdir("/tmp/rt-n10/sicht", 0755);
    mkdir("/tmp/rt-n10/offen", 0777);
    chmod("/tmp/rt-n10/offen", 0777);
    if ((fd = open("/tmp/rt-n10/rootgeheim", O_CREAT | O_WRONLY, 0600)) >= 0) close(fd);
    if ((fd = open("/tmp/rt-n10/fremd/geheim", O_CREAT | O_WRONLY, 0600)) >= 0) close(fd);
    chmod("/tmp/rt-n10/rootgeheim", 0600);
    chmod("/tmp/rt-n10/fremd/geheim", 0600);
    chmod("/tmp/rt-n10", 0777);
    if (chown("/tmp/rt-n10/fremd", 1000, 1000) != 0 || chown("/tmp/rt-n10/fremd/geheim", 1000, 1000) != 0) check("Zellen-root N-10: Vorbereitung", 0);
    as_with(844, 844, 0, R_SET_ID | R_MOUNT | R_CELL_CHOWN, cell_root_only_on_own_mounts);
    /* what the cell made here stays charged to it for as long as it exists, and a later test in the same
     * start counts what ended cells left behind (`grenztest` in the self-test kernel) */
    static const char *const made[] = {"eigen/f", "offen/neu", "fremd/geheim", "rootgeheim", "eigen", "offen", "fremd", "sicht"};
    for (unsigned i = 0; i < sizeof made / sizeof *made; i++) {
        char p[64];
        snprintf(p, sizeof p, "/tmp/rt-n10/%s", made[i]);
        if (unlink(p) != 0) rmdir(p);
    }
    check("Zellen-root N-10: aufgeräumt, nichts bleibt der beendeten Zelle angerechnet", rmdir("/tmp/rt-n10") == 0);
}

/* SECURITY-AUDIT V-15 (SA-3b): a window that bounds FILE_ADMIN as a whole – the developer access reads and
 * writes entries of the users in its window and the run directory, no file of root or of another user */
#define PR_ULTAR_ID_WINDOW_FILES 0x554c520e
static int window_bounds_files(void) {
    int f0 = fails;
    check("Dateifenster: FILE_ADMIN reicht vorher an die Datei von root", open("/tmp/rt-v15/root", O_RDWR) >= 0);
    denied("Dateifenster: ohne Fenster nicht zu setzen", (int)syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_FILES, 0, 0, 0, 0), ENODATA);
    check("Dateifenster: Fenster 850-851 mit Dateigrenze", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, 850UL | 851UL << 32, 0, 0, 0) == 0 && syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_FILES, 0, 0, 0, 0) == 0);
    denied("Dateifenster: Datei von root lesen", open("/tmp/rt-v15/root", O_RDONLY), EACCES);
    denied("Dateifenster: Datei einer Person (1000) schreiben", open("/tmp/rt-v15/person", O_WRONLY), EACCES);
    denied("Dateifenster: Datei von root an 851 geben", chown("/tmp/rt-v15/root", 851, 851), EPERM);
    denied("Dateifenster: chmod der Datei von root", chmod("/tmp/rt-v15/root", 0666), EPERM);
    denied("Dateifenster: Datei im Ordner von root anlegen", open("/tmp/rt-v15/zu/neu", O_CREAT | O_WRONLY, 0600), EACCES);
    denied("Dateifenster: Datei von root löschen", unlink("/tmp/rt-v15/zu/drin"), EACCES);
    check("Dateifenster: Datei des Sitzungsnutzers (851) lesen und schreiben", open("/tmp/rt-v15/sitzung", O_RDWR) >= 0);
    check("Dateifenster: Datei von 851 an 850 geben", chown("/tmp/rt-v15/sitzung", 850, 850) == 0);
    check("Dateifenster: Ordner von 851 (0700) betreten", open("/tmp/rt-v15/heim/drin", O_RDONLY) >= 0);
    check("Dateifenster: Einstellungen der Fernsteuerung lesen", open("/data/ultar/settings/system.toml", O_RDONLY) >= 0);
    denied("Dateifenster: Einstellungen der Fernsteuerung nicht schreiben", open("/data/ultar/settings/system.toml", O_WRONLY | O_CREAT, 0600), EACCES);
    /* a tmpfs the process mounts itself (root-owned root, as the launcher's view of a cell) stays reachable;
     * the host tree seen through the new namespace does not */
    pid_t c = syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) {
        int bad = 0;
        if (mount("tmpfs", "/tmp/rt-v15/sicht", "tmpfs", 0, "size=65536,mode=0755") != 0) bad |= 1;
        if (mkdir("/tmp/rt-v15/sicht/dev", 0755) != 0) bad |= 2;
        if (!(open("/tmp/rt-v15/root", O_RDONLY) == -1 && errno == EACCES)) bad |= 4;
        if (bad) say("       Dateifenster: eigene Einhängung, Fehlerbits 0x%x\n", bad);
        _exit(bad ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    check("Dateifenster: eigenes tmpfs (Wurzel gehört root) beschreibbar, Wirtsdatei von root weiter zu", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    return fails != f0;
}

/* the launcher's rights inside its window (V-06): mount only in a namespace of its own, memory groups only
 * below apps and cells, limits and priority only of the window's users */
#define CG "/sys/fs/cgroup"
static int put_text(const char *path, const char *text) {
    int fd = open(path, O_WRONLY);
    if (fd < 0) return -1;
    int n = (int)write(fd, text, strlen(text)), e = errno;
    close(fd);
    errno = e;
    return n < 0 ? -1 : 0;
}

static int window_bounds_launcher(void) {
    int f0 = fails;
    char pid[24];
    pid_t root = getppid();
    struct rlimit rl = {64, 64};
    check("Starterfenster: gesetzt", syscall(SYS_prctl, PR_ULTAR_ID_WINDOW, 20000UL | 50015UL << 32, 0, 0, 0) == 0 && syscall(SYS_prctl, PR_ULTAR_ID_WINDOW_FILES, 0, 0, 0, 0) == 0);
    denied("Starterfenster: im ersten Namensraum einhängen", mount("proc", "/tmp", "proc", 0, NULL), EPERM);
    denied("Starterfenster: im ersten Namensraum aushängen", umount2("/media/rt", 0), EPERM);
    denied("Starterfenster: Gruppe unter system anlegen", mkdir(CG "/system/rt-v06", 0755), EPERM);
    denied("Starterfenster: Grenze von system ändern", put_text(CG "/system/memory.max", "max"), EPERM);
    denied("Starterfenster: Grenze von apps selbst ändern", put_text(CG "/apps/memory.max", "max"), EPERM);
    denied("Starterfenster: system anhalten", put_text(CG "/system/cgroup.freeze", "0"), EPERM);
    denied("Starterfenster: größte Pipe des Systems ändern", put_text("/proc/sys/fs/pipe-max-size", "1048576"), EPERM);
    denied("Starterfenster: Grenze eines Prozesses von root ändern", syscall(SYS_prlimit64, root, RLIMIT_NOFILE, &rl, NULL), EPERM);
    denied("Starterfenster: Vorrang eines Prozesses von root ändern", setpriority(PRIO_PROCESS, root, 5), EPERM);
    check("Starterfenster: Gruppe unter apps anlegen", mkdir(CG "/apps/rt-v06", 0755) == 0);
    check("Starterfenster: ihre Grenze setzen", put_text(CG "/apps/rt-v06/memory.max", "33554432") == 0);
    snprintf(pid, sizeof pid, "%d", (int)root);
    denied("Starterfenster: einen Prozess von root hineinlegen", put_text(CG "/apps/rt-v06/cgroup.procs", pid), EPERM);
    pid_t c = fork();
    if (c == 0) {
        if (setresuid(20001, 20001, 20001) != 0) _exit(1);
        for (;;) pause();
    }
    usleep(50000);
    snprintf(pid, sizeof pid, "%d", (int)c);
    check("Starterfenster: einen App-Prozess hineinlegen", put_text(CG "/apps/rt-v06/cgroup.procs", pid) == 0);
    check("Starterfenster: seine Grenze und seinen Vorrang ändern", syscall(SYS_prlimit64, c, RLIMIT_NOFILE, &rl, NULL) == 0 && setpriority(PRIO_PROCESS, c, 5) == 0);
    int st = -1;
    kill(c, SIGKILL);
    waitpid(c, &st, 0);
    check("Starterfenster: die leere Gruppe entfernen", rmdir(CG "/apps/rt-v06") == 0);
    c = syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) _exit(mount("tmpfs", "/tmp", "tmpfs", 0, "size=65536,mode=0755") == 0 && umount2("/tmp", 0) == 0 ? 0 : 1);
    st = -1;
    waitpid(c, &st, 0);
    check("Starterfenster: im eigenen Namensraum ein- und aushängen", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    return fails != f0;
}

static void file_window_tests(void) {
    int fd;
    const char *files[] = {"/tmp/rt-v15/root", "/tmp/rt-v15/person", "/tmp/rt-v15/sitzung", "/tmp/rt-v15/zu/drin", "/tmp/rt-v15/heim/drin"};
    mkdir("/tmp/rt-v15", 0755);
    mkdir("/tmp/rt-v15/zu", 0700);
    mkdir("/tmp/rt-v15/heim", 0700);
    mkdir("/tmp/rt-v15/sicht", 0755);
    for (unsigned i = 0; i < sizeof files / sizeof *files; i++) {
        if ((fd = open(files[i], O_CREAT | O_WRONLY, 0600)) >= 0) close(fd);
        chmod(files[i], 0600);
    }
    if (chown("/tmp/rt-v15/person", 1000, 1000) != 0 || chown("/tmp/rt-v15/sitzung", 851, 851) != 0 || chown("/tmp/rt-v15/heim/drin", 851, 851) != 0 || chown("/tmp/rt-v15/heim", 851, 851) != 0)
        check("Dateifenster: Vorbereitung", 0);
    mkdir("/data", 0755);
    mkdir("/data/ultar", 0755);
    mkdir("/data/ultar/settings", 0700);
    if ((fd = open("/data/ultar/settings/system.toml", O_CREAT | O_WRONLY, 0600)) >= 0) close(fd);
    chmod("/data/ultar/settings", 0700);
    chmod("/data/ultar/settings/system.toml", 0600);
    as_with(850, 850, 0, R_SET_ID | R_KILL_ANY | R_FILE_ADMIN | R_MOUNT, window_bounds_files);
}

static void window_tests(void) {
    say("== Ausweisfenster der Rechte SET_ID, KILL_ANY, FILE_ADMIN\n");
    int fd = open("/tmp/rt-fenster", O_CREAT | O_WRONLY, 0600);
    if (fd >= 0) close(fd);
    if (chown("/tmp/rt-fenster", 20001, 20001) != 0) check("Ausweisfenster: Vorbereitung", 0);
    as_with(30000, 30000, 0, R_SET_ID | R_KILL_ANY | R_FILE_ADMIN, window_bounds);
    as_with(30000, 30000, 0, R_SET_ID | R_KILL_ANY | R_MOUNT, window_cell_root);
    as_with(30000, 30000, 0, R_SET_ID | R_MOUNT, window_no_cell_root_later);
    cell_root_tests();
    file_window_tests();
    as_with(805, 805, 0, R_MOUNT | R_SET_ID | R_KILL_ANY | R_FILE_ADMIN | R_MANAGE_GROUPS, window_bounds_launcher);
    unlink("/tmp/rt-fenster");
}

/* ------------------------------------------------------------------ modes and owners */

static int alice_files(void) {
    umask(022);
    check("Modus: Datei mit 0666 und umask 022 entsteht als 0644, gehört dem Anleger", put_file(D "/geheim", "geheim", 0666) == 0 && mode_is(D "/geheim", S_IFREG | 0644, ALICE, STAFF));
    check("Modus: chmod 0600 durch den Besitzer", chmod(D "/geheim", 0600) == 0 && mode_is(D "/geheim", S_IFREG | 0600, ALICE, STAFF) && file_is(D "/geheim", "geheim"));
    check("Modus: Verzeichnis 0700 mit Datei darin", mkdir(D "/privat", 0700) == 0 && mode_is(D "/privat", S_IFDIR | 0700, ALICE, STAFF) && put_file(D "/privat/drin", "drin", 0644) == 0);
    check("Modus: Datei für die Gruppe lesbar (0640)", put_file(D "/gruppe", "gruppe", 0640) == 0);
    denied("Besitzer: chown an einen anderen Benutzer ohne Recht", chown(D "/geheim", BOB, -1), EPERM);
    denied("Besitzer: chgrp an eine fremde Gruppe ohne Recht", chown(D "/geheim", -1, OTHERS), EPERM);
    check("Besitzer: chgrp an die eigene Gruppe geht", chown(D "/geheim", -1, STAFF) == 0);
    check("Modus: vorhandene Dateien der Startpartition lesen sich als root 0755", mode_is(hallo(), S_IFREG | 0755, 0, 0));
    check("Ausführen: Kopie mit 0644 angelegt", copy_file(hallo(), D "/prog", 0644) == 0);
    check("Ausführen: ohne x-Bit -> EACCES", runs(D "/prog") == 77);
    check("Ausführen: nach chmod 0750 läuft das Programm", chmod(D "/prog", 0750) == 0 && runs(D "/prog") == 0);
    int fd = open(D "/geheim", O_RDWR);
    check("Modus: fchmod über den Deskriptor", fd >= 0 && fchmod(fd, 0604) == 0 && mode_is(D "/geheim", S_IFREG | 0604, ALICE, STAFF) && fchmod(fd, 0600) == 0);
    close(fd);
    check("access: eigene Datei lesbar und schreibbar, nicht ausführbar", access(D "/geheim", R_OK | W_OK) == 0 && access(D "/geheim", X_OK) == -1 && errno == EACCES);
    return fails;
}

static int bob_is_kept_out(void) {
    struct stat sb;
    denied("Fremder: Datei 0600 lesen", open(D "/geheim", O_RDONLY), EACCES);
    denied("Fremder: Datei 0600 schreiben", open(D "/geheim", O_WRONLY), EACCES);
    denied("Fremder: Datei 0600 kürzen (O_TRUNC)", open(D "/geheim", O_RDONLY | O_TRUNC), EACCES);
    check("Fremder: stat zeigt Modus und Besitzer trotzdem", mode_is(D "/geheim", S_IFREG | 0600, ALICE, STAFF));
    denied("Fremder: access(R_OK)", access(D "/geheim", R_OK), EACCES);
    check("Fremder: access(F_OK) – die Datei gibt es", access(D "/geheim", F_OK) == 0);
    denied("Fremder: chmod auf fremde Datei", chmod(D "/geheim", 0666), EPERM);
    denied("Fremder: chown auf fremde Datei", chown(D "/geheim", BOB, OTHERS), EPERM);
    denied("Fremder: Datei im Verzeichnis 0700 öffnen", open(D "/privat/drin", O_RDONLY), EACCES);
    denied("Fremder: stat im Verzeichnis 0700", stat(D "/privat/drin", &sb), EACCES);
    denied("Fremder: Verzeichnis 0700 auflisten", open(D "/privat", O_RDONLY | O_DIRECTORY), EACCES);
    denied("Fremder: Datei im Verzeichnis 0700 anlegen", open(D "/privat/neu", O_WRONLY | O_CREAT, 0644), EACCES);
    denied("Fremder: Verzeichnis im Verzeichnis 0700 anlegen", mkdir(D "/privat/sub", 0755), EACCES);
    denied("Fremder: in das Verzeichnis 0700 wechseln", chdir(D "/privat"), EACCES);
    denied("Fremder: Datei im Verzeichnis 0700 löschen", unlink(D "/privat/drin"), EACCES);
    denied("Fremder: fremde Datei im Verzeichnis mit Klebe-Bit löschen", unlink(D "/geheim"), EPERM);
    denied("Fremder: fremde Datei im Verzeichnis mit Klebe-Bit umbenennen", rename(D "/geheim", D "/meins"), EPERM);
    denied("Fremder: Datei der Gruppe (0640) lesen", open(D "/gruppe", O_RDONLY), EACCES);
    check("Fremder: Programm 0750 einer fremden Gruppe startet nicht (EACCES)", runs(D "/prog") == 77);
    check("Fremder: eigene Datei im Verzeichnis mit Klebe-Bit anlegen und löschen geht", put_file(D "/bob", "bob", 0600) == 0 && mode_is(D "/bob", S_IFREG | 0600, BOB, OTHERS) && unlink(D "/bob") == 0);
    check("Fremder: nichts verändert", access(D "/meins", F_OK) == -1);
    return fails;
}

static int carol_in_group(void) {
    check("Gruppe: Mitglied über Zusatzgruppe liest die Datei 0640", file_is(D "/gruppe", "gruppe"));
    denied("Gruppe: schreiben erlaubt 0640 der Gruppe nicht", open(D "/gruppe", O_WRONLY), EACCES);
    check("Gruppe: Programm 0750 startet für das Mitglied", runs(D "/prog") == 0);
    denied("Gruppe: Datei 0600 bleibt zu", open(D "/geheim", O_RDONLY), EACCES);
    return fails;
}

/* files of the kernel that are root's alone: serial numbers, the key of this machine's TPM (7.17), the last stop */
static int kernel_files_closed(void) {
    denied("Fremder: Seriennummern des Kerns (/proc/ultar/ident)", open("/proc/ultar/ident", O_RDONLY), EACCES);
    denied("Fremder: Schlüssel des TPM (/proc/ultar/ident_key)", open("/proc/ultar/ident_key", O_RDONLY), EACCES);
    check("Fremder: … stat zeigt root und 0400", mode_is("/proc/ultar/ident_key", S_IFREG | 0400, 0, 0));
    return fails;
}

/* uid 0 that has dropped the right FILE_ADMIN: no bypass, only what root owns */
static int root_without_right(void) {
    prctl(PR_ULTAR_RIGHTS_DROP, R_FILE_ADMIN, 0, 0, 0);
    denied("root ohne FILE_ADMIN: fremde Datei 0600 lesen", open(D "/geheim", O_RDONLY), EACCES);
    denied("root ohne FILE_ADMIN: chown", chown(D "/geheim", 0, 0), EPERM);
    denied("root ohne FILE_ADMIN: Verzeichnis 0700 eines anderen", open(D "/privat/drin", O_RDONLY), EACCES);
    check("root ohne FILE_ADMIN: eigene Datei geht", put_file(D "/wurzel", "w", 0600) == 0 && file_is(D "/wurzel", "w") && unlink(D "/wurzel") == 0);
    return fails;
}

/* own mount namespace: modes of tmpfs roots and symbolic links */
static int tmpfs_modes(void) {
    struct stat sb;
    check("tmpfs: mode=abc wird abgelehnt", mount("tmpfs", "/tmp", "tmpfs", 0, "mode=abc") == -1 && errno == EINVAL);
    check("tmpfs: ohne Angabe gehört die Wurzel root mit 0755", mount("tmpfs", "/tmp", "tmpfs", 0, NULL) == 0 && mode_is("/tmp", S_IFDIR | 0755, 0, 0));
    check("tmpfs: mode=1777 wie /tmp unter Linux", mkdir("/tmp/s", 0755) == 0 && mount("tmpfs", "/tmp/s", "tmpfs", 0, "size=1m,mode=1777") == 0 && mode_is("/tmp/s", S_IFDIR | 01777, 0, 0));
    check("tmpfs: mode=700,uid=1000,gid=100 für einen Benutzer", mkdir("/tmp/a", 0755) == 0 && mount("tmpfs", "/tmp/a", "tmpfs", 0, "mode=700,uid=1000,gid=100") == 0 && mode_is("/tmp/a", S_IFDIR | 0700, ALICE, STAFF));
    if (setresgid(OTHERS, OTHERS, OTHERS) || setresuid(BOB, BOB, BOB)) return 1;
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    denied("tmpfs: fremder Benutzer kommt nicht in das tmpfs 0700", stat("/tmp/a/x", &sb), EACCES);
    denied("tmpfs: in der Wurzel 0755 von root legt ein Benutzer nichts an", open("/tmp/neu", O_WRONLY | O_CREAT, 0644), EACCES);
    check("tmpfs: Verknüpfung gehört dem Anleger, Modus 0777", symlink("ziel", "/tmp/s/l") == 0 && mode_is("/tmp/s/l", S_IFLNK | 0777, BOB, OTHERS));
    check("tmpfs: Datei und Verzeichnis im tmpfs tragen Modus und Besitzer", put_file("/tmp/s/f", "f", 0640) == 0 && mode_is("/tmp/s/f", S_IFREG | 0640, BOB, OTHERS) && mkdir("/tmp/s/d", 0750) == 0 && mode_is("/tmp/s/d", S_IFDIR | 0750, BOB, OTHERS));
    check("tmpfs: umbenennen behält Modus und Besitzer", rename("/tmp/s/f", "/tmp/s/g") == 0 && mode_is("/tmp/s/g", S_IFREG | 0640, BOB, OTHERS) && lstat("/tmp/s/f", &sb) == -1);
    return fails;
}

/* a tmpfs belongs to who mounts it, unless the options say whose it is (Linux: fsuid, fsgid) */
static int tmpfs_of_its_mounter(void) {
    check("tmpfs: Benutzer mit dem Recht einzuhängen, eigener Namensraum", syscall(SYS_unshare, CLONE_NEWNS) == 0);
    check("tmpfs: ohne Angabe gehört die Wurzel dem, der es einhängt", mount("tmpfs", "/tmp", "tmpfs", 0, NULL) == 0 && mode_is("/tmp", S_IFDIR | 0755, ALICE, STAFF));
    check("tmpfs: er legt darin an", mkdir("/tmp/a", 0755) == 0 && put_file("/tmp/f", "f", 0600) == 0);
    check("tmpfs: nur die Gruppe genannt", mount("tmpfs", "/tmp/a", "tmpfs", 0, "mode=1770,gid=12") == 0 && mode_is("/tmp/a", S_IFDIR | 01770, ALICE, 12) && umount2("/tmp/a", 0) == 0);
    check("tmpfs: uid=0,gid=0 genannt: es gehört root", mount("tmpfs", "/tmp/a", "tmpfs", 0, "uid=0,gid=0") == 0 && mode_is("/tmp/a", S_IFDIR | 0755, 0, 0));
    denied("tmpfs: darin legt der Einhängende nichts an", mkdir("/tmp/a/neu", 0755), EACCES);
    denied("tmpfs: eine Kennung, die keine ist (-1)", mount("tmpfs", "/tmp", "tmpfs", 0, "uid=4294967295"), EINVAL);
    return fails;
}

/* what a member of the group makes in a folder with the set-group-id bit belongs to that group (the person's
 * file areas: every app with the area works on it); a folder made there carries the bit on */
static const char *shared_dir;

static int in_shared_folder(void) {
    char file[128], sub[128], deep[160];
    snprintf(file, sizeof file, "%s/notiz", shared_dir);
    snprintf(sub, sizeof sub, "%s/projekt", shared_dir);
    snprintf(deep, sizeof deep, "%s/projekt/tief", shared_dir);
    umask(007);
    check("Set-GID-Ordner: neue Datei gehört der Gruppe des Ordners (0660)", put_file(file, "n", 0666) == 0 && mode_is(file, S_IFREG | 0660, ALICE, 836));
    check("Set-GID-Ordner: neuer Ordner trägt Gruppe und Bit weiter (02770)", mkdir(sub, 0775) == 0 && mode_is(sub, S_IFDIR | 02770, ALICE, 836));
    check("Set-GID-Ordner: auch eine Datei darunter gehört der Gruppe", put_file(deep, "t", 0666) == 0 && mode_is(deep, S_IFREG | 0660, ALICE, 836));
    return fails;
}

static int in_shared_folder_other(void) {
    char deep[160];
    snprintf(deep, sizeof deep, "%s/projekt/tief", shared_dir);
    check("Set-GID-Ordner: ein anderes Mitglied der Gruppe liest und schreibt sie", file_is(deep, "t") && put_file(deep, "u", 0666) == 0);
    return fails;
}

static int outside_shared_folder(void) {
    char deep[160];
    snprintf(deep, sizeof deep, "%s/projekt/tief", shared_dir);
    denied("Set-GID-Ordner: wer nicht in der Gruppe ist, bleibt draußen", open(deep, O_RDONLY), EACCES);
    return fails;
}

static void shared_folder(const char *dir) {
    shared_dir = dir;
    check("Vorbereitung: Ordner 02770 der Gruppe 836", mkdir(dir, 0755) == 0 && chown(dir, 0, 836) == 0 && chmod(dir, 02770) == 0 && mode_is(dir, S_IFDIR | 02770, 0, 836));
    as(ALICE, STAFF, 836, in_shared_folder);
    as(BOB, OTHERS, 836, in_shared_folder_other);
    as(CAROL, 300, 0, outside_shared_folder);
}

static void mode_tests(void) {
    say("== Modus und Besitzer von Dateien\n");
    mkdir("/tmp", 0755);
    check("Vorbereitung: Verzeichnis mit Klebe-Bit (01777) durch root", mkdir(D, 0755) == 0 && chmod(D, 01777) == 0 && mode_is(D, S_IFDIR | 01777, 0, 0));
    as(ALICE, STAFF, 0, alice_files);
    as(BOB, OTHERS, 0, bob_is_kept_out);
    as(CAROL, 300, STAFF, carol_in_group);
    as(BOB, OTHERS, 0, kernel_files_closed);
    shared_folder(D "/gemeinsam");
    check("root mit FILE_ADMIN: liest jede Datei, auch im Verzeichnis 0700", file_is(D "/geheim", "geheim") && file_is(D "/privat/drin", "drin"));
    check("root mit FILE_ADMIN: Programm ohne jedes x-Bit startet trotzdem nicht", chmod(D "/prog", 0644) == 0 && runs(D "/prog") == 77 && chmod(D "/prog", 0750) == 0);
    int fd = open(D "/gruppe", O_RDONLY);
    check("root mit FILE_ADMIN: chown/fchown, stat zeigt den neuen Besitzer", fd >= 0 && fchown(fd, BOB, OTHERS) == 0 && mode_is(D "/gruppe", S_IFREG | 0640, BOB, OTHERS) && chown(D "/gruppe", ALICE, STAFF) == 0 && mode_is(D "/gruppe", S_IFREG | 0640, ALICE, STAFF));
    close(fd);
    denied("chmod auf etwas, das es nicht gibt", chmod(D "/fehlt", 0600), ENOENT);
    denied("chmod im Baum des Kerns (/proc)", chmod("/proc/meminfo", 0600), EPERM);
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        _exit(root_without_right() ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    if (st) fails++;
    c = syscall(SYS_clone, CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) {
        fails = 0;
        _exit(tmpfs_modes() ? 1 : 0);
    }
    st = -1;
    waitpid(c, &st, 0);
    check("tmpfs: Prüfungen im eigenen Dateibaum liefen durch", WIFEXITED(st) && WEXITSTATUS(st) == 0);
    as_with(ALICE, STAFF, 0, R_MOUNT, tmpfs_of_its_mounter);
}

/* ------------------------------------------------------------------ Unix sockets */

#define SOCK D "/sock"

static int unix_sock(const char *path, int do_bind) {
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    socklen_t len = sizeof a;
    if (path[0] == '@') {
        strcpy(a.sun_path + 1, path + 1);
        len = sizeof(sa_family_t) + strlen(path);
    } else {
        strcpy(a.sun_path, path);
    }
    int r = do_bind ? bind(s, (struct sockaddr *)&a, len) : connect(s, (struct sockaddr *)&a, len);
    if (r != 0) {
        int e = errno;
        close(s);
        errno = e;
        return -1;
    }
    return s;
}

static int peer_of(int s, struct ucred *u) {
    socklen_t len = sizeof *u;
    memset(u, 0xee, sizeof *u);
    return getsockopt(s, SOL_SOCKET, SO_PEERCRED, u, &len) == 0 && len == sizeof *u;
}

static int ready_fd, go_fd;

/* server (alice): bind, restrict the node to its owner, serve `n` connections by telling each client
 * who the kernel says it is */
static int server(void) {
    struct ucred u;
    int n = 3, l = unix_sock(SOCK, 1);
    check("Sockel: bind legt einen Knoten an (Art Socket, 0777 & ~umask, Besitzer = Binder)", l >= 0 && mode_is(SOCK, S_IFSOCK | 0755, ALICE, STAFF));
    denied("Sockel: zweites bind auf denselben Pfad", unix_sock(SOCK, 1), EADDRINUSE);
    denied("Sockel: bind auf eine vorhandene Datei", unix_sock(D "/prog", 1), EADDRINUSE);
    denied("Sockel: Knoten lässt sich nicht mit open öffnen", open(SOCK, O_RDWR), ENXIO);
    check("Sockel: lauschender Sockel hat keinen Gegenüber (pid 0, uid -1)", peer_of(l, &u) && u.pid == 0 && u.uid == (uid_t)-1 && u.gid == (gid_t)-1);
    check("Sockel: chmod 0600 auf den Knoten", chmod(SOCK, 0600) == 0 && listen(l, 8) == 0 && write(ready_fd, "r", 1) == 1);
    for (int i = 0; i < n; i++) {
        int c = accept(l, NULL, NULL);
        if (c < 0 || !peer_of(c, &u) || write(c, &u, sizeof u) != sizeof u) fails++;
        close(c);
    }
    char b;
    if (read(go_fd, &b, 1) < 0) fails++;
    return fails;
}

/* connect and compare: what the server saw of us (`my_pid_at_server` < 0: any pid), and what we see
 * of the server */
static int talk(pid_t server_pid, pid_t my_pid_at_server) {
    struct ucred mine, theirs;
    int s = unix_sock(SOCK, 0);
    if (s < 0) return 0;
    int ok = peer_of(s, &theirs) && theirs.pid == server_pid && theirs.uid == ALICE && theirs.gid == STAFF;
    ok = ok && read(s, &mine, sizeof mine) == sizeof mine && (my_pid_at_server < 0 || mine.pid == my_pid_at_server) && mine.uid == geteuid() && mine.gid == getegid();
    close(s);
    return ok;
}

static pid_t the_server;
static int bob_connects(void) {
    denied("Sockel: fremder Benutzer verbindet sich mit dem Knoten 0600", unix_sock(SOCK, 0), EACCES);
    denied("Sockel: bind in einem Verzeichnis ohne Schreibrecht", unix_sock(D "/privat/s", 1), EACCES);
    return fails;
}
static int alice_connects(void) {
    check("Sockel: der Besitzer verbindet sich; beide Seiten sehen pid, uid, gid des anderen (SO_PEERCRED)", talk(the_server, getpid()));
    return fails;
}

static void socket_tests(void) {
    int ready[2], go[2], sv[2];
    char b;
    struct ucred u;
    say("== Unix-Sockel: Knoten, Zugriff, Gegenüber\n");
    if (pipe(ready) || pipe(go)) return;
    ready_fd = ready[1], go_fd = go[0];
    the_server = fork();
    if (the_server == 0) {
        fails = 0;
        if (setresgid(STAFF, STAFF, STAFF) || setresuid(ALICE, ALICE, ALICE)) _exit(9);
        prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
        _exit(server() ? 1 : 0);
    }
    if (read(ready[0], &b, 1) != 1) fails++;
    as(BOB, OTHERS, 0, bob_connects);
    as(ALICE, STAFF, 0, alice_connects);
    check("Sockel: root mit FILE_ADMIN verbindet sich; der Dienst sieht uid 0", talk(the_server, getpid()));
    /* from a pid namespace: the server's pid is not visible there (0), the server sees the real pid */
    pid_t c = syscall(SYS_clone, CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    if (c == 0) _exit(getpid() == 1 && talk(0, -1) ? 0 : 1);
    int st = -1;
    waitpid(c, &st, 0);
    check("Sockel: aus einem pid-Namensraum ist die pid des Dienstes 0 (dort unsichtbar), uid/gid stimmen", st == 0);
    if (write(go[1], "g", 1) != 1) fails++;
    st = -1;
    waitpid(the_server, &st, 0);
    check("Sockel: Dienst lief durch", st == 0);
    check("Sockel: nach dem Ende des Dienstes bleibt der Knoten", mode_is(SOCK, S_IFSOCK | 0600, ALICE, STAFF));
    denied("Sockel: verbinden ohne Lauscher", unix_sock(SOCK, 0), ECONNREFUSED);
    denied("Sockel: bind auf den verwaisten Knoten", unix_sock(SOCK, 1), EADDRINUSE);
    int l = -1;
    check("Sockel: nach unlink geht bind wieder", unlink(SOCK) == 0 && (l = unix_sock(SOCK, 1)) >= 0 && mode_is(SOCK, S_IFSOCK | 0755, 0, 0));
    check("Sockel: unlink bei lebendem Lauscher – Pfad frei, verbinden -> ENOENT", unlink(SOCK) == 0 && unix_sock(SOCK, 0) == -1 && errno == ENOENT);
    close(l);
    denied("Sockel: verbinden mit einer gewöhnlichen Datei", unix_sock(D "/prog", 0), ECONNREFUSED);
    check("Sockel: socketpair – jedes Ende sieht den eigenen Prozess", socketpair(AF_UNIX, SOCK_STREAM, 0, sv) == 0 && peer_of(sv[0], &u) && u.pid == getpid() && u.uid == 0 && peer_of(sv[1], &u) && u.pid == getpid());
    socklen_t small = 4;
    denied("Sockel: SO_PEERCRED mit zu kleinem Puffer", getsockopt(sv[0], SOL_SOCKET, SO_PEERCRED, &u, &small), EINVAL);
    int a1 = unix_sock("@rt-abstrakt", 1), a2 = -1;
    check("Sockel: abstrakter Name – kein Knoten, zweites bind EADDRINUSE, verbinden geht", a1 >= 0 && listen(a1, 2) == 0 && unix_sock("@rt-abstrakt", 1) == -1 && errno == EADDRINUSE && (a2 = unix_sock("@rt-abstrakt", 0)) >= 0 && access("rt-abstrakt", F_OK) == -1);
    close(a1), close(a2), close(sv[0]), close(sv[1]);
}

/* ------------------------------------------------------------------ fsync */

static void sync_tests(void) {
    struct stat sb;
    int p[2];
    say("== fsync\n");
    int fd = open(D "/sync", O_WRONLY | O_CREAT, 0644);
    check("fsync: geschriebene Daten zeigt stat über den Namen schon vorher (Länge 3, wie Linux)", fd >= 0 && write(fd, "abc", 3) == 3 && stat(D "/sync", &sb) == 0 && sb.st_size == 3);
    check("fsync: danach sehen andere die Daten", fsync(fd) == 0 && file_is(D "/sync", "abc"));
    check("fdatasync: ebenso nach weiterem Schreiben", write(fd, "def", 3) == 3 && fdatasync(fd) == 0 && file_is(D "/sync", "abcdef"));
    check("fsync: ohne Änderung und auf ein Verzeichnis -> 0", fsync(fd) == 0 && close(fd) == 0 && (fd = open(D, O_RDONLY | O_DIRECTORY)) >= 0 && fsync(fd) == 0);
    close(fd);
    denied("fsync: auf ein Rohr", pipe(p) == 0 ? fsync(p[1]) : 0, EINVAL);
    denied("fsync: ungültiger Deskriptor", fsync(987), EBADF);
    sync();
    check("sync: kehrt zurück", 1);
}

static const char *ext4_dir;

/* a user's private file as a service stores it (written as .name.new with 0600, fsync, rename): mode and
 * owner go with the rename, and the owner may chmod the renamed file (the device mesh keeps its key so) */
static int ext4_private(void) {
    char tmp[160], fin[160];
    snprintf(tmp, sizeof tmp, "%s/rt-eigen/.schluessel.new", ext4_dir);
    snprintf(fin, sizeof fin, "%s/rt-eigen/schluessel", ext4_dir);
    int fd = open(tmp, O_WRONLY | O_CREAT | O_TRUNC, 0600);
    check("ext4: eigene Datei 0600 anlegen, schreiben, fsync", fd >= 0 && write(fd, "geheim", 6) == 6 && fsync(fd) == 0 && close(fd) == 0);
    check("ext4: die neue Datei gehört dem, der sie anlegte (0600)", mode_is(tmp, S_IFREG | 0600, ALICE, STAFF));
    check("ext4: rename nimmt Modus und Besitzer mit", rename(tmp, fin) == 0 && mode_is(fin, S_IFREG | 0600, ALICE, STAFF));
    check("ext4: der Besitzer darf chmod nach dem rename", chmod(fin, 0400) == 0 && mode_is(fin, S_IFREG | 0400, ALICE, STAFF));
    /* /proc/<pid> belongs to the process's effective ids (OFFEN-PLAN 3.27: busybox ps named everyone root) */
    char me[48];
    snprintf(me, sizeof me, "/proc/%d", (int)getpid());
    struct stat a, b;
    check("/proc/<pid> und /proc/self/status gehören der wirksamen Kennung des Prozesses",
          stat(me, &a) == 0 && a.st_uid == ALICE && a.st_gid == STAFF && stat("/proc/self/status", &b) == 0 && b.st_uid == ALICE);
    snprintf(me, sizeof me, "/proc/%d", (int)getppid());
    check("/proc/<pid> des Elternprozesses (root) gehört weiter root", stat(me, &a) == 0 && a.st_uid == 0);
    return fails;
}

/* one device number per place (OFFEN-PLAN 3.27: st_dev was 1 for everything): the ext4 at `dir`, the RAM
 * layer (/tmp), /proc and /dev differ; a file and a folder on the ext4 share its number */
static int devices_differ(const char *dir, const char *file) {
    struct stat d, f, t, p, v;
    if (stat(dir, &d) || stat(file, &f) || stat("/tmp", &t) || stat("/proc", &p) || stat("/dev/null", &v)) return 0;
    if (d.st_dev == t.st_dev || d.st_dev == p.st_dev || d.st_dev == v.st_dev || t.st_dev == p.st_dev || p.st_dev == v.st_dev || f.st_dev != d.st_dev)
        say("       (st_dev: %s %lx, Datei %lx, /tmp %lx, /proc %lx, /dev/null %lx)\n", dir, (unsigned long)d.st_dev, (unsigned long)f.st_dev,
            (unsigned long)t.st_dev, (unsigned long)p.st_dev, (unsigned long)v.st_dev);
    return d.st_dev != t.st_dev && d.st_dev != p.st_dev && d.st_dev != v.st_dev && t.st_dev != p.st_dev && p.st_dev != v.st_dev && f.st_dev == d.st_dev;
}

/* write below `dir` (a writable ext4), then wait: the host looks at the disk while the file is still open */
static int ext4_part(const char *dir) {
    char path[128], sub[128];
    static char block[8192];
    snprintf(path, sizeof path, "%s/rt-dauer", dir);
    snprintf(sub, sizeof sub, "%s/rt-ordner", dir);
    for (unsigned i = 0; i < sizeof block; i++) block[i] = 'A' + i % 23;
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0600);
    check("ext4: Datei anlegen und 8 KiB schreiben", fd >= 0 && write(fd, block, sizeof block) == sizeof block);
    check("ext4: fsync", fsync(fd) == 0);
    check("ext4: chmod 0640 und chown 1000:100 stehen im Inode (stat)", chmod(path, 0640) == 0 && chown(path, ALICE, STAFF) == 0 && mode_is(path, S_IFREG | 0640, ALICE, STAFF));
    check("ext4: Verzeichnis 0750 für 2000:200", mkdir(sub, 0750) == 0 && chown(sub, BOB, OTHERS) == 0 && mode_is(sub, S_IFDIR | 0750, BOB, OTHERS));
    check("st_dev: ext4, RAM-Schicht, /proc und /dev haben je eine eigene Gerätenummer", devices_differ(dir, path));
    char own[128];
    snprintf(own, sizeof own, "%s/rt-eigen", dir);
    ext4_dir = dir;
    check("ext4: Verzeichnis 0700 für 1000:100", mkdir(own, 0700) == 0 && chown(own, ALICE, STAFF) == 0);
    as(ALICE, STAFF, 0, ext4_private);
    char shared[128];
    snprintf(shared, sizeof shared, "%s/rt-gemeinsam", dir);
    shared_folder(shared);
    links_of_apps(dir);
    say("RECHTETEST-EXT4: %s\n", fails == 0 ? "GESCHRIEBEN" : "SIEHE OBEN");
    for (;;) pause();
    return 0;
}

static void cleanup(void) {
    static const char *f[] = {"/geheim", "/privat/drin", "/gruppe", "/prog", "/sync", "/meins", "/gemeinsam/notiz", "/gemeinsam/projekt/tief"};
    for (unsigned i = 0; i < sizeof f / sizeof *f; i++) {
        char b[96];
        snprintf(b, sizeof b, D "%s", f[i]);
        unlink(b);
    }
    rmdir(D "/privat");
    rmdir(D "/gemeinsam/projekt");
    rmdir(D "/gemeinsam");
    rmdir(D);
}

/* The right DEVICE_NODES (the seat service, user 848): group and mode of device nodes below /dev and
 * nothing else – no ordinary file, no other tree, no node the kernel gates itself, and never to the
 * holder's own gain (owner stays root, not the holder's group, no new bits for everybody). */
#define NODE "/dev/random"
#define PLAIN D "/knoten-datei"
#define INPUT_UEVENT "/sys/class/input/event0/uevent"
enum { SEATD = 848, SEAT = 812, COMPOSITOR = 811 };

static int node_is(uid_t uid, gid_t gid, mode_t mode) {
    struct stat st;
    return stat(NODE, &st) == 0 && S_ISCHR(st.st_mode) && st.st_uid == uid && st.st_gid == gid && (st.st_mode & 07777) == mode;
}

static int try_open(const char *path, int flags) {
    int fd = open(path, flags);
    if (fd >= 0) close(fd);
    return fd >= 0 ? 0 : -1;
}

static int node_holder(void) {
    check("Knoten: Halter engt den Modus ein (0666 -> 0660)", chmod(NODE, 0660) == 0 && node_is(0, 0, 0660));
    check("Knoten: Halter gibt den Knoten der Gruppe seat (root:812)", chown(NODE, 0, SEAT) == 0 && node_is(0, SEAT, 0660));
    denied("Knoten: Besitzer bleibt root (chown auf sich selbst)", chown(NODE, SEATD, SEAT), EPERM);
    denied("Knoten: nicht an die eigene Gruppe", chown(NODE, 0, SEATD), EPERM);
    denied("Knoten: Bits fuer alle wachsen nicht (0666)", chmod(NODE, 0666), EPERM);
    check("Knoten: Set-Id-Bits werden nie gesetzt", chmod(NODE, 06660) == 0 && node_is(0, SEAT, 0660));
    denied("Knoten: Halter oeffnet das Geraet selbst nicht", try_open(NODE, O_RDONLY), EACCES);
    denied("Knoten: gewoehnliche Datei, chown", chown(PLAIN, 0, SEAT), EPERM);
    denied("Knoten: gewoehnliche Datei, chmod", chmod(PLAIN, 0600), EPERM);
    denied("Knoten: Dienstknoten des Kerns (/dev/ultar/uinput), chmod", chmod("/dev/ultar/uinput", 0660), EPERM);
    denied("Knoten: Dienstknoten des Kerns, chown", chown("/dev/ultar/uinput", 0, SEAT), EPERM);
    denied("Knoten: anderer Kern-Baum (/proc/uptime)", chmod("/proc/uptime", 0600), EPERM);
    if (access(INPUT_UEVENT, F_OK) == 0) check("Knoten: Halter meldet einen Eingabeknoten neu an (uevent)", try_open(INPUT_UEVENT, O_WRONLY) == 0);
    return fails;
}

static int node_without_right(void) {
    denied("Knoten: ohne das Recht kein chmod", chmod(NODE, 0600), EPERM);
    denied("Knoten: ohne das Recht kein chown", chown(NODE, 0, SEATD), EPERM);
    denied("Knoten: ohne das Recht und ohne Gruppe kein Oeffnen", try_open(NODE, O_RDONLY), EACCES);
    if (access(INPUT_UEVENT, F_OK) == 0) denied("Knoten: ohne das Recht keine Neuanmeldung (uevent)", try_open(INPUT_UEVENT, O_WRONLY), EACCES);
    return fails;
}

static int node_group_member(void) {
    check("Knoten: Mitglied der Gruppe seat oeffnet das Geraet", try_open(NODE, O_RDONLY) == 0);
    return fails;
}

static void device_node_tests(void) {
    mkdir(D, 0755);
    int fd = open(PLAIN, O_CREAT | O_WRONLY, 0644);
    if (fd >= 0) close(fd);
    check("Knoten: Vorbereitung (root:root 0666, Datei da)", fd >= 0 && node_is(0, 0, 0666));
    as_with(SEATD, SEATD, 0, R_DEVICE_NODES, node_holder);
    as(SEATD, SEATD, 0, node_without_right);
    as(COMPOSITOR, COMPOSITOR, SEAT, node_group_member);
    check("Knoten: root mit allen Rechten stellt zurueck", chown(NODE, 0, 0) == 0 && chmod(NODE, 0666) == 0 && node_is(0, 0, 0666));
    unlink(PLAIN);
}

/* files of the kernel for root alone: raw serial numbers, the last kernel stop, and the energy counters – how much
 * energy the work of others takes tells what they compute (CVE-2020-8694). What the WLAN card hears tells where the
 * machine is; through the second of its files root also commands it */
#define WLAN "/sys/kernel/ultar/wlan"
static const char *const ROOT_FILES[] = {"/proc/ultar/ident", "/proc/ultar/absturz", "/proc/ultar/energie",
                                         "/proc/ultar/wlan", WLAN};
enum { ROOT_FILES_N = sizeof ROOT_FILES / sizeof *ROOT_FILES };

static int root_files_as_user(void) {
    int f0 = fails;
    for (int i = 0; i < ROOT_FILES_N; i++) denied(ROOT_FILES[i], open(ROOT_FILES[i], O_RDONLY), EACCES);
    denied("WLAN-Karte steuern", open(WLAN, O_WRONLY), EACCES);
    return fails != f0;
}

static void root_files(void) {
    struct stat st;
    char text[200] = "";
    int modes = 1, fd = open("/proc/ultar/energie", O_RDONLY);
    for (int i = 0; i < ROOT_FILES_N; i++) {
        mode_t want = strcmp(ROOT_FILES[i], WLAN) ? 0400 : 0600;
        modes &= stat(ROOT_FILES[i], &st) == 0 && (st.st_mode & 07777) == want && st.st_uid == 0;
    }
    check("Nur für root: Kennungen, letzter Kernstopp, Energiezähler und WLAN-Umgebung", modes);
    if (fd >= 0 && read(fd, text, sizeof text - 1) < 0) text[0] = 0;
    close(fd);
    check("WLAN-Karte: root öffnet Übersicht und Steuerdatei",
          close(open("/proc/ultar/wlan", O_RDONLY)) == 0 && close(open(WLAN, O_RDWR)) == 0);
    check("Energiezähler: root liest Zahlen oder `nicht messbar`", !strncmp(text, "paket_mj ", 9) || !strcmp(text, "nicht messbar\n"));
    as(1000, 1000, 0, root_files_as_user);
}

static volatile sig_atomic_t told;
static void count_it(int sig) { (void)sig; told++; }

/* a child of PID 1 with the right to signal everybody: what it sends PID 1 counts as sent; 0: so it was */
static int signals_to_init(void) {
    static const int NOTHING[] = {SIGKILL, SIGSTOP, SIGTERM, SIGHUP, SIGINT, SIGTSTP};
    for (unsigned i = 0; i < sizeof NOTHING / sizeof *NOTHING; i++)
        if (kill(1, NOTHING[i]) != 0 || syscall(SYS_tgkill, 1, 1, NOTHING[i]) != 0) return 1 + (int)i;
    return kill(1, SIGUSR1) == 0 ? 0 : 20;
}

/* started as PID 1 (console command `init /bin/rechtetest`): the rights of ultar-init, also in
 * /proc/ultar/rechte, the missing right refused, and a child cannot have more */
static int as_init(void) {
    say("RECHTETEST-INIT: Rechte von PID 1\n");
    unsigned long r = (unsigned long)prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0);
    check("PID 1: die Rechte von ultar-init (alle ausser LOAD_DRIVER)", r == R_INIT);
    char want[32], line[256];
    snprintf(want, sizeof want, " %lx ", R_INIT);
    int shown = 0;
    FILE *f = fopen("/proc/ultar/rechte", "r");
    while (f && fgets(line, sizeof line, f)) {
        int pid = 0;
        if (sscanf(line, "%d", &pid) == 1 && pid == 1) shown = strstr(line, want) != 0;
    }
    if (f) fclose(f);
    check("PID 1: /proc/ultar/rechte zeigt denselben Satz", shown);
    denied("PID 1: Treiber laden (init_module) ohne das Recht", syscall(SYS_init_module, (void *)0, 0UL, ""), EPERM);
    pid_t c = fork();
    if (c == 0) _exit((unsigned long)prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0) == R_INIT ? 0 : 1);
    int st = -1;
    waitpid(c, &st, 0);
    check("PID 1: ein Kind erbt den Satz, nicht mehr", c > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    /* nobody ends or stops it, not even itself, as under Linux (without this the console is back here, and no verdict) */
    signal(SIGUSR1, count_it);
    if ((c = fork()) == 0) _exit(signals_to_init());
    waitpid(c, &st, 0);
    check("PID 1: SIGKILL, SIGSTOP und Signale, die es nicht behandelt, gelten als geschickt und tun nichts", WIFEXITED(st) && WEXITSTATUS(st) == 0 && kill(1, SIGKILL) == 0 && raise(SIGTERM) == 0);
    check("PID 1: ein Signal, das es behandelt, kommt an", told == 1);
    say("RECHTETEST-INIT: %s\n", fails == 0 ? "ALLES OK" : "SIEHE OBEN");
    return fails ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc == 1 && getpid() == 1) return as_init();
    if (access("/bin/hallo", F_OK) != 0) bin_dir = "/boot/efi/bin";
    if (argc > 1 && !strcmp(argv[1], "--ids")) return ids_after_exec();
    if (argc > 2 && !strcmp(argv[1], "--ext4")) return ext4_part(argv[2]);
    static char self[96];
    snprintf(self, sizeof self, "%s/rechtetest", bin_dir);
    say("RECHTETEST: Kennungen, Dateirechte, Unix-Sockel, fsync\n");
    check("Vorbereitung: root mit allen Rechten", (unsigned long)prctl(PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0) == R_ALL && getuid() == 0);
    id_tests(self);
    window_tests();
    mode_tests();
    device_node_tests();
    root_files();
    socket_tests();
    sync_tests();
    cleanup();
    check("Aufräumen: Prüfverzeichnis ist wieder weg", access(D, F_OK) == -1);
    say("RECHTETEST: %d Fehler\n", fails);
    say("RECHTETEST: %s\n", fails == 0 ? "ALLES OK" : "SIEHE OBEN");
    return fails ? 1 : 0;
}
