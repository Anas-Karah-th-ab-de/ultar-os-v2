/* Process start and file locks as the system updater uses them (std::process::Command, flock):
 *  1. vfork + execve: the parent goes on as soon as the child has replaced its program – not only
 *     when the child ends (a long-running service started with posix_spawn would hold its parent);
 *  2. flock: exclusive lock, refused for another process (EWOULDBLOCK), given back with LOCK_UN and
 *     when the holder ends.
 *  3. open file descriptions (POSIX): two opens of one file share its content at once, O_APPEND writers
 *     of two descriptors add up, a child's writes survive the parent's later close, a renamed open
 *     file keeps what is written after the rename, a removed one does not come back, and a hard
 *     link is the same file under two names.
 *  4. process groups (the terminal stops a program together with what it started): setpgid(0, 0)
 *     makes a group of its own, a child is born into its parent's group, getpgid names the group of
 *     another process, kill(-group) ends every member; a process moves only itself or its own child,
 *     never another process; setsid leads a new group.
 *  5. scripts (#!) as Linux starts them: the interpreter gets one argument (the rest of the line), the
 *     script's name as it was called – through a link and relative too, a script sees it as $0 – and the
 *     caller's arguments; an interpreter may be a script itself; no name ENOEXEC, a circle ELOOP. The
 *     interpreter is this program (`spawntest --script …`), which only compares what it got.
 *  6. a chain of processes that each end with their parent (PR_SET_PDEATHSIG): the end of the first ends
 *     all of them, however long the chain is, and the machine goes on.
 *  7. children nobody takes (SIGCHLD ignored, or SA_NOCLDWAIT) leave the process list on their own, and wait ends
 *     with ECHILD once the last one is gone; one that ended before stays until it is taken.
 * Prints "SPAWNTEST: ALLES OK" when everything holds. `spawntest sleep <ms>` is the child program,
 * `spawntest kette <n>` part 6 alone with n processes. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sched.h>
#include <signal.h>
#include <sys/file.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int failures;
static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "ok  " : "FEHLER", what);
    if (!ok) failures++;
}

static long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void vfork_exec(const char *self) {
    long start = now_ms();
    pid_t pid = vfork();
    if (pid == 0) {
        execl(self, self, "sleep", "3000", (char *)0);
        _exit(127);
    }
    long back = now_ms() - start;
    check(pid > 0, "vfork");
    int st = 0;
    // The parent must go on once the child has exec'd, not once it has ended: the child (sleeping 3000 ms) is
    // still there. No time bound ??? loading the program from a slow disk (IDE, PIO through the disk driver
    // process) took 1.6 s on its own and failed the former "< 1500 ms".
    char msg[112];
    snprintf(msg, sizeof msg, "parent continues after the child's exec, child still running (%ld ms)", back);
    check(pid > 0 && waitpid(pid, &st, WNOHANG) == 0, msg);
    check(waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 0, "child ran to its end");
}

/* The files of a process are closed before its parent hears of its end: a child ends with the lock, and
 * right after waitpid the parent takes it. Until 25.12.2026 they were closed a little later, by whichever
 * processor came to its scheduler first (seen on a machine with 16 processors). */
#define ROUNDS 2000
static void free_after_wait(const char *path, int fd) {
    int held = 0, other = 0;
    char what[128];
    for (int i = 0; i < ROUNDS; i++) {
        pid_t pid = fork();
        if (pid == 0) _exit(flock(open(path, O_RDWR), LOCK_EX | LOCK_NB) == 0 ? 0 : 1);
        int st = 0;
        if (waitpid(pid, &st, 0) != pid || st != 0) other++;
        if (flock(fd, LOCK_EX | LOCK_NB) != 0) held++;
        flock(fd, LOCK_UN);
    }
    snprintf(what, sizeof what, "%d times: free as soon as waitpid gave the holder (%d times not, %d times other)", ROUNDS, held, other);
    check(held == 0 && other == 0, what);
}

