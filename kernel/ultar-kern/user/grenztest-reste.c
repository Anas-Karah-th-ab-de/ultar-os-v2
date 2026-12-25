/* grenztest, section "reste": what a group leaves behind when it is removed. Files in memory with their names belong
 * to the parent group then, and the place of the group (one of 1024 in the kernel's table) is free at once. Until
 * 2026-12-25 every such file kept the place of its group: a thousand services or cells that each left one small file
 * in /tmp, and nothing could start any more. And `cells` cannot take the last places from the services. */
#include "grenztest.h"

#define GN "/session/grenz-reste"
#define G CG GN
#define KID G "/kind"
#define DIR "/tmp/grenz-reste"
/* more groups than the table has places */
#define MANY 1200

static long left_over(void) {
    return keyed_num("/proc/ultar/gruppen", "reste");
}

static int file_of(const char *path, size_t size) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return 0;
    memset(block, 'r', size);
    int ok = write(fd, block, size) == (ssize_t)size;
    return close(fd) == 0 && ok;
}

static int holds(const char *path, size_t size) {
    int fd = open(path, O_RDONLY);
    memset(back, 0, size + 1);
    int ok = fd >= 0 && read(fd, back, size + 1) == (ssize_t)size && (size == 0 || (back[0] == 'r' && back[size - 1] == 'r'));
    if (fd >= 0) close(fd);
    return ok;
}

/* what is left, and how large: small, in between and large objects of the kernel's heap */
static const struct { const char *path; size_t size; } left[] = {
    {DIR "/klein", 100}, {DIR "/mittel", 20000}, {DIR "/gross", 300000}, {DIR "/leer", 0},
    {DIR "/ein-langer-name-damit-auch-der-name-allein-eine-groessere-Klasse-im-Speicher-des-Kerns-braucht-als-die-kleinste", 10},
    {DIR "/umbenannt/darin", 5000}, {DIR "/baum/datei", 70000},
};
#define LEFT (int)(sizeof left / sizeof *left)
#define BYTES 395110

/* child in the group: leaves files, a renamed folder, and a link in a tmpfs that outlives it */
static int leave(void) {
    int ok = put_text(KID "/cgroup.procs", "0") == 0 && mkdir(DIR "/ordner", 0755) == 0 && file_of(DIR "/ordner/darin", 5000);
    ok = ok && rename(DIR "/ordner", DIR "/umbenannt") == 0 && symlink("irgendwohin", DIR "/baum/verweis") == 0;
    for (int i = 0; i < LEFT; i++) ok = ok && (i == 5 || file_of(left[i].path, left[i].size));
    return ok ? 0 : 1;
}

/* in a cell: only there a program may mount the tmpfs that outlives the group */
static int files_stay(long unused) {
    (void)unused;
    int st = -1, ok = mkdir(DIR "/baum", 0755) == 0 && mount("tmpfs", DIR "/baum", "tmpfs", 0, "size=8m") == 0 && mkdir(KID, 0755) == 0;
    long rest = left_over(), before = group_mem(GN);
    pid_t c = fork();
    if (c == 0) _exit(leave());
    ok = ok && c > 0 && waitpid(c, &st, 0) == c && st == 0;
    long held = group_mem(GN) - before;
    check("Reste: ein Programm in eigener Gruppe lässt Dateien, einen Ordner und einen Verweis im Speicher zurück", ok && held >= BYTES);
    int gone = rmdir(KID) == 0;
    long now = left_over(), mem = group_mem(GN) - before;
    say("       (belegt %ld Bytes, nach dem Entfernen der Gruppe %ld; entfernte Gruppen mit Rest vorher %ld, jetzt %ld)\n", held, mem, rest, now);
    if (now > rest) say_line("/proc/ultar/gruppen", "reste-liste");
    check("Reste: die Gruppe lässt sich entfernen, ihr Platz ist sofort wieder frei", gone && now <= rest);
    check("Reste: was sie hinterließ, zählt in der Gruppe darüber", mem >= BYTES && mem <= held);
    ok = 1;
    for (int i = 0; i < LEFT; i++) ok = holds(left[i].path, left[i].size) && ok;
    check("Reste: alle Dateien sind noch da, der Inhalt stimmt", ok);
    ok = unlink(DIR "/baum/verweis") == 0;
    for (int i = 0; i < LEFT; i++) ok = unlink(left[i].path) == 0 && ok;
    ok = rmdir(DIR "/umbenannt") == 0 && umount(DIR "/baum") == 0 && rmdir(DIR "/baum") == 0 && ok;
    say("       (nach dem Löschen: %ld Bytes)\n", group_mem(GN) - before);
    check("Reste: nach dem Löschen hält auch die Gruppe darüber nichts mehr", ok && group_mem(GN) == before);
    return fails ? 1 : 0;
}

