// WLAN: eigenes Netz zum Prüfen (ein Gast bekommt Adresse, Namen und Seiten von hier) oder Gast in einem fremden Netz.
// Befehle, jeweils nach „WLAN “; Einstellungen gelten ab dem nächsten AN und überstehen einen Neustart:
//   AN | AUS                       das eigene Netz (neu) in die Luft | Funk aus, auch als Gast
//   NETZ <kennwort> <name>         Kennwort (8 bis 63 Zeichen, „-“: offenes Netz) und Name
//   ART wpa2 | wpa3 | gemischt
//   KANAL <1-13> [40]              40: so viele MHz breit statt 20
//   PUNKT <0-9>                    je Zahl eine andere Kennung (BSSID): derselbe Name an einem anderen Zugangspunkt
//   LEISTUNG <2-20>                Sendeleistung in dBm, sofort
//   INTERNET ja | nein             sofort: jeden Namen mit der eigenen Adresse beantworten, als wäre hier das Internet | keinen Namen kennen
//   GAST <kennwort> <name>         einem fremden Netz beitreten und eine Adresse holen: beigetreten=1 adresse=… (0.0.0.0: es vergibt keine)
//   SUCHE <name>                   ist das Netz in der Luft? gefunden=1 kanal=… signal=…
//   HOLE http://<wirt>[:port]/<weg>    eine Seite abrufen: status=200 bytes=… ms=… titel=…
//   RUF <adresse> <port> [text]    Verbindung aufbauen, Text schicken: verbunden=1 ms=… antwort=…
//   SEITEN [NEU]                   welcher Gast welche Seite wie oft geholt hat: „.2 example.com/bild 3“ | von vorn zählen
//   STAND                          (was nicht gelang, steht ebenso in der Antwort, etwa verbunden=0; FEHLER heißt: der Befehl war falsch)
// Seiten des eigenen Netzes: /null/<n> liefert n Byte Nullen, POST schluckt alles, jede andere nennt sich selbst. Jede darf von überall gelesen
// werden (Access-Control-Allow-…, auch auf eine Vorfrage): hält etwas eine fremde Seite davon ab, dann der Browser.
#include "pruefgeraet.h"
#include "dhcpserver/dhcpserver.h"
#include "esp_event.h"
#include "esp_http_server.h"
#include "esp_mac.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "esp_wifi_ap_get_sta_list.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "lwip/netdb.h"
#include "lwip/sockets.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { STILL, PUNKT, GAST };
enum { WPA2, WPA3, GEMISCHT, SCHUTZARTEN };
enum { GAESTE_MAX = 4, BEITRITT_MS = 15000, RUF_MS = 8000, ANTWORT_MS = 5000, NAMEN_TTL_S = 5 };
static const char *const SCHUTZ[] = {"wpa2", "wpa3", "gemischt"};
static const char NAME[] = "Ultar-Pruef-WLAN", KENNWORT[] = "nur-zum-pruefen";  // ab Werk; ein Wegwerfkennwort, hier gibt es nichts zu holen
#define EIGENE_ADRESSE ESP_IP4TOADDR(192, 168, 77, 1)

static esp_netif_t *netz, *gast;
static volatile int jetzt = STILL;
static volatile bool beigetreten, adresse_da;  // als Gast
static wifi_auth_mode_t beitritt_mit;
static int angemeldet, abgemeldet, adressen, falsch, letzter_grund, seiten, fragen, tueren;
static uint64_t geliefert, geschluckt;

static int64_t ms(void) { return esp_timer_get_time() / 1000; }
static int warten(volatile bool *was, int frist) {
  for (; frist > 0 && !*was; frist -= 50) vTaskDelay(pdMS_TO_TICKS(50));
  return *was;
}

