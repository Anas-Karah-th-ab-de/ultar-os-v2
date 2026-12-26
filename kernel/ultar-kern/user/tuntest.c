// tuntest – the tunnel interface /dev/net/tun and the VPN lock (docs/archiv/integration/vpn-sperre.md, OFFEN-PLAN 8.5).
// The program is the VPN itself: it reads what goes into the tunnel and answers as the far side. Verdict line
// "TUNTEST: ALLES OK". `tuntest merken`, `tuntest start` and `tuntest offen` are three starts of one machine: the lock is
// on when it goes off, holds from the first moment of the next start (finding N-3), and is gone once switched off.
// `tuntest adresse <a.b.c.d> [<prefix::>]` tests nothing: it holds an address and plays a neighbour (see `hold`).
// QEMU user network (tools/kern-test/vpn-sperre.sh): device 10.0.2.15, router 10.0.2.2,
// name server 10.0.2.3, 10.0.2.100:8080 answers "LAN-OK"; nothing else is needed from outside.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/if.h>
#include <linux/if_tun.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <unistd.h>

#define PR_ULTAR_RIGHTS_DROP 0x554c5201UL
#define RIGHT_NET_ADMIN 2UL
#define NAME "ultar-vpn0"
#define SELF "10.9.0.2"
#define FAR "93.184.216.34"
#define SERVER "198.51.100.7"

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

static const char *err(int e) {
    return e ? strerror(e) : "ok";
}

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
static int iface(const char *line) {
    return put("/sys/class/net/" NAME "/ultar_ipv4", line);
}
static int lock(const char *line) {
    return put("/sys/kernel/ultar/vpn", line);
}
static long held(void) {
    char b[200] = "";
    int fd = open("/sys/kernel/ultar/vpn", O_RDONLY);
    if (fd < 0 || read(fd, b, sizeof b - 1) < 0) return -1;
    close(fd);
    char *p = strstr(b, "angehalten ");
    return p ? atol(p + 11) : -1;
}

static int tunnel(int *out) {
    int fd = open("/dev/net/tun", O_RDWR | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) return errno;
    struct ifreq r = {.ifr_flags = IFF_TUN | IFF_NO_PI};
    strcpy(r.ifr_name, NAME);
    if (ioctl(fd, TUNSETIFF, &r) != 0) {
        int e = errno;
        close(fd);
        return e;
    }
    *out = fd;
    return 0;
}

// the next packet to `dst` out of the tunnel within `ms`; its length or 0
static int next(int tun, unsigned char *b, const char *dst, int ms) {
    struct in_addr d;
    inet_pton(AF_INET, dst, &d);
    for (int t = 0; t < ms; t += 20) {
        ssize_t n = read(tun, b, 2000);
        if (n >= 20 && !memcmp(b + 16, &d, 4)) return (int)n;
        if (n < 0) usleep(20000);
    }
    return 0;
}

static unsigned short sum(const unsigned char *p, int n, unsigned s) {
    for (int i = 0; i + 1 < n; i += 2) s += p[i] << 8 | p[i + 1];
    if (n & 1) s += p[n - 1] << 8;
    while (s >> 16) s = (s & 0xffff) + (s >> 16);
    return (unsigned short)~s;
}

// send a UDP datagram to the caller of `q` (its packet out of the tunnel)
static void answer(int tun, const unsigned char *q, const char *text) {
    unsigned char p[200] = {0x45, 0, 0, 0, 0, 0, 0, 0, 64, 17};
    int n = 28 + (int)strlen(text);
    p[3] = n;
    memcpy(p + 12, q + 16, 4), memcpy(p + 16, q + 12, 4);
    unsigned short c = sum(p, 20, 0);
    p[10] = c >> 8, p[11] = c;
    memcpy(p + 20, q + 22, 2), memcpy(p + 22, q + 20, 2);
    p[25] = n - 20;
    memcpy(p + 28, text, strlen(text));
    if (write(tun, p, n) != n) printf("FEHLER write into the tunnel\n"), fails++;
}

static int send_to(const char *ip, int port) {
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = in4(ip, port);
    int r = sendto(s, "x", 1, 0, (void *)&a, sizeof a) == 1 ? 0 : errno;
    close(s);
    return r;
}
static int begin(const char *ip, int port, int *keep) {
    int s = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    struct sockaddr_in a = in4(ip, port);
    int r = connect(s, (void *)&a, sizeof a) == 0 ? 0 : errno;
    if (keep) *keep = s;
    else close(s);
    return r;
}

