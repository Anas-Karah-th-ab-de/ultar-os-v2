// ip6test – IPv6 on the Ultar kernel against the network tools/kern-test/ipv6-netz.py plays (docs/archiv/integration/ipv6.md).
//
//   ip6test aus      switched off there is no socket; switches it on, waits for the address: "ADRESSE <ip>"
//   ip6test host     sockets, both families on one socket, large transfers, path MTU, outgoing blocks
//   ip6test vier     the same small way over IPv4 ("fragmentation needed")
//   ip6test zelle    network namespaces, the barrier in both forms, "no network at all"
//   ip6test dienst   services for the attacks from outside; "DIENST BEREIT", ends by itself
//   ip6test ende     switches it off again
//
// The network: own prefix 2001:db8:1:2::/64, router fe80::fe, neighbour 2001:db8:1:2::77, name server
// 2001:db8:1:2::53, "the internet" 2606:4700::1111 (TCP 8080 says INTERNET-OK, 9000 takes data behind a
// way with MTU 1280 and says how much, 9001 gives 300000 bytes; UDP 7 sends back).
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <netinet/in.h>
#include <poll.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PR_ULTAR_NET_GUARD 0x554c5202UL
#define PR_ULTAR_NET_GUARD_LAN 0x554c5212UL
#define PR_ULTAR_NET_OFF 0x554c5210UL
#define NET "2606:4700::1111"
#define NEIGHBOUR "2001:db8:1:2::77"
#define DNS "2001:db8:1:2::53"
#define HOST_PORT 7101

static int fails;
static char own[64], local[64];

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

static struct sockaddr_in6 in6(const char *ip, int port, unsigned scope) {
    struct sockaddr_in6 a = {.sin6_family = AF_INET6, .sin6_port = htons(port), .sin6_scope_id = scope};
    if (inet_pton(AF_INET6, ip, &a.sin6_addr) != 1) printf("FEHLER address %s\n", ip), fails++;
    return a;
}

// connect: 0 or the errno; the socket stays in *out (if given)
static int tcp_scope(const char *ip, int port, unsigned scope, int *out) {
    int s = socket(AF_INET6, SOCK_STREAM, 0);
    if (s < 0) return errno;
    struct timeval t = {8, 0};
    setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
    struct sockaddr_in6 a = in6(ip, port, scope);
    int r = connect(s, (void *)&a, sizeof a) == 0 ? 0 : errno;
    if (out && r == 0) *out = s;
    else close(s);
    return r;
}
static int tcp_to(const char *ip, int port, int *out) {
    return tcp_scope(ip, port, 0, out);
}

static int udp_to(const char *ip, int port, unsigned scope) {
    int s = socket(AF_INET6, SOCK_DGRAM, 0);
    struct sockaddr_in6 a = in6(ip, port, scope);
    int r = sendto(s, "x", 1, 0, (void *)&a, sizeof a) == 1 ? 0 : errno;
    close(s);
    return r;
}

static int serve(int type, const char *ip, int port, int only) {
    int s = socket(AF_INET6, type, 0);
    if (only) setsockopt(s, IPPROTO_IPV6, IPV6_V6ONLY, &only, sizeof only);
    struct sockaddr_in6 a = in6(ip, port, 0);
    if (bind(s, (void *)&a, sizeof a) != 0 || (type == SOCK_STREAM && listen(s, 16) != 0)) {
        int e = errno;
        close(s);
        return -e;
    }
    return s;
}

static int says(int s, const char *word) {
    char b[64] = {0};
    struct pollfd p = {.fd = s, .events = POLLIN};
    return poll(&p, 1, 8000) > 0 && read(s, b, sizeof b - 1) > 0 && strstr(b, word);
}
static int internet(void) {
    int s = -1;
    if (tcp_to(NET, 8080, &s)) return 0;
    int r = says(s, "INTERNET-OK");
    close(s);
    return r;
}

static int rule(const char *line) {
    int fd = open("/proc/ultar/firewall", O_WRONLY | O_TRUNC);
    int r = fd >= 0 && write(fd, line, strlen(line)) == (ssize_t)strlen(line);
    close(fd);
    return r;
}

