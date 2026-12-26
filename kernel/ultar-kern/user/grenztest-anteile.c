/* grenztest, section "anteile" (OFFEN-PLAN 7.7): how a busy machine is divided (`cpu.weight`), how much
 * processor time a group gets at most (`cpu.max`), and slowing down instead of ending (`memory.high`). */
#include "grenztest.h"
#include <sys/time.h>

#define G CG "/apps/grenz-anteil"
#define GA G "/a"
#define GB G "/b"

static long cpus(void) {
    cpu_set_t s;
    return sched_getaffinity(0, sizeof s, &s) == 0 ? CPU_COUNT(&s) : 1;
}

/* starts `n` children that only compute in `group`; returns once all of them are in it */
static int busy(const char *group, int n, pid_t *kids) {
    long before = num_at(pf("%s/pids.current", group));
    for (int i = 0; i < n; i++) {
        kids[i] = fork();
        if (kids[i] == 0) {
            if (put_text(pf("%s/cgroup.procs", group), "0") != 0) _exit(40);
            for (volatile unsigned long x = 0;; x++);
        }
    }
    long end = now_ms() + 10000;
    while (num_at(pf("%s/pids.current", group)) < before + n && now_ms() < end) nap_ms(5);
    return num_at(pf("%s/pids.current", group)) == before + n;
}

static void stop(int n, pid_t *kids) {
    for (int i = 0; i < n; i++) if (kids[i] > 0) kill(kids[i], SIGKILL);
    for (int i = 0; i < n; i++) if (kids[i] > 0) waitpid(kids[i], NULL, 0);
}

static long used_ms(const char *group) {
    return keyed_num(pf("%s/cpu.stat", group), "usage_usec") / 1000;
}

/* the processor time both groups get in `ms`: a[0] group a, a[1] group b */
static void measure(long ms, long a[2]) {
    a[0] = used_ms(GA), a[1] = used_ms(GB);
    nap_ms(ms);
    a[0] = used_ms(GA) - a[0], a[1] = used_ms(GB) - a[1];
}

/* Whether both groups get the time they should (`right`), looked at up to three times. A virtual machine's processor is
 * taken away by its host now and then, and that time counts for whoever was computing: beside other work one look in
 * hundreds is wrong (CI, 26.12.2026: 338 ms beside 1687 ms, allowed were 337), a kernel that divides wrongly is every time. */
static int divides(long ms, long t[2], const char *what, int (*right)(const long *)) {
    char of[128];
    snprintf(of, sizeof of, "%s", what); /* `pf` keeps four texts, and a look needs four */
    for (int look = 0; look < 3; look++) {
        measure(ms, t);
        say("       (%s: %ld ms, %ld ms)\n", of, t[0], t[1]);
        if (right(t)) return 1;
    }
    return 0;
}

static int alike(const long *t) { return t[0] * 100 > t[1] * 65 && t[1] * 100 > t[0] * 65; }
static int one_to_three(const long *t) { return t[1] * 10 > t[0] * 22 && t[1] * 10 < t[0] * 42; }
static int nearly_all(const long *t) { return t[0] > 0 && t[1] > t[0] * 5; }

