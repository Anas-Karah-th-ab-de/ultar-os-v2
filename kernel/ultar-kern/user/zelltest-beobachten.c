/* zelltest, inotify in a cell (kernel/ultar-kern/src/notify.rs): it hears of the folder it was given and of its own
 * files, and of nothing outside – no name in a folder that was moved out of its sight, not what the host or another
 * cell reads in a folder all of them have, nothing from /proc. Two cells with one folder of the host between them; the
 * first one listens. See zelltest.c. */
#include "zelltest.h"
#include <sys/inotify.h>

#define AREA "/tmp/zell-beobachten"

struct cell {
    pid_t first;
    int to, from;
};

static int ino, host_ino;

static void put_name(char *out, size_t size, const char *name, uint32_t mask) {
    static const char *const names[] = {"ACCESS", "MODIFY", "ATTRIB", "CLOSE_WRITE", "CLOSE_NOWRITE", "OPEN", "FROM", "TO", "CREATE", "DELETE", "DELETE_SELF", "MOVE_SELF", "?", "UNMOUNT", "OVERFLOW", "IGNORED"};
    size_t used = strlen(out);
    int bit = __builtin_ctz(mask & 0xffff);
    snprintf(out + used, size - used, "%s%s%s%s", names[bit], mask & IN_ISDIR ? "/" : "", *name ? " " : "", name);
}

/* everything that waits, as text, is exactly `want` */
static void hears(const char *want, const char *what) {
    static char raw[8192] __attribute__((aligned(8)));
    char got[1024] = "";
    for (ssize_t n; (n = read(ino, raw, sizeof raw)) > 0;)
        for (char *p = raw; p < raw + n; p += sizeof(struct inotify_event) + ((struct inotify_event *)p)->len) {
            struct inotify_event *e = (void *)p;
            size_t used = strlen(got);
            snprintf(got + used, sizeof got - used, "%s%d ", used ? ", " : "", e->wd);
            put_name(got, sizeof got, e->len ? e->name : "", e->mask);
        }
    check(what, !strcmp(got, want));
    if (strcmp(got, want)) say("       gehört: %s\n", got);
}

static int read_it(const char *path) {
    char b[8];
    int fd = open(path, O_RDONLY), ok = fd >= 0 && read(fd, b, sizeof b) > 0;
    return close(fd) == 0 && ok;
}

/* own root in a tmpfs with the host's folder at /teil and an own /proc */
static int enter(void) {
    int ok = mount("tmpfs", "/tmp/zell-w", "tmpfs", 0, NULL) == 0 && mkdir("/tmp/zell-w/alt", 0755) == 0 && mkdir("/tmp/zell-w/teil", 0755) == 0 && mkdir("/tmp/zell-w/proc", 0755) == 0;
    ok = ok && mount(AREA "/teil", "/tmp/zell-w/teil", NULL, MS_BIND, NULL) == 0 && syscall(SYS_pivot_root, "/tmp/zell-w", "/tmp/zell-w/alt") == 0;
    return ok && chdir("/") == 0 && umount2("/alt", MNT_DETACH) == 0 && mount("proc", "/proc", "proc", 0, NULL) == 0;
}

static void done(int to_host) {
    char tag = 'x';
    if (write(to_host, &tag, 1) != 1) fails++;
}

static void next(int from_host, int to_host) {
    char tag;
    done(to_host);
    if (read(from_host, &tag, 1) != 1) fails++;
}

/* the cell that listens: `next` waits until the host has done the step its line names */
static int listener(int in, int out) {
    ino = inotify_init1(IN_NONBLOCK);
    check("Beobachten: die Zelle", enter());
    denied("Beobachten: eine Instanz aus der Zeit vor pivot_root nimmt in der neuen Sicht nichts an", inotify_add_watch(ino, "/teil", IN_ALL_EVENTS), EXDEV);
    close(ino);
    ino = inotify_init1(IN_NONBLOCK);
    int ok = inotify_add_watch(ino, "/teil", IN_ALL_EVENTS) == 1 && inotify_add_watch(ino, "/teil/ordner", IN_ALL_EVENTS) == 2 && inotify_add_watch(ino, "/proc", IN_ALL_EVENTS) == 3 && inotify_add_watch(ino, "/", IN_ALL_EVENTS) == 4;
    check("Beobachten: die Zelle beobachtet den geteilten Ordner, einen darin, /proc und ihre Wurzel", ok);
    denied("Beobachten: eine Instanz des Wirts nimmt aus der Zelle nichts an", inotify_add_watch(host_ino, "/teil", IN_ALL_EVENTS), EXDEV);
    next(in, out);
    hears("", "Beobachten: was der Wirt und die andere Zelle im geteilten Ordner und in /proc nur lesen, hört sie nicht");
    check("Beobachten: sie liest selbst", read_it("/teil/datei") && read_it("/proc/self/status"));
    hears("1 OPEN datei, 1 ACCESS datei, 1 CLOSE_NOWRITE datei", "Beobachten: das hört sie, aus /proc nichts");
    next(in, out);
    hears("1 MODIFY datei, 1 CLOSE_WRITE datei, 1 CREATE neu, 1 CLOSE_WRITE neu", "Beobachten: was der Wirt im geteilten Ordner schreibt, hört sie");
    next(in, out);
    hears("", "Beobachten: was er daneben anlegt, nicht");
    next(in, out);
    hears("1 FROM/ ordner, 2 MOVE_SELF, 2 IGNORED", "Beobachten: ein Ordner geht aus ihrer Sicht: das ist das Letzte, was sie von ihm hört");
    next(in, out);
    hears("", "Beobachten: kein Name, der dort danach entsteht");
    next(in, out);
    hears("1 TO/ ordner", "Beobachten: er kommt zurück: ein Name im geteilten Ordner, mehr nicht");
    check("Beobachten: Einhängung in der eigenen Wurzel", mkdir("/m", 0755) == 0 && mount("tmpfs", "/m", "tmpfs", 0, NULL) == 0 && inotify_add_watch(ino, "/m", IN_ALL_EVENTS) == 5);
    hears("4 CREATE/ m", "Beobachten: die eigene Wurzel");
    check("Beobachten: ausgehängt", umount2("/m", 0) == 0);
    hears("5 UNMOUNT, 5 IGNORED", "Beobachten: das Ende eines tmpfs hört, wer darin beobachtet");
    done(out);
    return 0;
}