// the public and the link-local address out of the state file
static int addresses(int seconds) {
    static char t[4096];
    for (int i = 0; i < seconds * 10; i++) {
        int fd = open("/sys/class/net/eth0/ultar_ipv6", O_RDONLY);
        ssize_t k = fd < 0 ? 0 : read(fd, t, sizeof t - 1);
        close(fd);
        t[k > 0 ? k : 0] = 0;
        own[0] = local[0] = 0;
        for (char *l = strtok(t, "\n"); l; l = strtok(NULL, "\n")) {
            char a[64];
            if (sscanf(l, "address=%63[0-9a-f:]", a) != 1 || !strstr(l, "preferred")) continue;
            strcpy(strncmp(a, "fe80", 4) ? own : local, a);
        }
        if (own[0] && local[0]) return 1;
        usleep(100000);
    }
    return 0;
}

static void in_child(void (*fn)(void)) {
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        alarm(90);
        fails = 0;
        fn();
        _exit(fails > 100 ? 100 : fails);
    }
    int st = 0;
    waitpid(c, &st, 0);
    CHECK(WIFEXITED(st), "child ended normally (status %d)", st);
    fails += WIFEXITED(st) ? WEXITSTATUS(st) : 0;
}

// ------------------------------------------------------------------ host

static void one_connection(void) {
    int s = -1, r = tcp_to(NET, 8080, &s);
    CHECK(r == 0 && says(s, "INTERNET-OK"), "TCP to the internet answers (%s)", err(r));
    struct sockaddr_in6 a = {0};
    socklen_t n = sizeof a;
    char t[64] = "";
    getsockname(s, (void *)&a, &n);
    inet_ntop(AF_INET6, &a.sin6_addr, t, sizeof t);
    CHECK(n == 28 && a.sin6_family == AF_INET6 && !strcmp(t, own), "getsockname: %s, %u bytes", t, n);
    getpeername(s, (void *)&a, &n);
    inet_ntop(AF_INET6, &a.sin6_addr, t, sizeof t);
    CHECK(!strcmp(t, NET) && ntohs(a.sin6_port) == 8080, "getpeername: %s", t);
    int dom = 0;
    socklen_t dn = sizeof dom;
    CHECK(getsockopt(s, SOL_SOCKET, SO_DOMAIN, &dom, &dn) == 0 && dom == AF_INET6, "SO_DOMAIN %d", dom);
    // a name with room for four bytes gets four, and hears how many there are
    unsigned char few[8];
    memset(few, 0xee, sizeof few);
    n = 4;
    getsockname(s, (void *)few, &n);
    CHECK(n == 28 && few[0] == AF_INET6 && few[4] == 0xee, "an address never overruns the caller's room (%u)", n);
    close(s);
}

static void datagrams(void) {
    int s = socket(AF_INET6, SOCK_DGRAM, 0);
    struct sockaddr_in6 a = in6(NET, 7, 0), f = {0};
    socklen_t n = sizeof f;
    char b[2000] = "hallo";
    struct pollfd p = {.fd = s, .events = POLLIN};
    int got = sendto(s, b, 5, 0, (void *)&a, sizeof a) == 5 && poll(&p, 1, 5000) > 0;
    memset(b, 0, sizeof b);
    got = got && recvfrom(s, b, sizeof b, 0, (void *)&f, &n) == 5 && !strcmp(b, "hallo");
    CHECK(got && !memcmp(&f.sin6_addr, &a.sin6_addr, 16) && f.sin6_port == a.sin6_port, "UDP there and back");
    int r = sendto(s, b, 1500, 0, (void *)&a, sizeof a) < 0 ? errno : 0;
    CHECK(r == EMSGSIZE, "a datagram over the MTU: %s", err(r));
    close(s);
    // connected without a packet: the C library orders the addresses of a name by this
    s = socket(AF_INET6, SOCK_DGRAM, 0);
    char t[64] = "";
    n = sizeof f;
    CHECK(connect(s, (void *)&a, sizeof a) == 0 && getsockname(s, (void *)&f, &n) == 0 && inet_ntop(AF_INET6, &f.sin6_addr, t, sizeof t) &&
              !strcmp(t, own), "a connected UDP socket knows its address (%s)", t);
    close(s);
}

