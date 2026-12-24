/* grenztest, part 3: a cell without rights tries to exhaust the machine (the four attacks of the
 * security review plus floods of small kernel objects), and the dynamic rules: protected minimum,
 * fair share, and the order in which the kernel ends processes when memory is critical. */
#include "grenztest.h"

static long cells_killed(void) {
    return keyed_num(CG "/cells/memory.events", "oom_kill");
}

/* after an attack: the machine works, memory is back, nothing is left charged. `again` runs the
 * attack once more (or NULL): see below. */
static void aftermath(const char *what, long free_before, long cells_before, void (*again)(void)) {
    check(pf("%s: Wirt lebt, ein normales Programm startet und endet mit Erfolg", what), normal_program_runs());
    int back = settled(cells_before);
    long now = free_kb();
    say("       (frei vorher %ld KiB, jetzt %ld KiB)\n", free_before, now);
    /* free memory is counted in whole pages: the kernel heap keeps up to a few of its 2-MiB blocks for
     * reuse. The exact test for a leak is the accounting (`settled`: zero bytes left charged). */
    int ok = back && now >= free_before - 8192;
    /* a flood of tens of thousands of processes (a machine with much memory allows that many) leaves
     * blocks of the kernel heap with a few live objects each: a high-water mark, not a leak (HW-7 E3:
     * 16 MiB with 96 GiB and 16 cores). A leak loses again on every round: the same attack once more
     * must not cost more than the slack. */
    if (back && !ok && again) {
        long base = now;
        again();
        int back2 = settled(cells_before);
        /* the kernel gives the memory of thousands of ended processes back over some seconds (HW-8
         * E3: 16 MiB were missing right after the second flood and back at the next measurement):
         * wait up to 30 s for it – a leak does not come back however long one waits */
        long t0 = now_ms();
        while ((now = free_kb()) < base - 8192 && now_ms() - t0 < 30000) nap_ms(100);
        say("       (zweiter Lauf: frei vorher %ld KiB, jetzt %ld KiB nach %ld ms – der erste Verlust war Hochwasser, wenn hier nichts dazukommt)\n", base, now, now_ms() - t0);
        ok = back2 && now >= base - 8192;
    }
    check(pf("%s: Speicher ist wieder frei, `cells` beim alten Stand, kein Rest", what), ok);
}

/* the cells that exist right now (`cells/cell-<pid>` in the group tree): their pids, at most `max` */
static int cell_pids(pid_t *out, int max) {
    DIR *d = opendir(CG "/cells");
    struct dirent *e;
    int n = 0;
    while (d && (e = readdir(d)) && n < max) {
        if (!strncmp(e->d_name, "cell-", 5)) out[n++] = atoi(e->d_name + 5);
    }
    if (d) closedir(d);
    return n;
}

static int listed(const pid_t *list, int n, pid_t p) {
    for (int i = 0; i < n; i++)
        if (list[i] == p) return 1;
    return 0;
}

/* end every cell that was not there before the attack (`old`): a cell of the attack before, whose
 * group the kernel still tears down on a machine with much memory, is not the attack's and does not
 * count (HW-3 E3, 11.12.2026: the pipe attack failed on the device only) */
static int end_new_cells(const pid_t *old, int n_old) {
    pid_t now[64];
    int n = cell_pids(now, 64), ended = 0;
    for (int i = 0; i < n; i++) {
        if (!listed(old, n_old, now[i]) && kill(now[i], SIGKILL) == 0) ended++;
    }
    if (ended != 1) say("       (Zellen vor dem Angriff %d, jetzt %d, beendet %d)\n", n_old, n, ended);
    return ended;
}

/* run `ausbruch --dos <mode>` (the reviewer's attack program); if it is still there `ms` after its
 * cell appeared, that cell is ended from outside. The clock starts with the cell, not with the
 * program: on a machine that still frees the previous attack's memory, starting may take seconds. */
