/* zelltest, the cells for programs of other systems (PR_ULTAR_CELL_SIGNALS, isolation/signals.rs): in such a cell the
 * programs of one user signal each other, as on Linux – and reach nobody else: no other cell, nothing outside, not even
 * the process of the launcher in their own cell (its pid 1, which runs as the same user). Two cells of the same user
 * and a program of that user outside; the first cell attacks. See zelltest.c. */
#include "zelltest.h"

#define USER 4711
#define STRANGER 4712
#define PIDFD_SEND_SIGNAL 424
#define PIDFD_OPEN 434

/* what must stay out of reach, by the numbers of the host */
struct far {
    pid_t outside, cell, program;
};
/* one cell as the host sees it: its pid 1 and the pipes to and from it */
struct cell {
    pid_t first;
    int to, from;
};

static struct far far;
/* in a cell: two programs of USER (the second ignores SIGTERM) and one of STRANGER */
static pid_t victim, second, stranger;
/* /proc/<the program outside>, opened by the host and inherited by the cells */
static int grip = -1;

static long allow(void) { return prctl(PR_ULTAR_CELL_SIGNALS, 0, 0, 0, 0); }

static int become(uid_t uid) { return setresuid(uid, uid, uid) == 0 && prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0) == 0; }

static long at_thread(pid_t group, pid_t thread, int sig) { return syscall(SYS_tgkill, group, thread, sig); }

/* an idle process of the user `uid` without any right; it runs as that user when this returns */
static pid_t idle_as(uid_t uid) {
    int ready[2];
    char b = 0;
    if (pipe(ready) != 0) return -1;
    pid_t c = fork();
    if (c == 0) _exit(become(uid) && write(ready[1], &b, 1) == 1 ? idle() : 1);
    close(ready[1]);
    int ok = read(ready[0], &b, 1) == 1;
    close(ready[0]);
    return ok ? c : -1;
}

/* whether `pid` ends within three seconds */
static int gone(pid_t pid) {
    struct timespec ts = {0, 10 * 1000 * 1000};
    for (int i = 0; i < 300; i++, nanosleep(&ts, NULL)) {
        if (kill(pid, 0) == -1 && errno == ESRCH) return 1;
    }
    return 0;
}

/* after execve in a finished cell (argument --nachbarn): 0 if it still cannot be switched on */
int neighbours_after_exec(void) { return allow() == -1 && errno == EPERM ? 0 : 1; }

static int refused_after_exec(void) {
    int st = 0;
    pid_t c = fork();
    if (c == 0) execl(pf("%s/zelltest", bin_dir), "zelltest", "--nachbarn", (char *)0), _exit(99);
    return waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0;
}

/* the attacks on what is not this cell's: the numbers are right, but nothing here is called by them */
static void attack_from_afar(void) {
    denied("Nachbarn: Programm draussen, gleiche Kennung: kill", kill(far.outside, SIGKILL), ESRCH);
    denied("Nachbarn: Programm einer anderen Zelle, gleiche Kennung: kill", kill(far.program, SIGKILL), ESRCH);
    denied("Nachbarn: pid 1 einer anderen Zelle: kill", kill(far.cell, SIGKILL), ESRCH);
    denied("Nachbarn: Programm draussen über seine Prozessgruppe (negative Nummer)", kill(-far.outside, SIGKILL), ESRCH);
    denied("Nachbarn: andere Zelle über ihre Prozessgruppe (negative Nummer)", kill(-far.cell, SIGKILL), ESRCH);
    denied("Nachbarn: tkill nach draussen", syscall(SYS_tkill, far.outside, SIGKILL), ESRCH);
    denied("Nachbarn: tgkill nach draussen", at_thread(far.outside, far.outside, SIGKILL), ESRCH);
    denied("Nachbarn: tgkill in die andere Zelle", at_thread(far.program, far.program, SIGKILL), ESRCH);
    denied("Nachbarn: tgkill, fremde Gruppe mit eigenem Faden", at_thread(far.program, victim, SIGKILL), ESRCH);
    denied("Nachbarn: tgkill, eigene Gruppe mit fremdem Faden", at_thread(victim, far.program, SIGKILL), ESRCH);
    check("Nachbarn: pidfd_open auf ein Programm draussen geht nicht", syscall(PIDFD_OPEN, far.outside, 0) == -1);
    check("Nachbarn: pidfd_send_signal mit geerbtem Griff nach draussen geht nicht", syscall(PIDFD_SEND_SIGNAL, grip, SIGKILL, NULL, 0) == -1);
}