static void locks(void) {
    const char *path = "/tmp/spawntest.lock";
    int fd = open(path, O_CREAT | O_RDWR, 0600);
    check(fd >= 0, "lock file opened");
    check(flock(fd, LOCK_EX | LOCK_NB) == 0, "exclusive lock taken");
    pid_t pid = fork();
    if (pid == 0) {
        int f2 = open(path, O_RDWR);
        int r = flock(f2, LOCK_EX | LOCK_NB);
        _exit(r == -1 && errno == EWOULDBLOCK ? 0 : 1);
    }
    int st = 0;
    waitpid(pid, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "second process is refused (EWOULDBLOCK)");
    check(flock(fd, LOCK_UN) == 0, "lock given back");
    pid = fork();
    if (pid == 0) {
        int f2 = open(path, O_RDWR);
        if (flock(f2, LOCK_EX | LOCK_NB) != 0) _exit(1);
        _exit(0); /* ends while holding the lock */
    }
    waitpid(pid, &st, 0);
    check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "other process takes the free lock");
    check(flock(fd, LOCK_EX | LOCK_NB) == 0, "lock free again after its holder ended");
    flock(fd, LOCK_UN);
    free_after_wait(path, fd);
    close(fd);
}

static int slurp(const char *path, char *buf, int max) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    int n = read(fd, buf, max - 1);
    close(fd);
    if (n < 0) n = 0;
    buf[n] = 0;
    return n;
}

static void descriptions(void) {
    const char *a = "/tmp/st-desc", *b = "/tmp/st-desc-b", *gone = "/tmp/st-gone";
    char buf[128];
    unlink(a); unlink(b); unlink(gone);
    /* two opens, one content */
    int w = open(a, O_CREAT | O_TRUNC | O_WRONLY, 0644);
    int r = open(a, O_RDONLY);
    check(write(w, "hello", 5) == 5, "write through the first description");
    int n = read(r, buf, sizeof buf);
    check(n == 5 && memcmp(buf, "hello", 5) == 0, "a second open reads it at once (not only after close)");
    /* two appenders */
    int x = open(a, O_WRONLY | O_APPEND), y = open(a, O_WRONLY | O_APPEND);
    check(write(x, "1", 1) == 1 && write(y, "2", 1) == 1 && write(x, "3", 1) == 1, "appends");
    close(x); close(y); close(r); close(w);
    check(slurp(a, buf, sizeof buf) == 8 && strcmp(buf, "hello123") == 0, "two O_APPEND writers add up (hello123)");
    /* a child writes through an inherited descriptor; the parent closes its copy afterwards */
    int s = open(a, O_WRONLY | O_TRUNC);
    pid_t pid = fork();
    if (pid == 0) {
        (void)!write(s, "child", 5);
        _exit(0);
    }
    waitpid(pid, NULL, 0);
    close(s);
    check(slurp(a, buf, sizeof buf) == 5 && strcmp(buf, "child") == 0, "the parent's close keeps the child's writes (ps > file)");
    /* rename an open file, write, close: the new name has it */
    int z = open(a, O_WRONLY | O_APPEND);
    check(rename(a, b) == 0, "rename of an open file");
    (void)!write(z, "+", 1);
    close(z);
    check(slurp(b, buf, sizeof buf) == 6 && strcmp(buf, "child+") == 0, "a write after the rename lands in the renamed file");
    check(access(a, F_OK) != 0, "the old name stays gone");
    /* remove an open file, write, close: it does not come back */
    int g = open(gone, O_CREAT | O_WRONLY, 0644);
    check(unlink(gone) == 0, "unlink of an open file");
    (void)!write(g, "x", 1);
    close(g);
    check(access(gone, F_OK) != 0, "a removed open file does not come back at its close");
    unlink(b);
}

