/* halttest, part 5: the terminal stops programs. A small shell on a pseudo-terminal of its own puts groups into the
 * foreground and hears of them; then busybox `ash`, as a person uses it: ^Z, `jobs`, `bg`, `fg`, ^C. */
#define _GNU_SOURCE
#include "halttest.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

/* What the terminal said; up to `heard` it was asked for already, the last time from `before` on. */
static char said[16384];
static size_t got, heard, before;
/* The name of the terminal's own end. */
static char name[64];

/* Starts a program on a new terminal it leads the session of; `*master`: the other end. */
static pid_t on_terminal(int *master, void (*body)(void)) {
    int m = posix_openpt(O_RDWR | O_NOCTTY);
    if (m < 0 || grantpt(m) != 0 || unlockpt(m) != 0) return -1;
    got = heard = before = said[0] = 0;
    snprintf(name, sizeof name, "%s", ptsname(m));
    pid_t pid = fork();
    if (pid == 0) {
        setsid();
        int s = open(name, O_RDWR);
        ioctl(s, TIOCSCTTY, 0);
        for (int i = 0; i < 3; i++) dup2(s, i);
        if (s > 2) close(s);
        close(m);
        body();
        _exit(0);
    }
    *master = m;
    return pid;
}

/* Waits at most `ms` for the terminal to say `word` (after what was heard last). */
static int hears(int master, const char *word, long ms) {
    for (long end = now_ms() + ms;;) {
        char *at = strstr(said + heard, word);
        if (at) {
            before = heard;
            heard = at - said + strlen(word);
            return 1;
        }
        struct pollfd p = {.fd = master, .events = POLLIN};
        if (now_ms() >= end || got == sizeof said - 1) return 0;
        if (poll(&p, 1, 50) <= 0) continue;
        ssize_t k = read(master, said + got, sizeof said - 1 - got);
        if (k <= 0) return 0;
        said[got += k] = 0;
    }
}

/* Whether it said `word` before what was heard last. */
static int first(const char *word) {
    return memmem(said + before, heard - before, word, strlen(word)) != NULL;
}

static void types(int master, const char *text) {
    if (write(master, text, strlen(text)) < 0) check(0, "typing");
}

/* ---------------------------------------------------------------- a small shell */

/* Runs `body` in a group of its own, in the foreground or not. */
static pid_t job(void (*body)(void), int front) {
    pid_t pid = fork();
    if (pid == 0) {
        setpgid(0, 0);
        if (front) tcsetpgrp(0, getpid());
        signal(SIGTTOU, SIG_DFL);
        body();
        _exit(0);
    }
    setpgid(pid, pid);
    if (front) tcsetpgrp(0, pid);
    return pid;
}

static void sits(void) {
    printf("sitting\n");
    fflush(stdout);
    for (;;) pause();
}

static void reads_a_line(void) {
    char line[64] = "";
    ssize_t n = read(0, line, sizeof line - 1);
    printf("read %zd %s\n", n, n > 0 ? strtok(line, "\n") : strerror(errno));
    fflush(stdout);
}

static void reads_without_sigttin(void) {
    signal(SIGTTIN, SIG_IGN);
    char c;
    printf("ignored: %s\n", read(0, &c, 1) == -1 && errno == EIO ? "EIO" : "other");
    fflush(stdout);
}

static void changes_the_terminal(void) {
    struct termios t;
    tcgetattr(0, &t);
    t.c_lflag &= ~(ICANON | ECHO);
    tcsetattr(0, TCSANOW, &t);
}

/* What the small shell says of each step; the test reads it at the master end. */
static void step(const char *what, int ok) {
    printf("%s:%s\n", what, ok ? "yes" : "no");
    fflush(stdout);
}