static int run_attack(const char *mode, long ms, int *timed_out) {
    pid_t old[64];
    int n_old = cell_pids(old, 64);
    long t0 = now_ms();
    pid_t c = fork();
    if (c == 0) {
        execl(pf("%s/ausbruch", bin_dir), "ausbruch", "--dos", mode, (char *)NULL);
        _exit(127);
    }
    int st = -1;
    for (int appeared = 0; !appeared && now_ms() - t0 < 30000;) {
        pid_t now[64];
        int n = cell_pids(now, 64);
        for (int i = 0; i < n && !appeared; i++) appeared = !listed(old, n_old, now[i]);
        if (!appeared) {
            if (waitpid(c, &st, WNOHANG) == c) {
                *timed_out = 0;
                return st; /* ended before its cell was seen */
            }
            nap_ms(10);
        }
    }
    say("       (%s: Zelle nach %ld ms da)\n", mode, now_ms() - t0);
    *timed_out = !wait_ms(c, &st, ms);
    if (*timed_out && (end_new_cells(old, n_old) != 1 || !wait_ms(c, &st, 20000))) {
        kill(c, SIGKILL);
        waitpid(c, &st, 0);
        return -1;
    }
    return st;
}

/* the process flood once more, for the check of a leak (`aftermath`) */
static void fork_again(void) {
    int timed_out = 0;
    int st = run_attack("fork", 600000, &timed_out);
    say("       (fork, zweiter Lauf: Status %#x%s)\n", st, timed_out ? ", von außen beendet" : "");
}

static void reviewer_attacks(void) {
    if (access(pf("%s/ausbruch", bin_dir), X_OK) != 0) {
        check("Angriffsprogramm ausbruch ist auf dem Abbild", 0);
        return;
    }
    static const struct {
        const char *mode, *name;
        long ms;
        int ends, killed;
    } a[] = {
        {"mem", "Angriff Speicher (3 GiB berühren)", 600000, 1, 1},
        {"tmpfs", "Angriff tmpfs (Datei ohne Ende)", 300000, 1, 0},
        {"pipe", "Angriff Rohr (ohne Leser füllen)", 4000, 0, 0},
        {"fork", "Angriff Prozess-Lawine", 600000, 1, 0},
    };
    for (unsigned i = 0; i < sizeof a / sizeof *a; i++) {
        long free_before = free_kb(), cells_before = group_mem("/cells"), kills = cells_killed();
        int timed_out = 0;
        long t0 = now_ms();
        int st = run_attack(a[i].mode, a[i].ms, &timed_out);
        say("       (%s: %ld ms, Status %#x, vom Kern beendet: %ld)\n", a[i].mode, now_ms() - t0, st, cells_killed() - kills);
        /* status 9: the attack program could not build its cell - nothing was attacked, and "ends by itself"
         * must not pass for that (it did on the Beelink until HW-5f70e717) */
        check(pf("%s: die Zelle des Angriffs wurde aufgebaut", a[i].name), !(WIFEXITED(st) && WEXITSTATUS(st) == 9));
        if (a[i].ends) {
            check(pf("%s: endet von selbst – abgewiesen oder beendet", a[i].name), !timed_out && WIFEXITED(st) && WEXITSTATUS(st) == 0);
        } else {
            long held = group_mem("/cells") - cells_before;
            say("       (während der Schreiber wartet, belegt die Zelle %ld KiB)\n", held >> 10);
            check(pf("%s: Schreiber wartet am vollen Rohr (64 KiB), bis der Wirt die Zelle beendet", a[i].name), timed_out && WIFEXITED(st) && WEXITSTATUS(st) == 0);
        }
        /* the attack touches 3 GiB: a machine with much more free memory simply grants them */
        if (a[i].killed && free_before < 4096L * 1024) check(pf("%s: der Kern hat die Zelle beendet", a[i].name), cells_killed() > kills);
        aftermath(a[i].name, free_before, cells_before, strcmp(a[i].mode, "fork") ? NULL : fork_again);
    }
}

