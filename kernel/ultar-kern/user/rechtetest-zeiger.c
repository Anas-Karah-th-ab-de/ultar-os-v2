/* rechtetest, symbolic links on a writable ext4 (kernel/ultar-kern/src/isolation/links.rs; OFFEN-PLAN 2.19, 3.16):
 * an app makes them in its own data and nowhere else, nobody but the app follows them, and a change of mode or owner
 * reaches what it was meant for: the link, or the entry behind it. The disk's own links (rechte-ext4.sh makes one:
 * <dir>/rt-zeiger -> rt-ziel) are followed by everybody as before. */
#define _GNU_SOURCE
#include "rechtetest.h"
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define CELL "/tmp/rt-zelle"
#define DATA CELL "/data"
#define GIVEN CELL "/ordner"
/* longer than the 59 bytes an inode holds: the target gets a block of its own */
#define LONG "ein/langer/weg/der/nicht/mehr/in/den/inode/passt/und/einen/block/braucht/ziel"
enum { APP = 20001, OTHER = 20002 };

/* the app's own data and a folder of the person on the disk, and a file of the system */
static char home[96], given[96], secret[96];

static const char *in(const char *dir, const char *name) {
    static char b[4][192];
    static int i;
    i = (i + 1) % 4;
    snprintf(b[i], sizeof b[i], "%s/%s", dir, name);
    return b[i];
}

/* the app in its cell: DATA is its own, GIVEN a folder of the person it may write to */
static int app_in_its_cell(void) {
    check("Zeiger: App legt Datei und Zeiger in den eigenen Daten an und liest hindurch",
          put_file(DATA "/ziel", "inhalt", 0640) == 0 && symlink("ziel", DATA "/eigen") == 0 && file_is(DATA "/eigen", "inhalt"));
    check("Zeiger: er gehört der App", mode_is(DATA "/eigen", S_IFLNK | 0777, APP, APP));
    check("Zeiger: ein langes Ziel", symlink(LONG, DATA "/lang") == 0 && mode_is(DATA "/lang", S_IFLNK | 0777, APP, APP));
    check("Zeiger: umbenannt über einen anderen (ln -sf)", symlink("ziel", DATA "/neu") == 0 && rename(DATA "/neu", DATA "/eigen") == 0 &&
          access(DATA "/neu", F_OK) == -1 && mode_is(DATA "/eigen", S_IFLNK | 0777, APP, APP) && file_is(DATA "/eigen", "inhalt"));
    check("Zeiger: gelöscht, das Ziel bleibt", symlink("ziel", DATA "/weg") == 0 && unlink(DATA "/weg") == 0 && file_is(DATA "/ziel", "inhalt"));
    check("Zeiger: lchown trifft ihn, nicht das Ziel", lchown(DATA "/eigen", (uid_t)-1, APP) == 0 && mode_is(DATA "/ziel", S_IFREG | 0640, APP, APP));
    check("Zeiger: auf eine Datei des Systems gelegt", symlink(secret, DATA "/falle") == 0);
    denied("Zeiger: im Ordner der Person keiner", symlink("/etc/passwd", GIVEN "/falle"), EPERM);
    check("Zeiger: auch nicht in einem eigenen Unterordner dort", mkdir(GIVEN "/meiner", 0700) == 0 && symlink("/etc/passwd", GIVEN "/meiner/falle") == -1 && errno == EPERM);
    denied("Zeiger: hineinbenannt auch nicht", rename(DATA "/falle", GIVEN "/falle"), EXDEV);
    return fails;
}

static int cell(void) {
    int ok = unshare(CLONE_NEWNS) == 0 && mkdir(CELL, 0755) == 0 && mount("tmpfs", CELL, "tmpfs", 0, "mode=0755") == 0;
    ok = ok && mkdir(DATA, 0755) == 0 && mkdir(GIVEN, 0755) == 0;
    ok = ok && mount(home, DATA, NULL, MS_BIND, NULL) == 0 && mount(given, GIVEN, NULL, MS_BIND, NULL) == 0;
    check("Zeiger: Zelle der App gebaut", ok);
    if (ok) as(APP, APP, 0, app_in_its_cell);
    return fails;
}

