// fdtest namen <dir> [knapp]: what stands behind a name after it was given, taken, moved, linked or handed on, asked
// for in two views of the folder (kernel src/ext4/names.rs, OFFEN-PLAN 3.34). The kernel keeps the names of an ext4 in
// memory; one kept too long would show a file that is gone, or somebody else's in its place.
//
// Two processes take turns: one outside, one in a cell whose root the folder is. Both draw the same row of numbers, so
// each knows what the other one did. After every step each of them asks for every name in every folder - kind, mode,
// owner, links, content, and that nothing is where nothing was put - and compares the list of the folder. With `knapp`
// the memory of the machine is used up half way, and the kernel drops what it kept (not on a device in use).
#define _GNU_SOURCE
#include "fdtest.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define STEPS 300
#define NODES 24
#define NAMES 4
#define DEEP 3

static const char *const names[NAMES] = {"a", "b", "B", "ein-recht-langer-name-fuer-eine-datei.txt"};

enum { NOTHING, A_FILE, A_FOLDER };
// What there is, as both processes know it. Number 0 is the folder itself.
static struct node {
    int kind, links, text;
    unsigned mode, uid, gid;
    int up, as; // of a folder: the one it lies in, and which name it has there
} node[NODES];
// what stands behind each name of a folder; 0: nothing
static int in[NODES][NAMES];

static unsigned long row = 0x9e3779b97f4a7c15;
static int bad, now;
static const char *me;

static int draw(int n) {
    row ^= row << 13, row ^= row >> 7, row ^= row << 17;
    return (int)(row % (unsigned long)n);
}

static void wrong(const char *what, const char *path) {
    if (bad++ < 6) printf("FEHLER %s, step %d: %s: %s (%s)\n", me, now, path, what, strerror(errno));
}

static int depth(int folder) { return folder ? 1 + depth(node[folder].up) : 0; }

static char *folder_path(int folder, char *out) {
    if (!folder) return strcpy(out, ".");
    return strcat(strcat(folder_path(node[folder].up, out), "/"), names[node[folder].as]);
}

static char *path(int folder, int name, char *out) {
    return strcat(strcat(folder_path(folder, out), "/"), names[name]);
}

// how many folders lie below each other in it
static int height(int folder) {
    int most = 0;
    for (int k = 0; k < NAMES; k++) {
        int x = in[folder][k], h = x && node[x].kind == A_FOLDER ? 1 + height(x) : 0;
        most = h > most ? h : most;
    }
    return most;
}

static int below(int folder, int above) {
    for (; folder; folder = node[folder].up)
        if (folder == above) return 1;
    return folder == above;
}

static int empty(int folder) {
    for (int k = 0; k < NAMES; k++)
        if (in[folder][k]) return 0;
    return 1;
}

// a new one with this mode under a free name, if there is a number left for it
static int put(int kind, int folder, int name, unsigned mode, int text) {
    for (int i = 1; i < NODES; i++) {
        if (node[i].kind) continue;
        node[i] = (struct node){kind, 1, text, mode, 0, 0, folder, name};
        return in[folder][name] = i;
    }
    return 0;
}

static void take(int folder, int name) {
    struct node *n = &node[in[folder][name]];
    in[folder][name] = 0;
    if (--n->links == 0) n->kind = NOTHING;
}

static int make_file(const char *p, unsigned mode, int text) {
    char t[16];
    int n = snprintf(t, sizeof t, "%d", text), fd = open(p, O_WRONLY | O_CREAT | O_EXCL, mode);
    if (fd < 0) return errno;
    int ok = write(fd, t, (size_t)n) == n;
    return close(fd) == 0 && ok ? 0 : EIO;
}

static int file_says(const char *p, int text) {
    char b[16] = {0};
    int fd = open(p, O_RDONLY), ok = fd >= 0 && read(fd, b, sizeof b - 1) > 0 && atoi(b) == text;
    if (fd >= 0) close(fd);
    return ok;
}

static int answer(int r) { return r ? errno : 0; }

static int some_folder(void) {
    int n = 0, k;
    for (int i = 0; i < NODES; i++) n += node[i].kind == A_FOLDER;
    k = draw(n);
    for (int i = 0;; i++)
        if (node[i].kind == A_FOLDER && k-- == 0) return i;
}

// gives the name `from` (folder, name) also, or instead, to `to`: the answer Linux gives, and what is there then
static int give(int d, int k, int e, int l, int link) {
    int x = in[d][k], y = in[e][l];
    if (!x) return ENOENT;
    if (link && y) return EEXIST;
    if (y && node[y].kind == A_FOLDER) return EISDIR;
    if (x == y) return 0;
    if (y) take(e, l);
    in[e][l] = x;
    if (link) node[x].links++;
    else in[d][k] = 0, node[x].up = e, node[x].as = l;
    return 0;
}