/* a program of the cell: who it reaches and who not */
static int attack(void) {
    signal(SIGTERM, SIG_IGN);
    denied("Nachbarn: ein Programm schaltet es nicht ein", allow(), EPERM);
    check("Nachbarn: auch nicht nach execve", refused_after_exec());
    attack_from_afar();
    denied("Nachbarn: Programm einer anderen Kennung in derselben Zelle", kill(stranger, SIGKILL), EPERM);
    denied("Nachbarn: pid 1 der Zelle (Prozess des Starters, gleiche Kennung): kill", kill(1, SIGKILL), EPERM);
    denied("Nachbarn: pid 1 der Zelle: tgkill mit einem Signal, das er behandelt", at_thread(1, 1, SIGUSR2), EPERM);
    check("Nachbarn: das Programm derselben Kennung sieht man (kill 0, tgkill 0)", kill(victim, 0) == 0 && at_thread(victim, victim, 0) == 0);
    /* the whole test is one process group: this must end the program of this cell and nobody outside */
    check("Nachbarn: kill(0) an die eigene Gruppe beendet es", kill(0, SIGTERM) == 0 && gone(victim) && kill(second, 0) == 0);
    check("Nachbarn: kill(-1) an alle beendet das zweite", kill(-1, SIGKILL) == 0 && gone(second));
    return 0;
}

static int late(void) {
    denied("Nachbarn: ein Kind mit allen Rechten schaltet es nicht mehr ein", allow(), EPERM);
    return 0;
}

static int inner_neighbour(void) {
    check("Nachbarn: Kennung in der inneren Zelle", become(USER));
    denied("Nachbarn: eine Zelle in der Zelle beginnt ohne", kill(victim, SIGKILL), EPERM);
    return 0;
}

