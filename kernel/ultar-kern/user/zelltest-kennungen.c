/* User namespaces (OFFEN-PLAN 3.18, isolation/userns.rs and idmaps.rs), part of zelltest: ids are names.
 * What a program inside calls 0 is an ordinary user outside, so every case is looked at from both
 * sides: a child works inside, this process looks at its files, sockets and /proc from outside. */
#include "zelltest.h"
#include <grp.h>
#include <sys/socket.h>
#include <sys/un.h>

#define R_SET_ID 0x100UL
#define PR_WINDOW 0x554c5208
#define PR_WINDOW_ROOT 0x554c520c
#define PERSON 805
#define LO 20000UL
#define HI 85535UL
#define D "/tmp/kennungen"
#define NOBODY 65534
/* the usual container: its root is the person, everybody else comes from the window */
#define MAP "0 805 1\n1 20000 65536\n"

static int up[2], down[2];

static void tell(int fd) {
    char c = 'x';
    if (write(fd, &c, 1) != 1) fails++;
}

static void hear(int fd) {
    char c;
    if (read(fd, &c, 1) != 1) fails++;
}

static int put_map(const char *file, const char *text) {
    int fd = open(file, O_WRONLY);
    if (fd < 0) return -errno;
    int r = write(fd, text, strlen(text)) == (ssize_t)strlen(text) ? 0 : -errno;
    close(fd);
    return r;
}

/* both maps of process `who` ("self" or its number) */
static int put_maps(const char *who, const char *text) {
    int r = put_map(pf("/proc/%s/uid_map", who), text);
    return r ? r : put_map(pf("/proc/%s/gid_map", who), text);
}

static int owned(const char *path, unsigned uid, unsigned gid) {
    struct stat st;
    if (stat(path, &st) != 0) return 0;
    if (st.st_uid != uid || st.st_gid != gid) say("       (%s: %u:%u)\n", path, st.st_uid, st.st_gid);
    return st.st_uid == uid && st.st_gid == gid;
}

/* effective user id of process `pid` as this process reads it */
static int uid_of(pid_t pid) {
    char b[512] = {0};
    int uid = -1, fd = open(pf("/proc/%d/status", pid), O_RDONLY);
    if (fd < 0) return -1;
    if (read(fd, b, sizeof b - 1) > 0 && strstr(b, "\nUid:")) sscanf(strstr(b, "\nUid:"), " Uid: %*d %d", &uid);
    close(fd);
    return uid;
}

static int window(int which, unsigned long lo, unsigned long hi) {
    return prctl(which, lo | (hi << 32), 0, 0, 0);
}

/* this process becomes the person with a window for its containers */
static int as_person(void) {
    return setgroups(0, NULL) == 0 && setresgid(PERSON, PERSON, PERSON) == 0 && setresuid(PERSON, PERSON, PERSON) == 0 && window(PR_WINDOW_ROOT, LO, HI) == 0;
}

static int connect_to(const char *path) {
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    strcpy(a.sun_path, path);
    return s >= 0 && connect(s, (struct sockaddr *)&a, sizeof a) == 0 ? s : -1;
}

/* one byte with the ids `uid`, `gid` claimed for it */
static int claim(int s, int uid, int gid) {
    char c = 'c', ctl[CMSG_SPACE(sizeof(struct ucred))] = {0};
    struct iovec io = {&c, 1};
    struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = ctl, .msg_controllen = sizeof ctl};
    struct cmsghdr *h = CMSG_FIRSTHDR(&m);
    struct ucred u = {getpid(), uid, gid};
    h->cmsg_level = SOL_SOCKET;
    h->cmsg_type = SCM_CREDENTIALS;
    h->cmsg_len = CMSG_LEN(sizeof u);
    memcpy(CMSG_DATA(h), &u, sizeof u);
    return sendmsg(s, &m, 0) == 1 ? 0 : -errno;
}

/* the user id that came with the next byte */
static int claimed(int s) {
    char c, ctl[CMSG_SPACE(sizeof(struct ucred))] = {0};
    struct iovec io = {&c, 1};
    struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = ctl, .msg_controllen = sizeof ctl};
    struct ucred u = {0, 0, 0};
    if (recvmsg(s, &m, 0) != 1 || !CMSG_FIRSTHDR(&m)) return -1;
    memcpy(&u, CMSG_DATA(CMSG_FIRSTHDR(&m)), sizeof u);
    return u.uid;
}