static void small_shell(void) {
    signal(SIGTTOU, SIG_IGN);
    step("own", tcgetpgrp(0) == getpgrp() && tcgetsid(0) == getpid() && getsid(0) == getpid());
    int tty = open("/dev/tty", O_RDWR);
    step("tty", tty >= 0 && tcgetsid(tty) == getpid() && tcgetpgrp(tty) == getpgrp());
    close(tty);
    step("name", ttyname(0) != NULL && strcmp(ttyname(0), name) == 0);
    pid_t pid = job(sits, 1);
    int st = news(pid, WUNTRACED, 5000);
    /* (asking for the terminal once more changes nothing) */
    step("ctrl-z", stopped(st, SIGTSTP) && ioctl(0, TIOCSCTTY, 0) == 0 && tcgetpgrp(0) == pid);
    tcsetpgrp(0, getpgrp());
    kill(-pid, SIGKILL);
    waitpid(pid, NULL, 0);

    pid = job(reads_a_line, 0);
    step("read", stopped(news(pid, WUNTRACED, 5000), SIGTTIN));
    tcsetpgrp(0, pid);
    kill(-pid, SIGCONT);
    waitpid(pid, NULL, 0);
    tcsetpgrp(0, getpgrp());

    pid = job(reads_without_sigttin, 0);
    waitpid(pid, NULL, 0);

    struct termios t;
    pid = job(changes_the_terminal, 0);
    st = news(pid, WUNTRACED, 5000);
    step("change", stopped(st, SIGTTOU) && tcgetattr(0, &t) == 0 && t.c_lflag & ICANON);
    kill(-pid, SIGKILL);
    waitpid(pid, NULL, 0);
    step("shell", 1);
}

void terminal_checks(void) {
    int m, other = posix_openpt(O_RDWR | O_NOCTTY); /* (its terminal is not the only one) */
    pid_t pid = on_terminal(&m, small_shell);
    if (pid < 0) return check(0, "a terminal (/dev/ptmx)");
    check(hears(m, "own:yes", 5000), "terminal: the shell's group and session are its own");
    check(hears(m, "tty:yes", 5000), "/dev/tty is the terminal of its session");
    check(hears(m, "name:yes", 5000), "ttyname names it");
    check(hears(m, "sitting", 5000), "a job in the foreground");
    types(m, "\x1a");
    check(hears(m, "ctrl-z:yes", 6000), "^Z stops it (SIGTSTP), the shell hears of it");
    check(hears(m, "read:yes", 6000), "a job in the background that reads is stopped (SIGTTIN)");
    types(m, "hello\n");
    check(hears(m, "read 6 hello", 5000), "in the foreground it reads on");
    check(hears(m, "ignored: EIO", 5000), "one that ignores SIGTTIN gets EIO");
    check(hears(m, "change:yes", 6000), "one that changes the terminal is stopped before it does (SIGTTOU)");
    check(hears(m, "shell:yes", 5000), "the shell ends");
    waitpid(pid, NULL, 0);
    close(m);
    close(other);
}

/* ---------------------------------------------------------------- busybox ash */

/* Where busybox may be; its shell has a `sleep` of its own, so the tests name the program. */
static const char *BOXES[] = {"/bin/busybox", "/usr/bin/busybox", "/boot/efi/bin/busybox"};
static const char *box;

static void ash(void) {
    setenv("PS1", "prompt> ", 1);
    setenv("TERM", "dumb", 1);
    unsetenv("ENV");
    execl(box, "sh", "-i", (char *)0);
}

void shell_checks(void) {
    int m;
    char line[64];
    for (int i = 0; i < 3 && !box; i++) box = access(BOXES[i], X_OK) == 0 ? BOXES[i] : NULL;
    if (!box) {
        printf("       (no busybox here: its shell is not tried)\n");
        return;
    }
    pid_t pid = on_terminal(&m, ash);
    int up = pid > 0 && hears(m, "prompt> ", 5000);
    check(up && !first("job control"), "busybox sh on a terminal, with job control");
    snprintf(line, sizeof line, "%s sleep 100\n", box);
    types(m, line);
    nap_ms(500);
    types(m, "\x1a");
    check(hears(m, "Stopped", 5000), "^Z: sleep is stopped, the shell is there again");
    types(m, "bg; jobs\n");
    check(hears(m, "Running", 5000), "bg: it goes on in the background");
    types(m, "fg\n");
    nap_ms(500);
    types(m, "\x03");
    types(m, "echo over$((40+2))\n");
    check(hears(m, "over42", 5000), "fg and ^C: it ends, the shell is there again");
    types(m, "jobs; echo none$((40+2)); exit\n");
    check(hears(m, "none42", 5000) && !first("Running") && !first("Stopped"), "no job is left");
    int st = news(pid, 0, 5000);
    check(st != -1 && WIFEXITED(st), "the shell ends");
    if (st == -1) kill(pid, SIGKILL), waitpid(pid, NULL, 0);
    close(m);
}