/* the other cell reads what both can see */
static int neighbour(int in, int out) {
    check("Beobachten: die andere Zelle", enter());
    next(in, out);
    check("Beobachten: die andere Zelle liest", read_it("/teil/datei") && read_it("/proc/self/status") && read_it("/proc/meminfo"));
    done(out);
    return 0;
}

static struct cell start(int (*act)(int, int)) {
    struct cell c = {-1, -1, -1};
    int in[2], out[2];
    if (pipe(in) != 0 || pipe(out) != 0) return c;
    c.first = syscall(SYS_clone, CLONE_NEWNS | CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    if (c.first == 0) {
        fails = 0;
        close(in[1]), close(out[0]);
        int r = act(in[0], out[1]);
        _exit(fails + r > 100 ? 100 : fails + r);
    }
    close(in[0]), close(out[1]);
    c.to = in[1], c.from = out[0];
    return c;
}

static int ready(struct cell c) {
    char tag;
    return read(c.from, &tag, 1) == 1;
}

static int go(struct cell c) {
    char tag = 'x';
    return write(c.to, &tag, 1) == 1;
}

static int ended(struct cell c) {
    int st = 0;
    close(c.to);
    int ok = waitpid(c.first, &st, 0) == c.first && WIFEXITED(st) && WEXITSTATUS(st) == 0;
    return close(c.from) == 0 && ok;
}

void watching(void) {
    int ok = mkdir(AREA, 0755) == 0 && mkdir(AREA "/teil", 0755) == 0 && mkdir(AREA "/teil/ordner", 0755) == 0 && mkdir(AREA "/draussen", 0755) == 0 && mkdir("/tmp/zell-w", 0755) == 0;
    host_ino = inotify_init1(IN_NONBLOCK);
    check("Beobachten: Vorbereitung beim Wirt", ok && put_file(AREA "/teil/datei", "inhalt") == 0 && host_ino >= 0);
    struct cell ear = start(listener), other = start(neighbour);
    ok = ready(ear) && ready(other) && go(other) && ready(other) && read_it(AREA "/teil/datei") && read_it("/proc/meminfo");
    ok = ok && go(ear) && ready(ear) && put_file(AREA "/teil/datei", "neu") == 0 && put_file(AREA "/teil/neu", "") == 0;
    ok = ok && go(ear) && ready(ear) && put_file(AREA "/draussen/geheim", "x") == 0;
    ok = ok && go(ear) && ready(ear) && rename(AREA "/teil/ordner", AREA "/draussen/ordner") == 0;
    ok = ok && go(ear) && ready(ear) && put_file(AREA "/draussen/ordner/geheimer-name", "x") == 0;
    ok = ok && go(ear) && ready(ear) && rename(AREA "/draussen/ordner", AREA "/teil/ordner") == 0 && go(ear) && ready(ear);
    check("Beobachten: alle Schritte des Wirts", ok);
    check("Beobachten: beide Zellen haben bestanden", ended(ear) & ended(other));
    /* the host hears of every view: what a cell did in the folder both have */
    ok = inotify_add_watch(host_ino, AREA "/teil", IN_DELETE) == 1 && unlink(AREA "/teil/ordner/geheimer-name") == 0 && unlink(AREA "/teil/neu") == 0;
    ino = host_ino;
    hears(ok ? "1 DELETE neu" : "-", "Beobachten: der Wirt beobachtet denselben Ordner");
    ok = unlink(AREA "/teil/datei") == 0 && unlink(AREA "/draussen/geheim") == 0 && rmdir(AREA "/teil/ordner") == 0 && rmdir(AREA "/teil") == 0;
    check("Beobachten: aufgeräumt", ok && rmdir(AREA "/draussen") == 0 && rmdir(AREA) == 0 && rmdir("/tmp/zell-w") == 0 && close(host_ino) == 0);
}