static void ereignis(void *egal, esp_event_base_t wer, int32_t was, void *d) {
  if (wer == IP_EVENT) {
    if (was == IP_EVENT_AP_STAIPASSIGNED) adressen++;
    if (was == IP_EVENT_STA_GOT_IP || was == IP_EVENT_STA_LOST_IP) adresse_da = was == IP_EVENT_STA_GOT_IP;
    return;
  }
  switch (was) {
  case WIFI_EVENT_AP_STACONNECTED: angemeldet++; break;
  case WIFI_EVENT_AP_STADISCONNECTED: abgemeldet++, letzter_grund = ((wifi_event_ap_stadisconnected_t *)d)->reason; break;
  case WIFI_EVENT_AP_WRONG_PASSWORD: falsch++; break;
  case WIFI_EVENT_STA_CONNECTED: beigetreten = true, beitritt_mit = ((wifi_event_sta_connected_t *)d)->authmode; break;
  case WIFI_EVENT_STA_DISCONNECTED: beigetreten = adresse_da = false, letzter_grund = ((wifi_event_sta_disconnected_t *)d)->reason; break;
  }
  if (jetzt == GAST && (was == WIFI_EVENT_STA_START || was == WIFI_EVENT_STA_DISCONNECTED)) esp_wifi_connect();
}

// ---- was es im eigenen Netz gibt ----

static struct { int mal; uint8_t gast; char ziel[56]; } buch[14];
static int daneben;  // Seiten, für die im Buch kein Platz mehr war

// die Anfrage ins Buch eintragen und jedem erlauben, die Antwort zu lesen
static void eintragen(httpd_req_t *r) {
  struct sockaddr_in6 wer = {0};
  socklen_t l = sizeof wer;
  char wirt[24] = "", ziel[sizeof buch[0].ziel];
  uint8_t gast = 0;
  if (!getpeername(httpd_req_to_sockfd(r), (void *)&wer, &l)) gast = wer.sin6_family == AF_INET6 ? ((const uint8_t *)&wer.sin6_addr)[15] : ((const uint8_t *)&((const struct sockaddr_in *)&wer)->sin_addr)[3];
  httpd_req_get_hdr_value_str(r, "Host", wirt, sizeof wirt);
  snprintf(ziel, sizeof ziel, "%s%s%.24s", r->method == HTTP_GET ? "" : r->method == HTTP_POST ? "POST " : "OPTIONS ", wirt, r->uri);
  int i = 0;
  while (i < (int)(sizeof buch / sizeof *buch) && buch[i].mal && (buch[i].gast != gast || strcmp(buch[i].ziel, ziel))) i++;
  if (i == (int)(sizeof buch / sizeof *buch)) daneben++;
  else {
    if (!buch[i].mal) buch[i].gast = gast, memcpy(buch[i].ziel, ziel, sizeof ziel);
    buch[i].mal++;
  }
  httpd_resp_set_hdr(r, "Access-Control-Allow-Origin", "*");
  httpd_resp_set_hdr(r, "Access-Control-Allow-Private-Network", "true");
}

static const char *buch_lesen(const char *rest, char *aus, size_t n) {
  if (!strcmp(rest, "NEU")) return memset(buch, 0, sizeof buch), daneben = 0, NULL;
  if (*rest) return "SEITEN oder SEITEN NEU";
  int p = snprintf(aus, n, " daneben=%d", daneben);
  for (int i = 0; i < (int)(sizeof buch / sizeof *buch) && buch[i].mal && p < (int)n; i++) p += snprintf(aus + p, n - p, " | .%d %s %d", buch[i].gast, buch[i].ziel, buch[i].mal);
  return NULL;
}

// die Vorfrage eines Browsers: ja, jeder darf
static esp_err_t vorfrage(httpd_req_t *r) {
  eintragen(r);
  httpd_resp_set_hdr(r, "Access-Control-Allow-Methods", "GET, POST, OPTIONS");
  httpd_resp_set_hdr(r, "Access-Control-Allow-Headers", "*");
  httpd_resp_set_status(r, "204 No Content");
  return httpd_resp_send(r, NULL, 0);
}

static esp_err_t seite(httpd_req_t *r) {
  char wirt[64] = "", h[640];
  eintragen(r);
  httpd_req_get_hdr_value_str(r, "Host", wirt, sizeof wirt);
  const int n = snprintf(h, sizeof h, "<!doctype html><html lang=de><meta charset=utf-8><title>Prüfgerät</title><body style='font:28px sans-serif;margin:2em'>"
    "<h1>Ultar-Prüfgerät</h1><p>Selbst gebaut (ESP32-S3), hier ist kein Internet.<p>Gefragt: %s<p>Seite %d</body></html>\n", wirt, ++seiten);
  httpd_resp_set_type(r, "text/html; charset=utf-8");
  httpd_resp_set_hdr(r, "Cache-Control", "no-store");
  return httpd_resp_send(r, h, n);
}