static void files_inside(void) {
    int fd = open(D "/eigen", O_CREAT | O_WRONLY, 0600);
    close(fd);
    check("Kennungen: eigene Datei gehört innen root", fd >= 0 && owned(D "/eigen", 0, 0));
    check("Kennungen: Datei von root draußen gehört innen niemandem (65534)", owned(D "/root", NOBODY, NOBODY));
    check("Kennungen: chown auf 1000 und zurück", chown(D "/eigen", 1000, 1000) == 0 && owned(D "/eigen", 1000, 1000) && chown(D "/eigen", 0, 0) == 0);
    denied("Kennungen: chown an eine Kennung ohne Namen", chown(D "/eigen", 70000, -1), EINVAL);
    check("Kennungen: chown einer zweiten Datei auf 1000:1001", put_file(D "/tausend", "t") == 0 && chown(D "/tausend", 1000, 1001) == 0);
}

static void sockets_inside(void) {
    struct ucred u = {0, 0, 0};
    socklen_t n = sizeof u;
    int s = connect_to(D "/sock");
    check("Kennungen: Gegenüber draußen (root) ist innen niemand", s >= 0 && getsockopt(s, SOL_SOCKET, SO_PEERCRED, &u, &n) == 0 && u.uid == NOBODY && u.gid == NOBODY);
    check("Kennungen: Ausweis am Socket mit Namen von innen (0:0)", claim(s, 0, 0) == 0);
    check("Kennungen: Ausweis mit einer Kennung ohne Namen -> EINVAL", claim(s, 70000, 0) == -EINVAL);
    tell(up[1]);
    hear(down[0]);
    close(s);
}

static void groups_inside(void) {
    gid_t g[3] = {5, 6, 70000};
    check("Kennungen: setgroups 5, 6 und getgroups", setgroups(2, g) == 0 && getgroups(3, g) == 2 && g[0] == 5 && g[1] == 6);
    g[2] = 70000;
    denied("Kennungen: setgroups mit einer Kennung ohne Namen", setgroups(3, g), EINVAL);
    check("Kennungen: setgroups abschalten, danach EPERM, kein Zurück", put_map("/proc/self/setgroups", "deny") == 0 && setgroups(0, NULL) == -1 && errno == EPERM && put_map("/proc/self/setgroups", "allow") == -EPERM);
}

/* root of the container without the kernel's rights is an ordinary user: nothing of the real root */
static void powerless_inside(void) {
    check("Kennungen: alle Kernrechte bis auf SET_ID abgeben", prctl(PR_ULTAR_RIGHTS_DROP, R_ALL & ~R_SET_ID, 0, 0, 0) == 0);
    denied("Kennungen: root innen liest die 0600-Datei von root draußen nicht", open(D "/root", O_RDONLY), EACCES);
    denied("Kennungen: root innen gibt ohne FILE_ADMIN nichts weg", chown(D "/eigen", 1000, 1000), EPERM);
    denied("Kennungen: root innen beendet keinen Prozess von root draußen", kill(host_parent, 0), EPERM);
}

/* user 1000 of the container makes a namespace of its own: names of names */
static void nested_inside(void) {
    char b[64];
    check("Kennungen: innen Benutzer 1000 werden", setresgid(1000, 1000, 1000) == 0 && setresuid(1000, 1000, 1000) == 0 && getuid() == 1000);
    denied("Kennungen: eine Kennung ohne Namen annehmen", setresuid(70000, 70000, 70000), EINVAL);
    tell(up[1]);
    hear(down[0]);
    check("Kennungen: zweite Ebene", unshare(CLONE_NEWUSER) == 0);
    denied("Kennungen: dritte Ebene vor den Karten der zweiten", unshare(CLONE_NEWUSER), EPERM);
    /* 70000 has no name in the first level, and 65000 + 1000 reaches beyond its last one */
    check("Kennungen: zweite Ebene kennt nur Kennungen der ersten", put_map("/proc/self/uid_map", "0 70000 1\n") == -EPERM && put_map("/proc/self/uid_map", "0 65000 1000\n") == -EPERM);
    check("Kennungen: zweite Ebene 0 = 1000", put_maps("self", "0 1000 1\n") == 0 && getuid() == 0 && getgid() == 0);
    snprintf(b, sizeof b, "%10d %10d %10d\n", 0, 1000, 1);
    check("Kennungen: Karte innen in Namen der ersten Ebene", file_is("/proc/self/uid_map", b));
    check("Kennungen: Datei von 1000 gehört dort root, die von root niemandem", owned(D "/tausend", 0, NOBODY) && owned(D "/eigen", NOBODY, NOBODY));
    check("Kennungen: dritte Ebene mit derselben Kennung", unshare(CLONE_NEWUSER) == 0 && put_maps("self", "7 0 1\n") == 0 && getuid() == 7 && getgid() == 7);
    tell(up[1]);
    hear(down[0]);
}