static void weights(int n) {
    pid_t kids[256];
    long t[2];
    int four = n * 4 > 256 ? 256 : n * 4;
    check("Anteil: Gewicht ist zuerst 100", num_at(GA "/cpu.weight") == 100 && num_at(GB "/cpu.weight") == 100);
    int in = busy(GA, four / 4, kids);
    in = busy(GB, four - four / 4, kids + four / 4) && in;
    in = divides(2000, t, pf("%ld Kerne; gleiches Gewicht, %d gegen %d Prozesse", cpus(), four / 4, four - four / 4), alike) && in;
    check("Anteil: gleiches Gewicht gibt gleiche Zeit, gleich wie viele Prozesse eine Gruppe hat", in);
    check("Anteil: Gewicht 300 setzen und lesen", put_text(GB "/cpu.weight", "300") == 0 && num_at(GB "/cpu.weight") == 300);
    pid_t more[128];
    int add = four / 4 * 3 > 128 ? 128 : four / 4 * 3;
    in = busy(GA, add, more);
    in = divides(2000, t, "Gewicht 100 gegen 300", one_to_three) && in;
    check("Anteil: Gewicht 100 gegen 300 gibt ein Viertel und drei Viertel", in);
    check("Anteil: dabei bleibt kein Kern ungenutzt", t[0] + t[1] > cpus() * 2000 * 6 / 10);
    stop(add, more);
    stop(four, kids);
    /* who had the machine alone owes nothing, who slept saved nothing */
    put_text(GB "/cpu.weight", "100");
    in = busy(GA, n, kids);
    nap_ms(1500);
    in = busy(GB, n, kids + n) && in;
    measure(1000, t);
    say("       (a rechnete schon 1,5 s allein, b kommt dazu: %ld ms, %ld ms)\n", t[0], t[1]);
    check("Anteil: wer vorher allein rechnete, bekommt weiter seinen Teil", in && t[0] * 100 > t[1] * 65 && t[1] * 100 > t[0] * 65);
    stop(2 * n, kids);
}

/* a group of weight 1 beside one of weight 10000: little, but never nothing */
static void nobody_starves(int n) {
    pid_t kids[128];
    long t[2];
    int in = put_text(GA "/cpu.weight", "1") == 0 && put_text(GB "/cpu.weight", "10000") == 0;
    in = busy(GA, 2, kids) && in;
    in = busy(GB, 2 * n, kids + 2) && in;
    in = divides(2000, t, "Gewicht 1 gegen 10000", nearly_all) && in;
    check("Anteil: auch Gewicht 1 neben 10000 kommt dran, und die andere hat fast alles", in);
    stop(2 * n + 2, kids);
    put_text(GA "/cpu.weight", "100");
    put_text(GB "/cpu.weight", "100");
}

static void bounds(int n) {
    pid_t kids[128];
    long t[2];
    char text[64] = "";
    check("Höchstzeit: cpu.max ist zuerst `max 100000`", keyed_num(GA "/cpu.max", "max") == 100000);
    check("Höchstzeit: 20 ms in 100 ms setzen", put_text(GA "/cpu.max", "20000 100000") == 0);
    int fd = open(GA "/cpu.max", O_RDONLY);
    if (fd >= 0 && read(fd, text, sizeof text - 1) < 0) text[0] = 0;
    close(fd);
    check("Höchstzeit: zurücklesen gibt, was geschrieben wurde", !strcmp(text, "20000 100000\n"));
    int in = busy(GA, n + 1, kids);
    in = busy(GB, 1, kids + n + 1) && in;
    measure(3000, t);
    long still = keyed_num(GA "/cpu.stat", "nr_throttled"), us = keyed_num(GA "/cpu.stat", "throttled_usec");
    say("       (%d Prozesse mit höchstens 20 %%: %ld ms in 3 s, %ld-mal angehalten, zusammen %ld ms; daneben %ld ms)\n", n + 1, t[0], still, us / 1000, t[1]);
    check("Höchstzeit: 20 % eines Kerns, gleich wie viele Prozesse und Kerne", in && t[0] > 300 && t[0] < 900);
    check("Höchstzeit: cpu.stat zählt das Anhalten", still >= 5 && us > 500000 && keyed_num(GA "/cpu.stat", "nr_periods") >= 20);
    check("Höchstzeit: eine Gruppe ohne Höchstzeit läuft daneben ungestört", t[1] > 1800);
    check("Höchstzeit: aufheben", put_text(GA "/cpu.max", "max") == 0 && keyed_num(GA "/cpu.max", "max") == 100000);
    measure(1000, t);
    check(pf("Höchstzeit: danach läuft die Gruppe sofort weiter (%ld ms in 1 s)", t[0]), t[0] > 350);
    /* the bound of the group above holds for both together */
    check("Höchstzeit: 50 ms in 100 ms für die Gruppe darüber", put_text(G "/cpu.max", "50000") == 0 && in);
    nap_ms(300);
    measure(3000, t);
    say("       (a und b unter einer gemeinsamen Höchstzeit von 50 %%: %ld ms, %ld ms in 3 s)\n", t[0], t[1]);
    /* b has one process: while all processors use up the common time it gets one processor's part of it (8 of them: 189 ms) */
    long least = 750 / cpus() < 200 ? 750 / cpus() : 200;
    check("Höchstzeit: gilt für alle Untergruppen zusammen", t[0] + t[1] > 900 && t[0] + t[1] < 2200 && t[0] > 200 && t[1] > least);
    /* a process of a group that stands still ends at once */
    put_text(G "/cpu.max", "1000 1000000");
    nap_ms(500);
    long t0 = now_ms();
    stop(n + 2, kids);
    check(pf("Höchstzeit: Prozesse einer angehaltenen Gruppe lassen sich beenden (%ld ms)", now_ms() - t0), now_ms() - t0 < 1000 && num_at(G "/pids.current") == 0);
    put_text(G "/cpu.max", "max");
}