static esp_err_t nullen(httpd_req_t *r) {
  static const char LEER[4096];
  char kopf[160];
  uint32_t rest = strtoul(r->uri + strlen("/null/"), NULL, 10);
  eintragen(r);
  int n = snprintf(kopf, sizeof kopf, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: %lu\r\n\r\n", (unsigned long)rest);
  if (httpd_send(r, kopf, n) != n) return ESP_FAIL;
  for (; rest; rest -= n, geliefert += n)
    if ((n = httpd_send(r, LEER, rest < sizeof LEER ? rest : sizeof LEER)) <= 0) return ESP_FAIL;
  return ESP_OK;
}

static esp_err_t schlucken(httpd_req_t *r) {
  static char weg[4096];
  const int64_t seit = ms();
  size_t rest = r->content_len;
  eintragen(r);
  for (int n; rest; rest -= n, geschluckt += n)
    if ((n = httpd_req_recv(r, weg, rest < sizeof weg ? rest : sizeof weg)) <= 0) return ESP_FAIL;
  snprintf(weg, sizeof weg, "%u Bytes in %lld ms\n", (unsigned)r->content_len, ms() - seit);
  return httpd_resp_sendstr(r, weg);
}

// eine Frage nach einem Namen steht in b (n Byte): die Antwort an dieselbe Stelle, ihre Länge zurück (0: keine)
static int antworten(uint8_t *b, int n) {
  static const uint8_t EINE[] = {0xC0, 12, 0, 1, 0, 1, 0, 0, 0, NAMEN_TTL_S, 0, 4};  // Name wie gefragt, A, IN, Dauer, vier Byte
  const uint32_t adresse = EIGENE_ADRESSE;
  int p = 12;
  while (p < n && b[p]) p += b[p] + 1;
  if (n < 12 || (p += 5) > n || b[2] & 0x80) return 0;
  const bool kennt = merke("wlan_internet", 1), a = kennt && !b[p - 4] && b[p - 3] == 1;
  const uint8_t kopf[] = {0x80 | (b[2] & 1), 0x80 | (kennt ? 0 : 2), 0, 1, 0, a, 0, 0, 0, 0};
  memcpy(b + 2, kopf, sizeof kopf);
  if (!a) return p;
  memcpy(b + p, EINE, sizeof EINE);
  memcpy(b + p + sizeof EINE, &adresse, 4);
  return p + sizeof EINE + 4;
}

static int offen(int art, uint16_t port) {
  const struct sockaddr_in hier = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_ANY)};
  int s = socket(AF_INET, art, 0);
  if (s >= 0 && (bind(s, (const void *)&hier, sizeof hier) || (art == SOCK_STREAM && listen(s, 4)))) close(s), s = -1;
  return s;
}

// Namen (53) und die Tür, an der ein Rechner klopft, um das Internet zu finden (443: annehmen, schließen)
static void auskunft(void *egal) {
  static uint8_t b[600];
  const int namen = offen(SOCK_DGRAM, 53), tuer = offen(SOCK_STREAM, 443);
  for (;;) {
    fd_set s;
    FD_ZERO(&s);
    FD_SET(namen, &s);
    FD_SET(tuer, &s);
    if (select((namen > tuer ? namen : tuer) + 1, &s, NULL, NULL, NULL) <= 0) continue;
    if (FD_ISSET(tuer, &s)) {
      const int c = accept(tuer, NULL, NULL);
      if (c >= 0) tueren++, close(c);
    }
    if (FD_ISSET(namen, &s)) {
      struct sockaddr_in von;
      socklen_t l = sizeof von;
      const int n = antworten(b, recvfrom(namen, b, sizeof b - 16, 0, (void *)&von, &l));
      if (n) fragen++, sendto(namen, b, n, 0, (void *)&von, l);
    }
  }
}