static int container(void) {
    char b[80];
    check("Kennungen: Mensch 805 mit Fenster 20000-85535", as_person());
    check("Kennungen: Namensraum mit zwei Zeilen", unshare(CLONE_NEWUSER) == 0 && put_maps("self", MAP) == 0);
    snprintf(b, sizeof b, "%10d %10d %10d\n%10d %10d %10d\n", 0, PERSON, 1, 1, 20000, 65536);
    char is[80] = {0};
    int fd = open("/proc/self/uid_map", O_RDONLY);
    check("Kennungen: beide Zeilen stehen in uid_map", fd >= 0 && read(fd, is, sizeof is - 1) > 0 && !strcmp(is, b));
    close(fd);
    check("Kennungen: innen root", getuid() == 0 && geteuid() == 0 && getgid() == 0 && getegid() == 0);
    files_inside();
    sockets_inside();
    groups_inside();
    powerless_inside();
    nested_inside();
    return 0;
}

static int listen_at(const char *path) {
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    int s = socket(AF_UNIX, SOCK_STREAM, 0), one = 1;
    strcpy(a.sun_path, path);
    if (s < 0 || setsockopt(s, SOL_SOCKET, SO_PASSCRED, &one, sizeof one) || bind(s, (struct sockaddr *)&a, sizeof a) || listen(s, 4)) return -1;
    return chmod(path, 0777) == 0 ? s : -1;
}

/* the same container seen from outside */
static void seen_from_outside(void) {
    struct ucred u = {0, 0, 0};
    socklen_t n = sizeof u;
    int l = listen_at(D "/sock"), one = 1;
    check("Kennungen: Vorbereitung draußen", l >= 0 && put_file(D "/root", "geheim") == 0 && chmod(D "/root", 0600) == 0 && pipe(up) == 0 && pipe(down) == 0);
    alarm(60); /* whoever waits for a side that gave up ends here, without "ALLES OK" */
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        container();
        _exit(fails > 100 ? 100 : fails);
    }
    int s = accept(l, NULL, NULL);
    setsockopt(s, SOL_SOCKET, SO_PASSCRED, &one, sizeof one);
    hear(up[0]);
    check("Kennungen: draußen ist der root des Behälters 805", uid_of(c) == PERSON && owned(D "/eigen", PERSON, PERSON));
    check("Kennungen: draußen 1000:1001 = 20999:21000", owned(D "/tausend", 20999, 21000));
    check("Kennungen: Gegenüber am Socket ist 805", getsockopt(s, SOL_SOCKET, SO_PEERCRED, &u, &n) == 0 && u.uid == PERSON && u.gid == PERSON && u.pid == c);
    check("Kennungen: Ausweis am Socket ist 805", claimed(s) == PERSON);
    tell(down[1]);
    hear(up[0]);
    check("Kennungen: draußen ist Benutzer 1000 des Behälters 20999", uid_of(c) == 20999);
    tell(down[1]);
    hear(up[0]);
    char b[64];
    snprintf(b, sizeof b, "%10d %10d %10d\n", 7, 20999, 1);
    check("Kennungen: draußen bleibt es 20999, die Karte zeigt es", uid_of(c) == 20999 && file_is(pf("/proc/%d/uid_map", c), b));
    tell(down[1]);
    int st = 0;
    check("Kennungen: alles im Behälter bestanden", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    alarm(0);
    close(s);
    close(l);
}

