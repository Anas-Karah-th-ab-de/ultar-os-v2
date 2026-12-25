// nettest – the wired network on the Ultar kernel, as the network service sees it.
//
//   nettest <driver> <host-port> [dns-name]   detection, link, DHCP lease, DNS, TCP to the host, ping,
//                                             outgoing firewall blocks, renew, static address and back to DHCP
//   nettest link <0|1> [driver]               wait (20 s) until the interface's carrier is 0 / 1
//                                             (with 1 also until it holds a DHCP lease again)
//
// Interfaces come from /sys/class/net (Linux layout: address, carrier, operstate, speed, type) and
// /sys/class/net/<if>/ultar_ipv4 (address state; writes: dhcp, renew, static …). QEMU user network:
// router 10.0.2.2 (the host), DNS 10.0.2.3. Verdict line: "NETTEST: ALLES OK" / "NETTEST-LINK: ALLES OK".
#include <arpa/inet.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <netpacket/packet.h>
#include <poll.h>
#include <signal.h>
#include <sys/prctl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fails;
#define CHECK(c, ...)                                                                                                   \
    do {                                                                                                                \
        if (c) {                                                                                                        \
            printf("ok    ");                                                                                           \
        } else {                                                                                                        \
            printf("FEHLER ");                                                                                          \
            fails++;                                                                                                    \
        }                                                                                                               \
        printf(__VA_ARGS__);                                                                                            \
        printf("\n");                                                                                                   \
        fflush(stdout);                                                                                                 \
    } while (0)

static int readf(const char *path, char *buf, size_t n) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t k = read(fd, buf, n - 1);
    close(fd);
    if (k < 0) return -1;
    buf[k] = 0;
    return (int)k;
}

static int writef(const char *path, const char *text) {
    int fd = open(path, O_WRONLY);
    if (fd < 0) return -errno;
    ssize_t k = write(fd, text, strlen(text));
    int e = errno;
    close(fd);
    return k < 0 ? -e : 0;
}

static void attr(const char *ifn, const char *name, char *out, size_t n) {
    char p[256];
    snprintf(p, sizeof p, "/sys/class/net/%s/%s", ifn, name);
    if (readf(p, out, n) < 0) out[0] = 0;
    char *nl = strchr(out, '\n');
    if (nl && nl[1] == 0) *nl = 0;
}

// value of `key=` in the ultar_ipv4 text
static int field(const char *text, const char *key, char *out, size_t n) {
    size_t kl = strlen(key);
    for (const char *l = text; l && *l;) {
        if (!strncmp(l, key, kl) && l[kl] == '=') {
            const char *v = l + kl + 1, *e = strchr(v, '\n');
            size_t len = e ? (size_t)(e - v) : strlen(v);
            if (len >= n) len = n - 1;
            memcpy(out, v, len);
            out[len] = 0;
            return 1;
        }
        l = strchr(l, '\n');
        if (l) l++;
    }
    out[0] = 0;
    return 0;
}

static double now_s(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

// the interface whose driver is `drv` (NULL: the first with a carrier)
static int find_if(const char *drv, char *ifn, size_t n) {
    DIR *d = opendir("/sys/class/net");
    if (!d) return 0;
    struct dirent *e;
    int found = 0;
    while (!found && (e = readdir(d))) {
        if (e->d_name[0] == '.') continue;
        char v[64];
        attr(e->d_name, drv ? "ultar_driver" : "carrier", v, sizeof v);
        if (drv ? !strcmp(v, drv) : !strcmp(v, "1")) {
            snprintf(ifn, n, "%s", e->d_name);
            found = 1;
        }
    }
    closedir(d);
    return found;
}

static int wait_state(const char *ifn, const char *state, double secs, char *ipv4, size_t n) {
    char p[256], st[32];
    snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", ifn);
    double end = now_s() + secs;
    do {
        if (readf(p, ipv4, n) > 0 && field(ipv4, "state", st, sizeof st) && !strcmp(st, state)) return 1;
        usleep(100000);
    } while (now_s() < end);
    return 0;
}

// a DNS question for an A record; returns the answer's rcode (>= 0), -1 without an answer
static int dns_query(const char *server, const char *name, int *answers, char *first, size_t fn) {
    unsigned char q[512], r[1500];
    int len = 12;
    memset(q, 0, sizeof q);
    q[0] = 0x55;
    q[1] = 0x4c;
    q[2] = 0x01; // recursion desired
    q[5] = 1;    // one question
    const char *s = name;
    while (*s) {
        const char *dot = strchr(s, '.');
        int l = dot ? (int)(dot - s) : (int)strlen(s);
        q[len++] = (unsigned char)l;
        memcpy(q + len, s, l);
        len += l;
        s += l + (dot ? 1 : 0);
    }
    q[len++] = 0;
    q[len++] = 0;
    q[len++] = 1; // A
    q[len++] = 0;
    q[len++] = 1; // IN
    int u = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(53)};
    inet_pton(AF_INET, server, &a.sin_addr);
    int rc = -1;
    for (int attempt = 0; attempt < 10 && rc < 0; attempt++) {
        sendto(u, q, len, 0, (void *)&a, sizeof a);
        struct pollfd pf = {.fd = u, .events = POLLIN};
        if (poll(&pf, 1, 3000) <= 0) continue;
        ssize_t k = recv(u, r, sizeof r, 0);
        if (k < 12 || r[0] != 0x55 || r[1] != 0x4c || !(r[2] & 0x80)) continue;
        rc = r[3] & 0x0f;
        *answers = r[6] << 8 | r[7];
        // first A record: skip the question, then walk the answers
        int p = 12;
        while (p < k && r[p]) p += r[p] + 1;
        p += 5;
        first[0] = 0;
        for (int i = 0; i < *answers && p + 12 <= k; i++) {
            if ((r[p] & 0xc0) == 0xc0) p += 2;
            else {
                while (p < k && r[p]) p += r[p] + 1;
                p++;
            }
            int type = r[p] << 8 | r[p + 1], rdlen = r[p + 8] << 8 | r[p + 9];
            p += 10;
            if (type == 1 && rdlen == 4 && p + 4 <= k) {
                snprintf(first, fn, "%d.%d.%d.%d", r[p], r[p + 1], r[p + 2], r[p + 3]);
                break;
            }
            p += rdlen;
        }
    }
    close(u);
    return rc;
}