static void carries(int tun) {
    unsigned char p[2000];
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = in4("10.9.0.1", 7);
    sendto(s, "frage", 5, 0, (void *)&a, sizeof a);
    int n = next(tun, p, "10.9.0.1", 3000);
    char from[20] = "";
    inet_ntop(AF_INET, p + 12, from, sizeof from);
    CHECK(n == 33 && !strcmp(from, SELF) && !memcmp(p + 28, "frage", 5), "a datagram comes out of the tunnel whole, from %s (%d bytes)", from, n);
    answer(tun, p, "antwort");
    char b[20] = "";
    struct pollfd f = {.fd = s, .events = POLLIN};
    CHECK(poll(&f, 1, 3000) > 0 && recv(s, b, sizeof b - 1, 0) == 7 && !strcmp(b, "antwort"), "and the answer goes in");
    close(s);
    // TCP: segments fit what the tunnel takes
    begin("10.9.0.1", 80, &s);
    n = next(tun, p, "10.9.0.1", 3000);
    CHECK(n >= 44 && p[9] == 6 && p[40] == 2 && (p[42] << 8 | p[43]) == 1380, "a SYN offers segments for MTU 1420 (%d)", n >= 44 ? p[42] << 8 | p[43] : 0);
    close(s);
    // nobody comes in uninvited
    int l = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in any = in4("0.0.0.0", 7201);
    if (bind(l, (void *)&any, sizeof any) || listen(l, 1)) CHECK(0, "listen");
    unsigned char syn[40] = {0x45, 0, 0, 40, 0, 0, 0, 0, 64, 6, 0, 0, 10, 9, 0, 1, 10, 9, 0, 2, 0x9c, 0x40, 7201 >> 8, 7201 & 255, 0, 0, 0, 9, 0, 0, 0, 0, 0x50, 2, 0xff, 0xff};
    unsigned short c = sum(syn, 20, 0);
    syn[10] = c >> 8, syn[11] = c;
    unsigned pseudo = 0;
    for (int i = 12; i < 20; i += 2) pseudo += syn[i] << 8 | syn[i + 1];
    c = sum(syn + 20, 20, pseudo + 6 + 20);
    syn[36] = c >> 8, syn[37] = c;
    if (write(tun, syn, 40) != 40) CHECK(0, "write");
    CHECK(next(tun, p, "10.9.0.1", 800) == 0, "a connection out of the tunnel gets no answer");
    close(l);
}

// the service looks for its server's name again while the lock holds: this one question may leave, and nobody else's
static void one_question(int tun) {
    unsigned char p[2000];
    char line[60];
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in me = in4("0.0.0.0", 0), near = in4("10.0.2.3", 53), far = in4("9.9.9.9", 53);
    socklen_t len = sizeof me;
    int r = bind(s, (void *)&me, sizeof me) || getsockname(s, (void *)&me, &len) ? errno : 0, port = ntohs(me.sin_port);
#define ASK(a) (sendto(s, "x", 1, 0, (void *)&a, sizeof a) == 1 ? 0 : errno)
    CHECK(r == 0 && port && ASK(near) == ENETUNREACH, "the service may ask no more than others (port %d, %s)", port, err(r));
    snprintf(line, sizeof line, "frage 10.0.2.3 %d", port);
    CHECK(!lock(line) && (r = ASK(near)) == 0, "unless it said so: its question leaves (%s)", err(r));
    r = send_to("10.0.2.3", 53);
    CHECK(r == ENETUNREACH, "another program's does not (%s)", err(r));
    snprintf(line, sizeof line, "frage 9.9.9.9 %d", port);
    CHECK(!lock(line) && (r = ASK(far)) == 0 && next(tun, p, "9.9.9.9", 500) == 0, "one to a public server goes around the tunnel (%s)", err(r));
    CHECK(ASK(near) == ENETUNREACH && send_to("9.9.9.9", 53) == ENETUNREACH, "one server, one port");
    CHECK(!lock("frage aus") && ASK(near) == ENETUNREACH, "and no more when it is over");
    CHECK(ASK(far) == 0 && next(tun, p, "9.9.9.9", 3000) == 29, "to a public server into the tunnel again");
    close(s);
}