/* the child of clone(CLONE_NEWUSER): its maps are written by the parent */
static int made_by_parent(void) {
    hear(down[0]);
    check("Kennungen: eigene Kennung (root draußen) hat innen keinen Namen", getuid() == NOBODY && getgid() == NOBODY);
    check("Kennungen: innen root werden", setgroups(0, NULL) == 0 && setresgid(0, 0, 0) == 0 && setresuid(0, 0, 0) == 0 && getuid() == 0);
    tell(up[1]);
    hear(down[0]);
    return 0;
}

/* a second process of the maker enters: only further in, only its own */
static int enters(int ns, const char *want) {
    char name[64] = {0};
    int own = open("/proc/self/ns/user", O_RDONLY);
    denied("Kennungen: setns mit falscher Art", setns(ns, CLONE_NEWNS), EINVAL);
    denied("Kennungen: setns in den eigenen Namensraum", setns(own, CLONE_NEWUSER), EINVAL);
    check("Kennungen: setns hinein", setns(ns, CLONE_NEWUSER) == 0 && readlink("/proc/self/ns/user", name, sizeof name - 1) > 0 && !strcmp(name, want));
    check("Kennungen: drinnen wie der erste Prozess", getuid() == NOBODY && setresuid(0, 0, 0) == 0 && getuid() == 0);
    denied("Kennungen: setns wieder hinaus", setns(own, CLONE_NEWUSER), EINVAL);
    return 0;
}

static int stranger(int ns) {
    check("Kennungen: anderer Benutzer", setresuid(LO + 5, LO + 5, LO + 5) == 0); /* one its window has */
    denied("Kennungen: setns in den Namensraum eines anderen", setns(ns, CLONE_NEWUSER), EPERM);
    return 0;
}

static int written_from_outside(void) {
    char name[64] = {0}, mine[64] = {0};
    check("Kennungen: Fenster, Leitungen", window(PR_WINDOW_ROOT, LO, HI) == 0 && pipe(up) == 0 && pipe(down) == 0);
    pid_t c = syscall(SYS_clone, CLONE_NEWUSER | SIGCHLD, 0, 0, 0, 0);
    if (c == -1) return check("Kennungen: clone(CLONE_NEWUSER)", 0), 0;
    if (c == 0) {
        fails = 0;
        made_by_parent();
        _exit(fails > 100 ? 100 : fails);
    }
    check("Kennungen: clone(CLONE_NEWUSER)", c > 0 && readlink(pf("/proc/%d/ns/user", c), name, sizeof name - 1) > 0 && !strncmp(name, "user:[", 6) && readlink("/proc/self/ns/user", mine, sizeof mine - 1) > 0 && strcmp(name, mine));
    const char *who = pf("%d", c);
    check("Kennungen: Karte des Kindes jenseits des Fensters -> EPERM", put_map(pf("/proc/%s/uid_map", who), "0 80000 65536\n") == -EPERM);
    check("Kennungen: Karten des Kindes von draußen geschrieben", put_maps(who, "0 20000 65536\n") == 0);
    tell(down[1]);
    hear(up[0]);
    check("Kennungen: das Kind ist draußen 20000", uid_of(c) == 20000);
    int ns = open(pf("/proc/%d/ns/user", c), O_RDONLY), st = 0;
    pid_t e = fork();
    if (e == 0) _exit((fails = 0, enters(ns, name), fails));
    check("Kennungen: zweiter Prozess hinein", waitpid(e, &st, 0) == e && st == 0);
    e = fork();
    if (e == 0) _exit((fails = 0, stranger(ns), fails));
    check("Kennungen: ein Fremder nicht", waitpid(e, &st, 0) == e && st == 0);
    tell(down[1]);
    check("Kennungen: Kind beendet", waitpid(c, &st, 0) == c && st == 0);
    return 0;
}

