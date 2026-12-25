// kartentest – rules per network card and per app, and the device's name service (docs/integration/netz-ton-mehrfach.md,
// OFFEN-PLAN 8.2b). `kartentest namen` checks by itself ("KARTENTEST-namen: ALLES OK"); the other forms do one thing for
// tools/kern-test/karten-e2e.py, which plays the networks at both cards and judges. Their answer: a line "KARTEN: …".
//
//   kartentest regel <line…>              a line of the firewall or, with `eth0:` in front, of a card (`eth0: internet aus`)
//   kartentest tcp|udp <uid> <ip> <port>  as this user: "von <own address> <answer>", "errno <n>" or "still"
//   kartentest innen <uid> <ip> <port>    the same (TCP) as another user inside a user namespace of <uid>
//   kartentest halten <uid> <ip> <port> <line…>  a connection, then the rule: how it ends
//   kartentest fragen                     such lines from the console, one after the other, until `ende`; besides
//                                         them `lauschen <port>`: listens there from now on
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#define PR_RIGHTS_DROP 0x554c5201UL
#define RIGHT_NET_ADMIN 2UL
#define PR_NET_GUARD 0x554c5202
#define PR_WINDOW_ROOT 0x554c520c
#define NAMES "127.0.0.53"

static int fails;
#define CHECK(c, ...)                                                                                                   \
    do {                                                                                                                \
        int ok_ = (c);                                                                                                  \
        printf(ok_ ? "ok    " : "FEHLER ");                                                                             \
        fails += !ok_;                                                                                                  \
        printf(__VA_ARGS__);                                                                                            \
        printf("\n");                                                                                                   \
        fflush(stdout);                                                                                                 \
    } while (0)

static struct sockaddr_in in4(const char *ip, int port) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    inet_pton(AF_INET, ip, &a.sin_addr);
    return a;
}

static int put(const char *file, const char *line) {
    int fd = open(file, O_WRONLY);
    int r = fd < 0 ? errno : write(fd, line, strlen(line)) == (ssize_t)strlen(line) ? 0 : errno;
    close(fd);
    return r;
}

static int rule(int n, char **w) {
    char line[300] = "", file[80] = "/proc/ultar/firewall";
    size_t card = strlen(w[0]);
    if (w[0][card - 1] == ':') {
        snprintf(file, sizeof file, "/sys/class/net/%.*s/ultar_ipv4", (int)card - 1, w[0]);
        w++, n--;
    }
    for (int i = 0; i < n; i++) strcat(strcat(line, i ? " " : ""), w[i]);
    return put(file, line);
}

static int become(int uid) {
    return setresgid(uid, uid, uid) == 0 && setresuid(uid, uid, uid) == 0;
}

// a socket with something to read within `ms`
static int hears(int s, int ms) {
    struct pollfd f = {.fd = s, .events = POLLIN};
    return poll(&f, 1, ms) > 0;
}

static int opened(int s, const char *ip, int port) {
    struct sockaddr_in a = in4(ip, port);
    struct timeval t = {3, 0};
    setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    return connect(s, (void *)&a, sizeof a) == 0 ? 0 : errno;
}

// sends "hallo", says what came back and which address of this device it was sent from
static void talk(int s, const char *ip, int port) {
    char b[200] = "", me[20] = "";
    struct sockaddr_in a = {0};
    socklen_t n = sizeof a;
    int e = opened(s, ip, port);
    if (e == EINPROGRESS || e == EAGAIN || e == ETIMEDOUT) printf("KARTEN: still\n");
    else if (e || send(s, "hallo", 5, 0) != 5) printf("KARTEN: errno %d\n", e ? e : errno);
    else if (!hears(s, 2500)) printf("KARTEN: still\n");
    else if (recv(s, b, sizeof b - 1, 0) <= 0) printf("KARTEN: errno %d\n", errno);
    else {
        getsockname(s, (void *)&a, &n);
        printf("KARTEN: von %s %s\n", inet_ntop(AF_INET, &a.sin_addr, me, sizeof me), b);
    }
    fflush(stdout);
}

// the caller becomes the root of a container of user `uid`, then somebody else in it
static int inside(int uid) {
    char map[80];
    if (prctl(PR_WINDOW_ROOT, (unsigned)uid | 30010UL << 32, 0, 0, 0) || !become(uid) || unshare(CLONE_NEWUSER)) return 0;
    snprintf(map, sizeof map, "0 %d 1\n1 30000 10\n", uid);
    return !put("/proc/self/uid_map", map) && !put("/proc/self/gid_map", map) && become(5);
}