static void locked(int tun) {
    unsigned char p[2000];
    int early = -1;
    int r = begin("203.0.113.9", 443, &early);
    CHECK(r == EINPROGRESS, "before the lock: an attempt over the card (%s)", err(r));
    CHECK(!lock("dns"), "lock while the server is looked for");
    // its SYN waits and goes out again without any call of the program
    long before = held();
    usleep(900000);
    CHECK(before >= 0 && held() > before, "the attempt from before the lock is held back (%ld, %ld)", before, held());
    close(early);
    r = begin("203.0.113.9", 443, NULL);
    CHECK(r == ENETUNREACH, "nothing else leaves (%s)", err(r));
    r = send_to("10.0.2.3", 53);
    CHECK(r == 0, "a name may be asked for (%s)", err(r));
    CHECK(!lock("nur " SERVER " 51820"), "lock with the server");
    CHECK(!iface("route add 0.0.0.0/1 192.0.0.8 1") && !iface("route add 128.0.0.0/1 192.0.0.8 1"), "everything into the tunnel");
    CHECK(send_to("9.9.9.9", 53) == 0 && next(tun, p, "9.9.9.9", 3000) == 29, "a question to a public server goes into the tunnel");
    r = send_to("10.0.2.3", 53);
    CHECK(r == ENETUNREACH, "none to the name server of the network (%s)", err(r));
    one_question(tun);
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = in4(SERVER, 51820), me = {0};
    r = sendto(s, "x", 1, 0, (void *)&a, sizeof a) == 1 ? 0 : errno;
    CHECK(r == 0 && next(tun, p, SERVER, 500) == 0, "the packets to the server go around the tunnel (%s)", err(r));
    socklen_t len = sizeof me;
    connect(s, (void *)&a, sizeof a), getsockname(s, (void *)&me, &len);
    close(s);
    r = send_to(SERVER, 53);
    CHECK(r == ENETUNREACH, "only they (%s)", err(r));
    int c = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in lan = in4("10.0.2.100", 8080);
    char b[20] = "";
    CHECK(connect(c, (void *)&lan, sizeof lan) == 0 && read(c, b, sizeof b - 1) > 0 && strstr(b, "LAN-OK"), "the own network stays reachable");
    close(c);
    // a connection keeps the card of its address: it would go around the tunnel
    c = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    struct sockaddr_in card = in4("10.0.2.15", 0), far = in4(FAR, 443);
    before = held();
    r = bind(c, (void *)&card, sizeof card) == 0 ? 0 : errno;
    int e = connect(c, (void *)&far, sizeof far) == 0 ? 0 : errno, inside = next(tun, p, FAR, 200);
    CHECK(r == 0 && held() > before && inside == 0, "one bound to the card's address is held back (%ld, %ld; %s, %s, %d)", before, held(), err(r), err(e), inside);
    close(c);
}

static void broken(void) {
    unsigned char p[2000];
    int tun = -1;
    usleep(400000);
    int r = begin(FAR, 443, NULL);
    CHECK(r == ENETUNREACH, "the tunnel broke: nothing goes around it (%s)", err(r));
    r = send_to("9.9.9.9", 53);
    CHECK(r == ENETUNREACH, "no names either (%s)", err(r));
    r = tunnel(&tun);
    CHECK(r == 0 && !iface("static " SELF "/24") && !iface("route add 0.0.0.0/1 192.0.0.8 1"), "it comes back (%s)", err(r));
    usleep(400000);
    CHECK(send_to("9.9.9.9", 53) == 0 && next(tun, p, "9.9.9.9", 3000) == 29, "and carries again");
    close(tun);
    CHECK(!lock("aus"), "switched off");
    usleep(400000);
    r = begin(FAR, 443, NULL);
    CHECK(r == EINPROGRESS, "everything over the card again (%s)", err(r));
}

// ---- IPv6 in the tunnel: with it switched on (`ipv6 an`), and never around a full one

#define SELF6 "fd00:9::2"
#define FAR6 "2606:4700::1111"
#define SERVER6 "2001:db8::7"