/* cell: fill tmpfs files until refused; reports the MiB written as exit status (max 250) */
static int many_files(long unused) {
    (void)unused;
    if (!enter_root(NULL)) return 255;
    long mb = 0;
    int e = 0;
    for (int f = 0; f < 4096 && !e; f++) {
        int fd = open(pf("/tmp/gross%d", f), O_WRONLY | O_CREAT, 0644);
        if (fd < 0) {
            e = errno;
            break;
        }
        for (int i = 0; i < 16; i++) {
            if (write(fd, block, sizeof block) != sizeof block) {
                e = errno;
                break;
            }
            mb++;
        }
        close(fd);
    }
    say("       (Zelle: %ld MiB in Dateien zu 16 MiB, dann %s)\n", mb, strerror(e));
    return e == ENOSPC || e == ENOMEM ? (mb > 250 ? 250 : (int)mb) : 254;
}

/* cell: floods of small kernel objects; each must end with an error number */
static int small_objects(long unused) {
    (void)unused;
    if (!enter_root("size=1m")) return 255;
    long n = 0, t0 = now_ms();
    while (n < 100000 && symlink("x", pf("/klein/l%ld", n)) == 0) n++;
    int e = errno;
    say("       (Zelle: %ld Verknüpfungen in einem tmpfs mit size=1m, dann %s; %ld ms)\n", n, strerror(e), now_ms() - t0);
    check("Flut Verknüpfungen: endet mit ENOSPC (Kontingent zählt jeden Eintrag)", n > 1000 && n < 100000 && e == ENOSPC);
    int p[2], pipes = 0;
    t0 = now_ms();
    while (pipes < 2000 && pipe2(p, O_NONBLOCK) == 0) {
        while (write(p[1], block, 65536) > 0) {}
        pipes++;
    }
    e = errno;
    say("       (Zelle: %d volle Rohre, dann %s; %ld ms)\n", pipes, strerror(e), now_ms() - t0);
    check("Flut Rohre: jedes nimmt 64 KiB, das Ende ist eine Fehlernummer oder die Schleifengrenze", pipes > 100 && (pipes == 2000 || e == EMFILE || e == ENOMEM || e == EAGAIN));
    /* descriptors: the table has room for 65536; start near its end (the kernel looks for the lowest
     * free number from the given one). The soft RLIMIT_NOFILE starts at 1024 as on Linux; a program
     * that needs more raises it to the hard value, which is the table's size */
    struct rlimit nofile;
    if (getrlimit(RLIMIT_NOFILE, &nofile) == 0) {
        nofile.rlim_cur = nofile.rlim_max;
        setrlimit(RLIMIT_NOFILE, &nofile);
    }
    n = 0, t0 = now_ms();
    while (n < 100000 && fcntl(0, F_DUPFD, 60000) >= 0) n++;
    e = errno;
    say("       (Zelle: %ld Deskriptoren ab Nummer 60000, dann %s; %ld ms)\n", n, strerror(e), now_ms() - t0);
    check("Flut Deskriptoren: die Tabelle endet bei 65536 -> EMFILE", n == 5536 && e == EMFILE);
    denied("Flut Deskriptoren: dup2 auf Nummer 65536", dup2(0, 65536), EBADF);
    n = 0, t0 = now_ms();
    while (n < 300000 && mmap(NULL, 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) != MAP_FAILED) n++;
    e = errno;
    say("       (Zelle: %ld Abbildungen, dann %s; %ld ms)\n", n, strerror(e), now_ms() - t0);
    check("Flut Abbildungen: endet mit ENOMEM bei 65530 Bereichen", n > 60000 && n <= 65530 && e == ENOMEM);
    return fails ? 1 : 0;
}

static void own_attacks(void) {
    long free_before = free_kb(), cells_before = group_mem("/cells");
    long quota = keyed_num("/proc/ultar/gruppen", "gesamt") / 4 / 1024;
    int st = -1;
    pid_t c = cell(many_files, 0);
    check("Angriff viele Dateien: Zelle endet von selbst", wait_ms(c, &st, 600000) && WIFEXITED(st));
    int mb = WIFEXITED(st) ? WEXITSTATUS(st) : -1;
    check("Angriff viele Dateien: abgewiesen (ENOSPC/ENOMEM) spätestens beim Kontingent des tmpfs (¼ des Speichers)", mb >= 16 && mb < 254 && (mb == 250 || mb <= quota));
    aftermath("Angriff viele Dateien", free_before, cells_before, NULL);
    free_before = free_kb();
    c = cell(small_objects, 0);
    st = -1;
    check("Angriff kleine Kern-Objekte: Zelle lief durch", wait_ms(c, &st, 600000) && WIFEXITED(st) && WEXITSTATUS(st) != 255);
    cell_status("Angriff kleine Kern-Objekte", st);
    aftermath("Angriff kleine Kern-Objekte", free_before, cells_before, NULL);
}