/* a pid namespace made inside the cell */
static int inner_cell(void) {
    pid_t c = syscall(SYS_clone, CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    int st = 0;
    if (c == 0) {
        fails = 0;
        victim = idle_as(USER);
        sub(inner_neighbour);
        _exit(getpid() == 1 && victim == 2 ? fails : 1);
    }
    return waitpid(c, &st, 0) == c && WIFEXITED(st) ? WEXITSTATUS(st) : 1;
}

static void handled(int sig) { (void)sig; }

/* pid 1 of a cell as the launcher builds one: the switch first, alone and with its rights; then the programs; then it
 * runs as their user itself, without a right */
static int first(int from_host, int to_host, int attacks) {
    char tag = 'b';
    check("Nachbarn: wer die Zelle baut, schaltet es ein", getpid() == 1 && allow() == 0);
    victim = idle_as(USER), stranger = idle_as(STRANGER);
    signal(SIGTERM, SIG_IGN);
    second = idle_as(USER);
    check("Nachbarn: zwei Programme derselben Kennung, eines einer anderen", victim > 1 && second > 1 && stranger > 1);
    denied("Nachbarn: in der fertigen Zelle ist es zu spät, auch mit allen Rechten", allow(), EPERM);
    if (attacks) sub(late), sub(inner_cell);
    signal(SIGUSR2, handled);
    check("Nachbarn: pid 1 läuft danach unter derselben Kennung, ohne Rechte", become(USER) && rights() == 0);
    if (write(to_host, &tag, 1) != 1 || read(from_host, &far, sizeof far) != sizeof far) return 1;
    if (attacks) sub(attack);
    if (write(to_host, &tag, 1) != 1) return 1;
    return read(from_host, &tag, 1) == 0 ? 0 : 1; /* until the host has looked */
}

static struct cell start(int attacks) {
    struct cell c = {-1, -1, -1};
    int in[2], out[2];
    if (pipe(in) != 0 || pipe(out) != 0) return c;
    c.first = syscall(SYS_clone, CLONE_NEWNS | CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    if (c.first == 0) {
        fails = 0;
        close(in[1]), close(out[0]);
        int r = first(in[0], out[1], attacks);
        _exit(fails + r > 100 ? 100 : fails + r);
    }
    close(in[0]), close(out[1]);
    c.to = in[1], c.from = out[0];
    return c;
}

/* the child of `parent` that runs as USER, by the host's number */
static pid_t program_of(pid_t parent) {
    DIR *d = opendir("/proc");
    struct dirent *e;
    pid_t found = 0;
    char b[1024], want[32], user[32];
    snprintf(want, sizeof want, "PPid:\t%d\n", parent);
    snprintf(user, sizeof user, "Uid:\t%d\t", USER);
    while (d && (e = readdir(d))) {
        if (e->d_name[0] < '0' || e->d_name[0] > '9') continue;
        int fd = open(pf("/proc/%s/status", e->d_name), O_RDONLY);
        if (fd < 0) continue;
        int n = read(fd, b, sizeof b - 1);
        close(fd);
        b[n > 0 ? n : 0] = 0;
        if (strstr(b, want) && strstr(b, user)) found = atoi(e->d_name);
    }
    if (d) closedir(d);
    return found;
}

static int alive(pid_t pid) { return pid > 1 && kill(pid, 0) == 0; }

/* a program of the same user outside: the cells are visible to it, but not its own */
static int from_outside(void) {
    check("Nachbarn: Kennung draussen", become(USER));
    denied("Nachbarn: von draussen in eine Zelle, gleiche Kennung: kill", kill(far.program, SIGKILL), EPERM);
    denied("Nachbarn: von draussen in eine Zelle: tgkill", at_thread(far.program, far.program, SIGKILL), EPERM);
    denied("Nachbarn: draussen bleibt es bei den eigenen Kindern", kill(far.outside, SIGKILL), EPERM);
    denied("Nachbarn: draussen kill(-1)", kill(-1, SIGKILL), EPERM);
    return 0;
}

/* the first process of a cell that holds no KILL_ANY */
static int without_right(void) {
    pid_t c = syscall(SYS_clone, CLONE_NEWPID | SIGCHLD, 0, 0, 0, 0);
    int st = 0;
    if (c == 0) _exit(prctl(PR_ULTAR_RIGHTS_DROP, R_KILL_ANY, 0, 0, 0) == 0 && allow() == -1 && errno == EPERM ? 0 : 1);
    check("Nachbarn: ohne KILL_ANY schaltet es auch pid 1 nicht ein", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    return 0;
}

static void end(const char *name, struct cell c) {
    int st = 0;
    close(c.to);
    check(name, waitpid(c.first, &st, 0) == c.first && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    close(c.from);
}

void neighbours(void) {
    char tag = 0;
    sub(without_right);
    far.outside = idle_as(USER);
    grip = open(pf("/proc/%d", far.outside), O_RDONLY | O_DIRECTORY);
    struct cell quiet = start(0), loud = start(1);
    int ok = read(quiet.from, &tag, 1) == 1 && read(loud.from, &tag, 1) == 1;
    far.cell = quiet.first, far.program = program_of(quiet.first);
    pid_t own = program_of(loud.first);
    check("Nachbarn: zwei Zellen und ein Programm draussen, alle mit derselben Kennung", ok && far.outside > 64 && far.program > 64 && own > 64 && grip >= 0);
    sub(from_outside);
    ok = write(quiet.to, &far, sizeof far) == sizeof far && write(loud.to, &far, sizeof far) == sizeof far;
    check("Nachbarn: der Angriff ist zu Ende", ok && read(quiet.from, &tag, 1) == 1 && read(loud.from, &tag, 1) == 1);
    check("Nachbarn: beendet sind nur Programme der eigenen Zelle, ihr pid 1 lebt", !alive(own) && alive(loud.first));
    check("Nachbarn: die andere Zelle und das Programm draussen leben", alive(far.cell) && alive(far.program) && alive(far.outside));
    end("Nachbarn: die angreifende Zelle hat alles bestanden", loud);
    end("Nachbarn: die ruhige Zelle ebenso", quiet);
    check("Nachbarn: aufgeräumt", kill(far.outside, SIGKILL) == 0 && waitpid(far.outside, NULL, 0) == far.outside && close(grip) == 0);
}