static bool dienste(void) {
  static const httpd_uri_t WEGE[] = {{"/null/*", HTTP_GET, nullen, NULL}, {"/*", HTTP_GET, seite, NULL}, {"/*", HTTP_POST, schlucken, NULL}, {"/*", HTTP_OPTIONS, vorfrage, NULL}};
  httpd_config_t c = HTTPD_DEFAULT_CONFIG();
  httpd_handle_t h;
  c.uri_match_fn = httpd_uri_match_wildcard;
  c.lru_purge_enable = true;
  if (httpd_start(&h, &c)) return false;
  for (size_t i = 0; i < sizeof WEGE / sizeof *WEGE; i++) httpd_register_uri_handler(h, WEGE + i);
  return xTaskCreatePinnedToCore(auskunft, "auskunft", 4096, NULL, 6, NULL, 0) == pdPASS;
}

// ---- der Funk ----

static bool bereit(void) {
  static bool fertig;
  if (fertig) return true;
  const wifi_init_config_t c = WIFI_INIT_CONFIG_DEFAULT();
  const esp_netif_ip_info_t hier = {.ip.addr = EIGENE_ADRESSE, .gw.addr = EIGENE_ADRESSE, .netmask.addr = ESP_IP4TOADDR(255, 255, 255, 0)};
  const esp_netif_dns_info_t namen = {.ip = {.type = ESP_IPADDR_TYPE_V4, .u_addr.ip4.addr = EIGENE_ADRESSE}};
  dhcps_offer_t nennen = OFFER_DNS;
  if (esp_netif_init() || esp_event_loop_create_default()) return false;
  netz = esp_netif_create_default_wifi_ap(), gast = esp_netif_create_default_wifi_sta();
  if (esp_wifi_init(&c) || esp_wifi_set_storage(WIFI_STORAGE_RAM) || esp_wifi_set_country_code("DE", true)) return false;
  esp_netif_dhcps_stop(netz);
  if (esp_netif_set_ip_info(netz, &hier) || esp_netif_set_dns_info(netz, ESP_NETIF_DNS_MAIN, (void *)&namen)) return false;
  esp_netif_dhcps_option(netz, ESP_NETIF_OP_SET, ESP_NETIF_DOMAIN_NAME_SERVER, &nennen, sizeof nennen);
  esp_netif_dhcps_start(netz);
  esp_netif_set_hostname(gast, "Ultar-Pruef-Gast");
  esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, ereignis, NULL);
  esp_event_handler_register(IP_EVENT, ESP_EVENT_ANY_ID, ereignis, NULL);
  return fertig = dienste();
}

static const char *still(void) {
  jetzt = STILL;
  beigetreten = adresse_da = false;
  if (netz) esp_wifi_stop();
  return NULL;
}

static const char *netz_an(void) {
  char name[33], kennwort[64];
  uint8_t kennung[6];
  const int schutz = merke("wlan_art", GEMISCHT) % SCHUTZARTEN, punkt = merke("wlan_punkt", 0);
  static const wifi_auth_mode_t ARTEN_WPA[] = {WIFI_AUTH_WPA2_PSK, WIFI_AUTH_WPA3_PSK, WIFI_AUTH_WPA2_WPA3_PSK};
  if (!bereit()) return "WLAN startet nicht";
  still();
  merke_text("wlan_name", NAME, name, sizeof name), merke_text("wlan_kennwort", KENNWORT, kennwort, sizeof kennwort);
  wifi_config_t c = {.ap = {.ssid_len = strlen(name), .channel = merke("wlan_kanal", 6), .max_connection = GAESTE_MAX, .beacon_interval = 100, .dtim_period = 2,
    .authmode = kennwort[0] ? ARTEN_WPA[schutz] : WIFI_AUTH_OPEN, .pairwise_cipher = WIFI_CIPHER_TYPE_CCMP, .pmf_cfg.required = schutz == WPA3, .sae_pwe_h2e = WPA3_SAE_PWE_BOTH}};
  memcpy(c.ap.ssid, name, strlen(name)), memcpy(c.ap.password, kennwort, strlen(kennwort));
  esp_read_mac(kennung, ESP_MAC_WIFI_SOFTAP);
  if (punkt) kennung[0] |= 2, kennung[4] ^= punkt;  // selbst vergeben
  if (esp_wifi_set_mode(WIFI_MODE_AP) || esp_wifi_set_mac(WIFI_IF_AP, kennung) || esp_wifi_set_config(WIFI_IF_AP, &c)) return "WLAN nimmt das Netz so nicht";
  esp_wifi_set_bandwidth(WIFI_IF_AP, merke("wlan_breit", 0) ? WIFI_BW_HT40 : WIFI_BW_HT20);
  if (esp_wifi_start()) return "WLAN sendet nicht";
  esp_wifi_set_max_tx_power(merke("wlan_dbm", 20) * 4);
  jetzt = PUNKT;
  return NULL;
}