/* vfork (CLONE_VM|CLONE_VFORK) inside a cell: the child shares the parent's memory until execve or its end.
 * A child killed before execve, a failed execve, and a child that takes the shared memory until the cell's
 * limit ends it must all leave the cell's account at exactly zero when the cell is gone. */
static int vfork_go;
static int vfork_cell(long unused) {
    (void)unused;
    char g;
    if (read(vfork_go, &g, 1) != 1) return 64;
    prctl(PR_ULTAR_RIGHTS_DROP, ~0UL, 0, 0, 0);
    int bad = 0, st = 0;
    pid_t c = vfork();
    if (c == 0) {
        kill(getpid(), SIGKILL);
        _exit(1);
    }
    if (!(c > 0 && waitpid(c, &st, 0) == c && WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL)) bad |= 1;
    c = vfork();
    if (c == 0) {
        execl("/gibt/es/nicht", "x", (char *)NULL);
        _exit(127);
    }
    if (!(c > 0 && waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 127)) bad |= 2;
    /* reserved by the parent (no pages yet); the child touches it until the cell's limit ends it */
    long len = 256 * MB;
    char *area = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (area == MAP_FAILED) return bad | 4;
    c = vfork();
    if (c == 0) {
        for (long i = 0; i < len; i += 4096) area[i] = 1;
        _exit(5);
    }
    if (!(c > 0 && waitpid(c, &st, 0) == c && WIFSIGNALED(st))) bad |= 8;
    /* the parent goes on in the memory its child died in */
    area[0] = 2;
    if (getpid() != 1 || area[0] != 2) bad |= 16;
    return bad;
}