static void loopback(void) {
    int l = serve(SOCK_STREAM, "::1", HOST_PORT, 0), c = -1, r = tcp_to("::1", HOST_PORT, &c), a = accept(l, NULL, NULL);
    CHECK(l >= 0 && r == 0 && a >= 0, "::1 (%s)", err(r));
    static char out[300000], in[300000];
    for (size_t i = 0; i < sizeof out; i++) out[i] = i * 7 + i / 251;
    fflush(stdout);
    pid_t p = fork();
    if (p == 0) {
        size_t k = 0;
        for (ssize_t w; k < sizeof out && (w = write(c, out + k, sizeof out - k)) > 0; k += w);
        _exit(k == sizeof out ? 0 : 1);
    }
    size_t k = 0;
    for (ssize_t w; k < sizeof in && (w = read(a, in + k, sizeof in - k)) > 0; k += w);
    waitpid(p, NULL, 0);
    CHECK(k == sizeof in && !memcmp(in, out, k), "300000 bytes over ::1 (%zu)", k);
    close(a), close(c), close(l);
    r = tcp_to("::1", 1, NULL);
    CHECK(r == ECONNREFUSED, "a closed port on ::1: %s", err(r));
    // this device's own address: no rule opens the port to the outside, from here it is reached (finding N-2)
    l = serve(SOCK_STREAM, "::", 7105, 0), r = tcp_to(own, 7105, NULL);
    CHECK(l >= 0 && r == 0, "a service on its own public address, from the device itself (%s)", err(r));
    r = tcp_to(own, 7106, NULL);
    CHECK(r == ECONNREFUSED, "a closed port on it: %s", err(r));
    close(l);
}

// an address of the other family on a socket for both
static void both_families(void) {
    int l = serve(SOCK_STREAM, "::", HOST_PORT, 0);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a4 = {.sin_family = AF_INET, .sin_port = htons(HOST_PORT), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int r = connect(s, (void *)&a4, sizeof a4) == 0 ? 0 : errno;
    struct sockaddr_in6 f = {0};
    socklen_t n = sizeof f;
    int a = r ? -1 : accept(l, (void *)&f, &n);
    char t[64] = "";
    inet_ntop(AF_INET6, &f.sin6_addr, t, sizeof t);
    CHECK(a >= 0 && !strcmp(t, "::ffff:127.0.0.1"), "an IPv4 caller at a [::] service: %s (%s)", t, err(r));
    int other = socket(AF_INET, SOCK_STREAM, 0);
    a4.sin_addr.s_addr = 0;
    r = bind(other, (void *)&a4, sizeof a4) == 0 ? 0 : errno;
    CHECK(r == EADDRINUSE, "its port is taken for IPv4 as well (%s)", err(r));
    close(a), close(s), close(l), close(other);
    l = serve(SOCK_STREAM, "::", HOST_PORT, 1);
    other = socket(AF_INET, SOCK_STREAM, 0);
    r = bind(other, (void *)&a4, sizeof a4) == 0 && listen(other, 1) == 0 ? 0 : errno;
    CHECK(l >= 0 && r == 0, "with IPV6_V6ONLY it is free (%s)", err(r));
    close(other);
    r = tcp_to("::ffff:127.0.0.1", HOST_PORT, NULL);
    CHECK(r == ECONNREFUSED, "and an IPv4 caller finds nobody (%s)", err(r));
    int one = 1;
    r = setsockopt(l, IPPROTO_IPV6, IPV6_V6ONLY, &one, sizeof one) == 0 ? 0 : errno;
    CHECK(r == EINVAL, "IPV6_V6ONLY after bind: %s", err(r));
    close(l);
    r = -serve(SOCK_STREAM, "2001:db8:9::1", HOST_PORT, 0);
    CHECK(r == EADDRNOTAVAIL, "an address of somebody else cannot be bound (%s)", err(r));
}

static void scopes(void) {
    int r = tcp_scope("fe80::fe", 8080, 0, NULL);
    CHECK(r == ENETUNREACH, "link-local without an interface: %s", err(r));
    int s = -1;
    r = tcp_scope("fe80::fe", 8080, 2, &s);
    CHECK(r == 0 && says(s, "INTERNET-OK"), "link-local through interface 2 (%s)", err(r));
    struct sockaddr_in6 a = {0};
    socklen_t n = sizeof a;
    getpeername(s, (void *)&a, &n);
    CHECK(a.sin6_scope_id == 2 && a.sin6_addr.s6_addr[2] == 0 && a.sin6_addr.s6_addr[3] == 0, "its peer has the interface beside the address (%u)", a.sin6_scope_id);
    close(s);
    r = tcp_scope("fe80:3::fe", 8080, 2, NULL);
    CHECK(r == EAFNOSUPPORT, "the kernel's own mark from outside is refused (%s)", err(r));
}

static int ping(const char *ip, unsigned scope) {
    int s = socket(AF_INET6, SOCK_DGRAM, IPPROTO_ICMPV6);
    struct sockaddr_in6 a = in6(ip, 0, scope);
    unsigned char m[16] = {128, 0, 0, 0, 0, 0, 0, 1, 'p', 'i', 'n', 'g'}, b[64];
    struct pollfd p = {.fd = s, .events = POLLIN};
    int r = sendto(s, m, 12, 0, (void *)&a, sizeof a) == 12 && poll(&p, 1, 4000) > 0 && recv(s, b, sizeof b, 0) == 12 && b[0] == 129 && !memcmp(b + 8, "ping", 4);
    close(s);
    return r;
}

// 100000 bytes over `s` to a far end behind a way that takes 1280 bytes: every larger segment comes back as
// "too big", and without reading that nothing arrives before two timeouts
static void small_way(int s, int r) {
    static char b[100000];
    struct timespec t0, t1;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    size_t k = 0;
    for (ssize_t w; r == 0 && k < sizeof b && (w = write(s, b, sizeof b - k)) > 0; k += w);
    shutdown(s, SHUT_WR);
    int ok = says(s, "BEKOMMEN 100000");
    clock_gettime(CLOCK_MONOTONIC, &t1);
    long ms = (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1000000;
    CHECK(ok, "100000 bytes over a way with MTU 1280 (%s)", err(r));
    CHECK(ms < 1000, "without waiting for a timeout (%ld ms)", ms);
    close(s);
}

static void small_way4(void) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(9000)};
    inet_pton(AF_INET, "10.79.0.1", &a.sin_addr);
    int r = connect(s, (void *)&a, sizeof a) == 0 ? 0 : errno;
    small_way(s, r);
}