// TCP to the host's test listener: send a line, expect "OK <line>"
static int tcp_to(const char *ip, int port, const char *line);
static int tcp_host(int port, const char *line) {
    return tcp_to("10.0.2.2", port, line);
}

static int tcp_to(const char *ip, int port, const char *line) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    inet_pton(AF_INET, ip, &a.sin_addr);
    if (connect(s, (void *)&a, sizeof a)) {
        printf("       connect: %s\n", strerror(errno));
        close(s);
        return 0;
    }
    char out[128], in[256] = {0};
    snprintf(out, sizeof out, "%s\n", line);
    write(s, out, strlen(out));
    size_t got = 0;
    double end = now_s() + 10;
    while (got < sizeof in - 1 && !strchr(in, '\n') && now_s() < end) {
        struct pollfd pf = {.fd = s, .events = POLLIN};
        if (poll(&pf, 1, 1000) <= 0) continue;
        ssize_t k = read(s, in + got, sizeof in - 1 - got);
        if (k <= 0) break;
        got += k;
    }
    close(s);
    char want[160];
    snprintf(want, sizeof want, "OK %s\n", line);
    return !strcmp(in, want);
}

// errno of a connect / sendto to ip:port (0: it went out)
static int connect_err(const char *ip, int port) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    inet_pton(AF_INET, ip, &a.sin_addr);
    int e = connect(s, (void *)&a, sizeof a) ? errno : 0;
    close(s);
    return e;
}

static int sendto_err(const char *ip, int port) {
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    inet_pton(AF_INET, ip, &a.sin_addr);
    int e = sendto(s, "x", 1, 0, (void *)&a, sizeof a) < 0 ? errno : 0;
    close(s);
    return e;
}

// rules for /proc/ultar/firewall: every line holds at once, one that is no rule is told (EINVAL)
static int fw(const char *rules) {
    int fd = open("/proc/ultar/firewall", O_WRONLY | O_TRUNC);
    if (fd < 0) return -errno;
    ssize_t k = write(fd, rules, strlen(rules));
    int e = errno;
    close(fd);
    return k == (ssize_t)strlen(rules) ? 0 : -e;
}

// Outgoing blocks of the kernel's firewall (drivers/kernel/firewall): a blocked port or address ends
// connect and sendto with EPERM before anything is sent, the rest of the network is untouched, and
// lifting the block opens the way again.
static void firewall_out(int port, const char *dns, const char *name) {
    char rule[96];
    snprintf(rule, sizeof rule, "sperre tcp %d\nsperre ziel 10.0.2.2\n", port);
    CHECK(fw(rule) == 0, "firewall: sperre tcp %d, sperre ziel 10.0.2.2", port);
    CHECK(connect_err("10.0.2.2", port) == EPERM, "firewall: connect to the blocked host refused (EPERM)");
    CHECK(sendto_err("10.0.2.2", 9) == EPERM, "firewall: sendto to the blocked host refused (EPERM)");
    int answers = 0;
    char first[32] = "";
    CHECK(dns_query(dns, name, &answers, first, sizeof first) >= 0, "firewall: DNS %s still answers", dns);
    snprintf(rule, sizeof rule, "entsperre ziel 10.0.2.2\n");
    CHECK(fw(rule) == 0 && connect_err("10.0.2.2", port) == EPERM, "firewall: the port block alone still holds");
    snprintf(rule, sizeof rule, "entsperre tcp %d\n", port);
    CHECK(fw(rule) == 0 && tcp_host(port, "ultar-frei"), "firewall: blocks lifted, TCP to the host again");
    snprintf(rule, sizeof rule, "sperre tcp %d\nsperre alles\n", port);
    CHECK(fw(rule) == -EINVAL && connect_err("10.0.2.2", port) == EPERM, "firewall: a line that is no rule is told, the other holds");
    snprintf(rule, sizeof rule, "# lifted\nentsperre tcp %d # again\n", port);
    CHECK(fw(rule) == 0 && connect_err("10.0.2.2", port) == 0, "firewall: comments are none");
}