static void stand_gast(char *aus, size_t n) {
  esp_netif_ip_info_t i = {0};
  esp_netif_dns_info_t d = {0};
  wifi_ap_record_t r = {0};
  esp_netif_get_ip_info(gast, &i), esp_netif_get_dns_info(gast, ESP_NETIF_DNS_MAIN, &d), esp_wifi_sta_get_ap_info(&r);
  snprintf(aus, n, " gast_in=%s beigetreten=%d adresse=" IPSTR " router=" IPSTR " namen=" IPSTR " kanal=%d signal=%d schutz=%s grund=%d", (char *)r.ssid, beigetreten, IP2STR(&i.ip), IP2STR(&i.gw),
           IP2STR(&d.ip.u_addr.ip4), r.primary, r.rssi, beitritt_mit == WIFI_AUTH_WPA3_PSK ? "wpa3" : beitritt_mit == WIFI_AUTH_WPA2_WPA3_PSK ? "gemischt" : beitritt_mit == WIFI_AUTH_OPEN ? "offen" : "wpa2", letzter_grund);
}

static const char *gast_sein(const char *rest, bool nur_suchen, char *aus, size_t n) {
  const char *name = nur_suchen ? rest : rest + strcspn(rest, " ");
  const size_t k = name - rest;
  while (*name == ' ') name++;
  if (!*name || strlen(name) > 32 || k > 63) return "Name fehlt";
  if (!bereit()) return "WLAN startet nicht";
  still();
  wifi_config_t c = {.sta = {.pmf_cfg.capable = true, .sae_pwe_h2e = WPA3_SAE_PWE_BOTH, .scan_method = WIFI_ALL_CHANNEL_SCAN}};
  memcpy(c.sta.ssid, name, strlen(name));
  if (k > 1) memcpy(c.sta.password, rest, k);
  if (esp_wifi_set_mode(WIFI_MODE_STA) || esp_wifi_set_config(WIFI_IF_STA, &c)) return "WLAN nimmt das so nicht";
  jetzt = nur_suchen ? STILL : GAST;
  if (esp_wifi_start()) return "WLAN startet nicht";
  if (!nur_suchen) {
    warten(&adresse_da, BEITRITT_MS);  // ohne Adresse bleibt es Gast: das Netz vergibt vielleicht keine
    return stand_gast(aus, n), NULL;
  }
  const wifi_scan_config_t s = {.ssid = (uint8_t *)c.sta.ssid};
  wifi_ap_record_t da[4];
  uint16_t zahl = 4;
  if (esp_wifi_scan_start(&s, true) || esp_wifi_scan_get_ap_records(&zahl, da)) zahl = 0;
  still();
  snprintf(aus, n, " gefunden=%d", zahl);
  for (int i = 0; i < zahl; i++)
    snprintf(aus + strlen(aus), n - strlen(aus), " kanal=%d signal=%d schutz=%d kennung=%02X:%02X", da[i].primary, da[i].rssi, da[i].authmode, da[i].bssid[4], da[i].bssid[5]);
  return NULL;
}

// ---- nach draußen ----

static int verbinden(const char *wirt, const char *port, int frist) {
  const struct addrinfo art = {.ai_family = AF_INET, .ai_socktype = SOCK_STREAM};
  struct addrinfo *wohin = NULL;
  if (getaddrinfo(wirt, port, &art, &wohin) || !wohin) return errno = EHOSTUNREACH, -1;
  const int s = socket(AF_INET, SOCK_STREAM, 0);
  const struct timeval t = {.tv_sec = frist / 1000}, a = {.tv_sec = ANTWORT_MS / 1000};
  fd_set f;
  int fehler = EMFILE;
  if (s >= 0) {
    socklen_t l = sizeof fehler;
    fcntl(s, F_SETFL, O_NONBLOCK);
    connect(s, wohin->ai_addr, wohin->ai_addrlen);
    FD_ZERO(&f);
    FD_SET(s, &f);
    if (select(s + 1, NULL, &f, NULL, (struct timeval *)&t) <= 0) fehler = ETIMEDOUT;
    else getsockopt(s, SOL_SOCKET, SO_ERROR, &fehler, &l);
    fcntl(s, F_SETFL, 0);
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &a, sizeof a);
  }
  freeaddrinfo(wohin);
  if (!fehler) return s;
  if (s >= 0) close(s);
  return errno = fehler, -1;
}