// one change that the numbers name; `mine`: this process makes it, the other one only notes what it does
static void change(int mine) {
    char p[256], q[256];
    int what = draw(12), d = some_folder(), k = draw(NAMES), e = some_folder(), l = draw(NAMES), text = draw(1 << 20);
    unsigned mode = 0600 | (unsigned)draw(0200), uid = (unsigned)draw(3) * 1000, gid = (unsigned)draw(3) * 100;
    int x = in[d][k], want = 0, got = 0, folder = node[x].kind == A_FOLDER && x;
    path(d, k, p), path(e, l, q);
    if (what < 5) {
        int kind = what < 3 ? A_FILE : A_FOLDER;
        if (kind == A_FOLDER && depth(d) >= DEEP) return;
        want = x ? EEXIST : 0;
        if (!x && !put(kind, d, k, mode, text)) return;
        if (mine) got = kind == A_FILE ? make_file(p, mode, text) : answer(mkdir(p, mode));
    } else if (what < 9) {
        // (what a folder may replace, where it may not go, a file in the place of a folder above it: not asked here)
        if (folder && (what == 8 || in[e][l] || below(e, x) || depth(e) + 1 + height(x) > DEEP)) return;
        if (in[e][l] && node[in[e][l]].kind == A_FOLDER && below(d, in[e][l])) return;
        want = give(d, k, e, l, what == 8);
        if (mine) got = answer(what == 8 ? link(p, q) : rename(p, q));
    } else if (what < 11) {
        want = !x ? ENOENT : folder && !empty(x) ? ENOTEMPTY : 0;
        if (x && !want) take(d, k);
        if (mine) got = answer(folder ? rmdir(p) : unlink(p));
    } else {
        want = x ? 0 : ENOENT;
        if (x) node[x].mode = mode, node[x].uid = uid, node[x].gid = gid;
        if (mine) got = answer(chown(p, uid, gid)), got = got ? got : answer(chmod(p, mode));
    }
    if (!mine || got == want || bad++ > 5) return;
    const char *done = what < 5 ? "made" : what < 8 ? "renamed" : what < 9 ? "linked" : what < 11 ? "removed" : "given";
    printf("FEHLER %s, step %d: %s %s", me, now, p, done);
    printf(" (%s): %s", what > 4 && what < 9 ? q : "-", strerror(got));
    printf(", not %s\n", strerror(want));
}

static void look_at(int folder, int name, ino_t *ino) {
    char p[256], q[256];
    struct stat st;
    int x = in[folder][name], there = lstat(path(folder, name, p), &st) == 0;
    const struct node *n = &node[x];
    if (!x) {
        // nothing: whoever asks, and whoever asks for something below it
        if (there || errno != ENOENT) return wrong("it is gone, or never was", p);
        if (open(p, O_RDONLY) != -1 || errno != ENOENT) wrong("it can be opened", p);
        if (access(strcat(strcpy(q, p), "/a"), F_OK) != -1 || errno != ENOENT) wrong("something is below it", q);
        return;
    }
    if (!there) return wrong("it is not found", p);
    *ino = st.st_ino;
    if (n->kind == A_FOLDER ? !S_ISDIR(st.st_mode) : !S_ISREG(st.st_mode)) return wrong("it is of another kind", p);
    if ((st.st_mode & 07777) != n->mode || st.st_uid != n->uid || st.st_gid != n->gid)
        wrong("mode or owner of before", p);
    if (n->kind == A_FILE && (int)st.st_nlink != n->links) wrong("another number of links", p);
    if (n->kind == A_FILE && !file_says(p, n->text)) wrong("another file's content", p);
}

// every name in every folder, and the folder's own list, which knows nothing of what is kept
static void look(void) {
    for (int f = 0; f < NODES; f++) {
        if (node[f].kind != A_FOLDER) continue;
        char p[256];
        ino_t ino[NAMES] = {0};
        int left = 0;
        for (int k = 0; k < NAMES; k++) look_at(f, k, &ino[k]), left += in[f][k] != 0;
        DIR *d = opendir(folder_path(f, p));
        for (struct dirent *e; d && (e = readdir(d));) {
            int k = 0;
            if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
            while (k < NAMES && strcmp(e->d_name, names[k])) k++;
            if (k == NAMES || !in[f][k] || e->d_ino != ino[k]) wrong("its list names something else", p);
            left--;
        }
        if (!d || closedir(d) || left) wrong("its list is not complete", p);
    }
}

// both have done what they had to: 0, or the other one is gone
static int met(int in_fd, int out_fd) {
    char c = 0;
    return write(out_fd, &c, 1) == 1 && read(in_fd, &c, 1) == 1 ? 0 : -1;
}