// One ICMP echo through a ping socket (SOCK_DGRAM: the kernel sets the identifier, the answer comes without
// its IP header) or a raw socket (root: own identifier, the answer with its IP header). 1: the matching
// echo reply arrived within 3 s.
static int echo(int raw, const char *ip) {
    int s = socket(AF_INET, raw ? SOCK_RAW : SOCK_DGRAM, IPPROTO_ICMP);
    if (s < 0) {
        printf("       icmp socket (%s): %s\n", raw ? "raw" : "dgram", strerror(errno));
        return 0;
    }
    unsigned char m[64] = {8, 0, 0, 0, 0x12, 0x34, 0, 7};
    memcpy(m + 8, "ultar-nettest-echo", 18);
    unsigned sum = 0;
    for (int i = 0; i < 26; i += 2) sum += (m[i] << 8) | m[i + 1];
    while (sum >> 16) sum = (sum & 0xffff) + (sum >> 16);
    m[2] = (unsigned char)(~sum >> 8);
    m[3] = (unsigned char)~sum;
    struct sockaddr_in a = {.sin_family = AF_INET};
    inet_pton(AF_INET, ip, &a.sin_addr);
    if (sendto(s, m, 26, 0, (void *)&a, sizeof a) != 26) {
        printf("       icmp sendto: %s\n", strerror(errno));
        close(s);
        return 0;
    }
    int ok = 0;
    double end = now_s() + 3;
    while (!ok && now_s() < end) {
        struct pollfd pf = {.fd = s, .events = POLLIN};
        if (poll(&pf, 1, 500) <= 0) continue;
        unsigned char in[256];
        ssize_t k = recv(s, in, sizeof in, 0);
        int off = raw && k > 0 ? (in[0] & 0xf) * 4 : 0;
        // an echo reply with our sequence and data; through the raw socket also with our identifier
        ok = k >= off + 26 && in[off] == 0 && in[off + 7] == 7 && !memcmp(in + off + 8, m + 8, 18) &&
             (!raw || (in[off + 4] == 0x12 && in[off + 5] == 0x34));
    }
    close(s);
    return ok;
}

// What a ping socket refuses: anything but an echo request; a raw ICMP socket for a user other than root.
static void echo_limits(void) {
    int s = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP);
    unsigned char m[8] = {3, 0, 0, 0, 0, 0, 0, 0};
    struct sockaddr_in a = {.sin_family = AF_INET};
    inet_pton(AF_INET, "127.0.0.1", &a.sin_addr);
    CHECK(s >= 0 && sendto(s, m, 8, 0, (void *)&a, sizeof a) < 0 && errno == EINVAL, "ping socket: no ICMP but an echo request (EINVAL)");
    close(s);
    pid_t c = fork();
    if (c == 0) {
        if (setuid(65534)) _exit(2);
        int r = socket(AF_INET, SOCK_RAW, IPPROTO_ICMP);
        int p = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP);
        _exit(r < 0 && errno == EPERM && p >= 0 ? 0 : 1);
    }
    int st = -1;
    waitpid(c, &st, 0);
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "user 65534: ping socket yes, raw ICMP socket no (EPERM)");
}

// One write of 512 KiB on a blocking TCP socket delivers everything (the send window holds 64 KiB:
// the call waits for acknowledgements instead of stopping short or failing with EAGAIN), and the
// other end receives every byte. Over the loopback to a child that reads.
// One write of `n` bytes on a blocking socket to a reader on loopback that starts reading after `pause_ms`:
// everything arrives. With a pause the receive window (1 MiB) closes and opens again – the writer probes it.
static int send_whole(int n, int pause_ms, int port) {
    int l = socket(AF_INET, SOCK_STREAM, 0), one = 1;
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    inet_pton(AF_INET, "127.0.0.1", &a.sin_addr);
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    if (l < 0 || bind(l, (void *)&a, sizeof a) || listen(l, 1)) {
        printf("       listener: %s\n", strerror(errno));
        return 0;
    }
    pid_t c = fork();
    if (c == 0) {
        int s = accept(l, NULL, NULL);
        static char in[65536];
        long got = 0;
        ssize_t k;
        usleep(pause_ms * 1000);
        while (s >= 0 && (k = read(s, in, sizeof in)) > 0) got += k;
        _exit(got == n ? 0 : 1);
    }
    close(l);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    static char out[3 << 20];
    memset(out, 'u', n);
    double t0 = now_s();
    ssize_t w = s >= 0 && connect(s, (void *)&a, sizeof a) == 0 ? write(s, out, n) : -1;
    if (w != n) printf("       write: %zd of %d (%s)\n", w, n, w < 0 ? strerror(errno) : "short");
    if (s >= 0) close(s);
    int st = -1;
    waitpid(c, &st, 0);
    printf("       %d KiB, reader starts after %d ms: %.2f s\n", n >> 10, pause_ms, now_s() - t0);
    return w == n && WIFEXITED(st) && WEXITSTATUS(st) == 0;
}

// how many TCP sockets /proc/net/tcp lists with this local port
static int on_port(int port) {
    char l[256];
    int n = 0;
    FILE *f = fopen("/proc/net/tcp", "r");
    while (f && fgets(l, sizeof l, f)) {
        unsigned p;
        if (sscanf(l, " %*d: %*8x:%x", &p) == 1 && p == (unsigned)port) n++;
    }
    if (f) fclose(f);
    return n;
}

