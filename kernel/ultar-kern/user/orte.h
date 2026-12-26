/* infos_agree (fdtest, zelltest): /proc/self/mountinfo tells the same places as /proc/self/mounts, in the same order, with
 * Linux' fields – number, the one it lies on, device as `stat` names it, folder shown, place, options, "-", type, source,
 * options of the file system. `cell`: no folder of the host is named. Holds on Linux (0), too. */
#pragma once
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>

static int infos_agree(int cell) {
    char a[2048], b[2048], at[512], kind[64], how[512], root[512], at2[512], kind2[64], how2[128], disk[512];
    unsigned id, on, major = 0, minor = 0, last = 0, root_dev[2] = {0, 0};
    int lines = 0, ok = 1;
    FILE *m = fopen("/proc/self/mounts", "r"), *i = fopen("/proc/self/mountinfo", "r");
    while (ok && m && i && fgets(a, sizeof a, m)) {
        const char *rest = fgets(b, sizeof b, i) ? strstr(b, " - ") : NULL;
        ok = rest && sscanf(a, "%*s %511s %63s %511s", at, kind, how) == 3
             && sscanf(b, "%u %u %u:%u %511s %511s %127s", &id, &on, &major, &minor, root, at2, how2) == 7
             && sscanf(rest, " - %63s %*s %511s", kind2, disk) == 2 && !strcmp(at, at2) && !strcmp(kind, kind2)
             && !strncmp(how, "ro", 2) == (!strncmp(how2, "ro", 2) || !strncmp(disk, "ro", 2))
             && id != on && id != last && (cell ? !strcmp(root, "/") : root[0] == '/' || strchr(root, ':') != NULL);
        if (!ok) printf("       mounts:    %s       mountinfo: %s", a, b);
        if (!strcmp(at, "/")) root_dev[0] = major, root_dev[1] = minor;
        last = id, lines++;
    }
    struct stat s;
    ok = ok && lines > 0 && !fgets(b, sizeof b, i) && stat("/", &s) == 0 && major(s.st_dev) == root_dev[0] && minor(s.st_dev) == root_dev[1];
    if (m) fclose(m);
    if (i) fclose(i);
    return ok;
}