// nur, was sich in einer Zeile zeigen lässt
static char *zeigbar(char *t) {
  for (char *p = t; *p; p++) if ((uint8_t)*p < ' ') *p = ' ';
  return t;
}

static const char *ruf(const char *rest, char *aus, size_t n) {
  char wirt[64], port[8], antwort[81] = "";
  int ende = 0;
  if (sscanf(rest, "%63s %7s%n", wirt, port, &ende) < 2) return "RUF <adresse> <port> [text]";
  const int64_t seit = ms();
  const int s = verbinden(wirt, port, RUF_MS), dauer = ms() - seit;
  if (s < 0) return snprintf(aus, n, " verbunden=0 ms=%d grund=%s", dauer, strerror(errno)), NULL;
  if (rest[ende]) send(s, rest + ende + 1, strlen(rest + ende + 1), 0), send(s, "\r\n", 2, 0);
  const int m = recv(s, antwort, sizeof antwort - 1, 0);
  antwort[m > 0 ? m : 0] = 0;
  close(s);
  snprintf(aus, n, " verbunden=1 ms=%d antwort=%s", dauer, zeigbar(antwort));
  return NULL;
}

static const char *hole(const char *rest, char *aus, size_t n) {
  static char b[2048];
  char wirt[64], port[8] = "80", titel[61] = "";
  int ende = 0, m;
  if (sscanf(rest, "http://%63[^/:]%n", wirt, &ende) < 1) return "HOLE http://<wirt>/<weg>";
  if (rest[ende] == ':') sscanf(rest + ende, ":%7[0-9]", port), ende += 1 + strlen(port);
  const int64_t seit = ms();
  const int s = verbinden(wirt, port, RUF_MS);
  if (s < 0) return snprintf(aus, n, " status=0 grund=%s", strerror(errno)), NULL;
  m = snprintf(b, sizeof b, "GET %s HTTP/1.0\r\nHost: %s\r\nUser-Agent: Ultar-Pruefgeraet\r\nConnection: close\r\n\r\n", rest[ende] ? rest + ende : "/", wirt);
  send(s, b, m, 0);
  uint64_t alle = 0;
  int status = 0;
  while ((m = recv(s, b, sizeof b - 1, 0)) > 0) {
    b[m] = 0;
    if (!alle) sscanf(b, "HTTP/%*s %d", &status);
    const char *t = titel[0] ? NULL : strstr(b, "<title>");
    if (t) snprintf(titel, sizeof titel, "%.*s", (int)strcspn(t + 7, "<"), t + 7);
    alle += m;
  }
  close(s);
  snprintf(aus, n, " status=%d bytes=%llu ms=%lld titel=%s", status, alle, ms() - seit, zeigbar(titel));
  return NULL;
}

// ---- Befehle ----

static void stand_punkt(char *aus, size_t n) {
  wifi_sta_list_t l = {0};
  wifi_sta_mac_ip_list_t a = {0};
  wifi_config_t c;
  uint8_t kanal = 0, k[6];
  wifi_second_chan_t zweiter = 0;
  esp_wifi_get_config(WIFI_IF_AP, &c), esp_wifi_get_mac(WIFI_IF_AP, k), esp_wifi_get_channel(&kanal, &zweiter);
  esp_wifi_ap_get_sta_list(&l), esp_wifi_ap_get_sta_list_with_ip(&l, &a);
  snprintf(aus, n, " netz=%.*s schutz=%s kanal=%d breite=%d kennung=%02X:%02X internet=%s an=%d adressen=%d ab=%d falsch=%d grund=%d seiten=%d fragen=%d tueren=%d geliefert=%llu geschluckt=%llu gaeste=%d",
           c.ap.ssid_len, c.ap.ssid, c.ap.authmode == WIFI_AUTH_OPEN ? "offen" : SCHUTZ[merke("wlan_art", GEMISCHT) % SCHUTZARTEN], kanal, zweiter ? 40 : 20, k[4], k[5],
           merke("wlan_internet", 1) ? "ja" : "nein", angemeldet, adressen, abgemeldet, falsch, letzter_grund, seiten, fragen, tueren, geliefert, geschluckt, l.num);
  for (int i = 0; i < l.num; i++)
    snprintf(aus + strlen(aus), n - strlen(aus), " gast=" IPSTR " signal=%d art=%s", IP2STR(&a.sta[i].ip), l.sta[i].rssi, l.sta[i].phy_11n ? "n" : l.sta[i].phy_11g ? "g" : "b");
}

