// fdtest, part 11: files the kernel makes when somebody asks (/proc). Every open has bytes of its own moment, also while
// somebody else has the file open, and a read from the start makes them anew (top, vmstat and free keep /proc/stat and
// /proc/meminfo open and read them from the start every second); /proc/self is whoever opened it. Until 2026-12-25 all
// opens shared the bytes of the first one: two programs that read /proc/self/stat at the same time both got the first one's.
// On the Ultar kernel its log tells of new lines: poll with POLLPRI on /proc/ultar/protokoll waits for the next one.
#define _GNU_SOURCE
#include "fdtest.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define LOG "/proc/ultar/protokoll"

static long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void pause_ms(long ms) {
    struct timespec t = {ms / 1000, ms % 1000 * 1000000};
    while (nanosleep(&t, &t) != 0 && errno == EINTR) {}
}

// the number a file begins with (pid of /proc/self/stat, seconds of /proc/uptime); -1: nothing read
static double number(int fd) {
    char b[256] = "";
    ssize_t n = read(fd, b, sizeof b - 1);
    return n > 0 ? atof(b) : -1;
}

static void own_bytes(void) {
    int first = open("/proc/uptime", O_RDONLY), idle = open("/proc/uptime", O_RDONLY);
    double a = number(first);
    pause_ms(150);
    int second = open("/proc/uptime", O_RDONLY);
    double b = number(second);
    check(a > 0 && b > a, "a second open of /proc/uptime while the first is open: its own, later time");
    check(number(first) == -1, "at the end of its bytes nothing follows");
    double c = lseek(first, 0, SEEK_SET) == 0 ? number(first) : -1;
    check(c > a && c >= b, "read from the start again: made anew");
    pause_ms(150);
    char t[64] = "";
    check(pread(first, t, sizeof t - 1, 0) > 0 && atof(t) > c, "pread at 0 as well");
    check(number(idle) > 0, "a descriptor nobody read until now gives its bytes");
    close(first), close(second), close(idle);
}

static void self_is_the_opener(void) {
    int mine = open("/proc/self/stat", O_RDONLY);
    check((pid_t)number(mine) == getpid(), "/proc/self/stat: the own number");
    pid_t child = fork();
    if (child == 0) {
        int own = open("/proc/self/stat", O_RDONLY);
        int r = (pid_t)number(own) == getpid() ? 0 : 1;
        // the descriptor of the parent stays the parent's, also when the child reads it from the start
        r |= lseek(mine, 0, SEEK_SET) == 0 && (pid_t)number(mine) == getppid() ? 0 : 2;
        _exit(r);
    }
    int st = -1;
    waitpid(child, &st, 0);
    check(WIFEXITED(st) && !(WEXITSTATUS(st) & 1), "a child that opens it while the parent has it open: the child's");
    check(WIFEXITED(st) && !(WEXITSTATUS(st) & 2), "the parent's descriptor in the child: the parent's");
    close(mine);
}

// the kernel says a line for every program it cannot load
static void a_line(const char *path) {
    if (fork() == 0) {
        execl(path, path, (char *)NULL);
        _exit(0);
    }
    wait(NULL);
}

static void log_tells(void) {
    int fd = open(LOG, O_RDONLY);
    if (fd < 0) return (void)printf("ok     (no log of the Ultar kernel here)\n");
    static const unsigned char broken[64] = {0x7f, 'E', 'L', 'F', 2, 1, 1};
    static char text[70000];
    char path[64];
    snprintf(path, sizeof path, "/tmp/zeile-%d", (int)getpid());
    int f = open(path, O_CREAT | O_WRONLY | O_TRUNC, 0755);
    check(f >= 0 && write(f, broken, sizeof broken) == sizeof broken && close(f) == 0, "a program the kernel cannot load");
    struct pollfd p = {fd, POLLPRI, 0};
    // (other lines may come at any time: it is quiet when it was once)
    int quiet = 0;
    for (int i = 0; i < 20 && !quiet; i++) quiet = pread(fd, text, sizeof text, 0) > 0 && poll(&p, 1, 100) == 0;
    check(quiet, "poll with POLLPRI on the read log of the kernel waits");
    long begin = now_ms();
    pid_t child = fork();
    if (child == 0) {
        pause_ms(300);
        a_line(path);
        _exit(0);
    }
    int r = poll(&p, 1, 8000);
    long took = now_ms() - begin;
    waitpid(child, NULL, 0);
    check(r == 1 && p.revents == POLLPRI && took < 800, "a new line ends the wait at once");
    ssize_t n = pread(fd, text, sizeof text - 1, 0);
    text[n > 0 ? n : 0] = 0;
    check(strstr(text, path) != NULL, "and stands in what is read then");
    p.events = POLLIN;
    check(poll(&p, 1, 0) == 1 && p.revents == POLLIN, "readable as every file");
    unlink(path);
    close(fd);
}

void made_files(void) {
    own_bytes();
    self_is_the_opener();
    log_tells();
}