static int another_app(void) {
    denied("Zeiger: eine andere App folgt ihm nicht", open(in(home, "eigen"), O_RDONLY), EACCES);
    return fails;
}

static int the_app_outside(void) {
    check("Zeiger: die App selbst folgt ihm auch ausserhalb der Zelle", file_is(in(home, "eigen"), "inhalt"));
    denied("Zeiger: ausserhalb einer Zelle legt sie keinen an", symlink("ziel", in(home, "draussen")), EPERM);
    return fails;
}

/* a service of the system: root with every right meets what the app left */
static void service(void) {
    struct stat st;
    char to[96] = {0};
    denied("Zeiger: ein Dienst liest nicht durch ihn", open(in(home, "falle"), O_RDONLY), EACCES);
    denied("Zeiger: ein Dienst schreibt nicht durch ihn", open(in(home, "falle"), O_WRONLY | O_CREAT | O_TRUNC, 0600), EACCES);
    denied("Zeiger: stat durch ihn", stat(in(home, "falle"), &st), EACCES);
    denied("Zeiger: chown durch ihn", chown(in(home, "falle"), OTHER, OTHER), EACCES);
    check("Zeiger: die Datei des Systems ist unberührt", file_is(secret, "geheim") && mode_is(secret, S_IFREG | 0644, 0, 0));
    check("Zeiger: ein Dienst sieht ihn selbst (lstat, readlink)",
          mode_is(in(home, "falle"), S_IFLNK | 0777, APP, APP) && readlink(in(home, "falle"), to, sizeof to - 1) == (ssize_t)strlen(secret) && !strcmp(to, secret));
    check("Zeiger: lchown gibt ihn einem anderen, das Ziel bleibt",
          lchown(in(home, "eigen"), OTHER, OTHER) == 0 && mode_is(in(home, "eigen"), S_IFLNK | 0777, OTHER, OTHER) && mode_is(in(home, "ziel"), S_IFREG | 0640, APP, APP));
    check("Zeiger: ein Dienst löscht ihn, das Ziel bleibt", unlink(in(home, "falle")) == 0 && lstat(in(home, "falle"), &st) == -1 && file_is(secret, "geheim"));
}

/* the disk's own link: a change through it is meant for the entry behind it, which keeps its owner */
static void link_of_the_disk(const char *dir) {
    struct stat before, after, link;
    const char *z = in(dir, "rt-zeiger"), *f = in(dir, "rt-ziel");
    int ok = lstat(z, &link) == 0 && S_ISLNK(link.st_mode) && stat(f, &before) == 0;
    check("Zeiger der Platte: jeder folgt ihm", ok && file_is(z, "platte"));
    check("Zeiger der Platte: chmod trifft das Ziel, und nur dessen Modus",
          ok && chmod(z, 0604) == 0 && stat(f, &after) == 0 && after.st_mode == (S_IFREG | 0604) && after.st_uid == before.st_uid && after.st_gid == before.st_gid);
    check("Zeiger der Platte: lchown trifft ihn allein",
          ok && lchown(z, 0, 7) == 0 && lstat(z, &link) == 0 && S_ISLNK(link.st_mode) && link.st_gid == 7 && stat(f, &after) == 0 && after.st_gid == before.st_gid && after.st_mode == (S_IFREG | 0604));
}

void links_of_apps(const char *dir) {
    snprintf(home, sizeof home, "%s/rt-app", dir);
    snprintf(given, sizeof given, "%s/rt-geteilt", dir);
    snprintf(secret, sizeof secret, "%s/rt-geheim", dir);
    check("Zeiger: Daten der App, Ordner der Person, Datei des Systems",
          mkdir(home, 0755) == 0 && chown(home, APP, APP) == 0 && mkdir(given, 0755) == 0 && chmod(given, 0777) == 0 && put_file(secret, "geheim", 0644) == 0);
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        _exit(cell() ? 1 : 0);
    }
    int st = -1;
    waitpid(c, &st, 0);
    if (!WIFEXITED(st) || WEXITSTATUS(st)) fails++;
    as(OTHER, OTHER, 0, another_app);
    as(APP, APP, 0, the_app_outside);
    service();
    link_of_the_disk(dir);
}