// a listener that is closed with connections nobody accepted: their peers read ECONNRESET and nothing of them
// stays in the kernel; the one accepted before goes on, and the port is free again at once
static void listener_closed(int port) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int l = socket(AF_INET, SOCK_STREAM, 0), c[5], took, reset = 0, on = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
    CHECK(bind(l, (void *)&a, sizeof a) == 0 && listen(l, 8) == 0, "listener on port %d", port);
    for (int i = 0; i < 5; i++) {
        c[i] = socket(AF_INET, SOCK_STREAM, 0);
        if (connect(c[i], (void *)&a, sizeof a) != 0) perror("connect");
    }
    took = accept(l, NULL, NULL);
    // a waiting connection may already hold data
    if (write(c[4], "unread", 6) != 6) perror("write");
    int before = on_port(port);
    close(l);
    for (int i = 1; i < 5; i++) {
        char b[8];
        struct timeval t = {3, 0};
        setsockopt(c[i], SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
        errno = 0;
        if (read(c[i], b, sizeof b) == -1 && errno == ECONNRESET) reset++;
    }
    int after = on_port(port);
    CHECK(before == 6 && reset == 4 && after == 1, "listener closed: %d of 4 connections nobody accepted are reset, sockets on its port %d -> %d", reset, before, after);
    char b[8] = "";
    CHECK(took >= 0 && write(c[0], "ping", 4) == 4 && read(took, b, sizeof b) == 4 && !memcmp(b, "ping", 4), "the accepted connection goes on without its listener");
    int l2 = socket(AF_INET, SOCK_STREAM, 0);
    setsockopt(l2, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
    CHECK(bind(l2, (void *)&a, sizeof a) == 0 && listen(l2, 8) == 0, "the port can be taken again at once");
    close(l2);
    close(took);
    for (int i = 0; i < 5; i++) close(c[i]);
}

// SO_RCVTIMEO and SO_SNDTIMEO end a blocking call in time; SO_TYPE, SO_ACCEPTCONN, accept on what does not listen, and
// a thread waiting in accept wakes up when the listener is shut down - all as on Linux
// This device's own address on the network (finding N-2): a service there is reached from here although no rule opens
// its port to the outside, also with a datagram, and a port nobody listens on says so at once instead of never.
static void own_address(const char *address) {
    char ip[32];
    snprintf(ip, sizeof ip, "%.*s", (int)strcspn(address, "/"), address);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(47023)};
    inet_pton(AF_INET, ip, &a.sin_addr);
    int l = socket(AF_INET, SOCK_STREAM, 0), u = socket(AF_INET, SOCK_DGRAM, 0), c = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(bind(l, (void *)&a, sizeof a) == 0 && listen(l, 4) == 0 && bind(u, (void *)&a, sizeof a) == 0, "a service on %s:47023, no rule opens it", ip);
    struct timeval t = {4, 0};
    setsockopt(c, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    int r = connect(c, (void *)&a, sizeof a) == 0 ? 0 : errno, s = r ? -1 : accept(l, NULL, NULL);
    char b[8] = "";
    CHECK(r == 0 && write(c, "eigen", 5) == 5 && read(s, b, sizeof b) == 5 && !memcmp(b, "eigen", 5), "reached from the device itself (%s)", strerror(r));
    struct pollfd f = {.fd = u, .events = POLLIN};
    CHECK(sendto_err(ip, 47023) == 0 && poll(&f, 1, 3000) > 0 && recv(u, b, sizeof b, 0) == 1, "a datagram too");
    close(c), close(s), close(l), close(u);
    double began = now_s();
    r = connect_err(ip, 47024);
    CHECK(r == ECONNREFUSED && now_s() - began < 2, "a closed port on it: %s after %.2f s", strerror(r), now_s() - began);
}

static int in_time(double began, double least, double most) { double d = now_s() - began; return d >= least && d <= most; }

static int opt_int(int s, int opt) {
    int v = -1;
    socklen_t l = sizeof v;
    return getsockopt(s, SOL_SOCKET, opt, &v, &l) == 0 ? v : -1;
}

static void timeouts(int port) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    struct timeval t = {0, 300000}, back = {9, 9};
    socklen_t l = sizeof back;
    char b[8];
    int s = socket(AF_INET, SOCK_STREAM, 0), c = socket(AF_INET, SOCK_STREAM, 0), u = socket(AF_INET, SOCK_DGRAM, 0);
    bind(s, (void *)&a, sizeof a);
    CHECK(accept(s, NULL, NULL) == -1 && errno == EINVAL, "accept on a socket that does not listen: EINVAL");
    listen(s, 4);
    CHECK(opt_int(u, SO_TYPE) == SOCK_DGRAM && opt_int(c, SO_TYPE) == SOCK_STREAM && opt_int(s, SO_ACCEPTCONN) == 1 && opt_int(c, SO_ACCEPTCONN) == 0,
          "SO_TYPE tells UDP from TCP, SO_ACCEPTCONN a listener");
    int set = setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t) == 0 && setsockopt(u, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t) == 0;
    CHECK(set && getsockopt(u, SOL_SOCKET, SO_RCVTIMEO, &back, &l) == 0 && back.tv_sec == 0 && back.tv_usec == 300000, "SO_RCVTIMEO is kept");
    double began = now_s();
    CHECK(accept(s, NULL, NULL) == -1 && errno == EAGAIN && in_time(began, 0.25, 3), "accept with SO_RCVTIMEO 300 ms: EAGAIN after %.2f s", now_s() - began);
    began = now_s();
    CHECK(recv(u, b, sizeof b, 0) == -1 && errno == EAGAIN && in_time(began, 0.25, 3), "UDP receive with SO_RCVTIMEO: EAGAIN after %.2f s", now_s() - began);
    connect(c, (void *)&a, sizeof a);
    int p = accept(s, NULL, NULL);
    setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
    int right = 1;
    for (int i = 0; i < 3; i++) { // data in between: each read has its full time
        began = now_s();
        right &= read(c, b, sizeof b) == -1 && errno == EAGAIN && in_time(began, 0.25, 3);
        right &= write(p, "x", 1) == 1 && read(c, b, sizeof b) == 1;
    }
    CHECK(right, "TCP read with SO_RCVTIMEO: EAGAIN each time, data in between arrives");
    // the peer reads nothing: its window closes
    static char big[4 << 20];
    setsockopt(c, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    began = now_s();
    ssize_t n = write(c, big, sizeof big), m = n;
    for (int i = 0; i < 8 && m > 0; i++) m = write(c, big, sizeof big);
    CHECK(n > 0 && m == -1 && errno == EAGAIN && in_time(began, 0.5, 9), "TCP write with SO_SNDTIMEO: %zd bytes, then EAGAIN, %.2f s", n, now_s() - began);
    close(p), close(c), close(u);
    t.tv_usec = 0;
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
    pid_t k = fork();
    if (k == 0) {
        usleep(300000);
        shutdown(s, SHUT_RDWR);
        _exit(0);
    }
    alarm(10); // (without the wake-up the call would never return)
    began = now_s();
    CHECK(accept(s, NULL, NULL) == -1 && errno == EINVAL && in_time(began, 0.2, 5), "shutdown of a listener wakes accept: EINVAL");
    alarm(0);
    waitpid(k, NULL, 0);
    close(s);
}