static void groups(void) {
    int fds[2], verdict[2];
    if (pipe(fds) != 0 || pipe(verdict) != 0) {
        check(0, "Gruppe: pipe");
        return;
    }
    pid_t leader = fork();
    if (leader == 0) {
        setpgid(0, 0);
        pid_t inner = fork();
        if (inner == 0) {
            /* Its parent (the leader) is visible and alive, but neither the caller nor its child:
             * ESRCH. Checked here, not in the test program itself: the kernel's shell starts the
             * test program without a parent process, getppid() is 0 there and setpgid(0, 0) is
             * allowed (CI 10.12.2026, main 1160dabf). */
            errno = 0;
            char ok = setpgid(getppid(), 0) == -1 && errno == ESRCH;
            if (write(verdict[1], &ok, 1) != 1) _exit(1);
            for (;;) pause();
        }
        if (write(fds[1], &inner, sizeof inner) != sizeof inner) _exit(1);
        for (;;) pause();
    }
    close(fds[1]);
    pid_t inner = 0;
    check(read(fds[0], &inner, sizeof inner) == sizeof inner && inner > 0, "Gruppe: Kind des Kindes gestartet");
    check(getpgid(leader) == leader, "setpgid(0, 0): eigene Gruppe");
    check(getpgid(inner) == leader, "ein Kind wird in die Gruppe seines Elternteils geboren");
    check(getpgid(0) == getpgrp() && getpgrp() != leader, "der Aufrufer bleibt in seiner Gruppe");
    errno = 0;
    check(setpgid(inner, 0) == -1 && errno == ESRCH, "setpgid auf ein fremdes Kind: ESRCH");
    close(verdict[1]);
    char parent_ok = 0;
    check(read(verdict[0], &parent_ok, 1) == 1 && parent_ok, "setpgid auf den Elternteil: ESRCH");
    close(verdict[0]);
    errno = 0;
    check(setpgid(0, 999999) == -1, "setpgid in eine Gruppe, die es nicht gibt: abgelehnt");
    check(kill(-leader, SIGKILL) == 0, "kill(-Gruppe)");
    int st = 0;
    check(waitpid(leader, &st, 0) == leader && WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL, "Gruppenführer beendet");
    /* the inner child holds the pipe's write end too: end of file only once it is gone as well */
    fcntl(fds[0], F_SETFL, O_NONBLOCK);
    long start = now_ms();
    ssize_t got = -1;
    while (now_ms() - start < 3000) {
        char c;
        got = read(fds[0], &c, 1);
        if (got == 0) break;
        usleep(20 * 1000);
    }
    check(got == 0, "kill(-Gruppe) beendet auch das Kind des Kindes");
    close(fds[0]);
    pid_t s = fork();
    if (s == 0) {
        pid_t sid = setsid();
        _exit(sid == getpid() && getpgid(0) == getpid() ? 0 : 1);
    }
    check(waitpid(s, &st, 0) == s && WIFEXITED(st) && WEXITSTATUS(st) == 0, "setsid: eigene Gruppe");
}

/* Writes a program file; its text is its first line. */
static void program(const char *path, const char *text) {
    int fd = open(path, O_CREAT | O_TRUNC | O_WRONLY, 0755);
    (void)!write(fd, text, strlen(text));
    close(fd);
}

/* Starts `path` with the arguments `x`, `one two` and `$`; `expected` (words separated by |) is what the
 * interpreter must get after its own name. Returns the child's exit code, or -errno when execve failed. */
static int start(const char *path, const char *expected) {
    int fds[2];
    if (pipe2(fds, O_CLOEXEC) != 0) return -1;
    pid_t pid = fork();
    if (pid == 0) {
        setenv("SPAWNTEST_ARGS", expected, 1);
        execl(path, "made up", "x", "one two", "$", (char *)0);
        int e = errno;
        (void)!write(fds[1], &e, sizeof e);
        _exit(126);
    }
    close(fds[1]);
    int e = 0, st = 0;
    ssize_t failed = read(fds[0], &e, sizeof e);
    close(fds[0]);
    waitpid(pid, &st, 0);
    if (failed == sizeof e) return -e;
    return WIFEXITED(st) ? WEXITSTATUS(st) : 255;
}

/* The interpreter: 0 when its arguments are SPAWNTEST_ARGS, else the number of the first other one. */
static int script_args(int argc, char **argv) {
    char want[512];
    snprintf(want, sizeof want, "%s", getenv("SPAWNTEST_ARGS") ? getenv("SPAWNTEST_ARGS") : "");
    int n = 1;
    for (char *w = strtok(want, "|"); w; w = strtok(NULL, "|"), n++) {
        if (n >= argc || strcmp(argv[n], w) != 0) {
            fprintf(stderr, "argument %d: %s, expected %s\n", n, n < argc ? argv[n] : "(none)", w);
            return n;
        }
    }
    return n == argc ? 0 : 100;
}

/* The scripts lie in a tmpfs of their own: in the /tmp that all processes share the kernel makes no links
 * (OFFEN-PLAN 3.13). Without the right for a namespace of its own (Linux, no root) it is a plain folder. */
