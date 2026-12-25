/* aslrtest: address-space layout randomisation (SECURITY-AUDIT V-01, docs/archiv/security/VULNERABILITY-REGISTER.md).
 *
 * Starts itself N times anew (fork + execve) and compares where each start put the program (PIE), the main
 * stack, the mmap area and the heap (break): every kind must differ between starts. A fork keeps the layout
 * of its parent (the child runs the same memory), and /proc/self/maps names the stack where it lies. The
 * guard page below the kernel stack holds, before and after the first page below 2 GiB.
 * Built as a static PIE, so the program itself is relocated.
 * Ends with "ASLRTEST: ALLES OK" or "ASLRTEST: FEHLER". */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

#define N 8
enum { CODE, STACK, MMAP, HEAP, KINDS };
static const char *names[KINDS] = {"Programm", "Stapel", "mmap", "Heap"};
static int fails;

static void check(const char *what, int ok) {
    printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) fails++;
}

static void probe(unsigned long v[KINDS]) {
    int local;
    v[CODE] = (unsigned long)&probe;
    v[STACK] = (unsigned long)&local;
    void *m = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    v[MMAP] = (unsigned long)m;
    v[HEAP] = (unsigned long)sbrk(0);
}

/* the end of the [stack] line in /proc/self/maps lies above the given address */
static int stack_named(unsigned long sp) {
    FILE *f = fopen("/proc/self/maps", "r");
    if (!f) return 0;
    char line[256];
    int found = 0;
    while (fgets(line, sizeof line, f)) {
        unsigned long a, b;
        if (strstr(line, "[stack]") && sscanf(line, "%lx-%lx", &a, &b) == 2 && a <= sp && sp < b) found = 1;
    }
    fclose(f);
    return found;
}

/* whether the guard page below the kernel stack of this thread holds in the tables its system calls run with; 1 also
 * where nothing tells it (Linux) */
static int kernel_stack_guarded(void) {
    FILE *f = fopen("/proc/ultar/sicherheit", "r");
    if (!f) return 1;
    char line[256];
    int ok = 0;
    while (fgets(line, sizeof line, f)) ok |= !strcmp(line, "kernstapel schutzseite gilt\n");
    fclose(f);
    return ok;
}

int main(int argc, char **argv) {
    unsigned long v[KINDS];
    if (argc > 1 && strcmp(argv[1], "kind") == 0) {
        probe(v);
        printf("%lx %lx %lx %lx %d\n", v[CODE], v[STACK], v[MMAP], v[HEAP], stack_named(v[STACK]));
        return 0;
    }
    unsigned long seen[N][KINDS];
    int named = 1, got = 0;
    for (int i = 0; i < N; i++) {
        int fd[2];
        if (pipe(fd) != 0) break;
        pid_t c = fork();
        if (c == 0) {
            dup2(fd[1], 1);
            close(fd[0]);
            execl("/proc/self/exe", argv[0], "kind", (char *)0);
            execl(argv[0], argv[0], "kind", (char *)0);
            _exit(127);
        }
        close(fd[1]);
        char buf[256] = {0};
        ssize_t n = read(fd[0], buf, sizeof buf - 1);
        close(fd[0]);
        waitpid(c, 0, 0);
        int s = 0;
        if (n > 0 && sscanf(buf, "%lx %lx %lx %lx %d", &seen[i][CODE], &seen[i][STACK], &seen[i][MMAP], &seen[i][HEAP], &s) == 5) {
            got++;
            named &= s;
            printf("     Start %d: Programm %#lx Stapel %#lx mmap %#lx Heap %#lx\n", i + 1, seen[i][CODE], seen[i][STACK], seen[i][MMAP], seen[i][HEAP]);
        }
    }
    check("alle Starts haben ihre Adressen gemeldet", got == N);
    for (int k = 0; k < KINDS && got == N; k++) {
        int distinct = 1;
        for (int i = 0; i < N; i++)
            for (int j = i + 1; j < N; j++)
                if (seen[i][k] == seen[j][k]) distinct = 0;
        char what[96];
        snprintf(what, sizeof what, "%s liegt bei jedem Start woanders (%d Starts)", names[k], N);
        check(what, distinct);
    }
    check("/proc/self/maps nennt den Stapel dort, wo er liegt", named);
    /* fork: the child runs in a copy of the same layout */
    probe(v);
    int fd[2];
    if (pipe(fd) == 0) {
        pid_t c = fork();
        if (c == 0) {
            unsigned long w[KINDS];
            probe(w);
            int same = w[CODE] == v[CODE] && w[STACK] == v[STACK];
            if (write(fd[1], &same, sizeof same) < 0) _exit(1);
            _exit(0);
        }
        int same = 0;
        if (read(fd[0], &same, sizeof same) != sizeof same) same = 0;
        waitpid(c, 0, 0);
        check("fork behält die Lage des Elternprozesses", same);
    }
    /* below 2 GiB this program (PIE) uses the kernel's own page directories until it has a page there; then it gets
     * copies, and those must keep the guard page below the kernel stack (paging/guard.rs) */
    int before = kernel_stack_guarded();
    char *low = mmap((void *)0x8000000, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
    if (low != MAP_FAILED) *(volatile char *)low = 1;
    check("Schutzseite unter dem Kernstapel gilt im Systemaufruf", before);
    check("sie gilt auch nach der ersten Seite unter 2 GiB", low != MAP_FAILED && kernel_stack_guarded());
    printf("ASLRTEST: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}