static volatile sig_atomic_t alarms;
static void on_alarm(int sig) { (void)sig; alarms++; }

// The interval timer (`setitimer`, `alarm`): ping sends every further request from its SIGALRM handler.
static int timer_ticks(void) {
    struct sigaction sa = {.sa_handler = on_alarm, .sa_flags = SA_RESTART};
    sigaction(SIGALRM, &sa, NULL);
    struct itimerval it = {.it_interval = {0, 50000}, .it_value = {0, 50000}}, left;
    alarms = 0;
    if (setitimer(ITIMER_REAL, &it, NULL)) return 0;
    double end = now_s() + 0.4;
    while (now_s() < end) usleep(10000);
    int got = alarms, cur = getitimer(ITIMER_REAL, &left) == 0 && left.it_interval.tv_usec == 50000;
    struct itimerval off = {0};
    setitimer(ITIMER_REAL, &off, NULL);
    alarm(30);
    unsigned rest = alarm(0);
    signal(SIGALRM, SIG_DFL);
    printf("       %d SIGALRM in 0.4 s at 50 ms, alarm(30) then alarm(0) reports %u s\n", got, rest);
    return got >= 4 && got <= 9 && cur && rest == 30;
}

static int link_mode(int want, const char *drv) {
    char ifn[64], v[32], ipv4[1024];
    if (!find_if(drv, ifn, sizeof ifn)) {
        CHECK(0, "interface with driver %s", drv ? drv : "(any)");
        return 1;
    }
    double t0 = now_s(), end = t0 + 20;
    do {
        attr(ifn, "carrier", v, sizeof v);
        if (atoi(v) == want) break;
        usleep(100000);
    } while (now_s() < end);
    char op[32], lc[32];
    attr(ifn, "operstate", op, sizeof op);
    attr(ifn, "ultar_link_changes", lc, sizeof lc);
    CHECK(atoi(v) == want, "%s: carrier %s operstate %s after %.1f s (link changes %s)", ifn, v, op, now_s() - t0, lc);
    if (want) {
        int bound = wait_state(ifn, "bound", 20, ipv4, sizeof ipv4);
        char addr[64];
        field(ipv4, "address", addr, sizeof addr);
        CHECK(bound && addr[0], "%s: DHCP lease again after the cable came back (%s)", ifn, addr);
    }
    printf("NETTEST-LINK: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}

/* The interface whose address starts with `net` (e.g. "10.0.3."), once it holds one (state bound). */
static int if_of_net(const char *net, double secs, char *ifn, size_t n, char *ipv4, size_t in) {
    double end = now_s() + secs;
    do {
        DIR *d = opendir("/sys/class/net");
        struct dirent *e;
        while (d && (e = readdir(d))) {
            char p[160], addr[64], st[32];
            if (e->d_name[0] == '.' || !strcmp(e->d_name, "lo")) continue;
            snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", e->d_name);
            if (readf(p, ipv4, in) > 0 && field(ipv4, "state", st, sizeof st) && !strcmp(st, "bound") &&
                field(ipv4, "address", addr, sizeof addr) && !strncmp(addr, net, strlen(net))) {
                snprintf(ifn, n, "%s", e->d_name);
                closedir(d);
                return 1;
            }
        }
        if (d) closedir(d);
        usleep(200000);
    } while (now_s() < end);
    return 0;
}

static int active_of(const char *ifn) {
    char p[160], t[1024], a[8] = "";
    snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", ifn);
    return readf(p, t, sizeof t) > 0 && field(t, "active", a, sizeof a) && !strcmp(a, "1");
}

/* Two interfaces in two networks (10.0.2.0/24 and 10.0.3.0/24, each with its own router): both
 * networks are reached at once, the default route follows metric and link.
 *   zwei <port> beide | aus | ein      (aus/ein: the cable of the 10.0.2 interface is out / back) */
static int zwei_mode(int port, const char *phase) {
    char a[32] = "", b[32] = "", t[1024], routes[2048] = "", p[160], m[32] = "";
    int hb = if_of_net("10.0.3.", 30, b, sizeof b, t, sizeof t);
    CHECK(hb, "second network: %s holds an address of 10.0.3.0/24", b);
    if (!strcmp(phase, "aus")) {
        double end = now_s() + 20;
        while (now_s() < end && !active_of(b)) usleep(200000);
        readf("/proc/net/ultar_routes", routes, sizeof routes);
        CHECK(active_of(b), "cable out: %s carries the default route", b);
        CHECK(!strstr(routes, "10.0.2.0/24") && strstr(routes, "10.0.3.0/24"), "cable out: only the second network is routed");
        CHECK(tcp_to("10.0.3.2", port, "aus"), "cable out: TCP through the second network");
    } else {
        int ha = if_of_net("10.0.2.", 30, a, sizeof a, t, sizeof t);
        CHECK(ha && strcmp(a, b), "first network: %s holds an address of 10.0.2.0/24", a);
        CHECK(field(t, "metric", m, sizeof m) && atoi(m) > 0, "%s: metric %s", a, m);
        readf("/proc/net/ultar_routes", routes, sizeof routes);
        int defaults = 0;
        for (char *q = routes; (q = strstr(q, "0.0.0.0/0 ")); q++) defaults++;
        CHECK(strstr(routes, "10.0.2.0/24") && strstr(routes, "10.0.3.0/24") && defaults == 2, "routes: both networks, two default routes");
        CHECK(active_of(a) + active_of(b) == 1, "exactly one interface carries the default route");
        CHECK(tcp_to("10.0.2.2", port, "eins"), "TCP through the first network (%s)", a);
        CHECK(tcp_to("10.0.3.2", port, "zwei"), "TCP through the second network (%s) at the same time", b);
        if (!strcmp(phase, "beide")) {
            /* the metric decides: a lower one on the second interface takes the default route, automatic gives it back */
            snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", b);
            int w = !writef(p, "metric 1");
            CHECK(w && active_of(b) && !active_of(a), "metric 1 on %s: it carries the default route", b);
            CHECK(tcp_to("10.0.2.2", port, "drei"), "the first network is still reached directly");
            snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", a);
            w = !writef(p, "metric 1");
            snprintf(p, sizeof p, "/sys/class/net/%s/ultar_ipv4", b);
            w = w && !writef(p, "metric auto");
            CHECK(w && active_of(a) && !active_of(b), "metric 1 on %s, automatic on %s: back", a, b);
            CHECK(writef(p, "metric viel") != 0, "a bad metric is refused");
        }
    }
    printf(fails ? "NETTEST-ZWEI: %d FEHLER\n" : "NETTEST-ZWEI: ALLES OK\n", fails);
    return fails != 0;
}

/* frames of the type EAPOL on interface `ifn` (802.1X, OFFEN-PLAN 8.5): the only ones a program gets at, with NET_ADMIN */
static void eapol_frames(const char *ifn) {
    unsigned char f[18] = {1, 0x80, 0xc2, 0, 0, 3, 2, 2, 2, 2, 2, 2, 0x88, 0x8e, 1, 1, 0, 0};
    struct sockaddr_ll a = {.sll_family = AF_PACKET, .sll_protocol = htons(0x888e)};
    char n[16];
    int s = socket(AF_PACKET, SOCK_RAW, htons(0x0800));
    CHECK(s == -1 && errno == EPROTONOSUPPORT, "packet socket for IPv4 frames is refused");
    s = socket(AF_PACKET, SOCK_RAW, htons(0x0003));
    CHECK(s == -1 && errno == EPROTONOSUPPORT, "packet socket for all frames is refused");
    s = socket(AF_PACKET, SOCK_RAW, htons(0x888e));
    CHECK(s >= 0, "packet socket for EAPOL");
    CHECK(send(s, f, sizeof f, 0) == -1 && errno == ENOTCONN, "EAPOL without an interface");
    a.sll_ifindex = 1;
    CHECK(bind(s, (struct sockaddr *)&a, sizeof a) == -1 && errno == ENODEV, "EAPOL on the loopback is refused");
    attr(ifn, "ifindex", n, sizeof n);
    a.sll_ifindex = atoi(n);
    CHECK(bind(s, (struct sockaddr *)&a, sizeof a) == 0, "EAPOL bound to %s (%s)", ifn, n);
    CHECK(send(s, f, sizeof f, 0) == sizeof f, "EAPOL-Start leaves");
    f[13] = 0;
    CHECK(send(s, f, sizeof f, 0) == -1 && errno == EINVAL, "a frame of another type does not leave");
    close(s);
    pid_t c = fork();
    if (c == 0) {
        prctl(0x554c5201, 2UL, 0, 0, 0); /* the right NET_ADMIN given up */
        _exit(socket(AF_PACKET, SOCK_RAW, htons(0x888e)) == -1 && errno == EPERM ? 0 : 1);
    }
    int st = 1;
    CHECK(waitpid(c, &st, 0) == c && st == 0, "EAPOL without the right NET_ADMIN is refused");
}

/* nettest senden|holen <address> <port> <KiB>: one transfer with a known content, timed (tcp-verlust.py is the other end:
 * it answers the bytes sent with their number, and to a number of KiB it sends them) */
static int transfer(int sending, const char *addr, int port, long kib) {
    static unsigned char piece[65536];
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    struct timespec t0, t1;
    long long done = 0, want = kib * 1024LL, right = 1, told = 0;
    int s = socket(AF_INET, SOCK_STREAM, 0);
    inet_pton(AF_INET, addr, &a.sin_addr);
    if (s < 0 || connect(s, (struct sockaddr *)&a, sizeof a) != 0) return printf("UEBERTRAGEN: verbinden errno %d\n", errno), 1;
    for (unsigned i = 0; i < sizeof piece; i++) piece[i] = i;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    if (sending) {
        memcpy(piece + sizeof piece - 4, "ENDE", 4);
        for (long k = 64; k <= kib; k += 64) {
            piece[sizeof piece - 1] = k < kib ? 'x' : 'E';
            for (size_t at = 0; at < sizeof piece;) {
                ssize_t n = send(s, piece + at, sizeof piece - at, 0);
                if (n <= 0) return printf("UEBERTRAGEN: senden errno %d\n", errno), 1;
                at += n;
            }
            done += sizeof piece;
        }
        if (recv(s, &told, 8, MSG_WAITALL) != 8 || told != done) right = 0;
    } else {
        long long ask = kib;
        ssize_t n = send(s, &ask, 8, 0);
        while ((n = recv(s, piece, sizeof piece, 0)) > 0) {
            for (ssize_t i = 0; i < n; i += 97) right &= piece[i] == (unsigned char)(done + i);
            done += n;
        }
    }
    clock_gettime(CLOCK_MONOTONIC, &t1);
    long ms = (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1000000;
    close(s);
    printf("UEBERTRAGEN: %s %lld %ld ms\n", right && done == want ? "ok" : "falsch", done, ms > 0 ? ms : 1);
    return !(right && done == want);
}

/* nettest still <address> <port> <limit>: the other end stops answering (tcp-verlust.py cuts the cable). With limit 0
 * keep-alive has to notice it: a question after one second of silence, one each second, three without an answer. Else
 * TCP_USER_TIMEOUT of that many ms has to, for a byte that is under way. Each option says what holds, before and after. */
static int silence(const char *addr, int port, int limit) {
    const int opts[][4] = {{SOL_SOCKET, SO_KEEPALIVE, 0, !limit},
                           {IPPROTO_TCP, TCP_KEEPIDLE, 7200, 1},
                           {IPPROTO_TCP, TCP_KEEPINTVL, 75, 1},
                           {IPPROTO_TCP, TCP_KEEPCNT, 9, 3},
                           {IPPROTO_TCP, TCP_USER_TIMEOUT, 0, limit}};
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port)};
    struct timespec t0, t1;
    int s = socket(AF_INET, SOCK_STREAM, 0), none = 0;
    char b = 'x';
    inet_pton(AF_INET, addr, &a.sin_addr);
    if (s < 0 || connect(s, (struct sockaddr *)&a, sizeof a) != 0) return printf("UEBERTRAGEN: verbinden errno %d\n", errno), 1;
    for (int i = 0; i < 5; i++) {
        int was = -1, now = -1;
        socklen_t n = sizeof was, m = sizeof now;
        getsockopt(s, opts[i][0], opts[i][1], &was, &n);
        int r = setsockopt(s, opts[i][0], opts[i][1], &opts[i][3], sizeof(int));
        getsockopt(s, opts[i][0], opts[i][1], &now, &m);
        if (r || was != opts[i][2] || now != opts[i][3]) return printf("UEBERTRAGEN: Option %d war %d, ist %d\n", opts[i][1], was, now), 1;
    }
    if (!setsockopt(s, IPPROTO_TCP, TCP_KEEPCNT, &none, sizeof none)) return printf("UEBERTRAGEN: TCP_KEEPCNT 0 angenommen\n"), 1;
    if (limit) {
        sleep(1);
        if (send(s, &b, 1, 0) != 1) return printf("UEBERTRAGEN: senden errno %d\n", errno), 1;
    }
    clock_gettime(CLOCK_MONOTONIC, &t0);
    int e = recv(s, &b, 1, 0) < 0 ? errno : 0;
    clock_gettime(CLOCK_MONOTONIC, &t1);
    close(s);
    printf("UEBERTRAGEN: %s %d %ld ms\n", e == ETIMEDOUT ? "ok" : "falsch", e, (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1000000);
    return e != ETIMEDOUT;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc == 5 && !strcmp(argv[1], "still")) return silence(argv[2], atoi(argv[3]), atoi(argv[4]));
    if (argc == 5 && (!strcmp(argv[1], "senden") || !strcmp(argv[1], "holen"))) return transfer(argv[1][0] == 's', argv[2], atoi(argv[3]), atol(argv[4]));
    if (argc >= 4 && !strcmp(argv[1], "zwei")) return zwei_mode(atoi(argv[2]), argv[3]);
    if (argc >= 3 && !strcmp(argv[1], "link")) return link_mode(atoi(argv[2]), argc > 3 ? argv[3] : NULL);
    if (argc < 3) {
        fprintf(stderr, "nettest <driver> <host-port> [dns-name] | nettest link <0|1> [driver]\n");
        return 2;
    }
    const char *drv = argv[1];
    int port = atoi(argv[2]);
    const char *name = argc > 3 ? argv[3] : "localhost"; // any answer counts, NXDOMAIN too: the test machine's resolver is needed, the internet is not

    // 0. a device that was just plugged in (USB hot-plug) is bound at the kernel's next network poll:
    //    wait up to 15 s for the interface of the driver under test; a socket call drives the poll
    {
        char w[64];
        for (int i = 0; i < 75 && !find_if(drv, w, sizeof w); i++) {
            int u = socket(AF_INET, SOCK_DGRAM | SOCK_NONBLOCK, 0);
            if (u >= 0) {
                char b[4];
                recv(u, b, sizeof b, 0);
                close(u);
            }
            usleep(200000);
        }
    }

    // 1. every interface as Linux shows it
    DIR *d = opendir("/sys/class/net");
    CHECK(d != NULL, "/sys/class/net is listed");
    struct dirent *e;
    int count = 0;
    while (d && (e = readdir(d))) {
        if (e->d_name[0] == '.') continue;
        char mac[32], car[8], op[16], sp[16], ty[8], dr[32], pci[32];
        attr(e->d_name, "address", mac, sizeof mac);
        attr(e->d_name, "carrier", car, sizeof car);
        attr(e->d_name, "operstate", op, sizeof op);
        attr(e->d_name, "speed", sp, sizeof sp);
        attr(e->d_name, "type", ty, sizeof ty);
        attr(e->d_name, "ultar_driver", dr, sizeof dr);
        attr(e->d_name, "ultar_pci", pci, sizeof pci);
        printf("       %s: driver %s pci %s mac %s carrier %s operstate %s speed %s type %s\n", e->d_name, dr, pci, mac, car, op, sp, ty);
        CHECK(strlen(mac) == 17 && strcmp(mac, "00:00:00:00:00:00") && !strcmp(ty, "1"), "%s: MAC and type", e->d_name);
        count++;
    }
    if (d) closedir(d);
    CHECK(count > 0, "%d interface(s)", count);

    // 2. the interface of the driver under test: link, speed, lease
    char ifn[64], v[64], ipv4[1024];
    if (!find_if(drv, ifn, sizeof ifn)) {
        CHECK(0, "an interface with driver %s", drv);
        printf("NETTEST: FEHLER\n");
        return 1;
    }
    attr(ifn, "carrier", v, sizeof v);
    CHECK(!strcmp(v, "1"), "%s (%s): carrier 1", ifn, drv);
    attr(ifn, "operstate", v, sizeof v);
    CHECK(!strcmp(v, "up"), "%s: operstate up", ifn);
    attr(ifn, "speed", v, sizeof v);
    printf("       %s: speed %s Mbit/s\n", ifn, v);
    int bound = wait_state(ifn, "bound", 20, ipv4, sizeof ipv4);
    char addr[64], gw[64], dns[64], lease[32], active[8];
    field(ipv4, "address", addr, sizeof addr);
    field(ipv4, "gateway", gw, sizeof gw);
    field(ipv4, "dns", dns, sizeof dns);
    field(ipv4, "lease", lease, sizeof lease);
    field(ipv4, "active", active, sizeof active);
    CHECK(bound && !strncmp(addr, "10.0.2.", 7) && !strcmp(gw, "10.0.2.2") && dns[0] && atoi(lease) > 0,
          "%s: DHCP lease %s router %s dns %s for %s s", ifn, addr, gw, dns, lease);
    /* the kernel shows the lease a moment before it moves the default route (dhcp.rs: `settle_active`
     * follows the state change; another core reads in between) */
    for (int i = 0; i < 20 && strcmp(active, "1"); i++) {
        usleep(100000);
        if (active_of(ifn)) strcpy(active, "1");
    }
    CHECK(!strcmp(active, "1"), "%s carries the default route", ifn);

    // 3. DNS through the leased server
    char server[32], first[32] = "";
    snprintf(server, sizeof server, "%s", dns);
    char *sp = strchr(server, ' ');
    if (sp) *sp = 0;
    int answers = 0, rc = dns_query(server, name, &answers, first, sizeof first);
    CHECK(rc >= 0, "DNS %s answered for %s: rcode %d, %d answer(s)%s%s", server, name, rc, answers, first[0] ? ", first " : "",
          first);

    // 4. TCP to the host through the router
    CHECK(tcp_host(port, "ultar-dhcp"), "TCP to the host 10.0.2.2:%d (address from DHCP)", port);
    firewall_out(port, server, name);

    // 4b. ping: ICMP echo through a ping socket (every user) and a raw socket (root) – the router and the loopback
    CHECK(echo(0, "10.0.2.2"), "ping socket: echo reply from the router 10.0.2.2");
    CHECK(echo(0, "127.0.0.1"), "ping socket: echo reply from 127.0.0.1");
    if (geteuid() == 0) {
        CHECK(echo(1, "10.0.2.2"), "raw ICMP socket (root): echo reply from 10.0.2.2 with its IP header");
        echo_limits();
    }

    // 4c. a large blocking send goes out whole; the interval timer fires (ping needs both)
    CHECK(send_whole(512 << 10, 0, 47019), "TCP: one write of 512 KiB on a blocking socket delivers everything");
    CHECK(send_whole(3 << 20, 1000, 47020), "TCP: 3 MiB to a reader that waits 1 s (window closes and opens again)");
    listener_closed(47021);
    timeouts(47022);
    own_address(addr);
    eapol_frames(ifn);
    CHECK(timer_ticks(), "setitimer/alarm: SIGALRM every 50 ms, the time left is reported");

    // 5. renew: the lease is asked for again and stays
    char path[256];
    snprintf(path, sizeof path, "/sys/class/net/%s/ultar_ipv4", ifn);
    CHECK(writef(path, "renew") == 0, "renew accepted");
    usleep(200000);
    bound = wait_state(ifn, "bound", 15, ipv4, sizeof ipv4);
    char addr2[64];
    field(ipv4, "address", addr2, sizeof addr2);
    CHECK(bound && !strcmp(addr, addr2), "lease renewed, address kept (%s)", addr2);

    // 6. a wrong command is refused, a static address works
    CHECK(writef(path, "static 10.0.2.300/24") == -EINVAL, "a bad address is refused (EINVAL)");
    CHECK(writef(path, "static 10.0.2.77/24 10.0.2.2 10.0.2.3") == 0, "static address accepted");
    readf(path, ipv4, sizeof ipv4);
    char mode[16], st[16];
    field(ipv4, "mode", mode, sizeof mode);
    field(ipv4, "state", st, sizeof st);
    field(ipv4, "address", addr2, sizeof addr2);
    CHECK(!strcmp(mode, "static") && !strcmp(st, "static") && !strcmp(addr2, "10.0.2.77/24"), "static: %s %s %s", mode, st, addr2);
    CHECK(tcp_host(port, "ultar-static"), "TCP to the host with the static address");

    // 7. back to DHCP
    CHECK(writef(path, "dhcp") == 0, "dhcp accepted");
    bound = wait_state(ifn, "bound", 20, ipv4, sizeof ipv4);
    field(ipv4, "address", addr2, sizeof addr2);
    CHECK(bound && !strncmp(addr2, "10.0.2.", 7) && strcmp(addr2, "10.0.2.77/24"), "DHCP again: %s", addr2);
    CHECK(tcp_host(port, "ultar-again"), "TCP to the host after DHCP again");

    printf("NETTEST: %s\n", fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}