static void nonsense(void) {
    check("Anteil: Unsinn -> EINVAL", put_text(GA "/cpu.weight", "0") == -EINVAL && put_text(GA "/cpu.weight", "10001") == -EINVAL && put_text(GA "/cpu.weight", "viel") == -EINVAL && num_at(GA "/cpu.weight") == 100);
    check("Höchstzeit: Unsinn -> EINVAL", put_text(GA "/cpu.max", "999 100000") == -EINVAL && put_text(GA "/cpu.max", "5000 999") == -EINVAL && put_text(GA "/cpu.max", "5000 1000001") == -EINVAL && put_text(GA "/cpu.max", "5000 100000 1") == -EINVAL && put_text(GA "/cpu.max", "viel") == -EINVAL);
    check("Höchstzeit: die festen Äste und die Wurzel haben keine", put_text(CG "/apps/cpu.max", "50000") == -EINVAL && put_text(CG "/system/cpu.max", "50000") == -EINVAL && put_text(CG "/cpu.weight", "50") == -EINVAL);
    check("Bremse: Unsinn -> EINVAL, die Wurzel hat keine", put_text(GA "/memory.high", "viel") == -EINVAL && put_text(CG "/memory.high", "64M") == -EINVAL);
}

static volatile sig_atomic_t alarms;
static void on_alarm(int s) {
    (void)s;
    alarms++;
}

/* child: takes memory far beyond `memory.high`, reports every MiB on `fd`; then its calls have the results they
 * should although signals come while it is held up */
static void grow(int fd) {
    if (put_text(GA "/cgroup.procs", "0") != 0) _exit(40);
    for (int i = 0; i < 40; i++)
        if (!eat(1) || write(fd, "x", 1) != 1) _exit(41);
    _exit(0);
}

static int steps_in(int fd, long ms) {
    char b[64];
    int n = 0;
    for (long end = now_ms() + ms; now_ms() < end;) {
        struct pollfd p = {fd, POLLIN, 0};
        if (poll(&p, 1, 20) == 1) {
            ssize_t r = read(fd, b, sizeof b);
            if (r <= 0) break;
            n += r;
        }
    }
    return n;
}