static int iface6(const char *line) {
    return put("/sys/class/net/" NAME "/ultar_ipv6", line);
}
static int rule(const char *line) {
    return put("/proc/ultar/firewall", line);
}

static struct sockaddr_in6 in6(const char *ip, int port) {
    struct sockaddr_in6 a = {.sin6_family = AF_INET6, .sin6_port = htons(port)};
    inet_pton(AF_INET6, ip, &a.sin6_addr);
    return a;
}

static int send6(const char *ip, int port) {
    int s = socket(AF_INET6, SOCK_DGRAM, 0);
    struct sockaddr_in6 a = in6(ip, port);
    int r = s < 0 ? errno : sendto(s, "x", 1, 0, (void *)&a, sizeof a) == 1 ? 0 : errno;
    close(s);
    return r;
}

static int next6(int tun, unsigned char *b, const char *dst, int ms) {
    struct in6_addr d;
    inet_pton(AF_INET6, dst, &d);
    for (int t = 0; t < ms; t += 20) {
        ssize_t n = read(tun, b, 2000);
        if (n >= 40 && b[0] >> 4 == 6 && !memcmp(b + 24, &d, 16)) return (int)n;
        if (n < 0) usleep(20000);
    }
    return 0;
}

// a packet from the far side to this device; its checksum is written at `at` of the body
static void into6(int tun, int proto, const unsigned char *body, int n, int at) {
    unsigned char p[300] = {0x60, 0, 0, 0, 0, n, proto, 64};
    inet_pton(AF_INET6, FAR6, p + 8), inet_pton(AF_INET6, SELF6, p + 24);
    memcpy(p + 40, body, n);
    unsigned pseudo = proto + n;
    for (int i = 8; i < 40; i += 2) pseudo += p[i] << 8 | p[i + 1];
    unsigned short c = sum(p + 40, n, pseudo);
    p[40 + at] = c >> 8, p[41 + at] = c;
    if (write(tun, p, 40 + n) != 40 + n) CHECK(0, "write into the tunnel");
}

static void carries6(int tun) {
    unsigned char p[2000];
    int s = socket(AF_INET6, SOCK_DGRAM, 0);
    struct sockaddr_in6 a = in6(FAR6, 7);
    sendto(s, "frage", 5, 0, (void *)&a, sizeof a);
    int n = next6(tun, p, FAR6, 3000);
    char from[50] = "", b[20] = "";
    inet_ntop(AF_INET6, p + 8, from, sizeof from);
    CHECK(n == 53 && !strcmp(from, SELF6) && !memcmp(p + 48, "frage", 5), "IPv6: a datagram comes out of the tunnel whole, from %s (%d bytes)", from, n);
    unsigned char u[15] = {p[42], p[43], p[40], p[41], 0, 15, 0, 0, 'a', 'n', 't', 'w', 'o', 'r', 't'};
    into6(tun, 17, u, 15, 6);
    struct pollfd f = {.fd = s, .events = POLLIN};
    CHECK(poll(&f, 1, 3000) > 0 && recv(s, b, sizeof b - 1, 0) == 7 && !strcmp(b, "antwort"), "IPv6: and the answer goes in");
    close(s);
    s = socket(AF_INET6, SOCK_STREAM | SOCK_NONBLOCK, 0);
    a = in6(FAR6, 80);
    connect(s, (void *)&a, sizeof a);
    n = next6(tun, p, FAR6, 3000);
    CHECK(n >= 64 && p[6] == 6 && p[60] == 2 && (p[62] << 8 | p[63]) == 1360, "IPv6: a SYN offers segments for MTU 1420 (%d)", n >= 64 ? p[62] << 8 | p[63] : 0);
    close(s);
    // a port open for the own network: with everything behind the tunnel "on its link", the internet is still not near
    int l = socket(AF_INET6, SOCK_STREAM, 0);
    struct sockaddr_in6 any = in6("::", 7202);
    CHECK(bind(l, (void *)&any, sizeof any) == 0 && listen(l, 1) == 0 && !rule("offen 7202"), "IPv6: a port open for the own network");
    const unsigned char syn[20] = {0x9c, 0x40, 7202 >> 8, 7202 & 255, 0, 0, 0, 9, 0, 0, 0, 0, 0x50, 2, 0xff, 0xff};
    into6(tun, 6, syn, 20, 16);
    CHECK(next6(tun, p, FAR6, 800) == 0, "IPv6: not for the far side of the tunnel");
    close(l), rule("zu 7202");
}

