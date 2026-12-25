// Befehle über die serielle Leitung (115200 Baud), je Zeile einer; Antwort „OK <zeile>“ oder „FEHLER <grund>“, nach dem Start „BEREIT“:
//   P                             da?
//   T <text>  K <taste>[+<taste>]  M <dx> <dy>  C [l|r]  D  W <rad>     Tastatur und Maus am USB
//   U <0-3>                       neu anmelden: 0 nur Tastatur und Maus, 1 dazu Kamera mit Mikrofon (MJPEG), 2 ebenso (nur unkomprimiert), 3 dazu Headset
//   J <länge> <crc32>, dann base64-Zeilen    Bild vor die Linse (JPEG 640x480, tools/bios-fern/bild.py); J 0: das Testbild
//   V                             Stand
//   BT …                          Tastatur und Maus über Bluetooth (funk.c)
//   TON …                         was das Headset hört, was das Mikrofon liefert (ton.c)
//   WLAN …                        eigenes WLAN zum Prüfen oder Gast in einem fremden (wlan.c)
#include "pruefgeraet.h"
#include "driver/uart.h"
#include "esp_rom_crc.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "mbedtls/base64.h"
#include "nvs.h"
#include "nvs_flash.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { LEITUNG = UART_NUM_0, ZEILE_MAX = 2048, EMPFANG = 32 * 1024, BILDZEILE_MS = 3000, STILLE_MS = 500 };

static nvs_handle_t gemerkt;

uint32_t merke(const char *name, uint32_t sonst) {
  uint32_t wert = sonst;
  nvs_get_u32(gemerkt, name, &wert);
  return wert;
}

void merken(const char *name, uint32_t wert) {
  if (merke(name, ~wert) == wert) return;
  nvs_set_u32(gemerkt, name, wert);
  nvs_commit(gemerkt);
}

const char *merke_text(const char *name, const char *sonst, char *aus, size_t n) {
  size_t l = n;
  if (nvs_get_str(gemerkt, name, aus, &l) != ESP_OK) snprintf(aus, n, "%s", sonst);
  return aus;
}

void merken_text(const char *name, const char *wert) {
  nvs_set_str(gemerkt, name, wert);
  nvs_commit(gemerkt);
}

static void sagen(const char *a, const char *b) {
  static char aus[ZEILE_MAX + 16];
  int n = snprintf(aus, sizeof aus, "%s%s\r\n", a, b);
  uart_write_bytes(LEITUNG, aus, n < (int)sizeof aus ? n : (int)sizeof aus - 1);
}

// eine Zeile ohne ihr Ende; false, wenn so lange nichts kommt
static bool zeile(char *z, TickType_t frist) {
  size_t n = 0;
  for (uint8_t c;;) {
    if (uart_read_bytes(LEITUNG, &c, 1, frist) != 1) return false;
    if (c == '\n') break;
    if (n < ZEILE_MAX - 1) z[n++] = c;
  }
  while (n && (uint8_t)z[n - 1] <= ' ') n--;
  z[n] = 0;
  return true;
}

static const char *bild_empfangen(size_t soll, uint32_t pruefsumme) {
  static char z[ZEILE_MAX];
  size_t ist = 0, n;
  if (soll > bild_groesse_max()) return "Bild zu gross";
  while (ist < soll) {
    if (!zeile(z, pdMS_TO_TICKS(BILDZEILE_MS))) return "Bild abgebrochen";
    if (mbedtls_base64_decode(bild_puffer() + ist, soll - ist, &n, (uint8_t *)z, strlen(z))) return "kein base64";
    ist += n;
  }
  return esp_rom_crc32_le(0, bild_puffer(), soll) == pruefsumme ? bild_neu(soll) : "Pruefsumme falsch";
}

static const char *bild(const char *rest) {
  char *weiter;
  size_t laenge = strtoul(rest, &weiter, 10);
  if (!laenge) return bild_testbild(), NULL;
  const char *grund = bild_empfangen(laenge, strtoul(weiter, NULL, 16));
  // was vom Bild noch unterwegs ist, ist kein Befehl
  for (uint8_t weg[64]; grund && uart_read_bytes(LEITUNG, weg, sizeof weg, pdMS_TO_TICKS(STILLE_MS)) > 0;) {}
  return grund;
}

// NULL: getan (in aus steht vielleicht mehr dazu), sonst der Grund
static const char *ausfuehren(const char *z, char *aus, size_t n) {
  const char *rest = z[1] ? z + 2 : "";
  if (!strncmp(z, "BT ", 3)) return funk(z + 3, aus, n) ? NULL : aus;
  if (!strncmp(z, "TON ", 4)) return ton(z + 4, aus, n) ? NULL : aus;
  if (!strncmp(z, "WLAN ", 5)) return wlan(z + 5, aus, n) ? NULL : aus;
  if (z[1] && z[1] != ' ') return "unbekannt";
  switch (z[0]) {
  case 'P': return NULL;
  case 'T': case 'K': case 'M': case 'C': case 'D': case 'W': return eingabe(usb_senden, z[0], rest) ? NULL : "am USB nicht angenommen";
  case 'J': return bild(rest);
  case 'U':
    if (*rest < '0' || *rest >= '0' + ARTEN) return "U 0 bis 3";
    merken("art", *rest - '0');
    usb_art(*rest - '0');
    return NULL;
  case 'V':
    snprintf(aus, n, " art=%d usb=%d ", usb_jetzt(), usb_da());
    kamera_stand(aus + strlen(aus), n - strlen(aus));
    return NULL;
  }
  return "unbekannt";
}

void app_main(void) {
  static char z[ZEILE_MAX], aus[768];
  const uart_config_t c = {.baud_rate = 115200, .data_bits = UART_DATA_8_BITS, .parity = UART_PARITY_DISABLE, .stop_bits = UART_STOP_BITS_1, .source_clk = UART_SCLK_DEFAULT};
  ESP_ERROR_CHECK(uart_driver_install(LEITUNG, EMPFANG, 0, 0, NULL, 0));
  ESP_ERROR_CHECK(uart_param_config(LEITUNG, &c));
  if (nvs_flash_init() != ESP_OK) {
    ESP_ERROR_CHECK(nvs_flash_erase());
    ESP_ERROR_CHECK(nvs_flash_init());
  }
  ESP_ERROR_CHECK(nvs_open("pruefgeraet", NVS_READWRITE, &gemerkt));
  kamera_start();
  ton_start();
  usb_start(merke("art", NUR_EINGABE) % ARTEN);
  funk_start();
  wlan_start();
  sagen("BEREIT", "");
  for (;;) {
    if (!zeile(z, portMAX_DELAY) || !z[0]) continue;
    aus[0] = 0;
    const char *grund = ausfuehren(z, aus, sizeof aus);
    if (grund) sagen("FEHLER ", grund);
    else if (aus[0]) z[strcspn(z, " ")] = 0, sagen("OK ", strcat(z, aus));
    else sagen("OK ", z);
  }
}