static void large(void) {
    int s = -1, r = tcp_to(NET, 9000, &s);
    small_way(s, r);
    r = tcp_to(NET, 9001, &s);
    static char b[300000];
    size_t k = 0;
    int right = 1;
    for (ssize_t w; r == 0 && (w = read(s, b, sizeof b)) > 0; k += w)
        for (ssize_t i = 0; i < w; i++) right &= (unsigned char)b[i] == (k + i) % 251;
    CHECK(k == 300000 && right, "300000 bytes from the internet (%zu, %s)", k, right ? "right" : "wrong");
    close(s);
}

static void blocks(void) {
    CHECK(rule("sperre ziel 2606:4700::/32"), "a rule for an IPv6 network");
    int r = tcp_to(NET, 8080, NULL);
    CHECK(r == EPERM && udp_to(NET, 7, 0) == EPERM, "blocked: %s", err(r));
    CHECK(rule("entsperre ziel 2606:4700::/32") && internet(), "and free again");
    CHECK(rule("sperre ziel 192.0.2.0/24"), "a rule for an IPv4 network");
    r = tcp_to("64:ff9b::192.0.2.9", 80, NULL);
    CHECK(r == EPERM, "holds behind a translator as well (%s)", err(r));
    r = tcp_to("::ffff:192.0.2.9", 80, NULL);
    CHECK(r == EPERM, "and for the mapped address (%s)", err(r));
    rule("entsperre ziel 192.0.2.0/24");
}

static void listed(void) {
    struct ifaddrs *l = NULL;
    int found = 0, lo = 0;
    getifaddrs(&l);
    for (struct ifaddrs *i = l; i; i = i->ifa_next) {
        char t[64] = "";
        if (!i->ifa_addr || i->ifa_addr->sa_family != AF_INET6) continue;
        inet_ntop(AF_INET6, &((struct sockaddr_in6 *)i->ifa_addr)->sin6_addr, t, sizeof t);
        found += !strcmp(t, own) && !strcmp(i->ifa_name, "eth0");
        lo += !strcmp(t, "::1");
    }
    freeifaddrs(l);
    CHECK(found == 1 && lo == 1, "getifaddrs names the address and ::1");
}

static void host(void) {
    CHECK(addresses(20), "addresses %s and %s", own, local);
    one_connection();
    datagrams();
    loopback();
    both_families();
    scopes();
    CHECK(ping("::1", 0), "ping ::1");
    CHECK(ping("fe80::fe", 2), "ping to the router");
    large();
    blocks();
    listed();
}

