// eigentmp – runs a program with its own tmpfs as TMPDIR, where symbolic links can be made
// (OFFEN-PLAN 3.13, 6.1b).
//
//   eigentmp <program> [args...]   own mount namespace, a fresh tmpfs at /tmp/eigentmp, TMPDIR set to
//                                  it, then exec; the program's children share the namespace
//   eigentmp --pruefen             the checks below; verdict line "EIGENTMP: ALLES OK"
//
// On the Ultar kernel `symlink()` in the host's /tmp (the RAM layer, shared by every service) stays
// `EPERM` – decided 10.12.2026: a link there opens link races between services. Links exist in a
// private tmpfs (a cell's, or one a process mounts in its own namespace). The link tests of
// `ultar-launcher/tests/handover.rs` and `ultar-mesh/tests/files_gate.rs` take their scratch folder
// from `std::env::temp_dir()`, i.e. from TMPDIR: on the device they run as
// `eigentmp ./handover-<hash>` and `eigentmp ./files_gate-<hash>`. On Linux the same works as root.
#define _GNU_SOURCE
#include <errno.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <unistd.h>

#define DIR_ "/tmp/eigentmp"

static int fails;

static void check(const char *name, int ok) {
    if (!ok) fails++;
    printf("%s %s\n", ok ? "ok    " : "FEHLER", name);
}

/* own namespace, tmpfs at DIR_; 0 on success, else the failing step on stderr */
static int own_tmp(void) {
    if (unshare(CLONE_NEWNS) != 0) {
        fprintf(stderr, "eigentmp: unshare(CLONE_NEWNS): %s\n", strerror(errno));
        return -1;
    }
    /* Linux: keep the new mount out of the host's namespace (Ultar: every namespace is private) */
    mount(NULL, "/", NULL, MS_REC | MS_PRIVATE, NULL);
    if (mkdir(DIR_, 01777) != 0 && errno != EEXIST) {
        fprintf(stderr, "eigentmp: mkdir %s: %s\n", DIR_, strerror(errno));
        return -1;
    }
    if (mount("eigentmp", DIR_, "tmpfs", 0, "mode=1777") != 0) {
        fprintf(stderr, "eigentmp: mount tmpfs %s: %s\n", DIR_, strerror(errno));
        return -1;
    }
    return 0;
}

static int link_works(const char *dir) {
    char l[256];
    snprintf(l, sizeof l, "%s/eigentmp-probe-%d", dir, (int)getpid());
    unlink(l);
    int ok = symlink("/etc/passwd", l) == 0;
    char back[64] = {0};
    ok = ok && readlink(l, back, sizeof back - 1) == 11 && !strcmp(back, "/etc/passwd");
    unlink(l);
    return ok;
}

static int pruefen(void) {
    int ultar = access("/proc/ultar", F_OK) == 0;
    if (ultar) {
        char l[64];
        snprintf(l, sizeof l, "/tmp/eigentmp-wirt-%d", (int)getpid());
        int r = symlink("/etc/passwd", l);
        int e = errno;
        if (r == 0) unlink(l);
        check("Wirts-/tmp: symlink bleibt EPERM (entschieden 10.12.2026)", r == -1 && e == EPERM);
    }
    check("eigener Namensraum mit tmpfs", own_tmp() == 0);
    check("im eigenen tmpfs: symlink und readlink", link_works(DIR_));
    printf("EIGENTMP: %s\n", fails ? "SIEHE OBEN" : "ALLES OK");
    return fails ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "eigentmp <program> [args...] | eigentmp --pruefen\n");
        return 2;
    }
    if (!strcmp(argv[1], "--pruefen")) return pruefen();
    if (own_tmp() != 0) return 1;
    if (!link_works(DIR_)) {
        fprintf(stderr, "eigentmp: no symbolic link in %s\n", DIR_);
        return 1;
    }
    setenv("TMPDIR", DIR_, 1);
    execvp(argv[1], argv + 1);
    fprintf(stderr, "eigentmp: %s: %s\n", argv[1], strerror(errno));
    return 127;
}