/* the first who maps a file (a library) brings its pages in, others use them and stay */
static void mapped_first(void) {
    enum { SIZE = 300000 };
    int st = -1, there[2], go[2];
    char c, *mine = MAP_FAILED;
    int ok = file_of(DIR "/bibliothek", SIZE) && mkdir(KID, 0755) == 0 && pipe(there) == 0 && pipe(go) == 0;
    int fd = open(DIR "/bibliothek", O_RDONLY);
    long rest = left_over(), before = group_mem(GN);
    pid_t kid = fork();
    if (kid == 0) {
        int in = put_text(KID "/cgroup.procs", "0") == 0;
        char *p = mmap(NULL, SIZE, PROT_READ, MAP_PRIVATE, fd, 0);
        in = in && p != MAP_FAILED && p[0] == 'r' && p[SIZE - 1] == 'r' && write(there[1], "x", 1) == 1;
        _exit(in && read(go[0], &c, 1) == 1 ? 0 : 1);
    }
    ok = ok && fd >= 0 && kid > 0 && read(there[0], &c, 1) == 1;
    if (ok) mine = mmap(NULL, SIZE, PROT_READ, MAP_PRIVATE, fd, 0);
    ok = ok && mine != MAP_FAILED && mine[SIZE / 2] == 'r' && write(go[1], "x", 1) == 1;
    ok = ok && waitpid(kid, &st, 0) == kid && st == 0;
    /* (a pipe still open would keep what the kid wrote into it, and with it the group) */
    for (int i = 0; i < 2; i++) close(there[i]), close(go[i]);
    ok = ok && rmdir(KID) == 0;
    long now = left_over(), mem = group_mem(GN) - before;
    say("       (die Gruppe darüber zählt danach %ld Bytes; entfernte Gruppen mit Rest vorher %ld, jetzt %ld)\n", mem, rest, now);
    if (now > rest) say_line("/proc/ultar/gruppen", "reste-liste");
    check("Reste: eine Datei, die ein Programm der Gruppe zuerst abgebildet hat, hält ihren Platz auch nicht", ok && now <= rest && mem >= SIZE);
    ok = mine != MAP_FAILED && mine[SIZE - 1] == 'r' && munmap(mine, SIZE) == 0 && close(fd) == 0 && unlink(DIR "/bibliothek") == 0;
    /* (the object goes with its last mapping, in the next pass of the scheduler) */
    long end = now_ms() + 3000;
    while (group_mem(GN) != before && now_ms() < end) nap_ms(5);
    say("       (ohne Abbildung: %ld Bytes)\n", group_mem(GN) - before);
    check("Reste: sie geht mit der letzten Abbildung", ok && group_mem(GN) == before);
}

/* one after the other, more than the table has places: each leaves one small file */
static void one_after_the_other(void) {
    int made = 0, e = 0;
    for (; made < MANY; made++) {
        int st = -1;
        if (mkdir(KID, 0755) != 0) break;
        pid_t c = fork();
        if (c == 0) _exit(put_text(KID "/cgroup.procs", "0") == 0 && file_of(pf(DIR "/f%d", made), 50) ? 0 : 1);
        if (c < 0 || waitpid(c, &st, 0) != c || st != 0 || rmdir(KID) != 0) break;
    }
    e = errno;
    check(pf("Reste: %d Gruppen nacheinander, jede lässt eine Datei zurück%s%s", made, made < MANY ? ": " : "", made < MANY ? strerror(e) : ""), made == MANY);
    int ok = 1;
    for (int i = 0; i < made; i++) ok = unlink(pf(DIR "/f%d", i)) == 0 && ok;
    rmdir(KID);
    check("Reste: alles gelöscht, die Gruppe darüber leer und entfernt", ok && rmdir(DIR) == 0 && group_mem(GN) == 0 && rmdir(G) == 0);
}

static void places_for_services(void) {
    int n = 0;
    while (n < 1024 && mkdir(pf(CG "/cells/grenz-%d", n), 0755) == 0) n++;
    int e = errno, service = mkdir(CG "/system/grenz-dienst", 0755) == 0;
    check(pf("Plätze: `cells` bekommt %d Gruppen, dann ENOSPC", n), n >= 512 && n < 1024 && e == ENOSPC);
    check("Plätze: für einen Dienst ist dann noch einer da", service && rmdir(CG "/system/grenz-dienst") == 0);
    int ok = 1;
    for (int i = 0; i < n; i++) ok = rmdir(pf(CG "/cells/grenz-%d", i)) == 0 && ok;
    check("Plätze: alle wieder entfernt", ok);
}

void rest_tests(void) {
    say("== Eine entfernte Gruppe hinterlässt keinen belegten Platz\n");
    mkdir("/tmp", 0755);
    int st = -1, ready = mkdir(DIR, 0755) == 0 && mkdir(G, 0755) == 0;
    pid_t c = ready ? cell(files_stay, 0) : -1;
    check("Reste: Zelle lief durch", c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st));
    cell_status("Reste", st);
    mapped_first();
    one_after_the_other();
    places_for_services();
}
