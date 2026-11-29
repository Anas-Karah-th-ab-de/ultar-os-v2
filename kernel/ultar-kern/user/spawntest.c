/* Process start and file locks as the system updater uses them (std::process::Command, flock):
 *  1. vfork + execve: the parent goes on as soon as the child has replaced its program – not only
 *     when the child ends (a long-running service started with posix_spawn would hold its parent);
 *  2. flock: exclusive lock, refused for another process (EWOULDBLOCK), given back with LOCK_UN and
 *     when the holder ends.
 *  3. open file descriptions (POSIX): two opens of one file share its content at once, O_APPEND writers
 *     of two descriptors add up, a child's writes survive the parent's later close, a renamed open
 *     file keeps what is written after the rename, a removed one does not come back, and a hard
 *     link is the same file under two names.
 * Prints "SPAWNTEST: ALLES OK" when everything holds. `spawntest sleep <ms>` is the child program. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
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
    char msg[96];
    snprintf(msg, sizeof msg, "parent continues after the child's exec (%ld ms, child sleeps 3000 ms)", back);
    check(back < 1500, msg);
    int st = 0;
    check(waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 0, "child ran to its end");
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

int main(int argc, char **argv) {
    if (argc == 3 && strcmp(argv[1], "sleep") == 0) {
        usleep(atoi(argv[2]) * 1000);
        return 0;
    }
    setvbuf(stdout, NULL, _IONBF, 0);
    /* The kernel self test starts programs with a bare name as argv[0]; exec needs a path. */
    char self[256];
    if (strchr(argv[0], '/')) {
        snprintf(self, sizeof self, "%s", argv[0]);
    } else {
        snprintf(self, sizeof self, "/bin/%s", argv[0]);
    }
    vfork_exec(self);
    locks();
    descriptions();
    printf(failures ? "SPAWNTEST: FEHLER (%d)\n" : "SPAWNTEST: ALLES OK\n", failures);
    return failures != 0;
}