// ---- a device in the own network with a public IPv6 address, played by this program (browser.txt, "ipv6-tunnel")

static const char PAGE[] = "<!doctype html><html lang=de><meta charset=utf-8><title>Probe-Nachbar</title><style>body{margin:40px;"
                           "font:24px sans-serif;background:#fff;color:#111}</style><h1>Hier ist der Probe-Nachbar</h1><p>Selbst gebaut";

// What the neighbour <prefix>::2 says to the packet `q` of `n` bytes, on every port: a web page to `GET /`, 404 to everything
// else. The answer goes to `p`; its length, 0: none. Nothing is remembered, what comes next stands in the numbers of the
// segment: a request comes in one of its own (the browser's gate writes it at once), and the page fits into one.
static int neighbour(const unsigned char *q, int n, unsigned char *p) {
    if (n < 60 || q[0] >> 4 != 6 || q[6] != 6 || q[39] != 2) return 0;
    const unsigned char *t = q + 40;
    const char *said = (const char *)t + (t[12] >> 4) * 4;
    int len = n - 40 - (t[12] >> 4) * 4, begins = t[13] & 2, ends = t[13] & 1, asks = 0, m = begins ? 24 : 20;
    if (len < 0 || t[13] & 4 || !(len || begins || ends)) return 0;
    unsigned seq = (unsigned)t[4] << 24 | t[5] << 16 | t[6] << 8 | t[7], next = seq + len + !!begins + ends;
    memset(p, 0, 64), p[0] = 0x60, p[6] = 6, p[7] = 64;
    memcpy(p + 8, q + 24, 16), memcpy(p + 24, q + 8, 16);
    unsigned char *a = p + 40;
    memcpy(a, t + 2, 2), memcpy(a + 2, t, 2);
    if (begins) a[6] = 16; // any number to begin with
    else memcpy(a + 4, t + 8, 4);
    for (int i = 0; i < 4; i++) a[8 + i] = next >> (24 - 8 * i);
    a[12] = m << 2, a[14] = a[15] = 0xff;
    if (begins) a[20] = 2, a[21] = 4, a[22] = 1360 >> 8, a[23] = 1360 & 255; // segments of up to 1360 bytes
    for (int i = 0; i < len && i < 8; i++) asks |= said[i] == ' ' && i > 2; // "GET /", "POST /", "OPTIONS /" …
    if (asks) {
        int line = 0, front = len > 6 && !memcmp(said, "GET / ", 6);
        while (line < len && line < 120 && said[line] >= ' ') line++;
        printf("nachbar %.*s\n", line, said), fflush(stdout);
        m += sprintf((char *)a + m, "HTTP/1.1 %s\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: %d\r\nConnection: close\r\n\r\n%s",
                     front ? "200 OK" : "404 Not Found", front ? (int)sizeof PAGE - 1 : 0, front ? PAGE : "");
    }
    a[13] = begins ? 0x12 : asks ? 0x19 : 0x10; // SYN and ACK; the page, and that was all; ACK
    p[4] = m >> 8, p[5] = m;
    unsigned pseudo = 6 + m;
    for (int i = 8; i < 40; i += 2) pseudo += p[i] << 8 | p[i + 1];
    unsigned short c = sum(a, m, pseudo);
    a[16] = c >> 8, a[17] = c;
    return 40 + m;
}

// The neighbour behind the tunnel, until the program ends.
static void play(int tun) {
    unsigned char q[2000], p[2000];
    for (int n;;) {
        struct pollfd f = {.fd = tun, .events = POLLIN};
        poll(&f, 1, -1);
        if ((n = read(tun, q, sizeof q)) > 0 && (n = neighbour(q, n, p)) > 0 && write(tun, p, n) != n) perror("nachbar");
        else if (n < 0) usleep(20000);
    }
}

// Asks the neighbour at `ip` for `path`; the answer in `b`, its length. It ends with the connection.
static int page(const char *ip, const char *path, char *b, int most) {
    int s = socket(AF_INET6, SOCK_STREAM, 0), n = 0, r;
    struct sockaddr_in6 a = in6(ip, 8181);
    struct timeval t = {.tv_sec = 5};
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t), setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    if (connect(s, (void *)&a, sizeof a) == 0) dprintf(s, "GET %s HTTP/1.1\r\nHost: x\r\n\r\n", path);
    while ((r = read(s, b + n, most - 1 - n)) > 0) n += r;
    b[n] = 0;
    close(s);
    return r < 0 ? -errno : n;
}