static void in_child(void (*f)(void)) {
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        alarm(60);
        fails = 0;
        f();
        _exit(fails > 100 ? 100 : fails);
    }
    int st = 0;
    waitpid(c, &st, 0);
    CHECK(WIFEXITED(st), "the child ended by itself");
    fails += WIFEXITED(st) ? WEXITSTATUS(st) : 0;
}

// ---- the name service

static int asked_by; // the user the question must come from

static void one_question(int type) {
    int s = socket(AF_INET, type, 0);
    char b[80] = "", from[20] = "";
    struct sockaddr_in a = in4(NAMES, 53);
    socklen_t n = sizeof a;
    int e;
    if (type == SOCK_STREAM) e = opened(s, NAMES, 53) || send(s, "wer", 3, 0) != 3 ? errno : 0;
    else e = sendto(s, "wer", 3, 0, (void *)&a, sizeof a) == 3 ? 0 : errno;
    ssize_t k = !e && hears(s, 3000) ? type == SOCK_STREAM ? recv(s, b, sizeof b - 1, 0) : recvfrom(s, b, sizeof b - 1, 0, (void *)&a, &n) : -1;
    inet_ntop(AF_INET, &a.sin_addr, from, sizeof from);
    CHECK(k > 0 && atoi(b) == asked_by && !strcmp(from, NAMES), "%s: the service knows user %d and answers (%s, errno %d)", type == SOCK_STREAM ? "TCP" : "UDP", asked_by, b, e);
    close(s);
}

static void questions(void) {
    one_question(SOCK_DGRAM);
    one_question(SOCK_STREAM);
}

static void a_program(void) {
    asked_by = 20003;
    CHECK(become(20003), "an app beside the service");
    questions();
}

static void a_cell(void) {
    asked_by = 20004;
    CHECK(unshare(CLONE_NEWNET) == 0 && prctl(PR_NET_GUARD, 0, 0, 0, 0) == 0 && become(20004), "a cell with a way out");
    questions();
    int s = socket(AF_INET, SOCK_STREAM, 0);
    int e = opened(s, "127.0.0.1", 7401);
    CHECK(e == ECONNREFUSED, "its loopback is its own otherwise (%s)", strerror(e));
    close(s);
}

static void a_closed_cell(void) {
    CHECK(unshare(CLONE_NEWNET) == 0 && become(20005), "a cell without a way out");
    int s = socket(AF_INET, SOCK_STREAM, 0);
    int e = opened(s, NAMES, 53);
    CHECK(e == ECONNREFUSED, "has nobody at the address (%s)", strerror(e));
    close(s);
}

static void a_barred_app(void) {
    CHECK(become(20006), "an app without a network");
    int s = socket(AF_INET, SOCK_STREAM, 0), e = opened(s, NAMES, 53);
    CHECK(e == ENETUNREACH, "TCP: is told no names (%s)", strerror(e));
    close(s);
    s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = in4(NAMES, 53);
    e = sendto(s, "wer", 3, 0, (void *)&a, sizeof a) == 3 ? 0 : errno;
    CHECK(e == ENETUNREACH, "UDP: is told no names (%s)", strerror(e));
    close(s);
}

static void an_impostor(void) {
    prctl(PR_RIGHTS_DROP, RIGHT_NET_ADMIN, 0, 0, 0);
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = in4(NAMES, 53);
    int r = bind(s, (void *)&a, sizeof a);
    CHECK(r != 0 && errno == EACCES, "nobody is the service without the right (%s)", strerror(errno));
}

// answers every question with the user its sender address names
static void service(int u, int l) {
    for (;;) {
        struct pollfd f[2] = {{.fd = u, .events = POLLIN}, {.fd = l, .events = POLLIN}};
        char b[80];
        struct sockaddr_in a;
        socklen_t n = sizeof a;
        poll(f, 2, -1);
        int c = f[1].revents & POLLIN ? accept(l, (void *)&a, &n) : -1;
        if (c >= 0) recv(c, b, sizeof b, 0);
        else if (recvfrom(u, b, sizeof b, 0, (void *)&a, &n) < 0) continue;
        unsigned h = ntohl(a.sin_addr.s_addr);
        int k = snprintf(b, sizeof b, "%d", h >> 23 == 0xff ? (int)(h & 0x7fffff) : -1);
        if (c >= 0) send(c, b, k, 0), close(c);
        else sendto(u, b, k, 0, (void *)&a, n);
    }
}