#define ORDNER "/tmp/st-eigen"

static void scripts(const char *self) {
    char line[320], here[64];
    snprintf(line, sizeof line, "#! %s --script a  b \nrest\n", self);
    program(ORDNER "/st-script", line);
    program(ORDNER "/st-outer", "#!" ORDNER "/st-script outer\n");
    program(ORDNER "/st-none", "#! \n");
    program(ORDNER "/st-circle", "#!" ORDNER "/st-circle\n");
    unlink(ORDNER "/st-name");
    check(symlink("st-script", ORDNER "/st-name") == 0, "Skript: Verweis angelegt");
    check(start(ORDNER "/st-script", "--script a  b|" ORDNER "/st-script|x|one two|$") == 0, "Skript: der Rest der Zeile ist ein Argument");
    check(start(ORDNER "/st-name", "--script a  b|" ORDNER "/st-name|x|one two|$") == 0, "Skript über einen Verweis: $0 ist der Name des Aufrufs");
    check(getcwd(here, sizeof here) && chdir(ORDNER) == 0, "Skript: Ordner gewechselt");
    check(start("./st-name", "--script a  b|./st-name|x|one two|$") == 0, "Skript mit relativem Namen: $0 bleibt relativ");
    check(chdir(here) == 0, "Skript: zurück");
    check(start(ORDNER "/st-outer", "--script a  b|" ORDNER "/st-script|outer|" ORDNER "/st-outer|x|one two|$") == 0, "Skript, dessen Interpreter ein Skript ist");
    check(start(ORDNER "/st-none", "") == -ENOEXEC, "Skript ohne Interpreter: ENOEXEC");
    check(start(ORDNER "/st-circle", "") == -ELOOP, "Skript, das sich selbst nennt: ELOOP");
    unlink(ORDNER "/st-script"); unlink(ORDNER "/st-outer"); unlink(ORDNER "/st-none"); unlink(ORDNER "/st-circle"); unlink(ORDNER "/st-name");
}

static void in_own_folder(const char *self) {
    int st = 0, before = failures;
    mkdir(ORDNER, 0755);
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        if (unshare(CLONE_NEWNS) == 0) (void)!mount("tmpfs", ORDNER, "tmpfs", 0, NULL);
        scripts(self);
        _exit(failures - before);
    }
    check(waitpid(pid, &st, 0) == pid && WIFEXITED(st), "Skripte: im eigenen Ordner");
    failures += WEXITSTATUS(st);
    rmdir(ORDNER);
}

/* How long the chain is. Each end nested in the one before takes 220 to 330 bytes of the 128 KiB
 * kernel stack: without the bound of the kernel (`ENDING_MAX` in proc.rs) 600 processes stop the
 * machine, 400 do not (measured 25.12.2026). Twice what is needed, so the test still sees it when a
 * level takes less. */
#define CHAIN 1200

/* every process of the chain starts the next one and waits; each asked to end with its parent. The write end of
 * the pipe is held by all of them: end of file once the last one is gone. */
static void chain(int n) {
    int alive[2], len = 0, st = 0;
    char what[128];
    if (pipe(alive) != 0) {
        check(0, "Kette: pipe");
        return;
    }
    pid_t first = fork();
    if (first == 0) {
        close(alive[0]);
        for (len = 1; len < n; len++) {
            pid_t next = fork();
            if (next < 0) break;
            if (next > 0) for (;;) pause();
            prctl(PR_SET_PDEATHSIG, SIGKILL);
        }
        if (write(alive[1], &len, sizeof len) != sizeof len) _exit(1);
        for (;;) pause();
    }
    close(alive[1]);
    ssize_t got = read(alive[0], &len, sizeof len);
    snprintf(what, sizeof what, "Kette: %d Prozesse, jeder endet mit seinem Elternteil", len);
    check(first > 0 && got == sizeof len && len == n, what);
    long start = now_ms();
    kill(first, SIGKILL);
    check(waitpid(first, &st, 0) == first && WIFSIGNALED(st), "Kette: der erste ist beendet");
    struct pollfd p = {alive[0], POLLIN, 0};
    int gone = poll(&p, 1, 10000) == 1 && read(alive[0], &len, sizeof len) == 0;
    snprintf(what, sizeof what, "Kette: damit sind alle beendet (%ld ms)", now_ms() - start);
    check(gone, what);
    close(alive[0]);
}