/* one id only, without any window of ids: what a foreign program does for itself */
static int one_id(void) {
    check("userns: Fenster 4711 mit Zellen-root", window(PR_WINDOW_ROOT, 4711, 4711) == 0);
    check("userns: unshare(CLONE_NEWUSER|CLONE_NEWNS)", unshare(CLONE_NEWUSER | CLONE_NEWNS) == 0);
    check("userns: uid_map vor dem Schreiben = Identitaet", file_is("/proc/self/uid_map", "         0          0 4294967295\n"));
    check("userns: uid_map mit fremder Kennung (99) -> EPERM", put_map("/proc/self/uid_map", "0 99 1\n") == -EPERM);
    check("userns: uid_map 0 4711 1", put_map("/proc/self/uid_map", "0 4711 1\n") == 0);
    check("userns: uid_map nur einmal", put_map("/proc/self/uid_map", "0 4711 1\n") == -EPERM);
    check("userns: setgroups deny, gid_map 0 4711 1", put_map("/proc/self/setgroups", "deny") == 0 && put_map("/proc/self/gid_map", "0 4711 1\n") == 0);
    check("userns: uid_map zeigt die Abbildung", file_is("/proc/self/uid_map", "         0       4711          1\n"));
    check("userns: innen root (setresuid 0)", setresgid(0, 0, 0) == 0 && setresuid(0, 0, 0) == 0 && getuid() == 0);
    check("userns: Einhängung mit Besitzer von innen", mkdir(D "/baum", 0755) == 0 && mount("tmpfs", D "/baum", "tmpfs", 0, "size=65536,uid=0,gid=0,mode=0700") == 0 && owned(D "/baum", 0, 0));
    denied("userns: Einhängung mit einer Kennung ohne Namen", mount("tmpfs", D "/baum", "tmpfs", 0, "size=65536,uid=5"), EINVAL);
    return 0;
}

/* a namespace without a root: how a program of another system builds a sandbox for itself (bubblewrap). What it mounts
 * is its own although nobody there is root */
static int nobody_is_root(void) {
    check("userns: Fenster 4711, kein root innen", window(PR_WINDOW_ROOT, 4711, 4711) == 0 && unshare(CLONE_NEWUSER | CLONE_NEWNS) == 0);
    check("userns: Abbildung 1000 4711 1", put_map("/proc/self/uid_map", "1000 4711 1\n") == 0 && put_map("/proc/self/setgroups", "deny") == 0 && put_map("/proc/self/gid_map", "1000 4711 1\n") == 0);
    check("userns: innen 1000 (setresuid 1000)", setresgid(1000, 1000, 1000) == 0 && setresuid(1000, 1000, 1000) == 0 && getuid() == 1000);
    check("userns: Einhängung ohne Besitzer gehört dem, der einhängt", mkdir(D "/baum", 0755) == 0 && mount("tmpfs", D "/baum", "tmpfs", 0, "size=65536,mode=0755") == 0 && owned(D "/baum", 1000, 1000));
    check("userns: und er legt darin an", mkdir(D "/baum/neu", 0755) == 0 && owned(D "/baum/neu", 1000, 1000));
    return 0;
}

static int without_right(void) {
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0); /* every right dropped, SET_ID with it */
    denied("userns: unshare ohne Recht SET_ID", unshare(CLONE_NEWUSER), EPERM);
    denied("userns: clone ohne Recht SET_ID", syscall(SYS_clone, CLONE_NEWUSER | SIGCHLD, 0, 0, 0, 0), EPERM);
    return 0;
}

static int window_without_root(void) {
    check("userns: Fenster ohne Zellen-root", window(PR_WINDOW, 20000, 20100) == 0);
    denied("userns: dann kein Namensraum", unshare(CLONE_NEWUSER), EPERM);
    denied("userns: auch nicht mit clone", syscall(SYS_clone, CLONE_NEWUSER | SIGCHLD, 0, 0, 0, 0), EPERM);
    check("userns: fremde uid_map nicht beschreibbar", put_map(pf("/proc/%d/uid_map", (int)getppid()), "0 20000 1\n") == -EACCES);
    return 0;
}

void user_namespaces(void) {
    mkdir(D, 0777);
    chmod(D, 0777);
    sub(one_id);
    rmdir(D "/baum");
    sub(nobody_is_root);
    sub(without_right);
    sub(window_without_root);
    seen_from_outside();
    sub(written_from_outside);
    unlink(D "/eigen");
    unlink(D "/tausend");
    unlink(D "/root");
    unlink(D "/sock");
    rmdir(D "/baum");
    rmdir(D);
}