// ------------------------------------------------------------------ cells

static void cell_alone(void) {
    CHECK(unshare(CLONE_NEWNET) == 0, "a network namespace");
    int r = tcp_to("::1", HOST_PORT, NULL);
    CHECK(r == ECONNREFUSED, "::1 is not the host's (%s)", err(r));
    r = tcp_to(NET, 8080, NULL);
    CHECK(r == ENETUNREACH, "no way out (%s)", err(r));
    r = udp_to(DNS, 53, 0);
    CHECK(r == ENETUNREACH, "no name server (%s)", err(r));
    int l = serve(SOCK_STREAM, "::1", HOST_PORT, 0);
    CHECK(l >= 0 && tcp_to("::1", HOST_PORT, NULL) == 0, "its own ::1 with the host's port");
}

static void cell_internet(void) {
    CHECK(unshare(CLONE_NEWNET) == 0 && prctl(PR_ULTAR_NET_GUARD, 0, 0, 0, 0) == 0, "a namespace with the barrier");
    CHECK(internet(), "the internet answers");
    int r = tcp_to("::1", HOST_PORT, NULL);
    CHECK(r == ECONNREFUSED, "::1 is its own (%s)", err(r));
    r = tcp_to("::ffff:127.0.0.1", HOST_PORT, NULL);
    CHECK(r == ECONNREFUSED, "so is the mapped loopback (%s)", err(r));
    const char *closed[] = {own, NEIGHBOUR, "2001:db8:1:9::1", "fd00::1", "::ffff:192.168.1.1", "::ffff:10.0.0.1",
                            "64:ff9b::192.168.1.1", "2002:c0a8:101::1", "::192.168.1.1", "ff0e::1", "fec0::1"};
    for (unsigned i = 0; i < sizeof closed / sizeof *closed; i++) {
        r = tcp_to(closed[i], 80, NULL);
        CHECK(r == EACCES, "%s is refused (%s)", closed[i], err(r));
    }
    r = tcp_scope("fe80::fe", 8080, 2, NULL);
    CHECK(r == EACCES, "the router's link-local address is refused (%s)", err(r));
    r = tcp_scope(local, HOST_PORT, 2, NULL);
    CHECK(r == EACCES, "this device's as well (%s)", err(r));
    r = udp_to("ff02::fb", 5353, 2);
    CHECK(r == EACCES, "a group is refused (%s)", err(r));
    r = udp_to(DNS, 53, 0);
    CHECK(r == 0, "the name server on 53 (%s)", err(r));
    r = udp_to(DNS, 80, 0);
    CHECK(r == EACCES, "nothing else there (%s)", err(r));
    // a service on every address is reachable from nowhere (looked at by the parent)
}

static void cell_lan(void) {
    CHECK(unshare(CLONE_NEWNET) == 0 && prctl(PR_ULTAR_NET_GUARD_LAN, 0, 0, 0, 0) == 0, "the wider barrier");
    int s = -1, r = tcp_to(NEIGHBOUR, 8080, &s);
    CHECK(r == 0 && says(s, "INTERNET-OK"), "the neighbour answers (%s)", err(r));
    r = tcp_to(own, HOST_PORT, NULL);
    CHECK(r == EACCES, "this device is refused (%s)", err(r));
    r = tcp_scope(local, HOST_PORT, 2, NULL);
    CHECK(r == EACCES, "also link-local (%s)", err(r));
    r = udp_to("ff02::fb", 5353, 2);
    CHECK(r == EACCES, "a group is refused (%s)", err(r));
    prctl(PR_ULTAR_NET_GUARD, 0, 0, 0, 0);
    r = tcp_to(NEIGHBOUR, 8080, NULL);
    CHECK(r == EACCES, "narrowed: refused (%s)", err(r));
}

static void cell_service(void) {
    int up[2];
    if (pipe(up)) return;
    fflush(stdout);
    pid_t c = fork();
    if (c == 0) {
        alarm(20);
        char b = unshare(CLONE_NEWNET) == 0 && prctl(PR_ULTAR_NET_GUARD, 0, 0, 0, 0) == 0 && serve(SOCK_STREAM, "::", 7103, 0) >= 0 && tcp_to("::1", 7103, NULL) == 0 ? 'R' : 'F';
        if (write(up[1], &b, 1) == 1) pause();
        _exit(0);
    }
    char b = 0;
    CHECK(read(up[0], &b, 1) == 1 && b == 'R', "a cell serves on [::]");
    int r = tcp_to("::1", 7103, NULL);
    CHECK(r == ECONNREFUSED, "not on the host's ::1 (%s)", err(r));
    kill(c, 9);
    waitpid(c, NULL, 0);
}

