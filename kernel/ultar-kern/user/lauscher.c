// Testdienst für den Angriffstest (tools/kern-test/angriff-test.sh): TCP 8080 und UDP 8081 antworten „hallo“
// (nur erreichbar, wenn die Brandmauer es erlaubt); UDP 8082 (offen ab PHASE2) nennt jedes Datagramm, das ankommt:
// „SUMMEN-ANGEKOMMEN <Text>“ (angriff.py summen).
//   lauscher                  nur der Dienst
//   lauscher <p1> <p2>        die ganze Gastseite des Angriffstests: Port 8080 nur für Benutzer 4242 öffnen (der
//                             Dienst läuft als root und bleibt dadurch unsichtbar), Dienst starten; nach <p1> s 8080
//                             für alle öffnen („PHASE2“), nach weiteren <p2> s Speicher, Sicherheit und Brandmauer
//                             und die Zahl geschlossener TCP-Verbindungen zeigen, Dienst beenden, „KERN-42-LEBT“ – ohne Shell im Abbild
#include <arpa/inet.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
#include <signal.h>

static int serve(void) {
  int t = socket(AF_INET, SOCK_STREAM, 0), u = socket(AF_INET, SOCK_DGRAM, 0), w = socket(AF_INET, SOCK_DGRAM, 0), on = 1;
  setsockopt(t, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
  struct sockaddr_in a = {AF_INET, htons(8080), {0}};
  if (bind(t, (void *)&a, sizeof a) || listen(t, 16)) { perror("tcp"); return 1; }
  a.sin_port = htons(8081);
  if (bind(u, (void *)&a, sizeof a)) { perror("udp"); return 1; }
  a.sin_port = htons(8082);
  if (bind(w, (void *)&a, sizeof a)) { perror("udp 8082"); return 1; }
  printf("LAUSCHER BEREIT tcp 8080 udp 8081\n"); fflush(stdout);
  signal(SIGCHLD, SIG_IGN);
  int n = 0;
  for (;;) {
    struct pollfd p[3] = {{t, POLLIN, 0}, {u, POLLIN, 0}, {w, POLLIN, 0}};
    if (poll(p, 3, -1) <= 0) continue;
    if (p[2].revents & POLLIN) { char b[64]; int k = recv(w, b, sizeof b - 1, 0); if (k >= 0) { b[k] = 0; printf("SUMMEN-ANGEKOMMEN %s\n", b); fflush(stdout); } }
    if (p[0].revents & POLLIN) { int c = accept(t, 0, 0); if (c >= 0) { if (fork() == 0) { sleep(2); write(c, "hallo\n", 6); _exit(0); } close(c); n++; } }
    if (p[1].revents & POLLIN) { char b[512]; struct sockaddr_in v; socklen_t l = sizeof v;
      int k = recvfrom(u, b, sizeof b, 0, (void *)&v, &l); if (k >= 0) { printf("UDP-ANGEKOMMEN %d\n", k); fflush(stdout); } if (k >= 0) sendto(u, "hallo\n", 6, 0, (void *)&v, l); }
  }
}

// the first `lines` lines of a file (-1: all)
static void show(const char *path, int lines) {
  char b[256];
  FILE *f = fopen(path, "r");
  while (f && lines-- != 0 && fgets(b, sizeof b, f)) fputs(b, stdout);
  if (f) fclose(f);
  fflush(stdout);
}

// how many TCP connections the kernel keeps in state CLOSE (07): those nobody owns any more must go (N-12); and in
// CLOSE-WAIT (08): a half-open connection must not get there (angriff.py halbfin)
static void closed_count(void) {
  char b[256];
  int n = 0, w = 0;
  FILE *f = fopen("/proc/net/tcp", "r");
  while (f && fgets(b, sizeof b, f)) {
    unsigned st;
    if (sscanf(b, "%*s %*s %*s %x", &st) != 1) continue;
    n += st == 7, w += st == 8;
  }
  if (f) fclose(f);
  printf("TCP-GESCHLOSSEN %d\nTCP-WARTEND %d\n", n, w); fflush(stdout);
}

// how many TCP sockets with local port `port` the kernel holds
static int on_port(unsigned port) {
  char b[256];
  int n = 0;
  unsigned p;
  FILE *f = fopen("/proc/net/tcp", "r");
  while (f && fgets(b, sizeof b, f)) n += sscanf(b, " %*d: %*8x:%x", &p) == 1 && p == port;
  if (f) fclose(f);
  return n;
}

// a service that never accepts and ends (angriff.py stau): waits on port 8083 until `want` connections wait, closes the
// listener and says how many sockets on the port were left before and after
static void stau(int want) {
  int t = socket(AF_INET, SOCK_STREAM, 0), before = 0;
  struct sockaddr_in a = {AF_INET, htons(8083), {0}};
  if (bind(t, (void *)&a, sizeof a) || listen(t, 64)) { perror("tcp 8083"); return; }
  for (int i = 0; i < 300 && (before = on_port(8083)) < want + 1; i++) usleep(100000);
  sleep(1);
  before = on_port(8083);
  close(t);
  printf("STAU-VORHER %d\nSTAU-NACHHER %d\n", before, on_port(8083)); fflush(stdout);
}

// a line for a file of the kernel that takes commands
static void order(const char *path, const char *line) {
  int fd = open(path, O_WRONLY | O_TRUNC);
  if (fd < 0 || write(fd, line, strlen(line)) != (ssize_t)strlen(line)) printf("FEHLER %s: %s", path, line);
  if (fd >= 0) close(fd);
}

// the ports of the older device group (UDP 47800, TCP 47801) while it is on, held by user `uid` for `secs` seconds;
// says what arrives: "VERBUND-<uid> udp|tcp"
static void verbund(int uid, int secs) {
  pid_t k = fork();
  if (k == 0) {
    if (uid && setuid(uid)) { perror("setuid"); _exit(1); }
    int t = socket(AF_INET, SOCK_STREAM, 0), u = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = {AF_INET, htons(47801), {0}};
    if (bind(t, (void *)&a, sizeof a) || listen(t, 4)) { perror("tcp 47801"); _exit(1); }
    a.sin_port = htons(47800);
    if (bind(u, (void *)&a, sizeof a)) { perror("udp 47800"); _exit(1); }
    printf("VERBUND-BEREIT-%d\n", uid); fflush(stdout);
    struct pollfd p[2] = {{t, POLLIN, 0}, {u, POLLIN, 0}};
    for (int i = 0; i < secs * 10; i++) {
      if (poll(p, 2, 100) <= 0) continue;
      char b[64];
      if (p[0].revents & POLLIN) { int c = accept(t, 0, 0); if (c >= 0) { printf("VERBUND-%d tcp\n", uid); if (write(c, "hallo\n", 6) != 6) perror("write"); close(c); } }
      if (p[1].revents & POLLIN && recv(u, b, sizeof b, 0) >= 0) printf("VERBUND-%d udp\n", uid);
      fflush(stdout);
    }
    _exit(0);
  }
  waitpid(k, 0, 0);
}

// a rule for the firewall: the file is written as a whole and applied when it is closed
static void rule(const char *r) { order("/proc/ultar/firewall", r); }

int main(int argc, char **argv) {
  if (argc < 3) return serve();
  int p1 = atoi(argv[1]), p2 = atoi(argv[2]);
  show("/proc/meminfo", 2);
  rule("offen 8080 nutzer 4242\n");
  show("/proc/ultar/firewall", -1);
  pid_t d = fork();
  if (d == 0) _exit(serve());
  sleep(p1);
  rule("offen 8080\noffen udp 8082\noffen 8083\n");
  printf("PHASE2\n"); fflush(stdout);
  pid_t s = fork();
  if (s == 0) { stau(30); _exit(0); }
  // the older device group on: held by root the ports stay invisible, held by its own service (852) they are open
  order("/proc/ultar/verbund", "an");
  show("/proc/ultar/firewall", -1);
  verbund(0, 14);
  verbund(852, 14);
  order("/proc/ultar/verbund", "aus");
  printf("VERBUND-ENDE\n"); fflush(stdout);
  sleep(p2 > 28 ? p2 - 28 : 0);
  show("/proc/meminfo", 2);
  show("/proc/ultar/sicherheit", -1);
  show("/proc/ultar/firewall", -1);
  closed_count();
  waitpid(s, 0, 0);
  kill(d, SIGKILL);
  waitpid(d, 0, 0);
  printf("KERN-%d-LEBT\n", 6 * 7); fflush(stdout);
  return 0;
}