// how many names the kernel keeps now; -1: it is no Ultar kernel
static long kept(void) {
    char b[1024] = {0};
    int fd = open("/proc/ultar/ext4", O_RDONLY);
    if (fd < 0) return -1;
    if (read(fd, b, sizeof b - 1) < 0) b[0] = 0;
    close(fd);
    const char *at = strstr(b, " namen ");
    return at ? atol(at + 7) : -1;
}

static int in_the_system_group(void) {
    int fd = open("/sys/fs/cgroup/system/cgroup.procs", O_WRONLY), ok = fd >= 0 && write(fd, "0", 1) == 1;
    if (fd >= 0) close(fd);
    return ok;
}

// touches `mib` MiB, a piece at a time, or stops when the kernel keeps fewer than `least` names
static void hold(long mib, long least) {
    const size_t piece = 1 << 20;
    char *p = mmap(NULL, (size_t)mib * piece, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) _exit(2);
    for (long k = 0; k < mib; k++) {
        for (size_t i = 0; i < piece; i += 4096) p[(size_t)k * piece + i] = 1;
        if (kept() < least) _exit(0);
    }
}

// Uses up the memory of the machine until the kernel drops what it kept. Who does it belongs to the system's group and
// is not ended; should that not be enough, the largest of the session is, which only waits for that here.
static void press(void) {
    long before = kept();
    int st = -1, ready[2];
    char c = 0;
    if (pipe(ready)) return check(0, "memory is short");
    pid_t largest = fork(), eater;
    if (largest == 0) {
        hold(96, 0);
        for (;;) st = (int)write(ready[1], &c, 1), pause();
    }
    int holds = read(ready[0], &c, 1) == 1;
    eater = holds ? fork() : -1;
    if (eater == 0) hold(in_the_system_group() ? 32 << 10 : 0, before / 2), _exit(1);
    waitpid(eater, &st, 0);
    kill(largest, SIGKILL), waitpid(largest, NULL, 0);
    close(ready[0]), close(ready[1]);
    long after = kept();
    char text[96];
    snprintf(text, sizeof text, "memory is short: the names the kernel keeps go (%ld, then %ld)", before, after);
    check(before > 20 && after < before / 2 && st == 0, text);
}

static int turns(int second, int in_fd, int out_fd, int pressure) {
    int gone = 0;
    me = second ? "cell" : "outside";
    memset(node, 0, sizeof node), memset(in, 0, sizeof in);
    node[0] = (struct node){A_FOLDER, 1, 0, 0755, 0, 0, 0, 0};
    for (now = 0; now < STEPS && !gone; now++) {
        change(now % 2 == second);
        gone = met(in_fd, out_fd);
        look();
        if (now == STEPS / 2 && pressure && !second) press();
        gone |= met(in_fd, out_fd);
    }
    if (gone) printf("FEHLER %s, step %d: the other process is gone\n", me, now);
    return gone || bad;
}

static int in_a_cell(const char *root) {
    if (unshare(CLONE_NEWNS) || mount("none", "/", NULL, MS_REC | MS_PRIVATE, NULL)) return -1;
    if (mount("tmpfs", "/tmp", "tmpfs", 0, NULL) || mkdir("/tmp/wurzel", 0755)) return -1;
    return mount(root, "/tmp/wurzel", NULL, MS_BIND, NULL) || chroot("/tmp/wurzel") || chdir("/") ? -1 : 0;
}

// everything the turns left, from the leaves on
static void away(int folder) {
    char p[256];
    for (int k = 0; k < NAMES; k++) {
        int x = in[folder][k];
        if (x && node[x].kind == A_FOLDER) away(x);
        if (x) path(folder, k, p), node[x].kind == A_FOLDER ? rmdir(p) : unlink(p);
    }
}

void kept_names(const char *dir, int pressure) {
    char root[128];
    int there[2], back[2], st = -1;
    snprintf(root, sizeof root, "%s/namen", dir);
    check(mkdir(root, 0755) == 0 && chdir(root) == 0 && pipe(there) == 0 && pipe(back) == 0, "a folder for the names");
    pid_t cell = fork();
    if (cell == 0) {
        close(there[1]), close(back[0]);
        if (in_a_cell(root)) perror("FEHLER the cell"), _exit(1);
        _exit(turns(1, there[0], back[1], 0));
    }
    close(there[0]), close(back[1]);
    int outside = turns(0, back[0], there[1], pressure);
    waitpid(cell, &st, 0);
    check(outside == 0, "names outside: what stands behind them after every change, whoever made it");
    check(st == 0, "names in the cell: the same");
    away(0);
    check(chdir("/") == 0 && rmdir(root) == 0, "the folder is empty at the end");
}