static void host_barrier(void) {
    CHECK(prctl(PR_ULTAR_NET_GUARD, 0, 0, 0, 0) == 0, "the barrier in the host's namespace");
    int r = tcp_to("::1", HOST_PORT, NULL);
    CHECK(r == EACCES, "::1 is refused (%s)", err(r));
    r = -serve(SOCK_STREAM, "::", 7104, 0);
    CHECK(r == EACCES, "a fixed port is refused (%s)", err(r));
    r = -serve(SOCK_STREAM, "::", 0, 0);
    CHECK(r == EACCES, "listening is refused (%s)", err(r));
    CHECK(internet(), "the internet answers");
}

static void no_network(void) {
    CHECK(prctl(PR_ULTAR_NET_OFF, 0, 0, 0, 0) == 0, "no network at all");
    const int kinds[][2] = {{SOCK_STREAM, 0}, {SOCK_DGRAM, 0}, {SOCK_DGRAM, IPPROTO_ICMPV6}, {SOCK_RAW, IPPROTO_ICMPV6}};
    for (int i = 0; i < 4; i++) {
        int s = socket(AF_INET6, kinds[i][0], kinds[i][1]);
        CHECK(s < 0 && errno == EACCES, "socket(AF_INET6, %d, %d): %s", kinds[i][0], kinds[i][1], err(s < 0 ? errno : 0));
    }
}

static void cells(void) {
    CHECK(addresses(20), "addresses %s and %s", own, local);
    int l = serve(SOCK_STREAM, "::", HOST_PORT, 0);
    CHECK(l >= 0 && tcp_to("::1", HOST_PORT, NULL) == 0, "a service of the host on [::], reached by itself");
    in_child(cell_alone);
    in_child(cell_internet);
    in_child(cell_lan);
    in_child(cell_service);
    in_child(host_barrier);
    in_child(no_network);
    close(l);
}

// ------------------------------------------------------------------ services for the attacks

static void services(void) {
    CHECK(addresses(20) && rule("offen 8080") && rule("offen udp 8082"), "TCP 8080 and UDP 8082 open");
    int l[2] = {serve(SOCK_STREAM, "::", 8080, 0), serve(SOCK_STREAM, "::", 8081, 0)}, u = serve(SOCK_DGRAM, "::", 8082, 0);
    CHECK(l[0] >= 0 && l[1] >= 0 && u >= 0, "services");
    printf("DIENST BEREIT %s\n", own);
    fflush(stdout);
    struct pollfd p[3] = {{l[0], POLLIN, 0}, {l[1], POLLIN, 0}, {u, POLLIN, 0}};
    for (time_t end = time(NULL) + 25; time(NULL) < end;) {
        if (poll(p, 3, 500) <= 0) continue;
        struct sockaddr_in6 f = {0};
        socklen_t n = sizeof f;
        char t[64] = "", b[64] = {0};
        for (int i = 0; i < 2; i++) {
            if (!(p[i].revents & POLLIN)) continue;
            int c = accept(l[i], (void *)&f, &n);
            inet_ntop(AF_INET6, &f.sin6_addr, t, sizeof t);
            printf("TCP-ANGEKOMMEN %d %s\n", 8080 + i, t);
            if (write(c, "hallo\n", 6) != 6) printf("kein Schreiben\n");
            close(c);
        }
        if (p[2].revents & POLLIN && recvfrom(u, b, sizeof b - 1, 0, (void *)&f, &n) > 0) {
            inet_ntop(AF_INET6, &f.sin6_addr, t, sizeof t);
            printf("UDP-ANGEKOMMEN %s %s\n", t, b);
        }
        fflush(stdout);
    }
    rule("zu 8080"), rule("zu udp 8082");
}

// ------------------------------------------------------------------ addresses that are given

#define STATE "/sys/class/net/eth0/ultar_ipv6"
#define GIVEN "2001:db8:1:2::d6"
#define FIXED "2001:db8:1:2::5"

static char t[4096]; // the state file as `state` read it last