static int name_service(void) {
    struct sockaddr_in a = in4(NAMES, 53), any = in4("0.0.0.0", 53), own = in4("127.0.0.1", 7401);
    int one = 1, w = socket(AF_INET, SOCK_DGRAM, 0), h = socket(AF_INET, SOCK_STREAM, 0);
    in_child(an_impostor);
    // somebody on every address before the service: the address of the service is not theirs
    CHECK(bind(h, (void *)&own, sizeof own) == 0 && listen(h, 4) == 0, "a service on the host's loopback");
    pid_t other = fork();
    if (other == 0) {
        char b[80];
        if (bind(w, (void *)&any, sizeof any) || !hears(w, 1500)) _exit(0);
        _exit(recv(w, b, sizeof b, 0) > 0);
    }
    usleep(200000);
    int s = socket(AF_INET, SOCK_DGRAM, 0), st = 1;
    sendto(s, "wer", 3, 0, (void *)&a, sizeof a);
    waitpid(other, &st, 0);
    CHECK(st == 0, "who listens on port 53 of every address hears no question for the service");
    close(s), close(w);
    int u = socket(AF_INET, SOCK_DGRAM, 0), l = socket(AF_INET, SOCK_STREAM, 0);
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    CHECK(bind(u, (void *)&a, sizeof a) == 0 && bind(l, (void *)&a, sizeof a) == 0 && listen(l, 8) == 0, "the service is there");
    pid_t c = fork();
    if (c == 0) service(u, l);
    close(u), close(l);
    CHECK(!put("/proc/ultar/firewall", "nutzer 20006 aus"), "a rule for one app");
    in_child(a_program);
    in_child(a_cell);
    in_child(a_closed_cell);
    in_child(a_barred_app);
    put("/proc/ultar/firewall", "nutzer 20006 frei");
    kill(c, SIGKILL);
    printf("KARTENTEST-namen: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}

// a connection of user `uid`, then the rule: how it ends for the program
static int hold(int uid, const char *ip, int port, int n, char **words) {
    int back[2];
    if (pipe(back)) return 1;
    if (fork() == 0) { // the app
        char b[80];
        int s = socket(AF_INET, SOCK_STREAM, 0), e;
        if (!become(uid)) _exit(1);
        e = opened(s, ip, port);
        printf("KARTEN: offen %d\n", e);
        fflush(stdout);
        if (write(back[1], "x", 1) != 1) _exit(1);
        e = !hears(s, 4000) ? -1 : recv(s, b, sizeof b, 0) < 0 ? errno : 0;
        printf("KARTEN: beendet %d\n", e);
        fflush(stdout);
        _exit(0);
    }
    char b;
    if (read(back[0], &b, 1) != 1) return 1;
    int r = rule(n, words);
    if (r) printf("KARTEN: regel %d\n", r);
    return wait(NULL) < 0;
}

static int one(int argc, char **argv) {
    const char *what = argv[1];
    if (!strcmp(what, "namen")) return name_service();
    if (!strcmp(what, "regel") && argc > 2) return printf("KARTEN: regel %d\n", rule(argc - 2, argv + 2)), 0;
    if (argc < 5) return 2;
    int uid = atoi(argv[2]), port = atoi(argv[4]), udp = !strcmp(what, "udp");
    if (!strcmp(what, "halten") && argc > 5) return hold(uid, argv[3], port, argc - 5, argv + 5);
    if (!strcmp(what, "innen") ? !inside(uid) : !become(uid)) return printf("KARTEN: user %s\n", strerror(errno)), 1;
    talk(socket(AF_INET, udp ? SOCK_DGRAM : SOCK_STREAM, 0), argv[3], port);
    return 0;
}

// (the console waits for a program and everything it started: what is to listen beside the other checks is here)
static int console(void) {
    char line[300];
    printf("KARTEN: bereit\n");
    fflush(stdout);
    while (fgets(line, sizeof line, stdin)) {
        char *w[40] = {"kartentest"};
        int n = 1;
        for (char *p = strtok(line, " \r\n"); p && n < 39; p = strtok(NULL, " \r\n")) w[n++] = p;
        if (n == 1) continue;
        if (!strcmp(w[1], "ende")) break;
        if (!strcmp(w[1], "lauschen") && n > 2) {
            struct sockaddr_in a = in4("0.0.0.0", atoi(w[2]));
            int l = socket(AF_INET, SOCK_STREAM, 0);
            printf("KARTEN: lauscht %d\n", bind(l, (void *)&a, sizeof a) || listen(l, 8) ? errno : 0);
            fflush(stdout);
            continue;
        }
        if (fork() == 0) exit(one(n, w));
        wait(NULL);
    }
    printf("KARTEN: ende\n");
    return 0;
}

int main(int argc, char **argv) {
    char *names[] = {argv[0], "namen", NULL};
    if (argc > 1 && !strcmp(argv[1], "fragen")) return console();
    return argc > 1 ? one(argc, argv) : one(2, names);
}