static void vfork_tests(void) {
    long free_before = free_kb(), cells_before = group_mem("/cells");
    int go[2], st = -1;
    if (pipe(go)) return;
    vfork_go = go[0];
    pid_t c = cell(vfork_cell, 0);
    int limited = put_text(pf(CG "/cells/cell-%d/memory.max", (int)c), "32M") == 0;
    int ran = write(go[1], "g", 1) == 1 && wait_ms(c, &st, 120000);
    close(go[0]);
    close(go[1]);
    say("       (vfork-Zelle: Grenze %s, Status %#x)\n", limited ? "32 MiB" : "fehlt", st);
    check("vfork in einer Zelle: Kind durch SIGKILL vor execve, execve-Fehler (127), Kind von der Grenze beendet – Elternprozess lebt weiter", limited && ran && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    aftermath("vfork in einer Zelle", free_before, cells_before, NULL);
}

void attack_tests(void) {
    say("== Angriffe einer Zelle ohne Rechte\n");
    reviewer_attacks();
    own_attacks();
    vfork_tests();
}

/* ------------------------------------------------------------------ dynamic rules */

/* a process that holds `mb` MiB, says so on `fd` and waits to be ended */
static void hold(long mb, int fd) {
    if (!eat(mb) || write(fd, "r", 1) != 1) _exit(1);
    for (;;) pause();
}

/* the "r" of a holder on `fd` within `ms`. A holder whose memory was refused ends instead of
 * reporting; the host then waited in read() for good. `pid` > 0: that holder's end is named. */
static int ready_from(int fd, pid_t pid, long ms) {
    struct pollfd p = {fd, POLLIN, 0};
    long end = now_ms() + ms;
    char r;
    while (now_ms() < end) {
        if (poll(&p, 1, 50) == 1) return read(fd, &r, 1) == 1;
        int st;
        if (pid > 0 && waitpid(pid, &st, WNOHANG) == pid) {
            say("       (Prozess %d endete ohne Meldung, Status %#x; frei %ld KiB)\n", pid, st, free_kb());
            return 0;
        }
    }
    say("       (keine Meldung nach %ld ms; frei %ld KiB)\n", ms, free_kb());
    return 0;
}

static int ready_fd;
static int holding_cell(long mb) {
    hold(mb, ready_fd);
    return 0;
}

/* cell: take memory with calls that are refused with ENOMEM (the process lives) until refused; then
 * on request from the host try `again` more MiB. Reports the MiB it got and the result of the second try. */
static int from_host, to_host;
static int brk_cell(long again) {
    int fd = open(pf("%s/hallo", bin_dir), O_RDONLY);
    long mb = fd < 0 ? 0 : grab_until_refused(fd, 1L << 22);
    char cmd;
    if (fd < 0 || write(to_host, &mb, sizeof mb) != sizeof mb || read(from_host, &cmd, 1) != 1) return 1;
    long more = 0;
    while (more < again && grab(fd, 1)) more++;
    if (write(to_host, &more, sizeof more) != sizeof more || read(from_host, &cmd, 1) != 1) return 1;
    return 0;
}

struct brk_peer {
    pid_t pid;
    int to[2], from[2];
};

static struct brk_peer start_brk_cell(long again) {
    struct brk_peer p = {0};
    if (pipe(p.to) || pipe(p.from)) return p;
    from_host = p.to[0];
    to_host = p.from[1];
    p.pid = cell(brk_cell, again);
    return p;
}

static long ask(struct brk_peer *p, int go) {
    long v = -1;
    if (go && write(p->to[1], "g", 1) != 1) return -1;
    if (read(p->from[0], &v, sizeof v) != sizeof v) return -1;
    return v;
}

static void end_peer(struct brk_peer *p) {
    int st;
    if (write(p->to[1], "e", 1) == 1) wait_ms(p->pid, &st, 20000);
    kill(p->pid, SIGKILL);
    waitpid(p->pid, &st, 0);
    close(p->to[0]), close(p->to[1]), close(p->from[0]), close(p->from[1]);
}

/* (a) the protected minimum of `system` and `session` cannot be consumed by a cell */
static void protected_minimum(void) {
    long prot_sys = num_at(CG "/system/memory.min"), prot_sess = num_at(CG "/session/memory.min");
    long reserve = keyed_num(CG "/ultar.memory.pressure", "reserve");
    struct brk_peer cellp = start_brk_cell(0);
    long got = ask(&cellp, 0);
    long free_now = free_kb() * 1024, sess = group_mem("/session"), sys = group_mem("/system");
    long kept = reserve + (prot_sys > sys ? prot_sys - sys : 0) + (prot_sess > sess ? prot_sess - sess : 0);
    say("       (Zelle bekam %ld MiB; frei %ld KiB; Vorrat + ungenutzter Schutz = %ld KiB)\n", got, free_now >> 10, kept >> 10);
    check("Schutz: Zelle wird abgewiesen (ENOMEM), bevor sie den Schutz von system/session antastet", got > 0 && free_now >= kept - MB && free_now < kept + 4 * MB);
    long want = (prot_sess - sess) / MB - 8;
    pid_t s = fork();
    if (s == 0) _exit(want > 0 && eat(want) ? 0 : 1);
    int st = -1;
    check("Schutz: ein Sitzungsprogramm bekommt den geschützten Rest der Sitzung trotzdem", waitpid(s, &st, 0) == s && st == 0);
    end_peer(&cellp);
}

/* (b) memory short and the protected minimums in use: the larger of two cells is refused first */
static void fair_share(void) {
    long prot_sys = num_at(CG "/system/memory.min") / MB, prot_sess = num_at(CG "/session/memory.min") / MB;
    int rd[2];
    if (pipe(rd)) return;
    pid_t sys = fork(), sess = -1;
    if (sys == 0) {
        if (put_text(CG "/system/cgroup.procs", "0") != 0) _exit(1);
        hold(prot_sys + 1, rd[1]);
    }
    int ok = ready_from(rd[0], sys, 60000);
    sess = fork();
    if (sess == 0) hold(prot_sess + 1, rd[1]);
    ok = ok && ready_from(rd[0], sess, 60000);
    check("Anteil: system und session nutzen ihren geschützten Anteil voll", ok && group_mem("/system") >= prot_sys * MB && group_mem("/session") >= prot_sess * MB);
    struct brk_peer big;
    ready_fd = rd[1];
    /* the small cell holds 8 MiB (plain pages), then the big one grows until refused */
    pid_t little = cell(holding_cell, 8);
    ok = ready_from(rd[0], little, 60000);
    big = start_brk_cell(2);
    long got = ask(&big, 0);
    long low = keyed_num(CG "/ultar.memory.pressure", "low"), free_now = free_kb() * 1024;
    say("       (grosse Zelle bekam %ld MiB und wurde abgewiesen; frei %ld KiB, Schwelle `knapp` %ld KiB)\n", got, free_now >> 10, low >> 10);
    check("Anteil: die grösste Zelle wird an der Schwelle `knapp` abgewiesen", ok && got > 8 && free_now < low + 2 * MB && free_now > low - 4 * MB);
    /* a third, small cell still gets memory below the watermark; the big one still does not */
    pid_t third = cell(holding_cell, 3);
    if (third < 0) {
        say("       (clone: %s; frei %ld KiB)\n", strerror(errno), free_kb());
        say_line("/proc/ultar/gruppen", "freie-bloecke");
        say_line("/proc/ultar/gruppen", "abgelehnt");
    }
    check("Anteil: eine kleine Zelle bekommt unterhalb der Schwelle weiter Speicher", ready_from(rd[0], third, 60000) && free_kb() * 1024 < low);
    check("Anteil: die grosse Zelle bleibt abgewiesen, lebt aber weiter", ask(&big, 1) == 0 && kill(big.pid, 0) == 0);
    end_peer(&big);
    pid_t all[] = {little, third, sess, sys};
    for (unsigned i = 0; i < sizeof all / sizeof *all; i++) {
        kill(all[i], SIGKILL);
        waitpid(all[i], NULL, 0);
    }
    close(rd[0]), close(rd[1]);
}

/* the memory eater of (c), a `system` process: touches memory one MiB after the other and stops as
 * soon as the kernel has ended a session process. Anonymous memory is only reserved by mmap (pages come
 * on first touch), so one reservation of 32 GiB serves 32768 steps. With one mapping per MiB the eater
 * hit the kernel's 65530 mappings at 64 GiB: on a machine with more free memory it gave up, nobody was
 * ended, and the host waited 15 minutes (remote test on the Beelink, OFFEN-PLAN 3.25). */
static int eat_until_session_kill(long session_kills) {
    const long chunk = 32L << 30;
    char *p = NULL;
    long used = chunk;
    for (long mb = 0; mb < (1L << 22); mb++) {
        if (used == chunk) {
            p = mmap(NULL, chunk, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            if (p == MAP_FAILED) return 2;
            used = 0;
        }
        for (long i = 0; i < MB; i += 4096) p[used + i] = (char)(i >> 12) | 1;
        used += MB;
        if (keyed_num(CG "/session/memory.events", "oom_kill") > session_kills) return 0;
    }
    return 3;
}

/* (c) critical: a `system` process takes memory until the kernel must end someone – first the larger
 * cell, then the smaller, then the largest session process; never a `system` process */
static void killing_order(void) {
    int rd[2];
    if (pipe(rd)) return;
    ready_fd = rd[1];
    long session_kills = keyed_num(CG "/session/memory.events", "oom_kill");
    pid_t small = cell(holding_cell, 24), large = cell(holding_cell, 48);
    pid_t hog = fork();
    if (hog == 0) hold(16, rd[1]);
    pid_t bystander = fork();
    if (bystander == 0) {
        if (put_text(CG "/system/cgroup.procs", "0") != 0) _exit(1);
        hold(40, rd[1]);
    }
    int ok = 1;
    for (int i = 0; i < 4; i++) ok = ok && ready_from(rd[0], -1, 60000);
    check("Reihenfolge: zwei Zellen (24 und 48 MiB), ein Sitzungsprogramm (16 MiB), ein Systemdienst (40 MiB) laufen", ok);
    long t0 = now_ms();
    pid_t eater = fork();
    if (eater == 0) {
        if (put_text(CG "/system/cgroup.procs", "0") != 0) _exit(1);
        _exit(eat_until_session_kill(session_kills));
    }
    pid_t victims[3] = {large, small, hog}, order[3] = {0, 0, 0};
    int status[3] = {0, 0, 0}, n = 0, st = -1, eater_ended = 0;
    /* ends when all three are gone, or 3 s after the eater (nothing presses any more), or after 5 min */
    long end = now_ms() + 300000, eater_at = 0;
    while (n < 3 && now_ms() < end && !(eater_ended && now_ms() - eater_at > 3000)) {
        for (int i = 0; i < 3; i++) {
            int vst;
            if (victims[i] > 0 && waitpid(victims[i], &vst, WNOHANG) == victims[i]) {
                say("       (%ld ms: %s vom Kern beendet, Status %#x)\n", now_ms(), i == 0 ? "grosse Zelle" : i == 1 ? "kleine Zelle" : "Sitzungsprogramm", vst);
                order[n] = victims[i];
                status[n++] = vst;
                victims[i] = 0;
            }
        }
        if (!eater_ended && waitpid(eater, &st, WNOHANG) == eater) eater_ended = 1, eater_at = now_ms();
        nap_ms(5);
    }
    if (!eater_ended) eater_ended = wait_ms(eater, &st, 60000);
    say("       (Speicherfresser: %s, Status %#x nach %ld ms; frei %ld KiB)\n", eater_ended ? "beendet" : "läuft noch", st, now_ms() - t0, free_kb());
    int eater_ok = eater_ended && WIFEXITED(st) && WEXITSTATUS(st) == 0;
    check("Reihenfolge: zuerst die grössere Zelle, dann die kleinere, zuletzt das Sitzungsprogramm", n == 3 && order[0] == large && order[1] == small && order[2] == hog);
    check("Reihenfolge: alle drei durch SIGKILL beendet", n == 3 && status[0] == SIGKILL && status[1] == SIGKILL && status[2] == SIGKILL);
    check("Reihenfolge: der Systemdienst, der den Speicher nahm, wurde nicht beendet", eater_ok);
    check("Reihenfolge: der unbeteiligte Systemdienst lebt", kill(bystander, 0) == 0 && waitpid(bystander, &st, WNOHANG) == 0);
    kill(bystander, SIGKILL);
    waitpid(bystander, NULL, 0);
    if (!eater_ok) kill(eater, SIGKILL), waitpid(eater, NULL, 0);
    close(rd[0]), close(rd[1]);
}

void dynamic_tests(void) {
    say("== Dynamischer Schutz ohne gesetzte Grenzen\n");
    long free_before = free_kb(), cells_before = group_mem("/cells");
    say("       (%s", "Regeln: ");
    say("Vorrat %ld, kritisch %ld, knapp %ld KiB; Schutz system %ld, session %ld KiB)\n", keyed_num(CG "/ultar.memory.pressure", "reserve") >> 10, keyed_num(CG "/ultar.memory.pressure", "critical") >> 10,
        keyed_num(CG "/ultar.memory.pressure", "low") >> 10, num_at(CG "/system/memory.min") >> 10, num_at(CG "/session/memory.min") >> 10);
    protected_minimum();
    aftermath("Schutz", free_before, cells_before, NULL);
    fair_share();
    aftermath("Anteil", free_before, cells_before, NULL);
    /* the same with a first piece larger than the machine: every refused piece had filled all memory down to
     * the kernel reserve and gave it back (OFFEN-PLAN 7.7) */
    say("       (Anteil noch einmal, erstes Stück 1 GiB)\n");
    first_piece = 1024;
    fair_share();
    first_piece = 0;
    aftermath("Anteil, grosse Stücke", free_before, cells_before, NULL);
    killing_order();
    aftermath("Reihenfolge", free_before, cells_before, NULL);
}