// whether the state file has `line` within `seconds`
static int state(const char *line, int seconds) {
    for (int i = 0; i <= seconds * 10; i++) {
        int fd = open(STATE, O_RDONLY);
        ssize_t k = fd < 0 ? 0 : read(fd, t, sizeof t - 1);
        close(fd);
        t[k > 0 ? k : 0] = 0;
        if (strstr(t, line)) return 1;
        usleep(100000);
    }
    return 0;
}

// how many addresses it named
static int stated(void) {
    int n = 0;
    for (const char *a = t; (a = strstr(a, "\naddress=")); a++) n++;
    return n;
}

static int setting(const char *line) {
    int fd = open(STATE, O_WRONLY), r = fd < 0 || write(fd, line, strlen(line)) != (ssize_t)strlen(line) ? errno : 0;
    close(fd);
    return r;
}

// the internet from exactly this address
static int internet_from(const char *address) {
    int s = socket(AF_INET6, SOCK_STREAM, 0);
    struct timeval t = {8, 0};
    setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
    struct sockaddr_in6 me = in6(address, 0, 0), far = in6(NET, 8080, 0);
    int r = bind(s, (void *)&me, sizeof me) == 0 && connect(s, (void *)&far, sizeof far) == 0 && says(s, "INTERNET-OK");
    close(s);
    return r;
}

static void by_server(void) {
    CHECK(state("address=" GIVEN "/128 preferred dhcp\n", 20), "an address from the DHCPv6 server");
    CHECK(state("dhcp=bound\n", 0) && state("dns=2001:db8:1:2::54\n", 0), "its name server");
    CHECK(internet_from(GIVEN), "the internet from it");
    usleep(6000000); // T1 is 4 s
    CHECK(state("address=" GIVEN "/128 preferred dhcp\n", 0) && state("dhcp=bound\n", 3), "renewed");
    CHECK(!state("2001:db8:66:", 0), "nothing from who only guesses");
}

static void by_hand(void) {
    const char *wrong[] = {"static " FIXED, "static fe80::1/64", "static " FIXED "/64 ff02::1", "static 10.0.0.1/24", "an"};
    for (int i = 0; i < 5; i++) CHECK(setting(wrong[i]) == EINVAL, "refused: %s", wrong[i]);
    CHECK(!setting("static " FIXED "/64 fe80::fe 2001:db8:1:2::53,2606:4700::1111"), "a fixed address");
    CHECK(state("address=" FIXED "/64 preferred static\n", 10) && state("mode=static\n", 0), "in use");
    CHECK(!state(" dhcp\n", 0) && stated() == 2, "beside the link-local one the only address");
    CHECK(state("dns=2606:4700::1111\n", 0) && internet() && internet_from(FIXED), "the internet from it");
    CHECK(!setting("auto") && addresses(20) && strcmp(own, FIXED), "what the network says again: %s", own);
}

int main(int argc, char **argv) {
    const char *what = argc > 1 ? argv[1] : "";
    if (!strcmp(what, "aus")) {
        int s = socket(AF_INET6, SOCK_STREAM, 0);
        CHECK(s < 0 && errno == EAFNOSUPPORT, "switched off: socket(AF_INET6) %s", err(s < 0 ? errno : 0));
        CHECK(rule("ipv6 an"), "ipv6 an");
        CHECK(addresses(30), "addresses by autoconfiguration");
        printf("ADRESSE %s %s\n", own, local);
    } else if (!strcmp(what, "host")) {
        host();
    } else if (!strcmp(what, "vier")) {
        small_way4();
    } else if (!strcmp(what, "zelle")) {
        cells();
    } else if (!strcmp(what, "dienst")) {
        services();
    } else if (!strcmp(what, "server")) {
        by_server();
    } else if (!strcmp(what, "fest")) {
        by_hand();
    } else if (!strcmp(what, "ende")) {
        CHECK(rule("ipv6 aus"), "ipv6 aus");
        int s = socket(AF_INET6, SOCK_STREAM, 0);
        CHECK(s < 0 && errno == EAFNOSUPPORT, "no socket any more: %s", err(s < 0 ? errno : 0));
        CHECK(!addresses(1), "no address any more");
    } else {
        return 2;
    }
    printf("IP6TEST-%s: %s\n", what, fails ? "FEHLER" : "ALLES OK");
    return fails != 0;
}