static void six(void) {
    unsigned char p[2000];
    int tun = -1, r = tunnel(&tun);
    CHECK(r == 0 && !iface("mtu 1420") && !iface("static " SELF "/24"), "a tunnel for both (%s)", err(r));
    const char *wrong[] = {"static " SELF6 "/64", "tunnel fe80::2 ::/0", "tunnel " SELF6 " ::/129", "tunnel " SELF, "auto jetzt"};
    for (int i = 0; i < 5; i++) CHECK(iface6(wrong[i]) == EINVAL, "refused: %s", wrong[i]);
    CHECK(put("/sys/class/net/eth0/ultar_ipv6", "tunnel " SELF6 " ::/0") == EINVAL, "a card is no tunnel");
    CHECK(!iface6("tunnel " SELF6 " ::/0") && send6(FAR6, 7) == EAFNOSUPPORT, "its IPv6 address is taken while IPv6 is off");
    CHECK(!rule("ipv6 an"), "IPv6 on");
    usleep(400000);
    carries6(tun);
    CHECK(!lock("nur " SERVER " 51820") && (r = send6(FAR6, 443)) == 0 && next6(tun, p, FAR6, 3000) == 49, "IPv6: under the lock through the tunnel (%s)", err(r));
    CHECK(!lock("nur " SERVER6 " 51820"), "a server with an IPv6 address");
    send6(SERVER6, 51820);
    CHECK(next6(tun, p, SERVER6, 500) == 0, "IPv6: the packets to the server go around the tunnel");
    close(tun);
    usleep(400000);
    r = send6(FAR6, 443);
    CHECK(r == ENETUNREACH, "IPv6: the tunnel broke: nothing goes around it (%s)", err(r));
    CHECK(!lock("aus"), "the lock is open");
    // a tunnel for one network only, and without an IPv4 address
    r = tunnel(&tun);
    CHECK(r == 0 && !iface("mtu 1420") && !iface6("tunnel " SELF6 " fd00:9::/64"), "a tunnel for IPv6 only (%s)", err(r));
    usleep(200000);
    CHECK(send6("fd00:9::1", 9) == 0 && next6(tun, p, "fd00:9::1", 3000) == 49, "IPv6: its network goes in");
    send6(FAR6, 9);
    CHECK(next6(tun, p, FAR6, 500) == 0, "IPv6: nothing else does");
    // `tuntest adresse` plays a device there: a page comes whole, and so does what it does not have
    char b[2000];
    CHECK(!iface6("tunnel 2001:db8:77:9::1 2001:db8:77:9::/64"), "IPv6: another network");
    pid_t far = fork();
    if (far == 0) play(tun);
    int n = page("2001:db8:77:9::2", "/", b, sizeof b), more = page("2001:db8:77:9::2", "/angriff", b + 1000, 1000);
    CHECK(n > 0 && !strncmp(b, "HTTP/1.1 200", 12) && !strcmp(b + n - 13, "Selbst gebaut"), "IPv6: the page of a neighbour (%d)", n);
    CHECK(more > 0 && !strncmp(b + 1000, "HTTP/1.1 404", 12), "IPv6: and one it does not have (%d)", more);
    kill(far, SIGKILL), waitpid(far, NULL, 0);
    CHECK(!rule("ipv6 aus") && send6("fd00:9::1", 9) == EAFNOSUPPORT, "IPv6 off again");
    close(tun);
}

// the first word of the kernel's state, and whether the next start begins locked
static int state(const char *word, const char *kept) {
    char b[200] = "";
    int fd = open("/sys/kernel/ultar/vpn", O_RDONLY);
    if (fd < 0 || read(fd, b, sizeof b - 1) < 0) return 0;
    close(fd);
    return !strncmp(b, word, strlen(word)) && strstr(b, kept) != NULL;
}