static const char *netz_nennen(const char *rest) {
  char kennwort[64];
  const size_t k = strcspn(rest, " ");
  const char *name = rest + k + strspn(rest + k, " ");
  const bool ohne = k == 1 && rest[0] == '-';
  if (!*name || strlen(name) > 32 || (!ohne && (k < 8 || k > 63))) return "NETZ <kennwort, 8 bis 63 Zeichen, oder -> <name>";
  snprintf(kennwort, sizeof kennwort, "%.*s", ohne ? 0 : (int)k, rest);
  merken_text("wlan_name", name), merken_text("wlan_kennwort", kennwort);
  return NULL;
}

static const char *einstellen(const char *z, const char *rest) {
  const int zahl = atoi(rest);
  if (!strcmp(z, "KANAL")) {
    if (zahl < 1 || zahl > 13) return "KANAL 1 bis 13";
    return merken("wlan_kanal", zahl), merken("wlan_breit", strstr(rest, " 40") != NULL), NULL;
  }
  if (!strcmp(z, "PUNKT")) return zahl < 0 || zahl > 9 ? "PUNKT 0 bis 9" : (merken("wlan_punkt", zahl), NULL);
  if (!strcmp(z, "LEISTUNG")) return zahl < 2 || zahl > 20 ? "LEISTUNG 2 bis 20" : (merken("wlan_dbm", zahl), jetzt == STILL || !esp_wifi_set_max_tx_power(zahl * 4) ? NULL : "nicht angenommen");
  if (!strcmp(z, "INTERNET")) return strcmp(rest, "ja") && strcmp(rest, "nein") ? "INTERNET ja oder nein" : (merken("wlan_internet", !strcmp(rest, "ja")), NULL);
  for (int i = 0; !strcmp(z, "ART") && i < SCHUTZARTEN; i++) if (!strcmp(rest, SCHUTZ[i])) return merken("wlan_art", i), NULL;
  return !strcmp(z, "ART") ? "ART wpa2, wpa3 oder gemischt" : "unbekannt";
}

static const char *wlan_befehl(const char *z, char *aus, size_t n) {
  char wort[12];
  const size_t l = strcspn(z, " ");
  const char *rest = z + l + strspn(z + l, " ");
  snprintf(wort, sizeof wort, "%.*s", (int)l, z);
  if (!strcmp(wort, "AN")) return merken("wlan", 1), netz_an();
  if (!strcmp(wort, "AUS")) return merken("wlan", 0), still();
  if (!strcmp(wort, "NETZ")) return netz_nennen(rest);
  if (!strcmp(wort, "GAST") || !strcmp(wort, "SUCHE")) return gast_sein(rest, wort[0] == 'S', aus, n);
  if (!strcmp(wort, "STAND")) return jetzt == PUNKT ? stand_punkt(aus, n) : jetzt == GAST ? stand_gast(aus, n) : (void)snprintf(aus, n, " aus"), NULL;
  if (!strcmp(wort, "SEITEN")) return buch_lesen(rest, aus, n);
  if (!strcmp(wort, "RUF") || !strcmp(wort, "HOLE")) return jetzt == STILL ? "WLAN ist aus" : wort[0] == 'R' ? ruf(rest, aus, n) : hole(rest, aus, n);
  return einstellen(wort, rest);
}

bool wlan(const char *befehl, char *aus, size_t n) {
  const char *grund = wlan_befehl(befehl, aus, n);
  if (grund && grund != aus) snprintf(aus, n, "%s", grund);
  return !grund;
}

void wlan_start(void) {
  if (merke("wlan", 0)) netz_an();
}