static void slowed(void) {
    int p[2], st = -1;
    check("Bremse: memory.high ist zuerst `max`; 16 MiB setzen und lesen", num_at(GA "/memory.high") == -2 && put_text(GA "/memory.high", "16M") == 0 && num_at(GA "/memory.high") == 16 * MB);
    if (pipe(p)) return;
    pid_t c = fork();
    if (c == 0) grow(p[1]);
    close(p[1]);
    int n = steps_in(p[0], 3000);
    long now = num_at(GA "/memory.current");
    say("       (nach 3 s: %d MiB bekommen, memory.current %ld KiB, %ld-mal darüber)\n", n, now >> 10, keyed_num(GA "/memory.events", "high"));
    check("Bremse: bis zur Grenze ungebremst, darüber nur noch langsam", n >= 15 && n <= 20 && now < 21 * MB);
    check("Bremse: niemand wird abgewiesen oder beendet", kill(c, 0) == 0 && waitpid(c, &st, WNOHANG) == 0 && keyed_num(GA "/memory.events", "high") >= 3 && keyed_num(GA "/memory.events", "max") == 0 && keyed_num(GA "/memory.events", "oom_kill") == 0);
    check("Bremse: aufheben", put_text(GA "/memory.high", "max") == 0);
    n += steps_in(p[0], 6000);
    check(pf("Bremse: danach bekommt das Programm den Rest und endet normal (%d MiB)", n), n == 40 && wait_ms(c, &st, 5000) && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    close(p[0]);
}

/* child: writes a RAM file far beyond the bound while a timer sends a signal every 20 ms */
static int results(void) {
    struct sigaction a = {.sa_handler = on_alarm};
    struct itimerval every = {{0, 20000}, {0, 20000}};
    if (put_text(GA "/cgroup.procs", "0") != 0) return 40;
    int fd = open("/tmp/grenz-bremse", O_RDWR | O_CREAT | O_TRUNC, 0600), ok = fd >= 0;
    sigaction(SIGALRM, &a, NULL);
    setitimer(ITIMER_REAL, &every, NULL);
    long t0 = now_ms();
    for (int i = 0; i < 6 && ok; i++) {
        memset(block, i + 1, sizeof block);
        ok = write(fd, block, sizeof block) == (ssize_t)sizeof block;
    }
    long ms = now_ms() - t0;
    memset(&every, 0, sizeof every);
    setitimer(ITIMER_REAL, &every, NULL);
    check(pf("Bremse: gebremste Aufrufe liefern ihr Ergebnis, auch wenn Signale kommen (%ld ms, %d Signale)", ms, (int)alarms), ok && ms > 300 && alarms > 0);
    for (int i = 0; i < 6 && ok; i++) ok = pread(fd, back, sizeof back, i * MB) == (ssize_t)sizeof back && back[0] == i + 1 && back[MB - 1] == i + 1;
    check("Bremse: der Inhalt stimmt", ok);
    close(fd);
    unlink("/tmp/grenz-bremse");
    return fails ? 1 : 0;
}

static void slowed_calls(void) {
    int st = -1;
    put_text(GA "/memory.high", "4M");
    pid_t c = fork();
    if (c == 0) {
        fails = 0;
        _exit(results());
    }
    check("Bremse: Prozess lief durch", waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) < 40);
    cell_status("Bremse", st);
    /* ended while it is held up */
    c = fork();
    if (c == 0) {
        if (put_text(GA "/cgroup.procs", "0") != 0) _exit(40);
        eat(64);
        _exit(0);
    }
    nap_ms(1500);
    long t0 = now_ms();
    kill(c, SIGKILL);
    int got = wait_ms(c, &st, 5000);
    check(pf("Bremse: ein gebremstes Programm lässt sich sofort beenden (%ld ms)", now_ms() - t0), got && WIFSIGNALED(st) && now_ms() - t0 < 500);
    put_text(GA "/memory.high", "max");
}

void share_tests(void) {
    say("== Rechenzeit teilen, bremsen statt beenden\n");
    mkdir("/tmp", 0755);
    int n = cpus() > 32 ? 32 : (int)cpus();
    check("Anteil: Gruppen angelegt, die Steuerdateien sind da", mkdir(G, 0755) == 0 && mkdir(GA, 0755) == 0 && mkdir(GB, 0755) == 0 && access(GA "/cpu.weight", W_OK) == 0 && access(GA "/cpu.max", W_OK) == 0 && access(GA "/memory.high", W_OK) == 0);
    nonsense();
    weights(n);
    nobody_starves(n);
    bounds(n);
    slowed();
    slowed_calls();
    check("Anteil: Gruppen leer und entfernt", num_at(G "/pids.current") == 0 && num_at(G "/memory.current") == 0 && rmdir(GA) == 0 && rmdir(GB) == 0 && rmdir(G) == 0);
    /* a new group starts anew, whatever the slot held before */
    check("Anteil: eine neue Gruppe erbt nichts von einer alten", mkdir(G, 0755) == 0 && num_at(G "/cpu.weight") == 100 && keyed_num(G "/cpu.max", "max") == 100000 && num_at(G "/memory.high") == -2 && keyed_num(G "/memory.events", "high") == 0 && keyed_num(G "/cpu.stat", "nr_throttled") == 0 && rmdir(G) == 0);
}