// one of three starts; no network service runs here: what a program may do before it has spoken
static int starts(const char *part) {
    if (!strcmp(part, "merken")) {
        CHECK(state("aus", "gemerkt nein"), "nothing locked, nothing kept");
        CHECK(!lock("nur " SERVER " 51820") && state("nur", "gemerkt ja"), "a full tunnel: the lock is kept for the next start");
    } else if (!strcmp(part, "start")) {
        CHECK(state("start", "gemerkt ja"), "locked from the start");
        int r = begin(FAR, 443, NULL);
        CHECK(r == ENETUNREACH, "nothing leaves (%s)", err(r));
        r = send_to("10.0.2.3", 53);
        CHECK(r == ENETUNREACH, "no name is asked for (%s)", err(r));
        r = begin("10.0.2.100", 8080, NULL);
        CHECK(r == 0 || r == EINPROGRESS, "the own network is reached (%s)", err(r));
        CHECK(!lock("aus") && state("aus", "gemerkt nein"), "the service opens it");
        r = begin(FAR, 443, NULL);
        CHECK(r == EINPROGRESS, "everything over the card (%s)", err(r));
    } else {
        CHECK(state("aus", "gemerkt nein"), "open again at the next start");
        int r = begin(FAR, 443, NULL);
        CHECK(r == EINPROGRESS, "everything over the card (%s)", err(r));
    }
    printf("TUNTEST-%s: %s\n", part, fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}

// `tuntest adresse <a.b.c.d> [<prefix::>]`: as root on a running device, which has this address too until the program ends.
// For a test page the browser opens: its gate refuses 127.0.0.1 and every private network (geraet-ober.sh). With a prefix
// (a /64, as "2001:db8:77:9::") the device has the one in it, and the neighbour the two, once IPv6 is on.
static int hold(const char *ip, const char *prefix) {
    int tun = -1, r = tunnel(&tun);
    char line[120];
    snprintf(line, sizeof line, "static %s/32", ip);
    if (r == 0) r = iface(line);
    printf("TUNTEST-adresse: %s %s\n", ip, err(r));
    if (r == 0 && prefix) {
        snprintf(line, sizeof line, "tunnel %s1 %s/64", prefix, prefix);
        printf("TUNTEST-nachbar: %s2 %s\n", prefix, err(iface6(line)));
    }
    fflush(stdout);
    if (r == 0) play(tun);
    return 1;
}

int main(int argc, char **argv) {
    int tun = -1, second = -1, r;
    if (argc >= 3 && !strcmp(argv[1], "adresse")) return hold(argv[2], argv[3]);
    usleep(2000000); // the lease
    for (int i = 0; i < 100 && begin("10.0.2.2", 9, NULL) == ENETUNREACH; i++) usleep(100000);
    // QEMU names no router in a network without a way out: the card gets one, else nothing could go
    // around the tunnel. Nobody has its address: an attempt over it neither succeeds nor ends.
    CHECK(!put("/sys/class/net/eth0/ultar_ipv4", "static 10.0.2.15/24 10.0.2.77 10.0.2.3"), "a default route over the card");
    if (argc > 1) return starts(argv[1]);
    pid_t c = fork();
    if (c == 0) {
        prctl(PR_ULTAR_RIGHTS_DROP, RIGHT_NET_ADMIN, 0, 0, 0);
        int fd = open("/dev/net/tun", O_RDWR);
        _exit(fd < 0 && (errno == EACCES || errno == EPERM) && lock("aus") != 0 ? 0 : 1);
    }
    int st = 1;
    waitpid(c, &st, 0);
    CHECK(st == 0, "without the right: neither tunnel nor lock");
    r = tunnel(&tun);
    CHECK(r == 0, "a tunnel (%s)", err(r));
    r = tunnel(&second);
    CHECK(r == EBUSY, "only one (%s)", err(r));
    CHECK(lock("nur 1.2.3") == EINVAL && lock("nur 127.0.0.1 5") == EINVAL && lock("frage 10.0.2.3") == EINVAL, "nonsense is refused");
    CHECK(put("/sys/class/net/eth0/ultar_ipv4", "mtu 1400") == EINVAL, "the MTU of a card stays");
    CHECK(!iface("mtu 1420") && !iface("static " SELF "/24"), "address and MTU");
    usleep(400000);
    carries(tun);
    locked(tun);
    close(tun);
    broken();
    six();
    printf("TUNTEST: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}