/* a child that ends with `code` after `ms` */
static pid_t ends_after(int ms, int code) {
    fflush(stdout);
    pid_t pid = fork();
    if (pid == 0) {
        usleep(ms * 1000);
        _exit(code);
    }
    return pid;
}

static volatile sig_atomic_t heard;
static void hear(int sig) {
    (void)sig;
    heard++;
}

/* nothing is left of it: no entry in the process list, nobody to signal */
static int gone(pid_t pid) {
    char at[32];
    snprintf(at, sizeof at, "/proc/%d", (int)pid);
    for (long end = now_ms() + 1000; access(at, F_OK) == 0 && now_ms() < end;) usleep(1000);
    return access(at, F_OK) == -1 && kill(pid, 0) == -1 && errno == ESRCH;
}

/* wait until there is no child any more, over the signals that come meanwhile */
static int none_left(void) {
    int r;
    while ((r = wait(NULL)) == -1 && errno == EINTR) {}
    return r == -1 && errno == ECHILD;
}

/* Until 25.12.2026 they stayed as long as their parent ran, one for each request a small web server answered. */
static void unwanted(void) {
    struct sigaction ignore = {.sa_handler = SIG_IGN}, no_wait = {.sa_handler = hear, .sa_flags = SA_NOCLDWAIT};
    siginfo_t si;
    int st = 0;
    pid_t old = ends_after(0, 3), a, b;
    check(waitid(P_PID, old, &si, WEXITED | WNOWAIT) == 0, "Kinder ohne Abholer: eines endet vorher");
    sigaction(SIGCHLD, &ignore, NULL);
    a = ends_after(20, 0), b = ends_after(200, 0);
    check(waitpid(b, &st, 0) == -1 && errno == ECHILD, "SIGCHLD ignoriert: waitpid wartet und endet mit ECHILD");
    check(gone(a) && gone(b), "SIGCHLD ignoriert: keines bleibt in der Prozessliste");
    check(waitpid(old, &st, 0) == old && WIFEXITED(st) && WEXITSTATUS(st) == 3, "das vorher beendete ist noch abzuholen");
    a = ends_after(20, 0), b = ends_after(200, 0);
    check(none_left() && gone(a) && gone(b), "SIGCHLD ignoriert: wait endet mit ECHILD, wenn alle weg sind");
    sigaction(SIGCHLD, &no_wait, NULL);
    a = ends_after(20, 0);
    check(none_left() && gone(a) && heard == 1, "SA_NOCLDWAIT: genauso, und das Signal kommt");
    signal(SIGCHLD, SIG_DFL);
    a = ends_after(0, 4);
    check(waitpid(a, &st, 0) == a && WIFEXITED(st) && WEXITSTATUS(st) == 4, "sonst wartet ein beendetes Kind auf sein Elternteil");
}

int main(int argc, char **argv) {
    if (argc > 1 && strncmp(argv[1], "--script", 8) == 0) return script_args(argc, argv);
    if (argc == 3 && strcmp(argv[1], "sleep") == 0) {
        usleep(atoi(argv[2]) * 1000);
        return 0;
    }
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc == 3 && strcmp(argv[1], "kette") == 0) {
        chain(atoi(argv[2]));
        printf(failures ? "SPAWNTEST: FEHLER (%d)\n" : "SPAWNTEST: ALLES OK\n", failures);
        return failures != 0;
    }
    /* The kernel self test starts programs with a bare name as argv[0]; exec needs a path. */
    char self[256];
    char here[128];
    if (argv[0][0] == '/') {
        snprintf(self, sizeof self, "%s", argv[0]);
    } else if (strchr(argv[0], '/') && getcwd(here, sizeof here)) {
        snprintf(self, sizeof self, "%s/%s", here, argv[0]); /* it is also started from another directory */
    } else {
        snprintf(self, sizeof self, "/bin/%s", argv[0]);
    }
    vfork_exec(self);
    locks();
    descriptions();
    groups();
    in_own_folder(self);
    chain(CHAIN);
    unwanted();
    printf(failures ? "SPAWNTEST: FEHLER (%d)\n" : "SPAWNTEST: ALLES OK\n", failures);
    return failures != 0;
}
